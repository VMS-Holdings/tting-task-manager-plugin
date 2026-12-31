//! When two texts mean the same: numbers of documents, names, ships, units and what a line says.

fn without(text: &str, drop: &[char]) -> String {
    text.chars().filter(|c| !c.is_whitespace() && !drop.contains(c)).flat_map(char::to_lowercase).collect()
}

pub fn number_key(t: &str) -> String {
    without(t, &['-', '/', '#', '.'])
}

pub fn part_key(t: &str) -> String {
    without(t, &['-', '/'])
}

pub fn account_key(t: &str) -> String {
    without(t, &['-'])
}

pub fn voyage_key(t: &str) -> String {
    without(t, &[])
}

/// The last four characters, for whoever must not see all of it.
pub fn tail(account: &str) -> String {
    let all: Vec<char> = account.chars().filter(|c| c.is_alphanumeric()).collect();
    all[all.len().saturating_sub(4)..].iter().collect()
}

pub fn words(t: &str) -> Vec<String> {
    t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

pub fn text_key(t: &str) -> String {
    words(t).join(" ")
}

const FORMS: &[&str] = &["ltd", "limited", "co", "company", "inc", "llc", "pte", "plc", "corp", "corporation", "gmbh", "bv", "ag", "sa", "as", "주식회사", "주"];

pub fn supplier_key(t: &str) -> String {
    let all = words(t);
    let own: Vec<&String> = all.iter().filter(|w| !FORMS.contains(&w.as_str())).collect();
    if own.is_empty() { all.concat() } else { own.into_iter().map(String::as_str).collect() }
}

/// The name of a ship without the `M/V` before it.
pub fn ship_name(t: &str) -> &str {
    let t = t.trim();
    let marked = ["m/v", "m.v.", "mv.", "mv "].iter().find(|p| t.get(..p.len()).is_some_and(|s| s.eq_ignore_ascii_case(p)));
    marked.map(|p| t[p.len()..].trim()).filter(|own| !own.is_empty()).unwrap_or(t)
}

fn ship_key(t: &str) -> String {
    ship_name(t).to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Every name a ship is written with: `새벽호 (Saebyeok)` has two.
pub fn ship_keys(t: &str) -> Vec<String> {
    let mut keys: Vec<String> = t.split(['(', ')']).map(ship_key).filter(|k| !k.is_empty()).collect();
    keys.dedup();
    keys
}

pub fn same_ship(a: &str, b: &str) -> bool {
    let b = ship_keys(b);
    ship_keys(a).iter().any(|k| b.contains(k))
}

const UNITS: &[&[&str]] = &[
    &["pce", "pcs", "pc", "ea", "each", "piece", "pieces", "개"], &["ltr", "l", "litre", "liter", "litres", "liters"], &["mtr", "m", "metre", "meter"],
    &["set", "sets", "세트"], &["kg", "kgs"], &["box", "boxes", "박스"], &["pr", "pair", "pairs", "켤레"],
];

fn unit_key(u: &str) -> String {
    let low = u.trim().trim_end_matches('.').to_lowercase();
    UNITS.iter().find(|g| g.contains(&low.as_str())).map_or(low, |g| g[0].to_string())
}

pub fn is_unit(u: &str) -> bool {
    let low = u.trim().trim_end_matches('.').to_lowercase();
    UNITS.iter().any(|g| g.contains(&low.as_str())) || ["mt", "ton", "tons", "roll", "can", "drum", "pail", "btl", "hr", "hrs", "day", "days", "lot", "job", "ls"].contains(&low.as_str())
}

/// One that is not written says nothing against the other.
pub fn same_unit(a: &str, b: &str) -> bool {
    a.trim().is_empty() || b.trim().is_empty() || unit_key(a) == unit_key(b)
}

/// Shared words twice, over all words of both.
#[derive(Clone, Copy)]
pub struct Alike {
    twice: i64,
    all: i64,
}

impl Alike {
    pub fn of(a: &[String], b: &[String]) -> Self {
        let mut left = b.to_vec();
        let shared = a.iter().filter(|w| left.iter().position(|x| x == *w).map(|i| left.swap_remove(i)).is_some()).count();
        Alike { twice: 2 * shared as i64, all: (a.len() + b.len()).max(1) as i64 }
    }

    /// 0.6 or more.
    pub fn enough(self) -> bool {
        self.twice * 10 >= self.all * 6
    }

    /// 0.1 or more above the other.
    pub fn above(self, o: Alike) -> bool {
        (self.twice * o.all - o.twice * self.all) * 10 >= self.all * o.all
    }

    pub fn cmp(self, o: Alike) -> std::cmp::Ordering {
        (self.twice * o.all).cmp(&(o.twice * self.all))
    }
}

pub fn clip(t: &str, max: usize) -> String {
    t.trim().chars().take(max).collect()
}

/// One line without extra space.
pub fn flat(t: &str, max: usize) -> String {
    clip(&t.split_whitespace().collect::<Vec<_>>().join(" "), max)
}
