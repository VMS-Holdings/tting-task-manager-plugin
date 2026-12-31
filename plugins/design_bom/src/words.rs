//! What changed, as facts, and the fixed sentences that tell it. The model gets the same facts, so its text can be checked against them.
use crate::app::Cx;
use crate::history;
use crate::model::{self, lot_name};
use plugin_kit::db;
use plugin_kit::rpc::{Out, user};
use plugin_kit::rusqlite::OptionalExtension;
use plugin_kit::serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};

/// Changes told of one item, and items told in one text. More would be a table and not a message.
const DIFFS: usize = 30;
const LINES: usize = 60;

#[derive(Default, Clone, PartialEq, Debug)]
pub struct Effect {
    pub start: Option<String>,
    pub end: Option<String>,
    pub lot: Option<i64>,
}

#[derive(Default, Debug)]
pub struct Diff {
    pub what: String,
    pub old: Option<String>,
    pub new: Option<String>,
}

#[derive(Default, Debug)]
pub struct Line {
    pub number: String,
    pub name: String,
    pub from: String,
    pub to: String,
    pub status: String,
    pub effect: Effect,
    pub diffs: Vec<Diff>,
}

#[derive(Default, Debug)]
pub struct Facts {
    pub person: String,
    pub change: String,
    pub due: Option<String>,
    pub lines: Vec<Line>,
}

fn plain(v: &Value) -> Option<String> {
    let text = match v {
        Value::Null => return None,
        Value::String(s) => s.trim().to_string(),
        Value::Array(all) => all.iter().filter_map(plain).collect::<Vec<_>>().join(", "),
        Value::Object(all) => all.values().filter_map(plain).collect::<Vec<_>>().join(" "),
        v => v.to_string(),
    };
    (!text.is_empty()).then_some(text)
}

/// A value a person can read: `prod` is a word of the code.
fn shown(cx: &Cx, lang: &str, field: &str, v: &Value) -> Option<String> {
    let text = plain(v)?;
    let key = match field {
        "status" => format!("status.{text}"),
        "unit" => format!("unit.{text}"),
        "category" => format!("category.{text}"),
        "lot" => return Some(text.parse().map_or(text, lot_name)),
        _ => return Some(text),
    };
    let word = cx.env.texts.t(lang, &key, &[]);
    Some(if word == key { text } else { word })
}

fn label(cx: &Cx, lang: &str, field: &str) -> String {
    if let Some((_, rest)) = field.split_once(':') {
        return rest.trim().to_string();
    }
    let key = format!("field.{field}");
    let word = cx.env.texts.t(lang, &key, &[]);
    if word == key { field.to_string() } else { word }
}

/// The version is told in the line of the item, the effect in a sentence of its own, and a photo has no words.
fn told_apart(field: &str) -> bool {
    ["rev", "start", "end", "lot", "photo"].contains(&field)
}

fn of_diffs(cx: &Cx, lang: &str, all: &[Value]) -> Vec<Diff> {
    all.iter()
        .filter_map(|d| Some((d["field"].as_str()?, d)))
        .filter(|(f, _)| !told_apart(f))
        .map(|(f, d)| Diff { what: label(cx, lang, f), old: shown(cx, lang, f, &d["old"]), new: shown(cx, lang, f, &d["new"]) })
        .collect()
}

/// The rows of `compare` that differ between its first and its last column.
fn of_compare(cx: &Cx, lang: &str, answer: &Value) -> Vec<Diff> {
    let mut out = vec![];
    for part in ["fields", "docs", "bom"] {
        for row in answer[part].as_array().into_iter().flatten().filter(|r| r["state"] != "same") {
            let values: Vec<&Value> = row["values"].as_array().into_iter().flatten().collect();
            let (Some(first), Some(last)) = (values.first(), values.last()) else { continue };
            if first == last {
                continue;
            }
            let field = row["label"].as_str().unwrap_or_default();
            let what = if part == "fields" { label(cx, lang, field) } else { field.to_string() };
            if part == "fields" && told_apart(field) {
                continue;
            }
            let side = |mine: &Value, other: &Value| -> Option<String> {
                let mine = mine.as_array()?;
                let same = |p: &&Value| other.as_array().is_some_and(|o| o.contains(p));
                let piece = |p: &Value| {
                    let f = p["field"].as_str().unwrap_or_default();
                    let text = shown(cx, lang, if part == "fields" { field } else { f }, &p["text"])?;
                    Some(if part == "fields" || f.is_empty() { text } else { format!("{} {text}", label(cx, lang, f)) })
                };
                Some(mine.iter().filter(|p| !same(p)).filter_map(piece).collect::<Vec<_>>().join(", ")).filter(|t| !t.is_empty())
            };
            out.push(Diff { what, old: side(first, last), new: side(last, first) });
        }
    }
    out
}

