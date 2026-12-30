//! Who a text means: a full name, a part of it, or a rank as it is said on board.
use super::words::{fold, word_at};
use crate::store::Book;
use crate::text::Texts;
use crate::time::Day;

/// Ranks as people shorten them. The names in the locale files are looked up besides these. All as `fold` leaves them.
const SAID: &[(&str, &[&str])] = &[
    ("master", &["캡틴", "キャプテン", "captain", "capt", "master", "capitan", "capitaine", "commandant", "comandante", "capitao"]),
    ("chief_officer", &["일항사", "1항사", "초사", "1등항해사", "一航士", "一等航海士", "チョッサー", "大副", "chief officer", "chief mate", "first mate", "first officer", "1st officer", "co", "primer oficial", "second capitaine", "imediato"]),
    ("second_officer", &["이항사", "2항사", "2등항해사", "二航士", "二等航海士", "二副", "second officer", "second mate", "2nd officer", "2nd mate", "2o", "segundo oficial"]),
    ("third_officer", &["삼항사", "3항사", "3등항해사", "三航士", "三等航海士", "三副", "third officer", "third mate", "3rd officer", "3rd mate", "3o", "tercer oficial", "terceiro oficial"]),
    ("bosun", &["보선", "갑판장", "ボースン", "甲板長", "水手长", "bosun", "boatswain", "bsn", "contramaestre", "bosco", "maitre d'equipage", "contramestre"]),
    ("able_seaman", &["갑판수", "甲板手", "一级水手", "一水", "able seaman", "able seafarer", "ab"]),
    ("ordinary_seaman", &["갑판원", "甲板員", "二级水手", "二水", "ordinary seaman", "os"]),
    ("chief_engineer", &["기관장", "機関長", "轮机长", "chief engineer", "ce", "jefe de maquinas", "chef mecanicien", "chefe de maquinas"]),
    ("first_engineer", &["일기사", "1기사", "1등기관사", "一機士", "一等機関士", "大管轮", "first engineer", "1st engineer", "1e", "primer maquinista", "primeiro maquinista"]),
    ("second_engineer", &["이기사", "2기사", "2등기관사", "二機士", "二等機関士", "二管轮", "second engineer", "2nd engineer", "2e", "segundo maquinista"]),
    ("third_engineer", &["삼기사", "3기사", "3등기관사", "三機士", "三等機関士", "三管轮", "third engineer", "3rd engineer", "3e", "tercer maquinista", "terceiro maquinista"]),
    ("oiler_foreman", &["조기장", "操機長", "机工长", "oiler foreman", "no1 oiler"]),
    ("oiler", &["기관수", "조기수", "오일러", "操機手", "机工", "oiler", "motorman", "engrasador"]),
    ("chief_cook", &["조리장", "司厨長", "大厨", "厨师长", "chief cook", "cook", "cocinero", "cuisinier", "cozinheiro"]),
    ("messman", &["조리원", "司厨員", "服务员", "messman", "steward", "mess man"]),
    ("cadet", &["실습생", "실습항해사", "실항사", "실기사", "実習生", "实习生", "cadet", "cadete", "eleve"]),
];

/// Said after a name in Korean and Japanese, and joined to it.
const TAILS: &[&str] = &["님", "씨", "さん", "様", "氏", "이랑", "랑", "하고", "과", "와", "은", "는", "이", "가", "을", "를", "도", "의", "と", "が", "は", "和"];
const TITLES: &[&str] = &["mr", "mrs", "ms", "sr", "sra", "m", "mme", "capt"];

/// Folded, and without the signs of short forms: C/O, 2/E, No.1.
fn plain(s: &str) -> (Vec<char>, Vec<usize>) {
    let all: Vec<char> = s.chars().map(fold).collect();
    let (mut out, mut at) = (vec![], vec![]);
    for (i, c) in all.iter().enumerate() {
        let short = matches!(c, '/' | '.') && i > 0 && all[i - 1].is_ascii_alphanumeric() && all.get(i + 1).is_some_and(|n| n.is_ascii_alphabetic() || (*c == '.' && n.is_ascii_digit() && all[i - 1].is_ascii_alphabetic()));
        if !short {
            out.push(*c);
            at.push(i);
        }
    }
    (out, at)
}

