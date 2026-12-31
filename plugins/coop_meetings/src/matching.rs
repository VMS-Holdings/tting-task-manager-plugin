//! Who was at the meeting: the roster, the attendance list and the proxies held against each other. Knows no storage, and is worked
//! out once for the screen, the tools, the sheets and the minutes. Whatever happens, a person counts once: attendance is a set of
//! people and not a number of lines.
use crate::store::{Attend, Decision, Meeting, Member, Proxy};
use crate::util::half;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet, VecDeque};

/// Names that are nearly the same, shown for a line nobody was found for.
const NEAR_TOP: usize = 6;

pub struct Records<'a> {
    pub meeting: &'a Meeting,
    pub members: &'a [Member],
    pub proxies: &'a [Proxy],
    pub attends: &'a [Attend],
    pub decisions: &'a [Decision],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Ok,
    Review,
    Revoked,
    Unused,
    Guest,
    Holder,
    Same,
    Auditor,
    Dropped,
}

impl State {
    pub fn code(self) -> &'static str {
        match self {
            State::Ok => "ok",
            State::Review => "review",
            State::Revoked => "revoked",
            State::Unused => "unused",
            State::Guest => "guest",
            State::Holder => "holder",
            State::Same => "same",
            State::Auditor => "auditor",
            State::Dropped => "dropped",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub code: &'static str,
    /// Index of the member it is about.
    pub member: Option<usize>,
    pub blocked: Option<&'static str>,
    pub blocked_by: Option<String>,
    pub memo: bool,
}

/// One record a person has to settle. Members, attends and proxies are indexes into what came in.
#[derive(Clone, Debug)]
pub struct Review {
    pub target: &'static str,
    pub id: i64,
    pub name: String,
    pub no: String,
    pub reasons: Vec<&'static str>,
    pub changed: bool,
    pub attends: Vec<usize>,
    pub proxy: Option<usize>,
    pub candidates: Vec<usize>,
    /// The holder with too many proxies, how many, and how many are allowed.
    pub holder: Option<(String, usize, i64)>,
    pub choices: Vec<Choice>,
}

impl Review {
    pub fn seen(&self) -> String {
        self.reasons.join(",")
    }
}

#[derive(Clone, Debug, Default)]
pub struct Tally {
    /// What is missing before anything can be counted.
    pub why: Option<&'static str>,
    pub voters: i64,
    pub need: Option<i64>,
    pub direct: i64,
    pub proxy: i64,
    pub sure: i64,
    pub most: i64,
    pub open: i64,
    pub state: &'static str,
    pub no_joined: i64,
    pub doubled: i64,
}

impl Tally {
    /// Nothing is left that could change the number.
    pub fn settled(&self) -> bool {
        self.why.is_none() && self.open == 0
    }
}

#[derive(Default)]
pub struct Outcome {
    pub tally: Tally,
    /// By member, whether they have a vote.
    pub votes: Vec<bool>,
    pub reviews: Vec<Review>,
    /// Indexes of the decisions that hold.
    pub settled: Vec<usize>,
    /// Who counts: first those who came, then those who gave a proxy, with its holder.
    pub people: Vec<(usize, Option<String>)>,
    pub attends: Vec<(Option<State>, Option<usize>)>,
    pub proxies: Vec<(Option<State>, Option<usize>)>,
}

/// A name for comparing: without spaces, and without the Korean words for Mr. and Ms. at its end.
pub fn plain(name: &str) -> String {
    let mut s: String = name.chars().map(half).filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect();
    while let Some(rest) = s.strip_suffix(['님', '씨']).filter(|r| !r.is_empty()) {
        s = rest.to_string();
    }
    s
}

struct Names<'a> {
    members: &'a [Member],
    by_no: HashMap<&'a str, Vec<usize>>,
    /// Without the zeros in front.
    by_bare: HashMap<&'a str, Vec<usize>>,
    by_name: HashMap<String, Vec<usize>>,
    /// Groups by who speaks for them.
    by_rep: HashMap<String, Vec<usize>>,
    /// Names by their cuts, made when the first name is not found.
    near: OnceCell<HashMap<String, Vec<usize>>>,
}

/// The name itself and what is left when one letter is taken out. Two names one letter apart always share one of these.
fn cuts(name: &str) -> Vec<String> {
    let all: Vec<char> = name.chars().collect();
    let mut out = vec![name.to_string()];
    out.extend((0..all.len()).map(|skip| all.iter().enumerate().filter(|(i, _)| *i != skip).map(|x| x.1).collect()));
    out
}

