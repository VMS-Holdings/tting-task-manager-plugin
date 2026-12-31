//! What a person reads before an act that cannot be taken back.
use super::acts::{Settled, proposed, settling};
use super::{ids, num, tell};
use crate::app::{Cx, route};
use crate::contracts;
use crate::db::{count, one};
use crate::rpc::{Out, s};
use crate::{alerts, rules};
use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Things named on a card.
const NAMED: usize = 5;

/// What each tool deletes: its name, the argument with the ids, its name and what tells that it changed, and the contracts it touches.
const DELETED: [(&str, &str, &str, &str, &str); 10] = [
    ("edit", "contract", "contract_ids", "SELECT name, changed || ':' || (SELECT count(*) FROM files f WHERE f.contract = c.id) FROM contracts c WHERE id = ?1", ""),
    ("edit_file", "file", "file_ids", "SELECT f.title || ' (' || c.name || ')', '' FROM files f JOIN contracts c ON c.id = f.contract WHERE f.id = ?1", ""),
    ("edit_folder", "folder", "folder_ids", "SELECT name, basic FROM folders WHERE id = ?1", "SELECT count(*) FROM contracts WHERE folder = ?1"),
    ("edit_type", "type", "type_ids", "SELECT name, key FROM types WHERE id = ?1", "SELECT count(*) FROM contracts WHERE type = ?1"),
    ("edit_field", "field", "keys", "SELECT name, '' FROM fields WHERE id = ?1", "SELECT count(*) FROM vals WHERE key = 'f' || ?1"),
    ("edit_alert", "alert", "ids", "SELECT kind, plan FROM alerts WHERE id = ?1", ""),
    ("edit_rule", "rule", "ids", "SELECT name, plan FROM rules WHERE id = ?1", ""),
    ("edit_review", "review", "ids", "SELECT name, changed FROM reviews WHERE id = ?1", ""),
    ("edit_draft", "draft", "ids", "SELECT title, changed FROM drafts WHERE id = ?1", ""),
    ("edit_chat", "chat", "ids", "SELECT title, (SELECT count(*) FROM turns t WHERE t.chat = c.id) FROM chats c WHERE id = ?1", ""),
];

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

pub struct Card {
    pub title: String,
    pub rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    pub stamp: String,
}