fn effect(cx: &Cx, rel: i64) -> Out<Effect> {
    let read = db::one(cx.c, "SELECT starts, ends, lot FROM releases WHERE id = ?1", [rel], |r| Ok(Effect { start: r.get(0)?, end: r.get(1)?, lot: r.get(2)? }))?;
    Ok(read.unwrap_or_default())
}

/// What the supplier had before this delivery, else the release before.
fn had(cx: &Cx, supplier: i64, item: i64, rel: i64) -> Out<Option<i64>> {
    let sent = "SELECT max(l.rel) FROM delivery_lines l JOIN deliveries d ON d.id = l.delivery WHERE d.supplier = ?1 AND l.item = ?2 AND l.rel < ?3 AND EXISTS (SELECT 1 FROM sends s WHERE s.delivery = d.id)";
    let last: Option<i64> = cx.c.query_row(sent, (supplier, item, rel), |r| r.get(0))?;
    Ok(match last {
        Some(id) => Some(id),
        None => cx.c.query_row("SELECT max(id) FROM releases WHERE item = ?1 AND id < ?2", (item, rel), |r| r.get(0))?,
    })
}

fn rev_of(cx: &Cx, rel: Option<i64>) -> Out<String> {
    let Some(rel) = rel else { return Ok(String::new()) };
    Ok(cx.c.query_row("SELECT rev FROM releases WHERE id = ?1", [rel], |r| r.get(0)).optional()?.unwrap_or_default())
}

pub fn of_delivery(cx: &Cx, id: i64, lang: &str) -> Out<Facts> {
    let head = "SELECT d.supplier, s.person, d.reply_due, coalesce(c.number, '') FROM deliveries d JOIN suppliers s ON s.id = d.supplier LEFT JOIN changes c ON c.id = d.change WHERE d.id = ?1";
    let row = db::one(cx.c, head, [id], |r| Ok((r.get::<_, i64>(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    let (supplier, person, due, change) = row.ok_or_else(|| user("error.gone"))?;
    let lines = "SELECT l.item, l.rel, i.number, i.name, r.rev, r.status FROM delivery_lines l JOIN items i ON i.id = l.item JOIN releases r ON r.id = l.rel WHERE l.delivery = ?1 ORDER BY l.id LIMIT ?2";
    let rows = db::all(cx.c, lines, (id, LINES as i64), |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, Line { number: r.get(2)?, name: r.get(3)?, to: r.get(4)?, status: r.get(5)?, ..Line::default() }))
    })?;
    let mut out = Facts { person, change, due, lines: vec![] };
    for (item, rel, line) in rows {
        let before = had(cx, supplier, item, rel)?;
        let diffs = before.map_or(Ok(vec![]), |b| between(cx, lang, item, b, Some(rel)))?;
        out.lines.push(Line { from: rev_of(cx, before)?, effect: effect(cx, rel)?, diffs, ..line });
    }
    Ok(out)
}

/// From one release to another, or to the item as it is now.
fn between(cx: &Cx, lang: &str, item: i64, from: i64, to: Option<i64>) -> Out<Vec<Diff>> {
    let written = |rel: i64| db::one(cx.c, "SELECT id FROM history WHERE item = ?1 AND rel = ?2 AND kind = 'release' ORDER BY id LIMIT 1", (item, rel), |r| r.get::<_, i64>(0));
    let old = written(from)?;
    let new = to.map(written).transpose()?.flatten();
    match (old, new, to) {
        (Some(old), new, to) if new.is_some() || to.is_none() => {
            Ok(of_compare(cx, lang, &history::compare(cx, &json!({ "refs": [{ "item": item, "hist": old }, { "item": item, "hist": new }] }))?))
        }
        (_, _, Some(to)) => Ok(of_diffs(cx, lang, &history::diff_of(cx, item, Some(from), to)?)),
        _ => Ok(vec![]),
    }
}

pub fn of_change(cx: &Cx, id: i64, lang: &str) -> Out<Facts> {
    let head = "SELECT number, by_date, starts, ends, by_lot, lot FROM changes WHERE id = ?1";
    let row = db::one(cx.c, head, [id], |r| {
        let (by_date, by_lot): (bool, bool) = (r.get(1)?, r.get(4)?);
        let start = r.get::<_, Option<String>>(2)?.filter(|_| by_date);
        Ok((r.get(0)?, by_lot, Effect { start, end: r.get::<_, Option<String>>(3)?.filter(|_| by_date), lot: r.get::<_, Option<i64>>(5)?.filter(|_| by_lot) }))
    })?;
    let (change, by_lot, mut planned): (String, bool, Effect) = row.ok_or_else(|| user("error.gone"))?;
    // By lot without a number: from the next one made.
    if by_lot && planned.lot.is_none() {
        planned.lot = Some(model::next_lot(cx)?);
    }
    let lines = "SELECT l.item, i.number, i.name, l.next_rev, l.next_status, (SELECT max(id) FROM releases r WHERE r.item = l.item AND r.change = l.change) FROM change_lines l JOIN items i ON i.id = l.item WHERE l.change = ?1 ORDER BY l.pos, l.item LIMIT ?2";
    let rows = db::all(cx.c, lines, (id, LINES as i64), |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(5)?, Line { number: r.get(1)?, name: r.get(2)?, to: r.get(3)?, status: r.get(4)?, ..Line::default() }))
    })?;
    let mut out = Facts { change, ..Facts::default() };
    for (item, rel, line) in rows {
        let before: Option<i64> = cx.c.query_row("SELECT max(id) FROM releases WHERE item = ?1 AND id < ?2", (item, rel.unwrap_or(i64::MAX)), |r| r.get(0))?;
        let diffs = before.map_or(Ok(vec![]), |b| between(cx, lang, item, b, rel))?;
        let effect = rel.map_or_else(|| Ok(planned.clone()), |r| effect(cx, r))?;
        out.lines.push(Line { from: rev_of(cx, before)?, effect, diffs, ..line });
    }
    Ok(out)
}