fn one_apart(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (short, long) = if a.len() <= b.len() { (&a, &b) } else { (&b, &a) };
    let front = short.iter().zip(long.iter()).take_while(|(x, y)| x == y).count();
    match long.len() - short.len() {
        0 => short[(front + 1).min(short.len())..] == long[(front + 1).min(long.len())..],
        1 => short[front..] == long[front + 1..],
        _ => false,
    }
}

impl<'a> Names<'a> {
    fn new(members: &'a [Member]) -> Self {
        let mut n = Names { members, by_no: HashMap::new(), by_bare: HashMap::new(), by_name: HashMap::new(), by_rep: HashMap::new(), near: OnceCell::new() };
        for (i, m) in members.iter().enumerate() {
            if !m.no.is_empty() {
                n.by_no.entry(&m.no).or_default().push(i);
                n.by_bare.entry(m.no.trim_start_matches('0')).or_default().push(i);
            }
            n.by_name.entry(plain(&m.name)).or_default().push(i);
            if m.group {
                let mut said = HashSet::new();
                for r in [&m.rep, &m.contact].into_iter().map(|r| plain(r)).filter(|r| !r.is_empty() && *r != plain(&m.name)) {
                    if said.insert(r.clone()) {
                        n.by_rep.entry(r).or_default().push(i);
                    }
                }
            }
        }
        n
    }

    fn number(&self, no: &str) -> Option<usize> {
        let one = |v: &Vec<usize>| if let [i] = v[..] { Some(i) } else { None };
        match self.by_no.get(no) {
            Some(v) => one(v),
            None => self.by_bare.get(no.trim_start_matches('0')).and_then(one),
        }
    }

    fn named(&self, key: &str) -> &[usize] {
        self.by_name.get(key).map_or(&[], Vec::as_slice)
    }

    fn speaking(&self, key: &str) -> &[usize] {
        self.by_rep.get(key).map_or(&[], Vec::as_slice)
    }

    fn is(&self, i: usize, key: &str) -> bool {
        plain(&self.members[i].name) == key || self.speaking(key).contains(&i)
    }

    fn almost(&self, key: &str) -> Vec<usize> {
        if key.chars().count() < 2 {
            return vec![];
        }
        let near = self.near.get_or_init(|| {
            let mut all: HashMap<String, Vec<usize>> = HashMap::new();
            for (name, of) in &self.by_name {
                for cut in cuts(name) {
                    all.entry(cut).or_default().extend(of);
                }
            }
            all
        });
        let mut found: Vec<usize> = cuts(key).iter().filter_map(|c| near.get(c)).flatten().copied().collect();
        found.sort_unstable();
        found.dedup();
        // One letter of two says nothing: half of all names would be alike.
        found.retain(|i| {
            let name = plain(&self.members[*i].name);
            name.chars().count().max(key.chars().count()) > 2 && one_apart(&name, key)
        });
        found.truncate(NEAR_TOP);
        found
    }
}

fn add(to: &mut Vec<usize>, more: &[usize]) {
    for i in more {
        if !to.contains(i) {
            to.push(*i);
        }
    }
}

/// What a line of the attendance list says by itself.
#[derive(Default)]
struct Line {
    who: Option<usize>,
    reasons: Vec<&'static str>,
    candidates: Vec<usize>,
    /// How many of the candidates bear this very name or number.
    sure: usize,
    state: Option<State>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Holder {
    Member(usize),
    /// Not on the roster, or several with this name.
    Name(String),
    /// Said to be someone else than the others with this name.
    Own(usize),
}

struct Paper {
    principal: Option<usize>,
    holder: Holder,
    /// Which members the holder may be.
    holders: Vec<usize>,
    live: bool,
}

pub fn eligible(m: &Member, meeting: &Meeting, base: &str) -> bool {
    let there = m.joined.as_deref().is_none_or(|d| d <= base) && m.left.as_deref().is_none_or(|d| d > base);
    there && (!meeting.board() || matches!(m.role.as_str(), "chair" | "director"))
}

pub fn run(r: &Records) -> Outcome {
    let Some(base) = r.meeting.base.as_deref() else {
        let state = |guest: bool, revoked: bool| (guest.then_some(State::Guest).or(revoked.then_some(State::Revoked)), None);
        return Outcome {
            tally: Tally { why: Some("base"), state: "none", ..Tally::default() },
            votes: vec![false; r.members.len()],
            attends: r.attends.iter().map(|a| state(a.guest, false)).collect(),
            proxies: r.proxies.iter().map(|p| state(false, p.revoked)).collect(),
            ..Outcome::default()
        };
    };
    Match::new(r, base).run()
}

struct Match<'a> {
    r: &'a Records<'a>,
    names: Names<'a>,
    ids: HashMap<i64, usize>,
    /// Decisions by what they are about.
    decided: HashMap<(&'a str, i64), usize>,
    votes: Vec<bool>,
    /// A vote that is not settled: counts for what is needed, and not as present.
    waiting: Vec<bool>,
    out: Outcome,
}

impl<'a> Match<'a> {
    fn new(r: &'a Records<'a>, base: &str) -> Self {
        let decided = r.decisions.iter().enumerate().map(|(i, d)| ((d.target.as_str(), d.of), i)).collect();
        let votes = r.members.iter().map(|m| eligible(m, r.meeting, base)).collect();
        Match { r, names: Names::new(r.members), ids: r.members.iter().enumerate().map(|(i, m)| (m.id, i)).collect(), decided, votes, waiting: vec![false; r.members.len()], out: Outcome::default() }
    }

