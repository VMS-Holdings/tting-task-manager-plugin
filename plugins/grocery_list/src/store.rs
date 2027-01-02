//! Rows of the plugin's file, and `Change`: one thing somebody did, written down so that it can be taken back.
use crate::app::Env;
use crate::day::Now;
use crate::db;
use crate::goods::OTHER;
use crate::rpc::Out;
use crate::undo;
use rusqlite::{Connection, Row, params};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const NAME_MAX: usize = 40;
pub const QTY_MAX: usize = 60;
pub const NOTE_MAX: usize = 60;
pub const DISH_MAX: usize = 80;

const ITEM: &str = "id, name, key, qty, note, mark, aisle, dish, bought_on, bought_at, added_at, hidden, sample, rev";

/// One line of text: no breaks, no control characters, at most `max` letters.
pub fn clean(s: &str, max: usize) -> String {
    let parts: Vec<&str> = s.split(|c: char| c.is_whitespace() || c.is_control()).filter(|p| !p.is_empty()).collect();
    parts.join(" ").chars().take(max).collect::<String>().trim_end().to_string()
}

pub fn letters(s: &str) -> usize {
    s.chars().count()
}

pub fn mark(s: &str) -> Option<&'static str> {
    ["", "must", "maybe"].into_iter().find(|m| *m == s)
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Item {
    pub id: i64,
    pub name: String,
    pub key: String,
    pub qty: String,
    pub note: String,
    pub mark: String,
    pub aisle: String,
    pub dish: String,
    /// The day and the moment it was bought. None: still to buy.
    pub on: Option<(String, i64)>,
    pub added_at: i64,
    pub hidden: bool,
    pub sample: bool,
    pub rev: i64,
}

impl Item {
    fn of(r: &Row<'_>) -> rusqlite::Result<Self> {
        let on: (Option<String>, Option<i64>) = (r.get(8)?, r.get(9)?);
        Ok(Item {
            id: r.get(0)?,
            name: r.get(1)?,
            key: r.get(2)?,
            qty: r.get(3)?,
            note: r.get(4)?,
            mark: r.get(5)?,
            aisle: r.get(6)?,
            dish: r.get(7)?,
            on: on.0.zip(on.1),
            added_at: r.get(10)?,
            hidden: r.get(11)?,
            sample: r.get(12)?,
            rev: r.get(13)?,
        })
    }

    pub fn json(&self) -> Value {
        json!({ "id": self.id, "key": self.key, "name": self.name, "qty": self.qty, "note": self.note, "mark": self.mark, "aisle": self.aisle,
            "dish": self.dish, "sample": self.sample, "rev": self.rev })
    }

    pub fn image(&self) -> Value {
        let mut v = self.json();
        v["on"] = json!(self.on.as_ref().map(|o| &o.0));
        v["at"] = json!(self.on.as_ref().map(|o| o.1));
        v["added_at"] = json!(self.added_at);
        v["hidden"] = json!(self.hidden);
        v
    }

    pub fn from_image(v: &Value) -> Option<Self> {
        let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        Some(Item {
            id: v["id"].as_i64()?,
            name: s("name"),
            key: s("key"),
            qty: s("qty"),
            note: s("note"),
            mark: s("mark"),
            aisle: s("aisle"),
            dish: s("dish"),
            on: v["on"].as_str().map(String::from).zip(v["at"].as_i64()),
            added_at: v["added_at"].as_i64()?,
            hidden: v["hidden"].as_bool()?,
            sample: v["sample"].as_bool()?,
            rev: v["rev"].as_i64()?,
        })
    }

    /// Name and quantity as one text.
    pub fn said(&self) -> String {
        format!("{} {}", self.name, self.qty).trim().to_string()
    }
}

/// What is remembered about a thing, on the list or not.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Thing {
    pub key: String,
    pub name: String,
    pub aisle: Option<String>,
    pub by_user: bool,
    pub never: bool,
    pub rest_until: Option<String>,
    pub sample: bool,
    pub rev: i64,
}

impl Thing {
    fn of(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Thing {
            key: r.get(0)?,
            name: r.get(1)?,
            aisle: r.get(2)?,
            by_user: r.get::<_, Option<String>>(3)?.as_deref() == Some("user"),
            never: r.get(4)?,
            rest_until: r.get(5)?,
            sample: r.get(6)?,
            rev: r.get(7)?,
        })
    }

    pub fn image(&self) -> Value {
        json!({ "key": self.key, "name": self.name, "aisle": self.aisle, "by_user": self.by_user, "never": self.never, "rest_until": self.rest_until,
            "sample": self.sample, "rev": self.rev })
    }

    pub fn from_image(v: &Value) -> Option<Self> {
        Some(Thing {
            key: v["key"].as_str()?.into(),
            name: v["name"].as_str()?.into(),
            aisle: v["aisle"].as_str().map(String::from),
            by_user: v["by_user"].as_bool()?,
            never: v["never"].as_bool()?,
            rest_until: v["rest_until"].as_str().map(String::from),
            sample: v["sample"].as_bool()?,
            rev: v["rev"].as_i64()?,
        })
    }
}

