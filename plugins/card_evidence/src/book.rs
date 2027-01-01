//! Everything a state depends on, read once with one query for each table, and the state of every card use decided in memory.
use crate::{dates, rules};
use plugin_kit::db::{all, setting};
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::{Connection, Row};
use plugin_kit::serde_json::{Map, Value, from_str, json};
use std::collections::{BTreeSet, HashMap};

pub const PROOFS: [&str; 4] = ["receipt", "decision", "approval", "other"];
pub const KINDS: [&str; 3] = ["corp", "personal", "other"];
pub const FIELDS: [&str; 6] = ["project", "user", "posted", "note", "claim", "nondeduct"];
pub const STATES: [&str; 6] = ["blank", "short", "check", "asked", "ready", "done"];
pub const GAP: i64 = 30;

pub struct Purpose {
    pub id: i64,
    pub rev: i64,
    pub name: String,
    pub star: bool,
    pub fields: Vec<(String, String)>,
    pub proofs: Map<String, Value>,
}

impl Purpose {
    pub fn needs(&self, proof: &str, kind: &str) -> bool {
        self.proofs
            .get(proof)
            .and_then(Value::as_array)
            .is_some_and(|kinds| kinds.iter().any(|k| k == kind))
    }
}

pub struct Project {
    pub id: i64,
    pub rev: i64,
    pub sample: bool,
    pub name: String,
    pub number: String,
    pub start: Option<String>,
    pub end: Option<String>,
    pub open: bool,
    pub color: i64,
}

#[derive(Clone)]
pub struct Split {
    pub id: i64,
    pub purpose: Option<i64>,
    pub project: Option<i64>,
    pub user: String,
    pub user_ref: String,
    pub posted: Option<String>,
    pub note: String,
    pub amount: i64,
    pub supply: Option<i64>,
    pub vat: Option<i64>,
    pub claim: Option<i64>,
    pub nondeduct: bool,
    pub state: String,
}

impl Split {
    pub fn claimed(&self) -> i64 {
        rules::claim(self.claim, self.amount)
    }
}

pub struct File {
    pub id: i64,
    pub rev: i64,
    pub sample: bool,
    pub kind: String,
    pub name: String,
    pub path: Option<String>,
    pub mime: String,
    pub hash: String,
    pub pages: i64,
    pub doc_number: String,
    pub doc_state: Option<String>,
    pub day: Option<String>,
    pub time: Option<String>,
    pub shop: String,
    pub amount: Option<i64>,
    pub currency: String,
    pub approval: String,
    pub turn: i64,
    pub reading: String,
    pub cards: Vec<i64>,
}

pub struct Request {
    pub id: i64,
    pub rev: i64,
    pub sample: bool,
    pub card: i64,
    pub reasons: Vec<Value>,
    pub who: String,
    pub who_ref: String,
    pub due: String,
    pub text: String,
    pub answer: String,
    pub state: String,
    pub solved_at: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Why {
    pub code: &'static str,
    pub vars: Value,
    /// The other card use it is about.
    pub id: Option<i64>,
}

impl Why {
    fn new(code: &'static str) -> Self {
        Why {
            code,
            vars: json!({}),
            id: None,
        }
    }

    pub fn json(&self) -> Value {
        json!({ "code": self.code, "vars": self.vars, "id": self.id })
    }

    /// Whether a kept reason says the same.
    pub fn is(&self, kept: &Value) -> bool {
        kept["code"] == self.code
            && ["field", "proof"]
                .iter()
                .all(|k| kept["vars"][k] == self.vars[k])
    }

    /// Only says how far it is, and is nothing to ask a person for.
    pub fn is_progress(&self) -> bool {
        matches!(self.code, "asked" | "answered" | "done" | "excluded")
    }
}

pub struct Card {
    pub id: i64,
    pub rev: i64,
    pub sample: bool,
    pub kind: String,
    pub day: String,
    pub time: Option<String>,
    pub shop: String,
    pub issuer: String,
    pub number: String,
    pub approval: String,
    pub amount: i64,
    pub currency: String,
    pub supply: Option<i64>,
    pub vat: Option<i64>,
    pub abroad: bool,
    pub status: String,
    pub biz_number: String,
    pub tax_type: String,
    pub trade: String,
    pub place: String,
    pub original: Option<i64>,
    pub splits: Vec<Split>,
    pub files: Vec<i64>,
    pub refunds: Vec<i64>,
    /// The request that is not solved yet.
    pub request: Option<i64>,
    pub answered: bool,
    pub shop_key: String,
    pub left: i64,
    pub left_vat: Option<i64>,
    pub needs: Vec<&'static str>,
    pub whys: Vec<Why>,
    pub state: &'static str,
}

impl Card {
    pub fn last(&self) -> &str {
        rules::last4(&self.number)
    }

