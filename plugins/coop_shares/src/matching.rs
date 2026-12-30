//! Which member a deposit belongs to. Only an exact and only match links by itself; everything else is held with its reasons and
//! the members it may belong to.
use crate::book::Book;
use crate::coop::{Change, Data, Deposit, Kind, Member, Part, half, norm};
use std::collections::{HashMap, HashSet};

/// Candidates shown for a name that is not in the register.
const MOST: usize = 5;

/// A text without its spaces, that still knows where its words began and ended.
struct Squeezed {
    chars: Vec<char>,
    starts: Vec<bool>,
    ends: Vec<bool>,
}

/// Written in words with spaces between, unlike Hangul, kana and Han.
fn roman(c: char) -> bool {
    let joined = matches!(c as u32, 0x1100..=0x11ff | 0x3040..=0x30ff | 0x3130..=0x318f | 0x3400..=0x9fff | 0xac00..=0xd7a3 | 0xf900..=0xfaff | 0xff66..=0xff9d | 0x20000..=0x3ffff);
    c.is_alphanumeric() && !joined
}

impl Squeezed {
    fn new(s: &str) -> Self {
        let all: Vec<char> = s.chars().map(half).flat_map(char::to_lowercase).collect();
        let mut out = Squeezed { chars: vec![], starts: vec![], ends: vec![] };
        for (i, c) in all.iter().enumerate().filter(|(_, c)| !c.is_whitespace()) {
            out.chars.push(*c);
            out.starts.push(i == 0 || !roman(all[i - 1]));
            out.ends.push(all.get(i + 1).is_none_or(|n| !roman(*n)));
        }
        out
    }

    fn has_at(&self, name: &[char], at: usize) -> bool {
        self.chars[at..].starts_with(name) && (!roman(name[0]) || self.starts[at]) && (!roman(name[name.len() - 1]) || self.ends[at + name.len() - 1])
    }
}

/// `김하늘 외 2명`, `山田 他2名`, `Ana and 2 others`.
fn and_others(name: &str) -> bool {
    let s = norm(name);
    let counted = ["외", "他", "外", "ほか", "等"].iter().any(|w| {
        s.match_indices(w).any(|(i, _)| {
            let rest = s[i + w.len()..].trim_start_matches(|c: char| c.is_ascii_digit());
            rest.len() < s.len() - i - w.len() && ["명", "인", "名", "人", "位"].iter().any(|u| rest.starts_with(u))
        })
    });
    let words: Vec<String> = name.to_lowercase().split_whitespace().map(String::from).collect();
    counted || words.windows(2).any(|w| w[0].trim_start_matches('+').parse::<u32>().is_ok() && ["others", "other", "autres", "autre", "otros", "otro", "más", "mas", "outros", "outro", "mais"].contains(&w[1].as_str()))
}

struct Written {
    chars: Vec<char>,
    who: Vec<i64>,
}

/// The register's names, ready to be looked up.
pub struct Names<'a> {
    data: &'a Data,
    named: HashMap<String, Vec<i64>>,
    aliased: HashMap<String, Vec<i64>>,
    by_start: HashMap<char, Vec<Written>>,
    /// Members' notes by each pair of letters in them.
    notes: HashMap<(char, char), Vec<i64>>,
    histories: HashMap<i64, Vec<&'a Change>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cand {
    pub member: i64,
    pub why: &'static str,
    /// What `why` tells: the money short, the note or the day left.
    pub money: Option<i64>,
    pub note: Option<String>,
    pub date: Option<String>,
}

impl Cand {
    fn new(member: i64, why: &'static str) -> Self {
        Cand { member, why, money: None, note: None, date: None }
    }

    /// More than the same amount of money speaks for this member.
    fn by_name(&self) -> bool {
        self.why != "short_same"
    }
}