    fn decision(&self, target: &str, of: i64) -> Option<(usize, &'a Decision)> {
        self.decided.get(&(target, of)).map(|i| (*i, &self.r.decisions[*i]))
    }

    /// Everything there is now was there when it was settled.
    fn holds(d: &Decision, reasons: &[&str]) -> bool {
        reasons.iter().all(|r| d.reasons.iter().any(|s| s == r))
    }

    fn run(mut self) -> Outcome {
        self.pending();
        let mut papers = self.papers();
        let lines = self.lines(&papers);

        // ---- who came ----
        let mut direct: HashSet<usize> = HashSet::new();
        let mut doubled: HashSet<usize> = HashSet::new();
        let mut open_lines: Vec<(usize, bool)> = vec![];
        for (i, line) in lines.iter().enumerate() {
            let a = &self.r.attends[i];
            if line.state.is_some() {
                self.out.attends.push((line.state, line.who.filter(|_| line.state == Some(State::Auditor))));
                continue;
            }
            let settled = self.decision("attend", a.id).map(|(at, d)| (at, self.settle_line(d, line)));
            let had = settled.is_some();
            let found = match settled {
                Some((at, Some(found))) => {
                    self.out.settled.push(at);
                    Some(found)
                }
                None if line.reasons.is_empty() => Some((State::Ok, line.who.into_iter().collect())),
                _ => None,
            };
            let Some((state, who)) = found else {
                open_lines.push((i, had));
                self.out.attends.push((Some(State::Review), None));
                continue;
            };
            let again: Vec<usize> = who.iter().copied().filter(|m| direct.contains(m)).collect();
            let state = if state == State::Ok && !who.is_empty() && again.len() == who.len() {
                State::Same
            } else if state == State::Ok && who.iter().any(|m| self.waiting[*m]) {
                State::Review
            } else {
                state
            };
            self.out.attends.push((Some(state), who.first().copied()));
            doubled.extend(again);
            direct.extend(who);
        }

        // ---- who gave a proxy ----
        let r = self.r;
        for (i, paper) in papers.iter_mut().enumerate() {
            // Settled as having come: only while they are on the attendance list.
            let came = self.decision("proxy", r.proxies[i].id).is_some_and(|(_, d)| d.choice == "direct" && paper.principal.is_some_and(|p| direct.contains(&p)));
            paper.live &= !came;
        }
        let mut by_holder: HashMap<Holder, usize> = HashMap::new();
        let mut by_principal: HashMap<usize, usize> = HashMap::new();
        for p in papers.iter().filter(|p| p.live) {
            *by_holder.entry(p.holder.clone()).or_default() += 1;
            if let Some(m) = p.principal {
                *by_principal.entry(m).or_default() += 1;
            }
        }
        // Members an open line could still turn out to be.
        let mut maybe: HashMap<usize, usize> = HashMap::new();
        for (i, _) in &open_lines {
            for m in &lines[*i].candidates[..lines[*i].sure] {
                maybe.entry(*m).or_insert(*i);
            }
        }
        let came: HashSet<String> = r.attends.iter().zip(&self.out.attends).filter(|(_, o)| o.0 != Some(State::Dropped)).map(|(a, _)| plain(&a.name)).collect();
        let here: HashSet<usize> = lines.iter().zip(&self.out.attends).filter(|(_, o)| o.0 != Some(State::Dropped)).filter_map(|(l, _)| l.who).collect();
        let max = r.meeting.rules.holder_max;
        let reasons: Vec<Vec<&'static str>> = papers
            .iter()
            .enumerate()
            .map(|(i, paper)| {
                let (p, mut out) = (&r.proxies[i], vec![]);
                let mut say = |when: bool, what: &'static str| {
                    if when {
                        out.push(what);
                    }
                };
                let m = paper.principal;
                let is_direct = m.is_some_and(|m| direct.contains(&m));
                say(is_direct, "also_direct");
                say(!is_direct && m.is_some_and(|m| maybe.contains_key(&m)), "maybe_direct");
                say(by_holder.get(&paper.holder).is_some_and(|n| *n as i64 > max), "holder_many");
                say(m.is_some_and(|m| by_principal.get(&m).is_some_and(|n| *n > 1)), "principal_many");
                let itself = self.itself(p, paper);
                say(!itself && !self.fit(p, paper), "holder_unfit");
                say(itself, "self");
                say(!p.paper, "no_paper");
                say(self.late(p), "late");
                let there = came.contains(&plain(&p.holder)) || paper.holders.iter().any(|h| here.contains(h));
                say(!r.attends.is_empty() && !there, "holder_absent");
                say(m.is_none(), "principal_unknown");
                say(m.is_some_and(|m| !self.votes[m]), "principal_no_vote");
                say(!r.meeting.takes_proxies(), "not_allowed");
                out
            })
            .collect();

