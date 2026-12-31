//! Decks, drafts and versions in the storage. What changes them on purpose goes through `edits`.
use crate::model::*;
use crate::rules;
use plugin_kit::rpc::{Fault, Out, user};
use plugin_kit::rusqlite::{Connection, OptionalExtension, Row, params};
use plugin_kit::serde_json::{self, Value, json};
use plugin_kit::{App, db, now_ms};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub const VERSIONS_MAX: i64 = 50;

/// One change in one transaction, with an answer of any type.
pub fn write<T>(app: &App, work: impl FnOnce(&Connection) -> Out<T>) -> Out<T> {
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let out = work(&tx)?;
    tx.commit()?;
    Ok(out)
}

/// What was stored by this plugin and cannot be read back is a fault of the storage, never an empty value.
pub fn read<T: DeserializeOwned>(text: &str) -> Out<T> {
    serde_json::from_str(text).map_err(|e| {
        eprintln!("storage: {e}");
        user("error.storage")
    })
}

pub fn text(v: &impl Serialize) -> String {
    json!(v).to_string()
}

/// The column `data` of a deck. The column `title` holds what the deck is called, for the list.
#[derive(Serialize, Deserialize)]
pub struct DeckData {
    #[serde(flatten)]
    pub look: Look,
    pub title: String,
    /// Slides still to be made.
    #[serde(default)]
    pub waiting: usize,
}

pub fn waiting(d: &Deck) -> usize {
    d.slides.iter().filter(|s| s.state == "wait").count()
}

pub fn deck_data(d: &Deck) -> String {
    text(&DeckData { look: d.look.clone(), title: d.title.clone(), waiting: waiting(d) })
}

pub fn slide_of(id: i64, rev: i64, data: &str) -> Out<Slide> {
    Ok(Slide { id, rev, ..read::<Slide>(data)? })
}

fn slides_where(c: &Connection, cond: &str, id: i64) -> Out<Vec<Slide>> {
    let rows = db::all(c, &format!("SELECT id, rev, data FROM slides WHERE {cond} ORDER BY pos, id"), [id], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?;
    rows.into_iter().map(|(id, rev, data)| slide_of(id, rev, &data)).collect()
}

/// With its slides, or only with the first `most` of them.
fn load(c: &Connection, id: i64, first: bool) -> Out<Option<Deck>> {
    type Cols = (String, bool, bool, Option<i64>, i64, i64, i64, Option<i64>);
    let row: Option<Cols> = db::one(c, "SELECT data, starred, sample, draft_id, rev, created, edited, trashed FROM decks WHERE id = ?1", [id], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?))
    })?;
    let Some((data, starred, sample, draft, rev, created, edited, trashed)) = row else { return Ok(None) };
    let data: DeckData = read(&data)?;
    let slides = if first { slides_where(c, "id = (SELECT id FROM slides WHERE deck_id = ?1 ORDER BY pos, id LIMIT 1)", id)? } else { slides_where(c, "deck_id = ?1", id)? };
    Ok(Some(Deck { id, rev, title: data.title, look: data.look, starred, sample, draft: draft.unwrap_or(0), created, edited, trashed, slides }))
}

pub fn find_deck(c: &Connection, id: i64) -> Out<Option<Deck>> {
    load(c, id, false)
}

pub fn deck(c: &Connection, id: i64) -> Out<Deck> {
    load(c, id, false)?.ok_or_else(|| user("error.deck_gone"))
}

/// The deck with its first slide only.
pub fn cover(c: &Connection, id: i64) -> Out<Option<Deck>> {
    load(c, id, true)
}

pub fn insert_slide(c: &Connection, deck: i64, pos: usize, s: &Slide, rev: i64) -> Out<i64> {
    if s.id != 0 {
        c.execute("INSERT INTO slides (id, deck_id, pos, data, rev) VALUES (?1, ?2, ?3, ?4, ?5)", params![s.id, deck, pos as i64, text(s), rev])?;
        return Ok(s.id);
    }
    c.execute("INSERT INTO slides (deck_id, pos, data, rev) VALUES (?1, ?2, ?3, ?4)", params![deck, pos as i64, text(s), rev])?;
    Ok(c.last_insert_rowid())
}

