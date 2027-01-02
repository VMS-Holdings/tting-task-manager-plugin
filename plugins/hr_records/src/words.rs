//! What is saved, written out in the app's language: org paths, states, and what a move changes. The screen, the tools and the
//! exports all show these.
use crate::book::{Attrs, Book, COMPANY, Kind, Move, Person, Ref, Set, Status};
use crate::text::Texts;
use serde_json::{Value, json};

#[derive(Clone, Default)]
pub struct Say {
    pub texts: Texts,
    pub lang: String,
}

/// One changed value. `from` and `to` are text to show; empty means there was or will be none.
#[derive(Debug, Clone, PartialEq)]
pub struct Diff {
    /// One of `FIELDS`, or `status`. The label is `field.<f>`.
    pub f: &'static str,
    pub from: String,
    pub to: String,
}

impl Diff {
    pub fn json(&self) -> Value {
        json!({ "f": self.f, "from": self.from, "to": self.to })
    }
}

impl Say {
    /// Only `{name}` places are filled here. Plural texts belong to the screen.
    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.texts.t(&self.lang, key, vars)
    }

    pub fn w(&self, key: &str) -> String {
        self.t(key, &[])
    }

    pub fn org(&self, book: &Book, id: Option<i64>) -> String {
        id.and_then(|o| book.org(o)).map(|o| o.name.clone()).unwrap_or_default()
    }

    /// Whether `name` is what a company without a name is called, in any language, and this one has none yet.
    pub fn is_unnamed_company(&self, book: &Book, name: &str) -> bool {
        let usual = |lang: &str| self.texts.t(lang, "company.default", &[]);
        self.org(book, Some(COMPANY)) == usual(&self.lang) && crate::LANGS.iter().any(|l| usual(l).eq_ignore_ascii_case(name.trim()))
    }

    /// `제품본부 > 개발팀`, without the company. The company itself is its name.
    pub fn path(&self, book: &Book, id: i64) -> String {
        if id == COMPANY {
            return self.org(book, Some(id));
        }
        book.line(id).iter().filter(|o| o.id != COMPANY).map(|o| o.name.as_str()).collect::<Vec<_>>().join(" > ")
    }

    pub fn status(&self, s: &Status) -> String {
        match s {
            Status::Leave(kind) => self.t("status.leave_of", &[("kind", self.w(&format!("leave.{kind}")))]),
            s => self.w(&format!("status.{}", s.id())),
        }
    }

    pub fn work(&self, w: &str) -> String {
        if w.is_empty() { String::new() } else { self.w(&format!("work.{w}")) }
    }

    fn yes(&self, on: bool) -> String {
        self.w(if on { "common.yes" } else { "common.no" })
    }

    /// The values that differ, in the order of `FIELDS`.
    pub fn attrs(&self, book: &Book, a: &Attrs, b: &Attrs) -> Vec<Diff> {
        let mut out = vec![];
        let mut add = |f, from: String, to: String| {
            if from != to {
                out.push(Diff { f, from, to });
            }
        };
        if a.org != b.org {
            // Two orgs may have the same name under different parents.
            let (from, to) = (self.org(book, a.org), self.org(book, b.org));
            let path = |o: Option<i64>| o.map(|o| self.path(book, o)).unwrap_or_default();
            if from == to { add("org", path(a.org), path(b.org)) } else { add("org", from, to) }
        }
        add("lead", self.yes(a.lead), self.yes(b.lead));
        add("post", a.post.clone(), b.post.clone());
        add("rank", a.rank.clone(), b.rank.clone());
        add("job", a.job.clone(), b.job.clone());
        add("work", self.work(&a.work), self.work(&b.work));
        out
    }

    /// `재직 (개발팀, 사원, 백엔드 개발, 정규직)`
    pub fn hired(&self, book: &Book, a: &Attrs) -> Diff {
        let post = if a.lead && a.post.is_empty() { self.w("field.lead") } else { a.post.clone() };
        let what: Vec<String> = [self.org(book, a.org), post, a.rank.clone(), a.job.clone(), self.work(&a.work)].into_iter().filter(|s| !s.is_empty()).collect();
        Diff { f: "status", from: String::new(), to: self.t("status.hired", &[("what", what.join(", "))]) }
    }

    /// What a saved move changes. Empty for a note, and for a change that no longer changes anything.
    pub fn diffs(&self, book: &Book, m: &Move) -> Vec<Diff> {
        let active = self.w("status.active");
        let one = |from: String, to: String| vec![Diff { f: "status", from, to }];
        let was = || {
            let leave = book.leaves(m.person).into_iter().rfind(|l| l.from < m.date && l.to.is_none_or(|t| t >= crate::day::plus(m.date, -1)));
            leave.map_or_else(|| active.clone(), |l| self.status(&Status::Leave(l.kind)))
        };
        match m.kind {
            Kind::Change => {
                let (a, b) = book.around(m);
                self.attrs(book, &a, &b)
            }
            Kind::Leave => one(active.clone(), self.status(&Status::Leave(m.leave.clone()))),
            Kind::Return => one(was(), active.clone()),
            Kind::Exit => one(was(), self.w("status.left")),
            Kind::Note => vec![],
        }
    }

    pub fn diffs_of(&self, book: &Book, r: Ref) -> Vec<Diff> {
        match r {
            Ref::Hire(id) => book.person(id).map(|p: &Person| vec![self.hired(book, &p.base)]).unwrap_or_default(),
            Ref::Move(id) => book.get(id).map(|m| self.diffs(book, m)).unwrap_or_default(),
            Ref::Org(_) => vec![],
        }
    }
}

/// What an `Attrs` becomes, only where `set` says so.
pub fn after(a: &Attrs, set: &Set) -> Attrs {
    let mut b = a.clone();
    set.apply(&mut b);
    b
}