        let mut used: HashMap<Holder, i64> = HashMap::new();
        // Who is counted by a proxy, and by which one.
        let mut given: HashMap<usize, usize> = HashMap::new();
        let mut state: Vec<Option<State>> = r.proxies.iter().map(|p| p.revoked.then_some(State::Revoked)).collect();
        let place: HashMap<i64, usize> = r.proxies.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
        for (at, d) in r.decisions.iter().enumerate().filter(|(_, d)| d.target == "proxy") {
            let Some(i) = place.get(&d.of).copied().filter(|i| state[*i].is_none()) else { continue };
            let paper = &papers[i];
            let holds = match d.choice.as_str() {
                "reject" => {
                    state[i] = Some(State::Unused);
                    true
                }
                "direct" if !paper.live => {
                    state[i] = Some(State::Unused);
                    true
                }
                "accept" | "proxy" => match paper.principal {
                    Some(m) if Self::holds(d, &reasons[i]) && self.votes[m] && !given.contains_key(&m) && used.get(&paper.holder).copied().unwrap_or(0) < max => {
                        *used.entry(paper.holder.clone()).or_default() += 1;
                        given.insert(m, i);
                        state[i] = Some(State::Ok);
                        true
                    }
                    _ => false,
                },
                // Only says who somebody is. Settled when nothing else is in the way.
                "principal" | "other_holder" => reasons[i].is_empty(),
                _ => false,
            };
            if holds {
                self.out.settled.push(at);
            }
        }
        for (i, paper) in papers.iter().enumerate() {
            if let Some(m) = paper.principal.filter(|_| state[i].is_none() && reasons[i].is_empty()) {
                *used.entry(paper.holder.clone()).or_default() += 1;
                given.insert(m, i);
                state[i] = Some(State::Ok);
            }
        }
        let clash: HashSet<usize> = papers.iter().enumerate().filter(|(i, _)| state[*i].is_none() && reasons[*i].contains(&"also_direct")).filter_map(|(_, p)| p.principal).collect();

        // ---- the count ----
        let came: Vec<usize> = (0..r.members.len()).filter(|m| direct.contains(m) && !clash.contains(m) && !given.contains_key(m)).collect();
        let sure_direct: Vec<usize> = came.iter().copied().filter(|m| !self.waiting[*m]).collect();
        let sure_proxy: Vec<usize> = (0..r.members.len()).filter(|m| given.contains_key(m) && !self.waiting[*m]).collect();
        let sure: HashSet<usize> = sure_direct.iter().chain(&sure_proxy).copied().collect();
        let mut flow = Flow::new(&sure);
        for m in came.iter().chain(given.keys()).filter(|m| self.waiting[**m]).chain(&clash) {
            flow.person(*m);
        }
        for (i, _) in &open_lines {
            let choices = self.line_choices(&lines[*i]);
            let of = |code: &str| choices.iter().filter(|c| c.code == code).filter_map(|c| c.member).collect::<Vec<usize>>();
            if choices.iter().any(|c| c.code == "both") {
                of("person").into_iter().for_each(|m| flow.person(m));
            } else {
                flow.line(&[of("person"), of("direct")].concat());
            }
        }
        for (i, paper) in papers.iter().enumerate().filter(|(i, _)| state[*i].is_none()) {
            if reasons[i].iter().any(|r| matches!(*r, "self" | "principal_no_vote" | "not_allowed")) {
                continue;
            }
            let whom = paper.principal.map_or_else(|| self.principals(&r.proxies[i]).into_iter().filter(|m| self.votes[*m]).collect(), |m| vec![m]);
            // Somebody outside the roster can still turn out to be two people with one name.
            let many = matches!(paper.holder, Holder::Name(_)) && reasons[i].contains(&"holder_many");
            let key = if many { Holder::Own(i) } else { paper.holder.clone() };
            let left = max - used.get(&key).copied().unwrap_or(0);
            flow.paper(key, left, &whom);
        }
        let most = sure.len() as i64 + flow.most();