impl<'a> Names<'a> {
    pub fn new(data: &'a Data) -> Self {
        let mut n = Names { data, named: HashMap::new(), aliased: HashMap::new(), by_start: HashMap::new(), notes: HashMap::new(), histories: data.histories() };
        for m in data.ordered() {
            n.named.entry(norm(&m.name)).or_default().push(m.id);
            for a in &m.aliases {
                n.aliased.entry(norm(a)).or_default().push(m.id);
            }
            let letters = norm(&m.note).chars().collect::<Vec<_>>();
            for pair in letters.windows(2).map(|w| (w[0], w[1])).collect::<HashSet<_>>() {
                n.notes.entry(pair).or_default().push(m.id);
            }
        }
        for (name, who) in &n.named {
            let chars: Vec<char> = name.chars().collect();
            if chars.len() >= 2 {
                n.by_start.entry(chars[0]).or_default().push(Written { chars, who: who.clone() });
            }
        }
        n
    }

    /// Members of this name, and members who only paid under it before.
    fn of_name(&self, name: &str) -> (&[i64], Vec<i64>) {
        let key = norm(name);
        if key.is_empty() {
            return (&[], vec![]);
        }
        let named = self.named.get(&key).map_or(&[][..], Vec::as_slice);
        let also = self.aliased.get(&key).into_iter().flatten().filter(|id| !named.contains(id)).copied().collect();
        (named, also)
    }

    /// Whether the member had left on that day.
    fn out_on(&self, member: i64, date: &str) -> bool {
        self.histories.get(&member).and_then(|list| list.iter().rfind(|c| c.date.as_str() <= date)).is_some_and(|c| c.kind == Kind::Leave)
    }

    /// Members' names inside a longer text: the longest first and never overlapping, in the order of the text.
    fn inside(&self, text: &str) -> Vec<&Written> {
        let s = Squeezed::new(text);
        let mut hits: Vec<(usize, &Written)> = vec![];
        for at in 0..s.chars.len() {
            hits.extend(self.by_start.get(&s.chars[at]).into_iter().flatten().filter(|w| s.has_at(&w.chars, at)).map(|w| (at, w)));
        }
        hits.sort_by_key(|(at, w)| (std::cmp::Reverse(w.chars.len()), *at));
        let mut used = vec![false; s.chars.len()];
        let mut found: Vec<(usize, &Written)> = vec![];
        for (at, w) in hits {
            let span = at..at + w.chars.len();
            if used[span.clone()].contains(&true) {
                continue;
            }
            used[span].fill(true);
            if !found.iter().any(|(_, f)| f.chars == w.chars) {
                found.push((at, w));
            }
        }
        found.sort_by_key(|(at, _)| *at);
        found.into_iter().map(|(_, w)| w).collect()
    }

    /// Members the bank's remark names: `박서연 엄마, 출자금`.
    fn in_memo(&self, d: &Deposit) -> impl Iterator<Item = Cand> {
        self.inside(&d.memo).into_iter().flat_map(|w| &w.who).map(|id| Cand::new(*id, "in_memo"))
    }

    fn in_notes(&self, name: &str) -> Vec<i64> {
        let key: Vec<char> = norm(name).chars().collect();
        if key.len() < 2 {
            return vec![];
        }
        let near = self.notes.get(&(key[0], key[1])).into_iter().flatten();
        near.filter(|id| {
            let note = Squeezed::new(&self.data.members[id].note);
            (0..note.chars.len()).any(|at| note.has_at(&key, at))
        })
        .copied()
        .collect()
    }

    /// The one member this deposit links to by itself.
    pub fn sure(&self, d: &Deposit) -> Option<i64> {
        let unit = self.data.unit();
        if d.returned || unit == 0 || d.amount % unit != 0 {
            return None;
        }
        match self.of_name(&d.name) {
            ([one], also) if also.is_empty() && !self.out_on(*one, &d.date) => Some(*one),
            _ => None,
        }
    }