/// Of what the compare screen shows, from its first column to its last.
pub fn of_refs(cx: &Cx, refs: &Value, lang: &str) -> Out<Facts> {
    let answer = history::compare(cx, &json!({ "refs": refs }))?;
    let cols = answer["cols"].as_array().cloned().unwrap_or_default();
    let (Some(first), Some(last)) = (cols.first(), cols.last()) else { return Err(user("error.gone")) };
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let line = Line { number: text(&last["item"]["number"]), name: text(&last["item"]["name"]), from: text(&first["rev"]), to: text(&last["rev"]), diffs: of_compare(cx, lang, &answer), ..Line::default() };
    Ok(Facts { lines: vec![line], ..Facts::default() })
}

/// Runs of letters and digits with a digit in them, such as `100-00002`, `0.45` and `M6`.
fn marks(text: &str) -> HashSet<String> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || ".-_".contains(c))).map(|w| w.trim_matches(['.', '-', '_'])).filter(|w| w.contains(|c: char| c.is_ascii_digit())).map(str::to_lowercase).collect()
}

impl Diff {
    /// Whether a text about the item tells this change: its numbers are there. A change without any is taken as told.
    fn told_in(&self, prose: &str) -> bool {
        let there = marks(prose);
        let (old, new) = (marks(self.old.as_deref().unwrap_or_default()), marks(self.new.as_deref().unwrap_or_default()));
        let news: HashSet<&String> = if new.is_empty() { old.iter().collect() } else { new.difference(&old).collect() };
        let what = marks(&self.what);
        (what.is_empty() || what.iter().any(|w| there.contains(w))) && (news.is_empty() || news.iter().any(|w| there.contains(*w)))
    }
}

impl Facts {
    /// What the model writes from: no versions, days or lots, which the fixed lines tell.
    pub fn changes(&self) -> Value {
        let line = |l: &Line| {
            let diffs: Vec<Value> = l.diffs.iter().take(DIFFS).map(|d| json!({ "what": d.what, "before": d.old, "after": d.new })).collect();
            json!({ "number": l.number, "name": l.name, "changes": diffs })
        };
        self.lines.iter().filter(|l| !l.diffs.is_empty()).map(line).collect()
    }

    /// Everything there is to tell, and the only place the numbers of a text may come from.
    pub fn json(&self) -> Value {
        let effect = |e: &Effect| json!({ "new_version_from": e.start, "old_version_until": e.end, "from_lot": e.lot.map(lot_name) });
        let line = |l: &Line| {
            let diffs: Vec<Value> = l.diffs.iter().take(DIFFS).map(|d| json!({ "what": d.what, "before": d.old, "after": d.new })).collect();
            let mut fact = json!({ "number": l.number, "name": l.name, "old_version": l.from, "new_version": l.to, "effective": effect(&l.effect), "changes": diffs });
            for k in ["old_version", "effective"] {
                if fact[k].as_str() == Some("") || fact[k].as_object().is_some_and(|e| e.values().all(Value::is_null)) {
                    fact[k].take();
                }
            }
            if l.status == "old" {
                fact["scrapped"] = json!(true);
            }
            fact
        };
        json!({ "contact": self.person, "change_order": self.change, "reply_by": self.due, "items": self.lines.iter().map(line).collect::<Vec<_>>() })
    }