        // ---- what is open ----
        let mut reviews: Vec<Review> = open_lines.iter().map(|(i, changed)| self.line_review(*i, &lines[*i], *changed)).collect();
        // The lines that have to do with a member.
        let mut lines_of: HashMap<usize, Vec<usize>> = HashMap::new();
        for (l, line) in lines.iter().enumerate() {
            let known = self.out.attends[l].1.or(line.who);
            for m in known.iter().chain(if known.is_none() { &line.candidates[..line.sure] } else { &[] }) {
                lines_of.entry(*m).or_default().push(l);
            }
        }
        let lines_with = |m: Option<usize>| m.and_then(|m| lines_of.get(&m)).cloned().unwrap_or_default();
        let holder_name = |i: usize| r.proxies[i].holder.clone();
        let mut groups: Vec<(Option<Holder>, Vec<Review>)> = vec![];
        for (i, paper) in papers.iter().enumerate().filter(|(i, _)| state[*i].is_none()) {
            let (p, why) = (&r.proxies[i], &reasons[i]);
            let has = |x: &str| why.contains(&x);
            let blocked = |code: &str| -> Option<(&'static str, Option<String>)> {
                let taken = paper.principal.and_then(|m| given.get(&m));
                if has("not_allowed") {
                    Some(("not_allowed", None))
                } else if has("self") {
                    Some(("self", None))
                } else if has("principal_unknown") {
                    Some(("principal_unknown", None))
                } else if has("principal_no_vote") {
                    Some(("principal_no_vote", None))
                } else if has("maybe_direct") && code == "accept" {
                    Some(("attend_first", paper.principal.and_then(|m| maybe.get(&m)).map(|l| r.attends[*l].name.clone())))
                } else if let Some(by) = taken {
                    Some(("principal_full", Some(holder_name(*by))))
                } else if used.get(&paper.holder).copied().unwrap_or(0) >= max {
                    Some(("holder_full", Some(p.holder.clone())))
                } else {
                    None
                }
            };
            let accept = |code: &'static str| {
                let b = blocked(code);
                Choice { code, member: None, blocked: b.as_ref().map(|b| b.0), blocked_by: b.and_then(|b| b.1), memo: has("holder_unfit") || has("late") || has("holder_absent") }
            };
            let open = |code: &'static str, member: Option<usize>| Choice { code, member, blocked: None, blocked_by: None, memo: false };
            let mut choices = vec![];
            let mut candidates = vec![];
            if paper.principal.is_none() {
                candidates = self.principals(p);
                choices.extend(candidates.iter().filter(|m| self.votes[**m]).map(|m| open("principal", Some(*m))));
            } else if has("principal_no_vote") {
                candidates.extend(paper.principal);
            }
            if has("also_direct") {
                choices.extend([open("direct", None), accept("proxy")]);
            } else {
                choices.push(accept("accept"));
            }
            if has("holder_many") && matches!(paper.holder, Holder::Name(_)) {
                choices.push(open("other_holder", None));
            }
            if !has("also_direct") {
                choices.push(open("reject", None));
            }
            let who = paper.principal.map(|m| &r.members[m]);
            let review = Review {
                target: "proxy",
                id: p.id,
                name: who.map_or(&p.principal, |m| &m.name).clone(),
                no: who.map_or(&p.principal_no, |m| &m.no).clone(),
                reasons: why.clone(),
                changed: self.decision("proxy", p.id).is_some_and(|(_, d)| matches!(d.choice.as_str(), "accept" | "proxy" | "direct")),
                attends: lines_with(paper.principal),
                proxy: Some(i),
                candidates,
                holder: has("holder_many").then(|| (p.holder.clone(), by_holder.get(&paper.holder).copied().unwrap_or(0), max)),
                choices,
            };
            let key = has("holder_many").then(|| paper.holder.clone());
            match groups.iter_mut().find(|g| key.is_some() && g.0 == key) {
                Some(g) => g.1.push(review),
                None => groups.push((key, vec![review])),
            }
        }
        reviews.extend(groups.into_iter().flat_map(|g| g.1));
        for (m, one) in r.members.iter().enumerate().filter(|(m, _)| self.waiting[*m]) {
            let choice = |code| Choice { code, member: None, blocked: None, blocked_by: None, memo: false };
            reviews.push(Review {
                target: "member",
                id: one.id,
                name: one.name.clone(),
                no: one.no.clone(),
                reasons: vec!["pending"],
                changed: false,
                attends: lines_with(Some(m)),
                proxy: None,
                candidates: vec![m],
                holder: None,
                choices: vec![choice("vote"), choice("no_vote")],
            });
        }