    pub fn reasons(&self, d: &Deposit) -> Vec<&'static str> {
        let (named, also) = self.of_name(&d.name);
        let unit = self.data.unit();
        let mut out = vec![];
        if named.len() + also.len() >= 2 {
            out.push("same_name");
        } else if named.is_empty() {
            out.push(if self.inside(&d.name).len() >= 2 || and_others(&d.name) { "combined" } else { "unknown" });
        }
        if unit > 0 && d.amount % unit != 0 {
            out.push("uneven");
        }
        if let ([one], true) = (named, also.is_empty())
            && self.out_on(*one, &d.date)
        {
            out.push("after_leave");
        }
        if d.returned {
            out.push("returned");
        }
        out
    }

    /// Members a held deposit may belong to, the likeliest first. `book` is today's.
    pub fn cands(&self, d: &Deposit, reasons: &[&str], book: &Book, by_gap: &HashMap<i64, Vec<i64>>) -> Vec<Cand> {
        let (named, also) = self.of_name(&d.name);
        let mut out: Vec<Cand> = vec![];
        for reason in reasons {
            let more: Vec<Cand> = match *reason {
                "same_name" | "uneven" => self.ranked(named.iter().chain(&also).copied(), d.amount, book),
                "after_leave" => named.iter().map(|id| self.gone(*id, book)).collect(),
                "combined" => also.iter().map(|id| Cand::new(*id, "alias")).chain(self.inside(&d.name).iter().flat_map(|w| &w.who).map(|id| Cand::new(*id, "in_name"))).chain(self.in_memo(d)).collect(),
                "returned" => d.returned_from.filter(|id| self.data.members.contains_key(id)).map(|id| Cand::new(id, "returned")).into_iter().collect(),
                _ => self.strangers(d, &also, by_gap),
            };
            for c in more {
                if !out.iter().any(|o| o.member == c.member) {
                    out.push(c);
                }
            }
        }
        out
    }

    fn strangers(&self, d: &Deposit, also: &[i64], by_gap: &HashMap<i64, Vec<i64>>) -> Vec<Cand> {
        let mut out: Vec<Cand> = also.iter().map(|id| Cand::new(*id, "alias")).collect();
        out.extend(self.inside(&d.name).iter().flat_map(|w| &w.who).map(|id| Cand::new(*id, "in_name")));
        out.extend(self.in_memo(d));
        out.extend(self.in_notes(&d.name).into_iter().map(|id| Cand { note: Some(self.data.members[&id].note.clone()), ..Cand::new(id, "note") }));
        out.extend(by_gap.get(&-d.amount).into_iter().flatten().map(|id| Cand::new(*id, "short_same")));
        let mut seen = HashSet::new();
        out.retain(|c| seen.insert(c.member));
        out.truncate(MOST);
        out
    }

    /// Short by exactly this much, then short, then the rest.
    fn ranked(&self, ids: impl Iterator<Item = i64>, amount: i64, book: &Book) -> Vec<Cand> {
        let mut all: Vec<(u8, Cand)> = ids
            .map(|id| {
                let short = book.get(id).short();
                if short == amount {
                    (0, Cand::new(id, "short_same"))
                } else if short > 0 {
                    (1, Cand { money: Some(short), ..Cand::new(id, "short") })
                } else if book.get(id).left.is_some() {
                    (2, self.gone(id, book))
                } else {
                    (2, Cand::new(id, "same_name"))
                }
            })
            .collect();
        all.sort_by_key(|(rank, _)| *rank);
        all.into_iter().map(|(_, c)| c).collect()
    }

    /// Without a day the member is back in by now.
    fn gone(&self, id: i64, book: &Book) -> Cand {
        match &book.get(id).left {
            Some(left) => Cand { date: Some(left.clone()), ..Cand::new(id, "left") },
            None => Cand::new(id, "same_name"),
        }
    }

    /// What the split form starts with. No amount: for the person to fill in.
    pub fn fill(&self, d: &Deposit, reasons: &[&str], cands: &[Cand], book: &Book) -> Vec<(&'static str, Option<i64>, Option<i64>)> {
        let unit = self.data.unit();
        let has = |r: &str| reasons.contains(&r);
        if has("combined") {
            let mut left = d.amount;
            let rows: Vec<_> = self
                .inside(&d.name)
                .iter()
                .map(|w| {
                    // Two members of one name: which of them is not for us to guess.
                    let [one] = w.who[..] else { return ("share", None, None) };
                    let part = book.get(one).short().min(left);
                    left -= part;
                    ("share", Some(one), (part > 0).then_some(part))
                })
                .collect();
            return if rows.is_empty() { vec![("share", None, None)] } else { rows };
        }
        let one = match cands {
            [c] if c.by_name() || !has("unknown") => Some(c.member),
            // A remark that names two does not say which.
            [c, next, ..] if c.why == "in_memo" && next.why == "in_memo" => None,
            [c, ..] if !has("same_name") && c.by_name() => Some(c.member),
            _ => None,
        };
        if has("uneven") && unit > 0 {
            let share = one.map_or(0, |id| book.get(id).short()).min(d.amount - d.amount % unit);
            return vec![("share", one, (share > 0).then_some(share)), ("fee", one, Some(d.amount - share))];
        }
        vec![("share", one, Some(d.amount))]
    }
}