fn text_of(s: &str) -> String {
    plain(s).0.into_iter().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn squeezed(s: &str) -> String {
    s.chars().filter(|c| *c != ' ' && *c != '.').collect()
}

#[derive(Default)]
struct Person {
    id: i64,
    /// Folded, with its spaces.
    name: String,
    /// Each with its rank and the days it holds.
    ranks: Vec<(String, Day, Day)>,
}

#[derive(Default)]
pub struct Names {
    people: Vec<Person>,
    /// What is said, and the rank it means as it is kept.
    said: Vec<(String, String)>,
}

/// People a stretch of a text means.
#[derive(Debug, Clone, PartialEq)]
pub struct Mention {
    pub at: usize,
    pub end: usize,
    pub ids: Vec<i64>,
    pub rank: bool,
}

impl Names {
    pub fn new(books: &[Book], texts: &Texts) -> Self {
        let person = |b: &Book| Person { id: b.crew.id, name: text_of(&b.crew.name), ranks: b.assignments.iter().map(|a| (a.rank.clone(), a.start, a.end.unwrap_or(Day::MAX))).collect() };
        let people: Vec<Person> = books.iter().map(person).collect();
        let mut said: Vec<(String, String)> = vec![];
        for (id, words) in SAID {
            let key = format!("rank.{id}");
            let names = crate::LANGS.iter().map(|l| texts.t(l, &key, &[])).filter(|t| *t != key).map(|t| text_of(&t));
            said.extend(words.iter().map(|w| w.to_string()).chain(names).map(|w| (w, format!("#{id}"))));
        }
        let own = people.iter().flat_map(|p| &p.ranks).filter(|r| !r.0.starts_with('#')).map(|r| (text_of(&r.0), r.0.clone()));
        said.extend(own.collect::<Vec<_>>());
        said.retain(|(w, _)| !w.is_empty());
        said.sort();
        said.dedup();
        Names { people, said }
    }

    pub fn knows(&self, id: i64) -> bool {
        self.people.iter().any(|p| p.id == id)
    }

    /// The text with `#id` for every name in it. Ranks stay.
    pub fn hide(&self, text: &str, day: Day) -> String {
        let raw: Vec<char> = text.chars().collect();
        let (mut out, mut at) = (String::new(), 0);
        for m in self.mentions(text, day).iter().filter(|m| !m.rank) {
            out.extend(&raw[at..m.at]);
            out.push_str(&m.ids.iter().map(|id| format!("#{id}")).collect::<Vec<_>>().join("/"));
            at = m.end;
        }
        out.extend(&raw[at..]);
        out
    }

    fn with_rank(&self, rank: &str, day: Day) -> Vec<i64> {
        let of = |on: bool| -> Vec<i64> { self.people.iter().filter(|p| p.ranks.iter().any(|(r, from, to)| r == rank && (!on || (*from..=*to).contains(&day)))).map(|p| p.id).collect() };
        let now = of(true);
        if now.is_empty() { of(false) } else { now }
    }

    fn aboard(&self, id: i64, day: Day) -> bool {
        self.people.iter().any(|p| p.id == id && p.ranks.iter().any(|(_, from, to)| (*from..=*to).contains(&day)))
    }

    /// Those with this full name, or else with this family or given name.
    fn named(&self, who: &str) -> Vec<i64> {
        let short = squeezed(who);
        let ids = |f: &dyn Fn(&Person) -> bool| -> Vec<i64> { self.people.iter().filter(|p| f(p)).map(|p| p.id).collect() };
        let full = ids(&|p| squeezed(&p.name) == short);
        if !full.is_empty() || short.is_empty() {
            return full;
        }
        if who.is_ascii() {
            let words: Vec<&str> = who.split([' ', ',', '.']).filter(|w| !w.is_empty()).collect();
            // `K. Reyes`: an initial has only to begin a part.
            let fits = |words: &[&str], p: &Person| {
                let parts: Vec<&str> = p.name.split([' ', '-', ',']).filter(|w| !w.is_empty()).collect();
                words.iter().any(|w| w.len() > 1) && words.iter().all(|w| parts.iter().any(|part| part == w || (w.len() == 1 && part.starts_with(w))))
            };
            // `M. Dupont` is an initial or a title.
            let bare: Vec<&str> = words.iter().copied().filter(|w| !TITLES.contains(w)).collect();
            let found = ids(&|p| fits(&words, p));
            return if found.is_empty() { ids(&|p| fits(&bare, p)) } else { found };
        }
        ids(&|p| p.name.split(' ').any(|w| w == who) || (!p.name.is_ascii() && (squeezed(&p.name).starts_with(&short) || squeezed(&p.name).ends_with(&short))))
    }

    fn rank_said(&self, who: &str) -> Option<&str> {
        let short = squeezed(who);
        self.said.iter().find(|(w, _)| squeezed(w) == short).map(|(_, r)| r.as_str())
    }

    /// A rank that everybody knows, though nobody here may have it.
    pub fn is_rank(&self, who: &str) -> bool {
        self.rank_said(&text_of(who)).is_some()
    }

    fn found(&self, who: &str, day: Day) -> Vec<i64> {
        let named = self.named(who);
        if !named.is_empty() {
            return named;
        }
        if let Some(rank) = self.rank_said(who) {
            return self.with_rank(rank, day);
        }
        // 김 일항사, Chief Officer Reyes: both have to fit.
        let chars: Vec<char> = who.chars().collect();
        for (word, rank) in &self.said {
            let n = word.chars().count();
            let rest: Option<String> = if chars.len() <= n {
                None
            } else if who.starts_with(word.as_str()) && (chars[n] == ' ' || !word.is_ascii()) {
                Some(chars[n..].iter().collect())
            } else if who.ends_with(word.as_str()) && (chars[chars.len() - n - 1] == ' ' || !word.is_ascii()) {
                Some(chars[..chars.len() - n].iter().collect())
            } else {
                None
            };
            let Some(rest) = rest.filter(|r| r.trim().chars().any(char::is_alphanumeric)) else { continue };
            let both: Vec<i64> = self.named(rest.trim_matches(|c: char| !c.is_alphanumeric())).into_iter().filter(|id| self.with_rank(rank, day).contains(id)).collect();
            if !both.is_empty() {
                return both;
            }
        }
        vec![]
    }

    /// Everyone the words may mean. Of several, those on board that day come first.
    pub fn find(&self, who: &str, day: Day) -> Vec<i64> {
        let mut text = text_of(who).trim_matches(|c: char| !c.is_alphanumeric()).to_string();
        let mut ids = self.found(&text, day);
        while ids.is_empty() {
            let Some(cut) = TAILS.iter().find_map(|t| text.strip_suffix(t)).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) else { break };
            text = cut;
            ids = self.found(&text, day);
        }
        let aboard: Vec<i64> = ids.iter().copied().filter(|id| self.aboard(*id, day)).collect();
        if aboard.is_empty() { ids } else { aboard }
    }

    /// Everyone named within a longer text, in order.
    pub fn mentions(&self, text: &str, day: Day) -> Vec<Mention> {
        let raw: Vec<char> = text.chars().collect();
        let (s, at) = plain(text);
        let mut out: Vec<Mention> = vec![];
        let mut i = 0;
        while i < s.len() {
            let mut best: Option<(usize, Vec<i64>, bool)> = None;
            let mut keep = |end: Option<usize>, ids: Vec<i64>, rank: bool| {
                if let Some(end) = end
                    && !ids.is_empty()
                    && best.as_ref().is_none_or(|b| end > b.0)
                {
                    best = Some((end, ids, rank));
                }
            };
            for p in &self.people {
                // Two people may have one name.
                for full in [&p.name, &squeezed(&p.name)] {
                    if let Some(end) = name_at(&s, i, full) {
                        keep(Some(end), self.named(&p.name), false);
                    }
                }
                // A given name, or a part of a longer one.
                let parts: Vec<String> = p.name.split([' ', '-']).map(String::from).collect();
                let given = if parts.len() == 1 && !p.name.is_ascii() && p.name.chars().count() >= 3 { vec![p.name.chars().skip(1).collect()] } else { parts };
                for part in given.iter().filter(|w| w.chars().count() >= if w.is_ascii() { 3 } else { 2 }) {
                    if let Some(end) = name_at(&s, i, part).filter(|_| !part.is_ascii() || raw[at[i]].is_uppercase()) {
                        keep(Some(end), self.named(part), false);
                    }
                }
            }
            for (word, rank) in &self.said {
                // `os` and `co` are words of their own in some languages: only as capitals here.
                let short = word.len() <= 3 && word.is_ascii();
                let end = name_at(&s, i, word).filter(|e| !short || (at[i]..=at[e - 1]).all(|k| !raw[k].is_lowercase()));
                if end.is_some() {
                    keep(end, self.with_rank(rank, day), true);
                }
            }
            let Some((end, ids, rank)) = best else {
                i += 1;
                continue;
            };
            let here = Mention { at: at[i], end: at[end - 1] + 1, ids, rank };
            // 김민재 갑판수: one person, said twice.
            if let Some(last) = out.last_mut()
                && last.rank != here.rank
                && raw[last.end..here.at].iter().all(|c| matches!(c, ' ' | '(' | '.'))
            {
                let both: Vec<i64> = last.ids.iter().copied().filter(|id| here.ids.contains(id)).collect();
                if !both.is_empty() {
                    (last.end, last.ids, last.rank) = (here.end, both, false);
                    i = end;
                    continue;
                }
            }
            out.push(here);
            i = end;
        }
        out
    }
}

fn name_at(s: &[char], i: usize, word: &str) -> Option<usize> {
    if word.is_empty() {
        return None;
    }
    // `AB1` and `2OS` are something else.
    let end = word_at(s, i, word)?;
    let digit = |k: Option<&char>| k.is_some_and(char::is_ascii_digit);
    (!word.is_ascii() || (!digit(s.get(end)) && (i == 0 || !digit(s.get(i - 1))))).then_some(end)
}