        let voters = self.votes.iter().filter(|v| **v).count() as i64;
        let need = r.meeting.rules.quorum_of(r.meeting.board()).need(voters);
        let sure = sure.len() as i64;
        self.out.tally = Tally {
            why: if r.members.is_empty() {
                Some("roster")
            } else if r.attends.is_empty() {
                Some("attend")
            } else {
                None
            },
            voters,
            need,
            direct: sure_direct.len() as i64,
            proxy: sure_proxy.len() as i64,
            sure,
            most,
            open: reviews.len() as i64,
            state: match need {
                None => "none",
                Some(_) if r.attends.is_empty() => "open",
                Some(n) if sure >= n => "met",
                Some(n) if most >= n => "open",
                Some(_) => "unmet",
            },
            no_joined: r.members.iter().zip(&self.votes).filter(|(m, v)| **v && m.joined.is_none()).count() as i64,
            doubled: doubled.len() as i64,
        };
        let waits = |paper: &Paper| paper.principal.is_some_and(|m| self.waiting[m]);
        self.out.proxies = papers.iter().zip(&state).map(|(p, s)| (Some(s.filter(|s| *s != State::Ok || !waits(p)).unwrap_or(State::Review)), p.principal)).collect();
        self.out.people = sure_direct.into_iter().map(|m| (m, None)).chain(sure_proxy.into_iter().map(|m| (m, Some(holder_name(given[&m]))))).collect();
        self.out.votes = self.votes;
        self.out.reviews = reviews;
        self.out
    }

    fn pending(&mut self) {
        for (i, m) in self.r.members.iter().enumerate().filter(|(_, m)| m.pending) {
            if !self.votes[i] {
                continue;
            }
            match self.decision("member", m.id) {
                Some((at, d)) => {
                    self.votes[i] = d.choice != "no_vote";
                    self.out.settled.push(at);
                }
                None => self.waiting[i] = true,
            }
        }
    }

    // ---------- the attendance list ----------
    fn lines(&self, papers: &[Paper]) -> Vec<Line> {
        let r = self.r;
        let mut outside: HashSet<String> = HashSet::new();
        let mut inside: HashSet<usize> = HashSet::new();
        for (p, paper) in r.proxies.iter().zip(papers).filter(|(p, _)| !p.revoked) {
            outside.insert(plain(&p.holder));
            inside.extend(&paper.holders);
        }
        r.attends.iter().map(|a| self.line(a, &outside, &inside)).collect()
    }

    fn line(&self, a: &Attend, outside: &HashSet<String>, inside: &HashSet<usize>) -> Line {
        let mut out = Line::default();
        // Written down as a guest: nobody has to look for a member behind the name.
        if a.guest {
            out.state = Some(State::Guest);
            return out;
        }
        let key = plain(&a.name);
        let (people, groups) = (self.names.named(&key).to_vec(), self.names.speaking(&key).to_vec());
        if a.no.is_empty() {
            match (&people[..], &groups[..]) {
                ([], []) if a.proxy && outside.contains(&key) => {
                    out.state = Some(State::Holder);
                    return out;
                }
                ([], []) => {
                    if a.proxy {
                        out.reasons.push("holder_without_paper");
                    }
                    out.reasons.push("not_listed");
                    out.candidates = self.names.almost(&key);
                }
                ([m], []) | ([], [m]) => out.who = Some(*m),
                ([p], [_]) if !self.r.members[*p].group => {
                    out.reasons.push("person_or_group");
                    out.candidates = [people, groups].concat();
                    out.sure = 2;
                }
                _ => {
                    out.reasons.push("same_name");
                    add(&mut out.candidates, &people);
                    add(&mut out.candidates, &groups);
                    out.sure = out.candidates.len();
                }
            }
        } else {
            match self.names.number(&a.no) {
                Some(m) if self.names.is(m, &key) => out.who = Some(m),
                found => {
                    out.reasons.push(if found.is_some() { "no_mismatch" } else { "no_unknown" });
                    out.candidates.extend(found);
                    add(&mut out.candidates, &people);
                    add(&mut out.candidates, &groups);
                    out.sure = out.candidates.len();
                    if people.is_empty() && groups.is_empty() {
                        add(&mut out.candidates, &self.names.almost(&key));
                    }
                }
            }
        }
        if let Some(m) = out.who {
            if !self.votes[m] {
                if self.r.meeting.board() && self.r.members[m].role == "auditor" {
                    out.state = Some(State::Auditor);
                    return out;
                }
                out.reasons.push("no_vote");
            } else if a.proxy && !inside.contains(&m) && !outside.contains(&key) {
                out.reasons.push("holder_without_paper");
            }
            if !out.reasons.is_empty() {
                out.candidates.push(m);
                out.sure = 1;
            }
        }
        out
    }

    /// What was settled about a line, or None when it no longer holds.
    fn settle_line(&self, d: &Decision, line: &Line) -> Option<(State, Vec<usize>)> {
        if !Self::holds(d, &line.reasons) {
            return None;
        }
        let who = match d.choice.as_str() {
            "guest" => return Some((State::Guest, vec![])),
            "drop" => return Some((State::Dropped, vec![])),
            "person" => vec![*self.ids.get(&d.member?)?],
            "both" if line.sure == 2 => line.candidates.clone(),
            "both" | "direct" => vec![line.who?],
            _ => return None,
        };
        who.iter().all(|m| self.votes[*m]).then_some((State::Ok, who))
    }

    fn line_choices(&self, line: &Line) -> Vec<Choice> {
        let open = |code: &'static str, member: Option<usize>| Choice { code, member, blocked: None, blocked_by: None, memo: false };
        let voting: Vec<usize> = line.candidates.iter().copied().filter(|m| self.votes[*m]).collect();
        let mut out = vec![];
        if let Some(m) = line.who.filter(|m| self.votes[*m]) {
            out.push(open("direct", Some(m)));
        } else {
            out.extend(voting.iter().map(|m| open("person", Some(*m))));
            if line.reasons == ["person_or_group"] && voting.len() == 2 {
                out.push(open("both", None));
            }
        }
        out.extend([open("guest", None), open("drop", None)]);
        out
    }

    fn line_review(&self, i: usize, line: &Line, changed: bool) -> Review {
        let a = &self.r.attends[i];
        let no = if a.no.is_empty() { line.who.map_or(String::new(), |m| self.r.members[m].no.clone()) } else { a.no.clone() };
        let (reasons, candidates) = (line.reasons.clone(), line.candidates.clone());
        Review { target: "attend", id: a.id, name: a.name.clone(), no, reasons, changed, attends: vec![i], proxy: None, candidates, holder: None, choices: self.line_choices(line) }
    }

    // ---------- the proxies ----------
    fn papers(&self) -> Vec<Paper> {
        let one = |(i, p): (usize, &Proxy)| {
            let d = self.decision("proxy", p.id).map(|d| d.1);
            let principal = match d.and_then(|d| d.member) {
                Some(id) => self.ids.get(&id).copied(),
                None => self.member(&p.principal_no, &p.principal),
            };
            let key = plain(&p.holder);
            let by_no = if p.holder_no.is_empty() { None } else { self.names.number(&p.holder_no).filter(|m| self.names.is(*m, &key)) };
            let holders = match by_no {
                Some(m) => vec![m],
                None if self.names.named(&key).is_empty() => self.names.speaking(&key).to_vec(),
                None => self.names.named(&key).to_vec(),
            };
            let holder = match holders[..] {
                [m] => Holder::Member(m),
                _ if d.is_some_and(|d| d.other) => Holder::Own(i),
                _ => Holder::Name(key),
            };
            Paper { principal, holder, holders, live: !p.revoked && d.is_none_or(|d| d.choice != "reject") }
        };
        self.r.proxies.iter().enumerate().map(one).collect()
    }

    fn member(&self, no: &str, name: &str) -> Option<usize> {
        let key = plain(name);
        if no.is_empty() {
            return if let [m] = self.names.named(&key) { Some(*m) } else { None };
        }
        self.names.number(no).filter(|m| self.names.is(*m, &key))
    }

    /// Who may have given a proxy nobody was found for.
    fn principals(&self, p: &Proxy) -> Vec<usize> {
        let key = plain(&p.principal);
        let mut out: Vec<usize> = self.names.number(&p.principal_no).filter(|_| !p.principal_no.is_empty()).into_iter().collect();
        add(&mut out, self.names.named(&key));
        add(&mut out, self.names.speaking(&key));
        if out.is_empty() { self.names.almost(&key) } else { out }
    }

    fn itself(&self, p: &Proxy, paper: &Paper) -> bool {
        match paper.principal {
            Some(m) => paper.holder == Holder::Member(m),
            None => paper.holders.len() < 2 && plain(&p.principal) == plain(&p.holder),
        }
    }

    fn fit(&self, p: &Proxy, paper: &Paper) -> bool {
        let rules = &self.r.meeting.rules;
        let family = rules.by_family && p.relation == "family";
        if paper.holders.is_empty() {
            return family;
        }
        // Several with this name, one of them the principal: it is not known that it was not that one.
        let doubt = paper.holders.len() > 1 && paper.principal.is_some_and(|m| paper.holders.contains(&m));
        !doubt && paper.holders.iter().any(|h| self.votes[*h]) && (rules.by_member || family)
    }

    fn late(&self, p: &Proxy) -> bool {
        let (Some(date), Some(given)) = (&self.r.meeting.date, &p.given_date) else { return false };
        match self.r.meeting.rules.deadline {
            "any" => false,
            "day_before" => given >= date,
            _ => given > date || given == date && self.r.meeting.time.as_ref().zip(p.given_time.as_ref()).is_some_and(|(t, g)| g > t),
        }
    }
}