/// Today's differences, to find who is short by an amount.
pub fn by_gap(data: &Data, book: &Book) -> HashMap<i64, Vec<i64>> {
    let mut all: HashMap<i64, Vec<i64>> = HashMap::new();
    for m in data.ordered() {
        let gap = book.get(m.id).gap();
        if gap < 0 {
            all.entry(gap).or_default().push(m.id);
        }
    }
    all
}

/// How many held deposits, up to a day, may be each member's. A member whose name or note says so counts those only;
/// the same amount of money counts when nothing else does.
pub fn held_for(data: &Data, names: &Names, book: &Book, at: &str) -> HashMap<i64, (i64, Vec<i64>)> {
    let gaps = by_gap(data, book);
    let mut strong: HashMap<i64, (i64, Vec<i64>)> = HashMap::new();
    let mut weak = strong.clone();
    for d in data.deposits.values().filter(|d| d.held() && d.date.as_str() <= at) {
        let reasons = names.reasons(d);
        // Of one name, being short by the amount only sorts them.
        let named = !reasons.contains(&"unknown");
        for c in names.cands(d, &reasons, book, &gaps) {
            let of = if named || c.by_name() { &mut strong } else { &mut weak };
            let e = of.entry(c.member).or_default();
            e.0 += 1;
            e.1.push(d.id);
        }
    }
    for (id, n) in weak {
        strong.entry(id).or_insert(n);
    }
    strong
}

/// Looks at every deposit no person decided again, whatever order things came in.
pub fn settle(data: &mut Data) {
    let links: Vec<(i64, Option<i64>)> = {
        let names = Names::new(data);
        let open = data.deposits.values().filter(|d| d.held() || d.auto());
        open.map(|d| (d.id, names.sure(d))).filter(|(id, to)| data.deposits[id].first_member() != *to || to.is_none() && !data.deposits[id].held()).collect()
    };
    for (id, to) in links {
        let d = data.deposits.get_mut(&id).unwrap();
        d.free();
        if let Some(m) = to {
            d.by = Some("auto".into());
            d.parts = vec![Part { kind: "share".into(), member: Some(m), amount: d.amount, note: String::new() }];
        }
    }
    // The amount may have been corrected under a link that still holds.
    for d in data.deposits.values_mut().filter(|d| d.auto()) {
        d.parts[0].amount = d.amount;
    }
}

/// Deposits linked by themselves in `was` that are on hold in `now`.
pub fn reheld(was: &Data, now: &Data) -> Vec<i64> {
    was.deposits.values().filter(|d| d.auto() && now.deposits.get(&d.id).is_some_and(Deposit::held)).map(|d| d.id).collect()
}

pub fn same_name(names: &Names, m: &Member) -> bool {
    names.named.get(&norm(&m.name)).is_some_and(|who| who.len() > 1)
}
