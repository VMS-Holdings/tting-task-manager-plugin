//! The contacts and companies that are there, for finding the ones a text speaks of.
use super::plain;
use crate::cx::Cx;
use crate::store;
use plugin_kit::db;
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

/// What stands around the name of a firm.
const FORMS: &[&str] = &["주식회사", "유한회사", "(주)", "㈜", "(유)", "株式会社", "有限会社", "(株)", "有限公司", "股份有限公司", " inc", " ltd", " llc", " co", " corp", " gmbh", " s.a", " ltda"];
const PHONE: usize = 8;

#[derive(Debug, Clone)]
pub struct Person {
    pub id: i64,
    pub last: String,
    pub first: String,
    emails: Vec<String>,
    phones: Vec<String>,
    pub company: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct Firm {
    pub id: i64,
    pub name: String,
    domains: Vec<String>,
    phone: Option<String>,
}

pub struct Known {
    pub people: Vec<Person>,
    pub firms: Vec<Firm>,
}

/// The last eight digits: the rest is written in many ways.
pub fn tail(phone: &str) -> Option<String> {
    let digits = plain::digits(phone);
    digits.len().checked_sub(PHONE).map(|from| digits[from..].to_string())
}

pub fn firm_key(name: &str) -> String {
    let folded: String = plain::fold(name).into_iter().collect::<String>().replace([',', '.'], " ");
    let bare = FORMS.iter().fold(format!(" {folded} "), |s, form| if form.starts_with(' ') { s.replace(&format!("{form} "), " ") } else { s.replace(form, " ") });
    let key = plain::key(&bare);
    if key.is_empty() { plain::key(name) } else { key }
}

/// The digits of what can be phone numbers in a text. Two that stand side by side come as one.
fn numbers(text: &str) -> Vec<String> {
    let folded: String = plain::fold(text).into_iter().collect();
    folded.split(|c: char| !(c.is_ascii_digit() || " +-().".contains(c))).map(plain::digits).filter(|d| d.len() >= PHONE).collect()
}

fn holds(numbers: &[String], tail: &str) -> bool {
    numbers.iter().any(|n| n.contains(tail))
}

fn emails(text: &str) -> Vec<String> {
    let folded: String = text.to_lowercase();
    let part = |c: char| c.is_ascii_alphanumeric() || "._%+-@".contains(c);
    folded.split(|c| !part(c)).map(|w| w.trim_matches('.')).filter(|w| w.contains('@')).map(String::from).collect()
}

/// Does the text name this one? A name inside a longer word is another word, except in scripts without spaces.
fn names(text: &[char], name: &str) -> bool {
    let name: Vec<char> = plain::fold(name).into_iter().filter(|c| *c != ' ').collect();
    if name.len() < 2 {
        return false;
    }
    let spaced = |c: char| c.is_alphabetic() && !('\u{3040}'..='\u{9fff}').contains(&c);
    (0..text.len()).any(|from| {
        if from > 0 && spaced(text[from - 1]) && spaced(name[0]) {
            return false;
        }
        let (mut i, mut n) = (from, 0);
        while i < text.len() && n < name.len() {
            if text[i] == name[n] {
                (i, n) = (i + 1, n + 1);
            } else if n > 0 && text[i] == ' ' {
                i += 1;
            } else {
                return false;
            }
        }
        n == name.len() && !(name[n - 1].is_ascii_alphanumeric() && text.get(i).is_some_and(char::is_ascii_alphanumeric))
    })
}

impl Known {
    pub fn read(c: &Connection) -> Out<Self> {
        let mut addresses: HashMap<i64, Vec<String>> = HashMap::new();
        for (id, value) in db::all(c, "SELECT record, value FROM addresses", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            addresses.entry(id).or_default().push(value);
        }
        let mut of = |id: i64| addresses.remove(&id).unwrap_or_default();
        let sql = "SELECT r.id, coalesce(r.last, ''), coalesce(r.first, ''), coalesce(r.phone, ''), coalesce(r.mobile, ''),
                (SELECT l.other FROM links l JOIN records o ON o.id = l.other WHERE l.record = r.id AND l.main = 1 AND o.deleted_at IS NULL)
            FROM records r WHERE r.kind = 'contact' AND r.deleted_at IS NULL ORDER BY r.id";
        let person = |r: &plugin_kit::rusqlite::Row| {
            let phones = [r.get::<_, String>(3)?, r.get::<_, String>(4)?].iter().filter_map(|p| tail(p)).collect();
            Ok(Person { id: r.get(0)?, last: r.get(1)?, first: r.get(2)?, emails: of(r.get(0)?), phones, company: r.get(5)? })
        };
        let people = db::all(c, sql, [], person)?;
        let sql = "SELECT id, coalesce(name, ''), coalesce(phone, '') FROM records WHERE kind = 'company' AND deleted_at IS NULL ORDER BY id";
        let firms = db::all(c, sql, [], |r| Ok(Firm { id: r.get(0)?, name: r.get(1)?, domains: of(r.get(0)?), phone: tail(&r.get::<_, String>(2)?) }))?;
        Ok(Known { people, firms })
    }