/// What every piece of work needs: the file, the language with its texts, and the time.
pub struct Ctx<'a> {
    pub c: &'a Connection,
    pub e: &'a Env,
    pub now: Now,
}

impl Ctx<'_> {
    pub fn t(&self, key: &str) -> String {
        self.e.texts.t(&self.e.lang, key, &[])
    }

    pub fn marks(&self) -> [String; 2] {
        [self.t("mark.must"), self.t("mark.maybe")]
    }

    pub fn key(&self, name: &str) -> String {
        self.e.goods.key(name)
    }

    pub fn item(&self, id: i64) -> Out<Option<Item>> {
        Ok(db::one(self.c, &format!("SELECT {ITEM} FROM items WHERE id = ?1"), [id], Item::of)?)
    }

    /// Things to buy, the first written first.
    pub fn listed(&self) -> Out<Vec<Item>> {
        Ok(db::all(self.c, &format!("SELECT {ITEM} FROM items WHERE state = 'to_buy' ORDER BY added_at, id"), [], Item::of)?)
    }

    pub fn listed_of(&self, key: &str) -> Out<Vec<Item>> {
        Ok(db::all(self.c, &format!("SELECT {ITEM} FROM items WHERE state = 'to_buy' AND key = ?1 ORDER BY added_at, id"), [key], Item::of)?)
    }

    /// The line to buy that is the same thing with the same note.
    pub fn twin(&self, key: &str, note: &str, but: i64) -> Out<Option<Item>> {
        Ok(self.listed_of(key)?.into_iter().find(|i| i.note == note && i.id != but))
    }

    /// Bought and not hidden, the latest first.
    pub fn shown_bought(&self) -> Out<Vec<Item>> {
        Ok(db::all(self.c, &format!("SELECT {ITEM} FROM items WHERE state = 'bought' AND NOT hidden ORDER BY bought_at DESC, id DESC"), [], Item::of)?)
    }

    pub fn bought_of(&self, key: &str) -> Out<Vec<Item>> {
        Ok(db::all(self.c, &format!("SELECT {ITEM} FROM items WHERE state = 'bought' AND key = ?1 ORDER BY bought_at DESC, id DESC"), [key], Item::of)?)
    }

    pub fn thing(&self, key: &str) -> Out<Option<Thing>> {
        Ok(db::one(self.c, "SELECT key, name, aisle, aisle_by, never, rest_until, sample, rev FROM things WHERE key = ?1", [key], Thing::of)?)
    }

    pub fn things(&self) -> Out<Vec<Thing>> {
        Ok(db::all(self.c, "SELECT key, name, aisle, aisle_by, never, rest_until, sample, rev FROM things ORDER BY key", [], Thing::of)?)
    }

    pub fn aisle_exists(&self, id: &str) -> Out<bool> {
        Ok(db::count(self.c, "SELECT count(*) FROM aisles WHERE id = ?1", [id])? > 0)
    }

    /// The remembered aisle, else the one the name points to, else the last one.
    pub fn place(&self, key: &str, name: &str) -> Out<String> {
        if let Some(aisle) = self.thing(key)?.and_then(|t| t.aisle)
            && self.aisle_exists(&aisle)?
        {
            return Ok(aisle);
        }
        for aisle in [self.e.goods.exact(&self.e.lang, key), self.e.goods.inside(&self.e.lang, name)].into_iter().flatten() {
            if self.aisle_exists(aisle)? {
                return Ok(aisle.into());
            }
        }
        Ok(OTHER.into())
    }

    /// The aisle the person chose for this thing, while the aisle is there.
    pub fn chosen(&self, key: &str) -> Out<Option<String>> {
        match self.thing(key)?.filter(|t| t.by_user).and_then(|t| t.aisle) {
            Some(a) if self.aisle_exists(&a)? => Ok(Some(a)),
            _ => Ok(None),
        }
    }

    pub fn write_item(&self, i: &Item) -> Out<i64> {
        let id = (i.id != 0).then_some(i.id);
        let state = if i.on.is_some() { "bought" } else { "to_buy" };
        self.c.execute(
            &format!("INSERT OR REPLACE INTO items ({ITEM}, state) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)"),
            params![
                id,
                i.name,
                i.key,
                i.qty,
                i.note,
                i.mark,
                i.aisle,
                i.dish,
                i.on.as_ref().map(|o| &o.0),
                i.on.as_ref().map(|o| o.1),
                i.added_at,
                i.hidden,
                i.sample,
                i.rev,
                state
            ],
        )?;
        Ok(self.c.last_insert_rowid())
    }

    pub fn write_thing(&self, t: &Thing) -> Out<()> {
        let by = t.aisle.as_ref().map(|_| if t.by_user { "user" } else { "ai" });
        self.c.execute(
            "INSERT OR REPLACE INTO things (key, name, aisle, aisle_by, never, rest_until, sample, rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![t.key, t.name, t.aisle, by, t.never, t.rest_until, t.sample, t.rev],
        )?;
        Ok(())
    }

    /// What is in the text field and the preview below it.
    pub fn draft(&self) -> Out<(String, Value)> {
        let d = db::setting(self.c, "draft")?;
        Ok((d["text"].as_str().unwrap_or_default().to_string(), d["preview"].clone()))
    }

    pub fn put_draft(&self, text: &str, preview: &Value) -> Out<()> {
        Ok(db::put_setting(self.c, "draft", &json!({ "text": text, "preview": preview }))?)
    }
}