/// A new deck with new slides, whatever ids it carries.
pub fn add_deck(c: &Connection, d: &Deck) -> Out<i64> {
    let now = now_ms();
    let draft = (d.draft != 0).then_some(d.draft);
    c.execute(
        "INSERT INTO decks (title, data, starred, sample, draft_id, slides, created, edited) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![rules::name_of(d), deck_data(d), d.starred, d.sample, draft, d.slides.len() as i64, now],
    )?;
    let id = c.last_insert_rowid();
    for (pos, s) in d.slides.iter().enumerate() {
        insert_slide(c, id, pos, &Slide { id: 0, ..s.clone() }, 1)?;
    }
    db::bump(c)?;
    Ok(id)
}

pub fn purge(c: &Connection, ids: &[i64]) -> Out<()> {
    for id in ids {
        for table in ["suggestions", "versions", "slides"] {
            c.execute(&format!("DELETE FROM {table} WHERE deck_id = ?1"), [id])?;
        }
        c.execute("DELETE FROM changes WHERE owner = ?1", [format!("deck:{id}")])?;
        c.execute("DELETE FROM decks WHERE id = ?1", [id])?;
        c.execute("UPDATE drafts SET deck_id = NULL, step = CASE step WHEN 'input' THEN 'input' ELSE 'outline' END WHERE deck_id = ?1", [id])?;
    }
    db::bump(c)?;
    Ok(())
}


#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub id: i64,
    pub text: String,
    pub layout: String,
    pub rev: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub id: i64,
    pub rev: i64,
    pub draft: Draft,
    /// input, outline, making or done.
    pub step: String,
    pub deck: i64,
    pub sample: bool,
    pub edited: i64,
    pub removed: bool,
    pub items: Vec<Item>,
}

pub fn find_draft(c: &Connection, id: i64) -> Out<Option<Plan>> {
    let get = |r: &Row<'_>| {
        let data: String = r.get(0)?;
        Ok((data, Plan { id, step: r.get(1)?, deck: r.get::<_, Option<i64>>(2)?.unwrap_or(0), rev: r.get(3)?, sample: r.get(4)?, edited: r.get(5)?, removed: r.get(6)?, ..Plan::default() }))
    };
    let Some((data, plan)) = db::one(c, "SELECT data, step, deck_id, rev, sample, edited, removed IS NOT NULL FROM drafts WHERE id = ?1", [id], get)? else { return Ok(None) };
    let items = db::all(c, "SELECT id, text, layout, rev FROM outline_items WHERE draft_id = ?1 ORDER BY pos, id", [id], |r| Ok(Item { id: r.get(0)?, text: r.get(1)?, layout: r.get(2)?, rev: r.get(3)? }))?;
    Ok(Some(Plan { draft: read(&data)?, items, ..plan }))
}

pub fn draft(c: &Connection, id: i64) -> Out<Plan> {
    find_draft(c, id)?.filter(|p| !p.removed).ok_or_else(|| user("error.draft_gone"))
}