// ---------- the most there can be ----------
/// The largest number of people that open records can still add, each line and each proxy used once, each person counted once, and
/// no holder over the limit: a largest flow from holders and lines to people.
struct Flow<'a> {
    sure: &'a HashSet<usize>,
    edges: Vec<(usize, i64)>,
    out: Vec<Vec<usize>>,
    people: HashMap<usize, usize>,
    holders: HashMap<Holder, usize>,
}

const FROM: usize = 0;
const TO: usize = 1;

impl<'a> Flow<'a> {
    fn new(sure: &'a HashSet<usize>) -> Self {
        Flow { sure, edges: vec![], out: vec![vec![], vec![]], people: HashMap::new(), holders: HashMap::new() }
    }

    fn node(&mut self) -> usize {
        self.out.push(vec![]);
        self.out.len() - 1
    }

    fn edge(&mut self, a: usize, b: usize, room: i64) {
        for (x, y, r) in [(a, b, room), (b, a, 0)] {
            self.out[x].push(self.edges.len());
            self.edges.push((y, r));
        }
    }

    fn whom(&mut self, m: usize) -> Option<usize> {
        if self.sure.contains(&m) {
            return None;
        }
        if let Some(n) = self.people.get(&m) {
            return Some(*n);
        }
        let n = self.node();
        self.people.insert(m, n);
        self.edge(n, TO, 1);
        Some(n)
    }