/// Every write of one act goes through here, so the rows as they were can be brought back.
pub struct Change<'a> {
    pub x: &'a Ctx<'a>,
    pub items: BTreeMap<i64, Option<Item>>,
    pub things: BTreeMap<String, Option<Thing>>,
    /// The text and the preview to open again when this is taken back.
    pub draft: Option<Value>,
    /// Nothing is kept: the answer says what has to be put right first.
    pub void: bool,
}

impl<'a> Change<'a> {
    pub fn new(x: &'a Ctx<'a>) -> Self {
        Change { x, items: BTreeMap::new(), things: BTreeMap::new(), draft: None, void: false }
    }

    pub fn insert(&mut self, mut i: Item) -> Out<i64> {
        (i.id, i.rev) = (0, 1);
        let id = self.x.write_item(&i)?;
        self.items.entry(id).or_insert(None);
        Ok(id)
    }

    pub fn save(&mut self, i: &Item) -> Out<()> {
        let Some(old) = self.x.item(i.id)? else { return Ok(()) };
        if (Item { rev: old.rev, ..i.clone() }) != old {
            self.x.write_item(&Item { rev: old.rev + 1, ..i.clone() })?;
            self.items.entry(i.id).or_insert(Some(old));
        }
        Ok(())
    }

    pub fn delete(&mut self, id: i64) -> Out<()> {
        if let Some(old) = self.x.item(id)? {
            self.x.c.execute("DELETE FROM items WHERE id = ?1", [id])?;
            self.items.entry(id).or_insert(Some(old));
        }
        Ok(())
    }

    /// Changes what is remembered. `name` is for a thing not remembered yet; without it such a thing is left alone.
    pub fn thing(&mut self, key: &str, name: Option<&str>, set: impl FnOnce(&mut Thing)) -> Out<()> {
        let old = self.x.thing(key)?;
        let mut new = match (&old, name) {
            (Some(t), _) => t.clone(),
            (None, Some(n)) => Thing { key: key.into(), name: n.into(), sample: true, ..Thing::default() },
            (None, None) => return Ok(()),
        };
        set(&mut new);
        if old.as_ref() != Some(&new) {
            new.rev += 1;
            self.x.write_thing(&new)?;
            self.things.entry(key.into()).or_insert(old);
        }
        Ok(())
    }

    /// The name was just written. A person's own word for it wins over the sample's.
    pub fn know(&mut self, key: &str, name: &str, sample: bool) -> Out<()> {
        self.thing(key, Some(name), |t| {
            if !sample {
                (t.name, t.sample) = (name.into(), false);
            }
        })
    }

    pub fn forget_thing(&mut self, key: &str) -> Out<()> {
        if let Some(old) = self.x.thing(key)? {
            self.x.c.execute("DELETE FROM things WHERE key = ?1", [key])?;
            self.things.entry(key.into()).or_insert(Some(old));
        }
        Ok(())
    }

    /// The batch to take it back with, or None when no row changed.
    pub fn finish(self) -> Out<Option<String>> {
        let changed = !self.items.is_empty() || !self.things.is_empty();
        if changed || self.draft.is_some() {
            db::bump(self.x.c)?;
        }
        if changed { undo::keep(self).map(Some) } else { Ok(None) }
    }
}