pub fn insert_item(c: &Connection, draft: i64, pos: usize, i: &Item, rev: i64) -> Out<i64> {
    let id = (i.id != 0).then_some(i.id);
    c.execute("INSERT INTO outline_items (id, draft_id, pos, text, layout, rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![id, draft, pos as i64, i.text, i.layout, rev])?;
    Ok(c.last_insert_rowid())
}

pub fn add_draft(c: &Connection, p: &Plan) -> Out<i64> {
    let now = now_ms();
    let deck = (p.deck != 0).then_some(p.deck);
    c.execute("INSERT INTO drafts (data, step, deck_id, sample, created, edited) VALUES (?1, ?2, ?3, ?4, ?5, ?5)", params![text(&p.draft), p.step, deck, p.sample, now])?;
    let id = c.last_insert_rowid();
    for (pos, i) in p.items.iter().enumerate() {
        insert_item(c, id, pos, &Item { id: 0, ..i.clone() }, 1)?;
    }
    db::bump(c)?;
    Ok(id)
}

pub fn set_step(c: &Connection, id: i64, step: &str, deck: i64) -> Out<()> {
    c.execute("UPDATE drafts SET step = ?2, deck_id = ?3, edited = ?4 WHERE id = ?1", params![id, step, (deck != 0).then_some(deck), now_ms()])?;
    db::bump(c)?;
    Ok(())
}

pub fn draft_name(p: &Draft, first: &str) -> String {
    let of = |t: &str| t.lines().map(|l| l.trim().trim_start_matches('#').trim()).find(|l| !l.is_empty() && *l != "---").unwrap_or_default().chars().take(120).collect::<String>();
    let name = of(&p.input);
    if name.is_empty() { of(first) } else { name }
}


#[derive(Serialize, Deserialize)]
pub struct Kept {
    pub id: i64,
    pub rev: i64,
    #[serde(flatten)]
    pub slide: Slide,
}
#[derive(Serialize, Deserialize)]
pub struct Version {
    pub title: String,
    pub look: Look,
    pub slides: Vec<Kept>,
}

pub fn keep_version(c: &Connection, d: &Deck, why: &str) -> Out<()> {
    let slides = d.slides.iter().map(|s| Kept { id: s.id, rev: s.rev, slide: s.clone() }).collect();
    let v = Version { title: d.title.clone(), look: d.look.clone(), slides };
    c.execute("INSERT INTO versions (deck_id, why, data, slides, at) VALUES (?1, ?2, ?3, ?4, ?5)", params![d.id, why, text(&v), d.slides.len() as i64, now_ms()])?;
    c.execute("DELETE FROM versions WHERE deck_id = ?1 AND id NOT IN (SELECT id FROM versions WHERE deck_id = ?1 ORDER BY id DESC LIMIT ?2)", [d.id, VERSIONS_MAX])?;
    Ok(())
}

pub fn last_version_at(c: &Connection, deck: i64) -> Out<Option<i64>> {
    Ok(c.query_row("SELECT max(at) FROM versions WHERE deck_id = ?1", [deck], |r| r.get(0)).optional()?.flatten())
}

/// The deck as it was, with the ids its slides had.
pub fn version(c: &Connection, id: i64) -> Out<Deck> {
    let row: Option<(i64, String)> = db::one(c, "SELECT deck_id, data FROM versions WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let (deck, data) = row.ok_or_else(|| user("error.version_gone"))?;
    let v: Version = read(&data)?;
    let slides = v.slides.into_iter().map(|k| Slide { id: k.id, rev: k.rev, ..k.slide }).collect();
    Ok(Deck { id: deck, title: v.title, look: v.look, slides, ..Deck::default() })
}


fn numbers_in(v: &Value, out: &mut Vec<i64>) {
    match v {
        Value::Number(n) => out.extend(n.as_i64()),
        Value::Array(a) => a.iter().for_each(|v| numbers_in(v, out)),
        _ => {}
    }
}

/// Every id under `pic` and `spare`, also in the before and after of a change.
pub fn pics_in(v: &Value, out: &mut Vec<i64>) {
    match v {
        Value::Object(o) => {
            for (k, v) in o {
                if k == "pic" || k == "spare" { numbers_in(v, out) }
                pics_in(v, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|v| pics_in(v, out)),
        _ => {}
    }
}

/// The pictures any deck, version, suggestion or change still has.
pub fn used_pictures(c: &Connection) -> Out<Vec<i64>> {
    let mut out = vec![];
    for table in ["decks", "slides", "versions", "suggestions", "changes"] {
        let mut st = c.prepare(&format!("SELECT data FROM {table}"))?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let data: String = r.get(0)?;
            pics_in(&read(&data)?, &mut out);
        }
    }
    out.sort_unstable();
    out.dedup();
    out.retain(|id| *id != 0);
    Ok(out)
}

pub fn bad() -> Fault {
    user("error.bad_value")
}