    fn person(&mut self, m: usize) {
        self.line(&[m]);
    }

    fn line(&mut self, whom: &[usize]) {
        let n = self.node();
        self.edge(FROM, n, 1);
        for m in whom {
            if let Some(p) = self.whom(*m) {
                self.edge(n, p, 1);
            }
        }
    }

    fn paper(&mut self, holder: Holder, left: i64, whom: &[usize]) {
        if left <= 0 {
            return;
        }
        let h = match self.holders.get(&holder) {
            Some(h) => *h,
            None => {
                let h = self.node();
                self.edge(FROM, h, left);
                self.holders.insert(holder, h);
                h
            }
        };
        let n = self.node();
        self.edge(h, n, 1);
        for m in whom {
            if let Some(p) = self.whom(*m) {
                self.edge(n, p, 1);
            }
        }
    }

    /// Dinic's algorithm, without recursion: ten thousand lines would be too deep for a thread.
    fn most(&mut self) -> i64 {
        let mut total = 0;
        loop {
            let mut level = vec![usize::MAX; self.out.len()];
            level[FROM] = 0;
            let mut queue = VecDeque::from([FROM]);
            while let Some(n) = queue.pop_front() {
                for e in &self.out[n] {
                    let (to, room) = self.edges[*e];
                    if room > 0 && level[to] == usize::MAX {
                        level[to] = level[n] + 1;
                        queue.push_back(to);
                    }
                }
            }
            if level[TO] == usize::MAX {
                return total;
            }
            let mut next = vec![0; self.out.len()];
            let mut path: Vec<usize> = vec![];
            let mut at = FROM;
            loop {
                if at == TO {
                    for e in path.drain(..) {
                        self.edges[e].1 -= 1;
                        self.edges[e ^ 1].1 += 1;
                    }
                    total += 1;
                    at = FROM;
                    continue;
                }
                match self.out[at].get(next[at]) {
                    Some(e) if self.edges[*e].1 > 0 && level[self.edges[*e].0] == level[at] + 1 => {
                        path.push(*e);
                        at = self.edges[*e].0;
                    }
                    Some(_) => next[at] += 1,
                    None => {
                        let Some(e) = path.pop() else { break };
                        at = self.edges[e ^ 1].0;
                        next[at] += 1;
                    }
                }
            }
        }
    }
}