    /// Those whose email, phone or name stands in the text.
    pub fn people_in(&self, text: &str) -> Vec<&Person> {
        let (folded, emails, numbers) = (plain::fold(text), emails(text), numbers(text));
        let either = |p: &Person| [format!("{}{}", p.last, p.first), format!("{}{}", p.first, p.last)].iter().any(|n| !p.last.is_empty() && !p.first.is_empty() && names(&folded, n));
        self.people.iter().filter(|p| p.emails.iter().any(|e| emails.contains(e)) || p.phones.iter().any(|t| holds(&numbers, t)) || either(p)).collect()
    }

    pub fn firms_in(&self, text: &str) -> Vec<&Firm> {
        let (folded, emails, numbers) = (plain::fold(text), emails(text), numbers(text));
        let hosts: Vec<&str> = emails.iter().filter_map(|e| Some(e.split_once('@')?.1)).collect();
        let named = |f: &Firm| names(&folded, &f.name) || names(&folded, &firm_key(&f.name));
        self.firms.iter().filter(|f| f.domains.iter().any(|d| hosts.contains(&d.as_str())) || f.phone.as_ref().is_some_and(|t| holds(&numbers, t)) || named(f)).collect()
    }

    /// The one it is for sure, and otherwise the ones it could be.
    pub fn person(&self, last: &str, first: &str, email: &str, phone: &str, company: Option<i64>) -> (Option<&Person>, Vec<&Person>) {
        let email = email.to_lowercase();
        let by_email = self.people.iter().find(|p| p.emails.contains(&email));
        let same_phone: Vec<&Person> = tail(phone).map(|t| self.people.iter().filter(|p| p.phones.contains(&t)).collect()).unwrap_or_default();
        if by_email.is_some() || same_phone.len() == 1 {
            return (by_email.or(same_phone.first().copied()), vec![]);
        }
        let name = plain::key(&format!("{last}{first}"));
        if first.trim().is_empty() || last.trim().is_empty() {
            // Only 김 대표: whoever has that name at the same company.
            let part = |p: &&Person| !name.is_empty() && (plain::key(&p.last) == name || plain::key(&p.first) == name || plain::key(&format!("{}{}", p.last, p.first)) == name) && company.is_some() && p.company == company;
            return (None, if same_phone.is_empty() { self.people.iter().filter(part).collect() } else { same_phone });
        }
        let same: Vec<&Person> = self.people.iter().filter(|p| plain::key(&format!("{}{}", p.last, p.first)) == name).collect();
        let elsewhere = |p: &Person| company.is_some() && p.company.is_some() && p.company != company;
        let here: Vec<&Person> = same.iter().filter(|p| company.is_some() && p.company == company).copied().collect();
        match (&here[..], &same[..]) {
            ([one], _) => (Some(one), vec![]),
            ([], [one]) if !elsewhere(one) => (Some(one), vec![]),
            _ => (None, same),
        }
    }

