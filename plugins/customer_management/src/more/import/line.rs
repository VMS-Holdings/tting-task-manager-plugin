//! One line of a table: finding the records it is about, then making or changing them.
use super::super::{csv, money, plain, when};
use super::words::GIVEN;
use super::{Asked, Place};
use crate::cx::{Cx, iso};
use crate::fields::{self, Type};
use crate::store::{self, Stage};
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{LANGS, db};
use std::collections::{HashMap, HashSet};

/// Family names of two letters. Any other name in one piece has a family name of one.
const LONG_FAMILY: &[&str] = &["남궁", "황보", "제갈", "사공", "선우", "서문", "독고", "동방", "欧阳", "歐陽", "司马", "诸葛", "上官", "司徒", "东方", "皇甫", "尉迟", "公孙", "慕容"];

/// A name in one cell as family name and given name.
pub fn split_name(name: &str) -> (Option<String>, Option<String>) {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let some = |s: &str| Some(s.trim().to_string()).filter(|s| !s.is_empty());
    let cjk = |c: char| ('가'..='힣').contains(&c) || ('\u{3040}'..='\u{9fff}').contains(&c);
    if let Some((last, first)) = name.split_once([',', '，']) {
        return (some(last), some(first));
    }
    if !name.chars().any(cjk) {
        return name.rsplit_once(' ').map_or((None, some(&name)), |(first, last)| (some(last), some(first)));
    }
    if let Some((last, first)) = name.split_once(' ') {
        return (some(last), some(first));
    }
    let kana = name.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c));
    if name.chars().count() > 4 || name.chars().count() < 2 || kana {
        return (None, some(&name));
    }
    let cut = LONG_FAMILY.iter().find(|f| name.starts_with(**f) && name.chars().count() > 2).map_or(name.chars().next().map_or(0, char::len_utf8), |f| f.len());
    (some(&name[..cut]), some(&name[cut..]))
}

struct Wrong {
    error: String,
    value: String,
}

/// Why a line stops: something is wrong with it, or the storage failed.
enum Halt {
    Wrong(Wrong),
    Fault(plugin_kit::rpc::Fault),
}

impl<E: Into<plugin_kit::rpc::Fault>> From<E> for Halt {
    fn from(e: E) -> Self {
        Halt::Fault(e.into())
    }
}

type Step<T> = Result<T, Halt>;

fn wrong<T>(error: &str, value: &str) -> Step<T> {
    Err(Halt::Wrong(Wrong { error: error.into(), value: plain::clip(value, 200) }))
}

/// The values of one kind in a line, and the cells they came from.
#[derive(Default)]
struct Part {
    v: Map<String, Value>,
    cells: HashMap<&'static str, String>,
    keep: HashSet<&'static str>,
}

/// What one line did, counted only when all of it went well.
#[derive(Default)]
struct Done {
    added: Vec<i64>,
    edited: Vec<i64>,
    named: Vec<(String, i64)>,
    skipped: usize,
    new_stage: usize,
    missing: usize,
}

pub struct Import<'a> {
    cx: &'a Cx,
    c: &'a Connection,
    asked: &'a Asked,
    batch: String,
    currency: String,
    stages: Vec<Stage>,
    /// Companies by their exact name. A table of 5,000 lines cannot look through all of them for each.
    companies: HashMap<String, Vec<i64>>,
    /// The words of each choice in every language.
    choices: HashMap<(&'static str, String), &'static str>,
    split: bool,
    links: i64,
    added: HashSet<i64>,
    edited: HashSet<i64>,
    total: Done,
    wrong: Vec<Value>,
}