    pub fn diff(&self) -> i64 {
        if self.splits.is_empty() {
            0
        } else {
            rules::diff(self.left, self.splits.iter().map(|s| s.amount))
        }
    }

    /// The amount, the proofs and the way it is divided stay as they are.
    pub fn locked(&self) -> bool {
        self.splits.iter().any(|s| s.state == "settled")
            || (!self.splits.is_empty() && self.splits.iter().all(|s| s.state != "open"))
    }

    /// A row of its own in its list. A linked refund is part of its original, except among the canceled ones.
    pub fn listed(&self) -> bool {
        self.place == "canceled" || self.original.is_none()
    }

    pub fn is_refund(&self) -> bool {
        self.amount < 0
    }

    /// When it was, to put card uses in order. Without a time it is the first of its day.
    pub fn when(&self) -> (&str, &str) {
        (&self.day, self.time.as_deref().unwrap_or(""))
    }
}

/// Card uses a person should look at together.
pub struct Group {
    pub kind: &'static str,
    pub how: Option<&'static str>,
    pub minutes: Option<i64>,
    pub amount: i64,
    pub cards: Vec<i64>,
    /// For each card the proof that is the reason.
    pub files: Vec<Option<i64>>,
    /// What the cards hold now. When a person found the group fine, it stays away for as long as this is the same.
    pub seen: String,
}

impl Group {
    pub fn key(&self) -> String {
        let name = if self.kind == "same_receipt" {
            "same"
        } else {
            self.kind
        };
        let mut ids = self.cards.clone();
        ids.sort_unstable();
        format!(
            "{name}:{}",
            ids.iter().map(i64::to_string).collect::<Vec<_>>().join("-")
        )
    }
}

pub struct Cleared {
    pub key: String,
    pub seen: String,
    pub why: String,
    pub at: i64,
}

pub struct Suggestion {
    pub purpose: Option<i64>,
    pub project: Option<i64>,
    pub why: String,
    pub by: String,
}

pub struct Book {
    pub cards: Vec<Card>,
    pub purposes: Vec<Purpose>,
    pub projects: Vec<Project>,
    pub files: HashMap<i64, File>,
    pub requests: Vec<Request>,
    pub suggestions: HashMap<i64, Suggestion>,
    pub groups: Vec<Group>,
    /// Groups a person found to be fine.
    pub fine: Vec<(Group, Cleared)>,
    pub gap: i64,
    at: HashMap<i64, usize>,
}

fn list(text: String) -> Vec<Value> {
    from_str(&text).unwrap_or_default()
}

fn card(r: &Row) -> plugin_kit::rusqlite::Result<Card> {
    let shop: String = r.get("shop")?;
    let amount = r.get("amount")?;
    Ok(Card {
        id: r.get("id")?,
        rev: r.get("rev")?,
        sample: r.get("sample")?,
        kind: r.get("kind")?,
        day: r.get("day")?,
        time: r.get("time")?,
        shop_key: rules::shop(&shop),
        shop,
        issuer: r.get("issuer")?,
        number: r.get("number")?,
        approval: r.get("approval")?,
        amount,
        currency: r.get("currency")?,
        supply: r.get("supply")?,
        vat: r.get("vat")?,
        abroad: r.get("abroad")?,
        status: r.get("status")?,
        biz_number: r.get("biz_number")?,
        tax_type: r.get("tax_type")?,
        trade: r.get("trade")?,
        place: r.get("place")?,
        original: r.get("original")?,
        splits: vec![],
        files: vec![],
        refunds: vec![],
        request: None,
        answered: false,
        left: amount,
        left_vat: None,
        needs: vec![],
        whys: vec![],
        state: "ready",
    })
}

fn split(r: &Row) -> plugin_kit::rusqlite::Result<(i64, Split)> {
    let split = Split {
        id: r.get("id")?,
        purpose: r.get("purpose")?,
        project: r.get("project")?,
        user: r.get("user")?,
        user_ref: r.get("user_ref")?,
        posted: r.get("posted")?,
        note: r.get("note")?,
        amount: r.get("amount")?,
        supply: r.get("supply")?,
        vat: r.get("vat")?,
        claim: r.get("claim")?,
        nondeduct: r.get("nondeduct")?,
        state: r.get("state")?,
    };
    Ok((r.get("card")?, split))
}

fn file(r: &Row) -> plugin_kit::rusqlite::Result<File> {
    Ok(File {
        id: r.get("id")?,
        rev: r.get("rev")?,
        sample: r.get("sample")?,
        kind: r.get("kind")?,
        name: r.get("name")?,
        path: r.get("path")?,
        mime: r.get("mime")?,
        hash: r.get("hash")?,
        pages: r.get("pages")?,
        doc_number: r.get("doc_number")?,
        doc_state: r.get("doc_state")?,
        day: r.get("day")?,
        time: r.get("time")?,
        shop: r.get("shop")?,
        amount: r.get("amount")?,
        currency: r.get("currency")?,
        approval: r.get("approval")?,
        turn: r.get("turn")?,
        reading: r.get("reading")?,
        cards: vec![],
    })
}

fn request(r: &Row) -> plugin_kit::rusqlite::Result<Request> {
    Ok(Request {
        id: r.get("id")?,
        rev: r.get("rev")?,
        sample: r.get("sample")?,
        card: r.get("card")?,
        reasons: list(r.get("reasons")?),
        who: r.get("who")?,
        who_ref: r.get("who_ref")?,
        due: r.get("due")?,
        text: r.get("text")?,
        answer: r.get("answer")?,
        state: r.get("state")?,
        solved_at: r.get::<_, Option<i64>>("solved_at")?.unwrap_or(0),
    })
}

fn purpose(r: &Row) -> plugin_kit::rusqlite::Result<Purpose> {
    let fields = list(r.get("fields")?);
    Ok(Purpose {
        id: r.get("id")?,
        rev: r.get("rev")?,
        name: r.get("name")?,
        star: r.get("star")?,
        fields: fields
            .iter()
            .filter_map(|f| {
                Some((
                    f["key"].as_str()?.to_string(),
                    f["show"].as_str()?.to_string(),
                ))
            })
            .collect(),
        proofs: from_str(&r.get::<_, String>("proofs")?).unwrap_or_default(),
    })
}

fn project(r: &Row) -> plugin_kit::rusqlite::Result<Project> {
    Ok(Project {
        id: r.get("id")?,
        rev: r.get("rev")?,
        sample: r.get("sample")?,
        name: r.get("name")?,
        number: r.get("number")?,
        start: r.get("start_day")?,
        end: r.get("end_day")?,
        open: r.get("open")?,
        color: r.get("color")?,
    })
}

/// Uses with the same receipt: how that shows, their places among the cards, and the receipt of each.
type Alike = (&'static str, BTreeSet<usize>, HashMap<usize, i64>);

impl Book {
    pub fn read(c: &Connection) -> Out<Self> {
        let mut book = Book {
            cards: all(c, "SELECT * FROM cards ORDER BY id", [], card)?,
            purposes: all(c, "SELECT * FROM purposes ORDER BY pos, id", [], purpose)?,
            projects: all(
                c,
                "SELECT * FROM projects ORDER BY open DESC, id",
                [],
                project,
            )?,
            files: all(c, "SELECT * FROM files", [], file)?
                .into_iter()
                .map(|f| (f.id, f))
                .collect(),
            requests: all(c, "SELECT * FROM requests ORDER BY due, id", [], request)?,
            suggestions: all(c, "SELECT * FROM suggestions", [], |r| {
                Ok((
                    r.get("card")?,
                    Suggestion {
                        purpose: r.get("purpose")?,
                        project: r.get("project")?,
                        why: r.get("why")?,
                        by: r.get("by")?,
                    },
                ))
            })?
            .into_iter()
            .collect(),
            groups: vec![],
            fine: vec![],
            gap: setting(c, "gap")?.as_i64().unwrap_or(GAP),
            at: HashMap::new(),
        };
        book.at = book
            .cards
            .iter()
            .enumerate()
            .map(|(n, c)| (c.id, n))
            .collect();
        for (card, split) in all(c, "SELECT * FROM splits ORDER BY card, pos, id", [], split)? {
            if let Some(card) = book.card_mut(card) {
                card.splits.push(split);
            }
        }
        for (file, card) in all(
            c,
            "SELECT file, card FROM links ORDER BY card, pos, file",
            [],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
        )? {
            if let Some(f) = book.files.get_mut(&file) {
                f.cards.push(card);
            }
            if let Some(card) = book.card_mut(card) {
                card.files.push(file);
            }
        }
        let refunds: Vec<(i64, i64)> = book
            .cards
            .iter()
            .filter_map(|c| Some((c.original?, c.id)))
            .collect();
        for (original, refund) in refunds {
            if let Some(card) = book.card_mut(original) {
                card.refunds.push(refund);
            }
        }
        for n in 0..book.requests.len() {
            let (id, card, state) = (
                book.requests[n].id,
                book.requests[n].card,
                book.requests[n].state.clone(),
            );
            if let Some(card) = book.card_mut(card).filter(|_| state != "solved") {
                card.request = Some(id);
                card.answered = state == "answered";
            }
        }
        for n in 0..book.cards.len() {
            let back: Vec<(i64, Option<i64>)> = book.cards[n]
                .refunds
                .iter()
                .filter_map(|id| book.card(*id))
                .map(|r| (r.amount, r.vat))
                .collect();
            let card = &mut book.cards[n];
            card.left = rules::left(card.amount, back.iter().map(|b| b.0));
            card.left_vat = rules::left_vat(
                card.vat,
                card.amount,
                card.left,
                &back.iter().map(|b| b.1).collect::<Vec<_>>(),
            );
        }
        let cleared = all(c, "SELECT key, seen, why, at FROM cleared", [], |r| {
            Ok(Cleared {
                key: r.get(0)?,
                seen: r.get(1)?,
                why: r.get(2)?,
                at: r.get(3)?,
            })
        })?;
        let mut cleared: HashMap<String, Cleared> =
            cleared.into_iter().map(|c| (c.key.clone(), c)).collect();
        for group in book.suspects() {
            match cleared
                .remove(&group.key())
                .filter(|c| c.seen == group.seen)
            {
                Some(found) => book.fine.push((group, found)),
                None => book.groups.push(group),
            }
        }
        book.decide();
        Ok(book)
    }

    pub fn card(&self, id: i64) -> Option<&Card> {
        self.at.get(&id).map(|n| &self.cards[*n])
    }

    fn card_mut(&mut self, id: i64) -> Option<&mut Card> {
        self.at.get(&id).map(|n| &mut self.cards[*n])
    }

    pub fn purpose(&self, id: Option<i64>) -> Option<&Purpose> {
        self.purposes.iter().find(|p| Some(p.id) == id)
    }

    pub fn project(&self, id: Option<i64>) -> Option<&Project> {
        self.projects.iter().find(|p| Some(p.id) == id)
    }

    pub fn request(&self, id: i64) -> Option<&Request> {
        self.requests.iter().find(|r| r.id == id)
    }

    pub fn is_locked(&self, file: &File) -> bool {
        file.cards
            .iter()
            .any(|c| self.card(*c).is_some_and(Card::locked))
    }

    /// The same receipt, uses close to each other, amounts that do not add up and refunds nobody can place.
    fn suspects(&self) -> Vec<Group> {
        let mut out = self.same_receipts();
        out.extend(self.repeats());
        let single = |kind, amount: i64, card: &Card| Group {
            kind,
            how: None,
            minutes: None,
            amount,
            cards: vec![card.id],
            files: vec![None],
            seen: format!("{}|{amount}", card.amount),
        };
        let open = || {
            self.cards
                .iter()
                .filter(|c| c.place == "list" && !c.locked())
        };
        out.extend(
            open()
                .filter(|c| c.diff() != 0)
                .map(|c| single("diff", c.diff(), c)),
        );
        out.extend(
            open()
                .filter(|c| c.is_refund() && c.original.is_none())
                .map(|c| single("no_original", c.amount, c)),
        );
        out.extend(
            open()
                .filter(|c| !c.is_refund() && c.left < 0)
                .map(|c| single("over_refund", c.left, c)),
        );
        out
    }

    fn same_receipts(&self) -> Vec<Group> {
        // What two receipts have in common, the surest first. Empty values are never the same.
        let marks = |f: &File| {
            let mut out = vec![("file", format!("id{}", f.id))];
            if !f.hash.is_empty() {
                out.push(("file", format!("hash{}", f.hash)));
            }
            if !f.approval.is_empty() {
                out.push(("approval", f.approval.clone()));
            }
            let shop = rules::shop(&f.shop);
            if let (Some(day), Some(amount), false) = (&f.day, f.amount, shop.is_empty()) {
                out.push(("values", format!("{day}|{amount}|{}|{shop}", f.currency)));
            }
            out
        };
        let mut held: HashMap<(&'static str, String), Vec<(usize, i64)>> = HashMap::new();
        for card in self.cards.iter().filter(|c| c.place == "list") {
            // A refund that is linked is the same purchase as its original.
            let Some(root) = self.at.get(&card.original.unwrap_or(card.id)).copied() else {
                continue;
            };
            for f in card
                .files
                .iter()
                .filter_map(|f| self.files.get(f))
                .filter(|f| f.kind == "receipt")
            {
                for mark in marks(f) {
                    held.entry(mark).or_default().push((root, f.id));
                }
            }
        }
        let mut sets = Sets::default();
        // Two approval numbers are two purchases, however much the rest is alike.
        let is_same = |how: &str, of: &[(usize, i64)]| {
            how != "values" || of.iter().any(|(_, f)| self.files[f].approval.is_empty())
        };
        let mut found: Vec<(&'static str, Vec<(usize, i64)>)> = held
            .into_iter()
            .map(|((how, _), of)| (how, of))
            .filter(|(how, of)| of.iter().any(|(c, _)| *c != of[0].0) && is_same(how, of))
            .collect();
        found.sort();
        for (_, of) in &found {
            of.windows(2).for_each(|w| sets.join(w[0].0, w[1].0));
        }
        let mut groups: HashMap<usize, Alike> = HashMap::new();
        for how in ["file", "approval", "values"] {
            for (_, of) in found.iter().filter(|(h, _)| *h == how) {
                let group = groups
                    .entry(sets.root(of[0].0))
                    .or_insert_with(|| (how, BTreeSet::new(), HashMap::new()));
                for (card, file) in of {
                    group.1.insert(*card);
                    group.2.entry(*card).or_insert(*file);
                }
            }
        }
        let mut out: Vec<Group> = groups
            .into_values()
            .map(|(how, cards, files)| {
                let cards: Vec<&Card> = cards.iter().map(|n| &self.cards[*n]).collect();
                let file = |c: &Card| files.get(&self.at[&c.id]).copied();
                let seen = cards.iter().map(|c| {
                    let f = file(c).and_then(|f| self.files.get(&f));
                    let kept = f
                        .map(|f| {
                            format!(
                                "{}|{}|{}|{:?}|{:?}|{}",
                                f.id, f.hash, f.approval, f.day, f.amount, f.shop
                            )
                        })
                        .unwrap_or_default();
                    format!("{}|{}|{}|{kept}", c.day, c.shop, c.amount)
                });
                let seen = format!("{how};{}", seen.collect::<Vec<_>>().join(";"));
                Group {
                    kind: "same_receipt",
                    how: Some(how),
                    minutes: None,
                    amount: cards[0].amount,
                    files: cards.iter().map(|c| file(c)).collect(),
                    cards: cards.iter().map(|c| c.id).collect(),
                    seen,
                }
            })
            .collect();
        out.sort_by_key(|g| g.cards[0]);
        out
    }

    fn repeats(&self) -> Vec<Group> {
        let mut used: Vec<(&str, &str, i64, &Card)> = self
            .cards
            .iter()
            .filter(|c| c.place == "list" && c.amount > 0 && c.left != 0 && !c.number.is_empty())
            .filter_map(|c| {
                Some((
                    c.last(),
                    c.shop_key.as_str(),
                    dates::minutes(&c.day, c.time.as_deref()?)?,
                    c,
                ))
            })
            .collect();
        used.sort_by_key(|u| (u.0, u.1, u.2, u.3.id));
        let near = |a: &(&str, &str, i64, &Card), b: &(&str, &str, i64, &Card)| {
            a.0 == b.0
                && a.1 == b.1
                && b.2 - a.2 <= self.gap
                && rules::same_card(&a.3.number, &b.3.number)
        };
        used.chunk_by(near)
            .filter(|g| g.len() > 1)
            .map(|g| Group {
                kind: "repeat",
                how: None,
                minutes: Some(g[g.len() - 1].2 - g[0].2),
                amount: g[0].3.amount,
                cards: g.iter().map(|u| u.3.id).collect(),
                files: vec![None; g.len()],
                seen: g
                    .iter()
                    .map(|u| format!("{}|{}|{}|{}", u.2, u.1, u.3.number, u.3.amount))
                    .collect::<Vec<_>>()
                    .join(";"),
            })
            .collect()
    }

    /// The table of states, in one place.
    fn decide(&mut self) {
        let mut suspect: HashMap<i64, Vec<Why>> = HashMap::new();
        for g in &self.groups {
            for id in &g.cards {
                let vars = match g.kind {
                    "diff" => json!({ "amount": g.amount }),
                    "repeat" => json!({ "minutes": g.minutes }),
                    _ => json!({}),
                };
                suspect.entry(*id).or_default().push(Why {
                    code: g.kind,
                    vars,
                    id: g.cards.iter().find(|c| *c != id).copied(),
                });
            }
        }
        for n in 0..self.cards.len() {
            let card = &self.cards[n];
            if card.place != "list" {
                continue;
            }
            let lines = || card.splits.iter().filter(|s| s.state != "excluded");
            let (mut blank, mut short) = (vec![], vec![]);
            for line in lines() {
                let Some(p) = self.purpose(line.purpose) else {
                    blank.push(Why::new("no_purpose"));
                    continue;
                };
                for (key, show) in &p.fields {
                    let empty = match key.as_str() {
                        "project" => line.project.is_none(),
                        "user" => line.user.is_empty(),
                        "posted" => line.posted.is_none(),
                        "note" => line.note.is_empty(),
                        // The amount asked for and the tax always have a value.
                        _ => false,
                    };
                    if show == "required" && empty {
                        blank.push(Why {
                            vars: json!({ "field": key }),
                            ..Why::new("no_field")
                        });
                    }
                }
            }
            blank = blank.into_iter().fold(vec![], |mut all, w| {
                if !all.contains(&w) {
                    all.push(w);
                }
                all
            });
            let needs: Vec<&str> = if card.is_refund() || card.left <= 0 {
                vec![]
            } else {
                PROOFS
                    .into_iter()
                    .filter(|k| {
                        lines().any(|l| {
                            self.purpose(l.purpose)
                                .is_some_and(|p| p.needs(k, &card.kind))
                        })
                    })
                    .collect()
            };
            for k in &needs {
                if !card
                    .files
                    .iter()
                    .any(|f| self.files.get(f).is_some_and(|f| f.kind == *k))
                {
                    short.push(Why {
                        vars: json!({ "proof": k }),
                        ..Why::new("no_proof")
                    });
                }
            }
            let check = suspect.remove(&card.id).unwrap_or_default();
            let closed = !card.splits.is_empty() && lines().all(|s| s.state == "settled");
            let state = if closed {
                "done"
            } else if card.request.is_some() {
                "asked"
            } else if !blank.is_empty() {
                "blank"
            } else if !short.is_empty() {
                "short"
            } else if !check.is_empty() {
                "check"
            } else {
                "ready"
            };
            let first = match state {
                "done" if lines().next().is_none() => Some("excluded"),
                "done" => Some("done"),
                "asked" if card.answered => Some("answered"),
                "asked" => Some("asked"),
                _ => None,
            };
            let mut whys: Vec<Why> = first.map(Why::new).into_iter().collect();
            if state != "done" {
                whys.extend(blank.into_iter().chain(short).chain(check));
            }
            let card = &mut self.cards[n];
            (card.state, card.whys, card.needs) = (state, whys, needs);
        }
    }
}

/// Which cards belong together, directly or through others.
#[derive(Default)]
struct Sets(HashMap<usize, usize>);

impl Sets {
    fn root(&self, mut n: usize) -> usize {
        while let Some(up) = self.0.get(&n) {
            n = *up;
        }
        n
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        if a != b {
            self.0.insert(a.max(b), a.min(b));
        }
    }
}