/// What a person reads before the act, in their language.
pub fn card(x: &Cx, lang: &str, tool: &str, act: &str, a: &Value) -> Out<Card> {
    let say = |key: &str, vars: &[(&str, String)]| x.env.texts.t(lang, &format!("card.{key}"), vars);
    let label = |key: &str| say(key, &[]);
    let few = |lines: Vec<String>| {
        let more = lines.len().saturating_sub(NAMED);
        let mut some: Vec<String> = lines.into_iter().take(NAMED).collect();
        some.extend((more > 0).then(|| say("more", &[("n", more.to_string())])));
        some.join("\n")
    };
    let or_none = |v: String| if v.is_empty() { label("no_value") } else { v };
    let mut card = match (tool, act) {
        ("edit_renewal", _) => {
            let items = settling(x, a)?;
            let line = |i: &Settled| {
                let title = s(&i.item, "title");
                let what = match i.way.as_str() {
                    "renew" => format!("{} → {}", or_none(i.ends.clone()), i.new_end),
                    "end" => say("end", &[("date", or_none(i.ends.clone()))]),
                    _ => label("other"),
                };
                (i.name.clone(), if title.is_empty() { what } else { format!("{what}\n{title}") })
            };
            let mut rows: Vec<(String, String)> = items.iter().map(line).collect();
            if items.iter().any(|i| i.way == "end") {
                rows.push((label("notice"), label("nobody_told")));
            }
            Card { title: label("settle"), rows, stamp: stamp(&items.iter().map(|i| i.item.to_string()).collect::<Vec<_>>()) }
        }
        ("sample", _) => {
            let n = num(&route(x, "state", &json!({}))?, "sample");
            if n == 0 {
                return Err(tell("There is no sample to remove."));
            }
            Card { title: label("remove.sample"), rows: vec![(label("count"), n.to_string())], stamp: stamp(&n) }
        }
        (_, "delete") => {
            let Some(&(_, what, given, sql, touched)) = DELETED.iter().find(|d| d.0 == tool) else { return Err(tell("There is nothing to delete here.")) };
            // A field goes by its key: `f3` is the third row.
            let key = |k: &Value| k.as_str().and_then(|k| k.strip_prefix('f')?.parse().ok()).ok_or_else(|| tell(format!("{k} is no added field. Nothing was deleted.")));
            let of = if what == "field" { a[given].as_array().into_iter().flatten().map(key).collect::<Out<std::collections::BTreeSet<i64>>>()?.into_iter().collect() } else { ids(a, given) };
            let (mut names, mut seen, mut inside) = (vec![], vec![], 0);
            for id in of {
                let row: Option<(String, String)> = one(x.c, sql, [id], |r| Ok((r.get(0)?, r.get::<_, rusqlite::types::Value>(1).map(|v| format!("{v:?}"))?)))?;
                let (mut name, mark) = row.ok_or_else(|| tell(format!("No {what} {id}. Nothing was deleted.")))?;
                if what == "alert" {
                    name = alerts::list(x)?.iter().find(|r| r.id == id).map(|r| alerts::label(x, lang, r)).transpose()?.unwrap_or_default();
                }
                if !touched.is_empty() {
                    inside += count(x.c, touched, [id])?;
                }
                seen.push((id, name.clone(), mark));
                names.push(name);
            }
            let mut rows = vec![(label("count"), names.len().to_string()), (label("which"), few(names))];
            if !touched.is_empty() {
                rows.push((label(if what == "field" { "used" } else { "inside" }), inside.to_string()));
            }
            Card { title: label(&format!("remove.{what}")), rows, stamp: stamp(&(seen, inside)) }
        }
        ("edit_field", _) => {
            let key = s(a, "key");
            let field = crate::fields::all(x)?.into_iter().find(|f| f.key == key && !f.basic).ok_or_else(|| tell("No added field with this `key`."))?;
            let mut empty = 0;
            for c in contracts::all(x)?.iter().filter(|c| !c.vals.contains_key(&key)) {
                empty += usize::from(crate::fields::of(x, c)?.iter().any(|f| f.key == key));
            }
            Card { title: label("fill_field"), rows: vec![(label("field"), field.name.clone()), (label("empty"), empty.to_string()), (label("kept"), label("kept_text"))], stamp: stamp(&(key, field.name, empty)) }
        }
        ("edit", _) => {
            let found = proposed(x, act, a)?;
            let sorts = act == "apply_sort";
            let (mut lines, mut seen) = (vec![], vec![]);
            for r in &found {
                let c = contracts::get(x, num(r, "contract")).map_err(|_| tell("A contract of this job was deleted. Start it again."))?;
                let key = s(r, "key");
                let now = c.vals.get(&key).map(|v| v.value.clone()).unwrap_or_default();
                lines.push(if sorts { format!("{}: {} → {}", c.name, s(r, "now_name"), s(r, "to_name")) } else { format!("{}, {}: {} → {}", c.name, s(r, "field"), or_none(now.clone()), or_none(s(r, "value"))) });
                seen.push((c.id, c.folder, c.type_, now, r.to_string()));
            }
            let rows = vec![(label("count"), found.len().to_string()), (label("which"), few(lines))];
            Card { title: label(act), rows, stamp: stamp(&seen) }
        }
        ("edit_rule", _) => {
            let rule = rules::get(x, num(a, "id"))?;
            Card { title: label("rule_auto"), rows: vec![(label("rule"), rule.name.clone()), (label("what"), label("rule_auto_text"))], stamp: stamp(&rule.json().to_string()) }
        }
        ("edit_issue", _) => {
            let row: Option<(String, String, String, String)> = one(x.c, "SELECT title, state, new, comment FROM issues WHERE id = ?1", [num(a, "issue_id")], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
            let row = row.ok_or_else(|| tell("No issue with this `issue_id`."))?;
            if row.1 == "open" {
                return Err(tell("This issue is not decided yet."));
            }
            Card { title: label("reopen"), rows: vec![(label("issue"), row.0.clone()), (label("what"), label("reopen_text"))], stamp: stamp(&row) }
        }
        ("edit_review", _) => {
            let id = num(a, "id");
            let row: Option<(String, i64)> = one(x.c, "SELECT name, changed FROM reviews WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            let row = row.ok_or_else(|| tell(format!("No review {id}.")))?;
            let n = count(x.c, "SELECT count(*) FROM issues WHERE review = ?1", [id])?;
            Card { title: label("restart"), rows: vec![(label("review"), row.0.clone()), (label("issues_lost"), n.to_string())], stamp: stamp(&(row, n)) }
        }
        _ => {
            let id = num(a, "id");
            let row: Option<(String, i64)> = one(x.c, "SELECT title, rev FROM drafts WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            let row = row.ok_or_else(|| tell(format!("No draft {id}.")))?;
            Card { title: label("reset"), rows: vec![(label("draft"), row.0.clone()), (label("what"), label("reset_text"))], stamp: stamp(&row) }
        }
    };
    if (tool, act) != ("edit_rule", "auto_on") {
        card.rows.push((label("undo"), label("no_undo")));
    }
    Ok(card)
}