impl<'a> Import<'a> {
    pub fn new(cx: &'a Cx, c: &'a Connection, asked: &'a Asked, batch: String) -> Out<Self> {
        // The first call of the store sets up the stages.
        store::run(cx, c, "rev", &Value::Null)?;
        let mut companies: HashMap<String, Vec<i64>> = HashMap::new();
        let sql = "SELECT id, name FROM records WHERE kind = 'company' AND deleted_at IS NULL AND sample = 0 AND name IS NOT NULL";
        for (id, name) in db::all(c, sql, [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            companies.entry(name).or_default().push(id);
        }
        let mut choices = HashMap::new();
        for f in fields::KINDS.iter().flat_map(|k| fields::of(k)) {
            let Type::Choice(all) = f.ty else { continue };
            for value in all {
                let shown = LANGS.iter().map(|l| cx.env.texts.t(l, &format!("opt.{}.{value}", f.key), &[]));
                choices.extend(shown.chain([value.to_string()]).map(|w| ((f.key, plain::key(&w)), *value)));
            }
        }
        let has = |key: &str| asked.map.iter().position(|p| p.as_ref().is_some_and(|p| p.kind == "contact" && p.key == key));
        let given = |i: usize| GIVEN.split('|').any(|w| plain::key(w) == plain::key(asked.head.get(i).map_or("", String::as_str)));
        Ok(Import {
            cx, c, asked, batch, companies, choices,
            currency: store::currency(cx, c), stages: store::stages(c)?, links: links(c)?,
            split: has("last").is_none() && has("first").is_some_and(|i| !given(i)),
            added: HashSet::new(), edited: HashSet::new(), total: Done::default(), wrong: vec![],
        })
    }

    pub fn counts(self) -> Rpc {
        let linked = (links(self.c)? - self.links) / 2;
        Ok(json!({ "added": self.added.len(), "edited": self.edited.len(), "linked": linked, "skipped": self.total.skipped,
            "new_stage": self.total.new_stage, "missing": self.total.missing, "wrong": self.wrong }))
    }

    /// False when nothing of the line may stay.
    pub fn line(&mut self, n: usize, row: &[String]) -> Out<bool> {
        let mut done = Done::default();
        match self.bring(row, &mut done) {
            Ok(()) => {
                self.edited.extend(done.edited.iter().filter(|id| !self.added.contains(id) && !done.added.contains(id)));
                self.added.extend(done.added);
                for (name, id) in done.named {
                    self.companies.entry(name).or_default().push(id);
                }
                self.total.skipped += done.skipped;
                self.total.new_stage += done.new_stage;
                self.total.missing += done.missing;
                Ok(true)
            }
            Err(Halt::Wrong(w)) => {
                self.wrong.push(json!({ "line": n, "error": w.error, "value": w.value }));
                Ok(false)
            }
            Err(Halt::Fault(f)) => Err(f),
        }
    }

    fn bring(&self, row: &[String], done: &mut Done) -> Step<()> {
        if row.iter().all(|c| c.trim().is_empty()) {
            return Ok(());
        }
        let mut parts: HashMap<&'static str, Part> = HashMap::new();
        for (place, cell) in self.asked.map.iter().zip(row).filter_map(|(p, c)| Some((p.as_ref()?, csv::unsafe_mark(c.trim())))) {
            if !cell.is_empty() {
                self.put(parts.entry(place.kind).or_default(), place, cell, done)?;
            }
        }
        let what = self.asked.what.as_str();
        let company = parts.remove("company").map(|p| self.company(p, done)).transpose()?.flatten();
        let contact = parts.remove("contact").map(|p| self.contact(p, company, done)).transpose()?.flatten();
        match (what, parts.remove("deal")) {
            ("deal", Some(p)) => self.deal(p, company, contact, done),
            // Without a name there is no deal to hang the rest on.
            ("deal", None) => wrong("bad.empty", ""),
            _ => Ok(()),
        }
    }

    fn put(&self, part: &mut Part, place: &Place, cell: &str, done: &mut Done) -> Step<()> {
        if place.keep {
            part.keep.insert(place.key);
        }
        part.cells.insert(place.key, cell.to_string());
        if place.kind == "contact" && place.key == "first" && self.split {
            let (last, first) = split_name(cell);
            part.v.extend([("last".to_string(), json!(last)), ("first".to_string(), json!(first))].into_iter().filter(|(_, v)| !v.is_null()));
            if place.keep {
                part.keep.insert("last");
            }
            return Ok(());
        }
        let value = self.value(place, cell, done)?;
        part.v.insert(place.key.into(), value);
        Ok(())
    }

    /// A cell as the value is stored. What is only text is left to the store.
    fn value(&self, place: &Place, cell: &str, done: &mut Done) -> Step<Value> {
        let ty = fields::get(place.kind, place.key).map_or(Type::Text, |f| f.ty);
        let found = match ty {
            Type::Choice(_) => (self.choices.get(&(place.key, plain::key(cell))).map(|v| json!(v)), "bad.choice"),
            Type::Money => (money::read(cell, &self.currency).map(|n| json!(n)), "bad.amount"),
            Type::Int => (plain::whole(cell).map(|n| json!(n)), "bad.whole"),
            Type::Percent => (plain::percent(cell).map(|n| json!(n)), "bad.percent"),
            Type::Date => (when::full_date(cell, &self.cx.env.lang).map(|d| json!(iso(d))), "bad.date"),
            Type::Stage => {
                let stage = self.stages.iter().find(|s| plain::key(&s.name) == plain::key(cell));
                done.new_stage += usize::from(stage.is_none());
                return Ok(json!(stage.or(self.stages.first()).map(|s| s.id)));
            }
            _ => (Some(json!(cell)), ""),
        };
        found.0.map_or_else(|| wrong(found.1, cell), Ok)
    }

    fn run(&self, method: &str, mut args: Value, part: &Part) -> Step<Value> {
        args["batch"] = json!(self.batch);
        let out = store::run(self.cx, self.c, method, &args)?;
        if let Some(bad) = out["bad"].get(0) {
            let cell = bad["field"].as_str().and_then(|f| part.cells.get(f)).map_or("", String::as_str);
            return wrong(bad["error"].as_str().unwrap_or("bad.choice"), cell);
        }
        if out["dup"].is_object() {
            let error = if out["dup"]["trashed"] == true { "bad.in_trash" } else { "bad.taken" };
            return wrong(error, out["dup"]["name"].as_str().unwrap_or_default());
        }
        Ok(out)
    }

    /// The living record with this email or domain.
    fn by_address(&self, kind: &str, value: &Value) -> Out<Option<i64>> {
        let sql = "SELECT r.id FROM addresses a JOIN records r ON r.id = a.record WHERE a.value = ?1 AND r.kind = ?2 AND r.deleted_at IS NULL";
        Ok(db::one(self.c, sql, (value.as_str(), kind), |r| r.get(0))?)
    }

    fn company(&self, part: Part, done: &mut Done) -> Step<Option<i64>> {
        let name = part.v.get("name").and_then(Value::as_str).map(|n| n.split_whitespace().collect::<Vec<_>>().join(" "));
        let domain = part.v.get("domain").map(|d| store::validate(self.cx, self.c, "company", "domain", d).unwrap_or_else(|_| d.clone()));
        let mut found = domain.as_ref().map(|d| self.by_address("company", d)).transpose()?.flatten();
        if found.is_none() && domain.is_none() {
            found = name.as_ref().and_then(|n| self.companies.get(n)).filter(|ids| ids.len() == 1).map(|ids| ids[0]);
        }
        if found.is_none() && name.is_none() && self.asked.what != "company" {
            return Ok(None);
        }
        let id = self.save("company", found, part, &[], done)?;
        if let (None, Some(id), Some(name)) = (found, id, name) {
            done.named.push((name, id));
        }
        Ok(id)
    }

    fn contact(&self, part: Part, company: Option<i64>, done: &mut Done) -> Step<Option<i64>> {
        let email = part.v.get("email").and_then(Value::as_str).map(str::to_lowercase);
        let found = email.map(|e| self.by_address("contact", &json!(e))).transpose()?.flatten();
        // The name of a company that is there is a link, not a text.
        let named = part.v.get("company_text").and_then(Value::as_str).and_then(|n| self.companies.get(n)).filter(|ids| ids.len() == 1).map(|ids| ids[0]);
        let mut part = part;
        if named.is_some() {
            part.v.remove("company_text");
        }
        self.save("contact", found, part, &company.or(named).into_iter().collect::<Vec<_>>(), done)
    }

    /// Makes the record or changes the one found, as the mode allows, and links it.
    fn save(&self, kind: &str, found: Option<i64>, mut part: Part, ties: &[i64], done: &mut Done) -> Step<Option<i64>> {
        let Some(id) = found else {
            if self.asked.mode == "edit" && self.asked.what != "deal" {
                done.skipped += 1;
                return Ok(None);
            }
            let out = self.run("rec.add", json!({ "kind": kind, "v": part.v, "links": ties }), &part)?;
            done.added.extend(out["id"].as_i64());
            return Ok(out["id"].as_i64());
        };
        // A later line of the same file corrects an earlier one.
        let may = self.added.contains(&id) || (self.asked.mode != "new" && self.asked.what != "deal");
        if !may {
            done.skipped += usize::from(self.asked.what != "deal");
        } else {
            let now = store::rec(self.cx, self.c, id)?.map(|r| r["v"].clone()).unwrap_or_default();
            part.v.retain(|k, v| now[k.as_str()] != *v && (now[k.as_str()].is_null() || !part.keep.contains(k.as_str())));
            if part.v.is_empty() {
                done.skipped += usize::from(ties.is_empty() || self.linked(id, ties[0])?);
            } else {
                self.run("rec.edit", json!({ "id": id, "set": part.v }), &part)?;
                done.edited.push(id);
            }
        }
        if (may || self.asked.what == "deal") && !ties.is_empty() && !self.linked(id, ties[0])? {
            self.run("link", json!({ "a": id, "b": ties, "on": true }), &part)?;
        }
        Ok(Some(id))
    }

    fn linked(&self, a: i64, b: i64) -> Out<bool> {
        Ok(db::count(self.c, "SELECT count(*) FROM links WHERE record = ?1 AND other = ?2", (a, b))? > 0)
    }

    fn deal(&self, mut part: Part, company: Option<i64>, contact: Option<i64>, done: &mut Done) -> Step<()> {
        // A closing day the file does not give stays open instead of becoming the usual one.
        part.v.entry("close").or_insert(Value::Null);
        let ties: Vec<i64> = company.into_iter().chain(contact).collect();
        let args = json!({ "kind": "deal", "v": part.v, "links": ties, "before": null });
        let mut out = self.run("rec.add", args.clone(), &part)?;
        if out["missing"].is_array() {
            done.missing += 1;
            let mut args = args;
            args["incomplete"] = json!(true);
            out = self.run("rec.add", args, &part)?;
        }
        done.added.extend(out["id"].as_i64());
        Ok(())
    }
}

fn links(c: &Connection) -> Out<i64> {
    Ok(db::count(c, "SELECT count(*) FROM links", [])?)
}