    pub fn firm(&self, name: &str, domain: &str) -> (Option<&Firm>, Vec<&Firm>) {
        let domain = domain.to_lowercase();
        if let Some(found) = self.firms.iter().find(|f| f.domains.contains(&domain)) {
            return (Some(found), vec![]);
        }
        let key = firm_key(name);
        if key.is_empty() {
            return (None, vec![]);
        }
        let same: Vec<&Firm> = self.firms.iter().filter(|f| firm_key(&f.name) == key).collect();
        if let [one] = same[..] {
            return (Some(one), vec![]);
        }
        let near = |f: &&Firm| {
            let other = firm_key(&f.name);
            other.chars().count().min(key.chars().count()) >= 2 && (other.contains(&key) || key.contains(&other))
        };
        (None, if same.is_empty() { self.firms.iter().filter(near).take(5).collect() } else { same })
    }
}

/// Open deals of these records, the newest first.
pub fn open_deals(cx: &Cx, c: &Connection, of: &[i64], most: usize) -> Out<Vec<Value>> {
    let sql = "SELECT DISTINCT r.id FROM links l JOIN records r ON r.id = l.other JOIN stages s ON s.id = r.stage
        WHERE l.record IN (SELECT value FROM json_each(?1)) AND r.kind = 'deal' AND r.deleted_at IS NULL AND s.kind = 'open' ORDER BY r.created_at DESC, r.id DESC LIMIT ?2";
    let ids: Vec<i64> = db::all(c, sql, (json!(of).to_string(), most as i64), |r| r.get(0))?;
    ids.iter().filter_map(|id| store::rec(cx, c, *id).transpose()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(id: i64, last: &str, first: &str, company: Option<i64>) -> Person {
        Person { id, last: last.into(), first: first.into(), emails: vec![format!("p{id}@a.example")], phones: tail(&format!("010-0000-000{id}")).into_iter().collect(), company }
    }

    fn known() -> Known {
        let firm = |id, name: &str| Firm { id, name: name.into(), domains: vec![format!("f{id}.example")], phone: None };
        Known { people: vec![person(1, "오", "유진", Some(11)), person(2, "김", "하늘", Some(12)), person(3, "김", "하늘", None), person(4, "Smith", "Ann", None)], firms: vec![firm(11, "새벽물류"), firm(12, "(주)한빛 상사")] }
    }

    fn ids<T>(all: &[&T], id: fn(&T) -> i64) -> Vec<i64> {
        all.iter().map(|x| id(x)).collect()
    }

    #[test]
    fn finds_whom_a_text_speaks_of() {
        let k = known();
        let people = |text| ids(&k.people_in(text), |p| p.id);
        assert_eq!(people("새벽물류 오유진 과장이랑 통화함"), [1]);
        assert_eq!(people("P2@A.example 로 보냄"), [2]);
        assert_eq!(people("+82 10 0000 0004 로 전화"), [4]);
        assert_eq!((people("met Ann Smith."), people("Joann Smithers")), (vec![4], vec![]));
        assert_eq!(people("푸른김하늘색"), Vec::<i64>::new());
        assert_eq!(ids(&k.firms_in("한빛상사와 (주)새벽물류, x@f12.example"), |f| f.id), [11, 12]);
    }

    #[test]
    fn is_sure_or_offers_the_ones_alike() {
        let k = known();
        let find = |last, first, email, phone, company| {
            let (one, more) = k.person(last, first, email, phone, company);
            (one.map(|p| p.id), ids(&more, |p| p.id))
        };
        assert_eq!(find("오", "유진", "", "", None), (Some(1), vec![]));
        assert_eq!(find("김", "하늘", "", "", None), (None, vec![2, 3]));
        assert_eq!(find("김", "하늘", "", "", Some(12)), (Some(2), vec![]));
        assert_eq!(find("김", "하늘", "p3@a.example", "", Some(12)), (Some(3), vec![]));
        assert_eq!(find("", "", "", "82-10-0000-0004", None), (Some(4), vec![]));
        assert_eq!(find("오", "", "", "", Some(11)), (None, vec![1]));
        assert_eq!(find("오", "유진", "", "", Some(12)), (None, vec![1]));
        assert_eq!(find("박", "하나", "", "", None), (None, vec![]));
        let firm = |name, domain| {
            let (one, more) = k.firm(name, domain);
            (one.map(|f| f.id), ids(&more, |f| f.id))
        };
        assert_eq!((firm("주식회사 한빛상사", ""), firm("", "f11.example")), ((Some(12), vec![]), (Some(11), vec![])));
        assert_eq!((firm("한빛", ""), firm("주식회사 새벽", ""), firm("온누리", "")), ((None, vec![12]), (None, vec![11]), (None, vec![])));
    }
}