    pub fn revs(&self) -> BTreeSet<String> {
        self.lines.iter().flat_map(|l| [&l.from, &l.to]).filter(|r| !r.is_empty()).cloned().collect()
    }

    fn effect_lines(&self, say: &impl Fn(&str, &[(&str, &str)]) -> String, e: &Effect) -> Vec<String> {
        let mut out = vec![];
        if let Some(start) = &e.start {
            out.push(say("from_day", &[("day", start)]));
        }
        if let Some(end) = &e.end {
            out.push(say("until_day", &[("day", end)]));
        }
        if let Some(n) = e.lot {
            out.push(say("from_lot", &[("lot", &lot_name(n))]));
        }
        out
    }

    /// The facts in fixed sentences. `letter`: to a supplier, with an opening and what to answer. `prose` tells what changed in other
    /// words: only the changes it leaves out are listed then.
    pub fn told(&self, cx: &Cx, lang: &str, letter: bool, prose: Option<&str>) -> String {
        let say = |key: &str, vars: &[(&str, &str)]| {
            let vars: Vec<(&str, String)> = vars.iter().map(|(k, v)| (*k, v.to_string())).collect();
            cx.env.texts.t(lang, &format!("words.{key}"), &vars)
        };
        let mut parts: Vec<String> = vec![];
        if letter {
            parts.push(if self.person.is_empty() { say("opening", &[]) } else { say("opening_name", &[("name", &self.person)]) });
            parts.push(if self.change.is_empty() { say("intro", &[]) } else { say("intro_change", &[("number", &self.change)]) });
        }
        let shared = self.lines.first().map(|l| l.effect.clone()).filter(|e| self.lines.iter().all(|l| l.effect == *e || l.status == "old"));
        for l in &self.lines {
            let vars = [("number", l.number.as_str()), ("name", l.name.as_str()), ("from", l.from.as_str()), ("to", l.to.as_str())];
            let key = match (l.status == "old", l.from.is_empty(), l.to.is_empty(), l.from == l.to) {
                (true, ..) => "item_scrapped",
                (_, true, true, _) => "item_bare",
                (_, true, ..) => "item_first",
                (_, _, true, _) | (_, _, _, true) => "item_same",
                _ => "item",
            };
            let mut lines = vec![say(key, &vars)];
            let here = prose.filter(|p| self.lines.len() == 1 || p.contains(&l.number) || p.contains(&l.name));
            let left: Vec<&Diff> = l.diffs.iter().filter(|d| here.is_none_or(|p| !d.told_in(p))).collect();
            for d in left.iter().take(DIFFS) {
                lines.push(match (&d.old, &d.new) {
                    (Some(old), Some(new)) => say("changed", &[("what", &d.what), ("old", old), ("new", new)]),
                    (None, Some(new)) => say("added", &[("what", &d.what), ("new", new)]),
                    (Some(old), None) => say("removed", &[("what", &d.what), ("old", old)]),
                    (None, None) => say("differs", &[("what", &d.what)]),
                });
            }
            if left.len() > DIFFS {
                lines.push(say("more", &[("n", &(left.len() - DIFFS).to_string())]));
            }
            if shared.is_none() && l.status != "old" {
                lines.extend(self.effect_lines(&say, &l.effect));
            }
            parts.push(lines.join("\n"));
        }
        if let Some(prose) = prose {
            let first = parts.len() - self.lines.len();
            let items = parts.split_off(first);
            parts.push(items.join("\n"));
            parts.push(prose.to_string());
        }
        if let Some(e) = shared {
            let mut lines = self.effect_lines(&say, &e);
            if lines.is_empty() && letter && self.lines.iter().any(|l| l.status != "old") {
                lines.push(say("from_now", &[]));
            }
            parts.push(lines.join("\n"));
        }
        if letter {
            parts.push(self.due.as_ref().map_or_else(|| say("ask", &[]), |due| say("ask_by", &[("day", due)])));
        }
        parts.retain(|p| !p.is_empty());
        parts.join("\n\n")
    }
}

/// The message to a supplier in fixed sentences of `lang`.
pub fn fill(cx: &Cx, delivery: i64, lang: &str) -> Out<String> {
    Ok(of_delivery(cx, delivery, lang)?.told(cx, lang, true, None))
}
