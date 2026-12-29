//! The preview between a text and the list: what was read, what the code counts on top, and putting it on the list.
use crate::list::{By, New, Tally, more_urgent, put as put_one, sum};
use crate::rpc::{Out, Rpc, user};
use crate::store::{Change, Ctx, NAME_MAX, NOTE_MAX, QTY_MAX, clean, letters, mark};
use crate::{amount, day, sample};
use serde_json::{Value, json};
use std::collections::HashSet;

pub const TEXT_MAX: usize = 5000;
pub const SERVINGS_MAX: i64 = 50;
const ROWS: usize = 600;
/// Bought within so many days is worth a word.
const LATELY: i64 = 14;

#[derive(Debug, Clone)]
pub struct Dish {
    pub id: String,
    pub name: String,
    pub servings: u32,
    pub base: u32,
    pub guess: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Row {
    pub id: String,
    pub on: bool,
    pub name: String,
    pub qty: String,
    pub base: String,
    pub guess: bool,
    pub mine: bool,
    pub touched: bool,
    pub aisle: String,
    pub by_user: bool,
    pub mark: String,
    pub note: String,
    pub dish: Option<String>,
    /// `''`, `said` or `likely`.
    pub home: String,
    pub have: Value,
    pub ago: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct Preview {
    pub by_rules: bool,
    pub text: String,
    pub sample: bool,
    pub dishes: Vec<Dish>,
    pub rows: Vec<Row>,
    pub unused: Vec<(i64, String)>,
}

impl Preview {
    /// Takes any JSON a screen may send: what does not fit is left out. None when it is no preview at all.
    pub fn read(x: &Ctx, v: &Value) -> Option<Self> {
        let raw = v["rows"].as_array()?;
        let s = |v: &Value, k: &str, max| clean(v[k].as_str().unwrap_or_default(), max);
        let yes = |v: &Value, k: &str| v[k].as_bool().unwrap_or(false);
        let people = |v: &Value| v.as_i64().unwrap_or(2).clamp(1, SERVINGS_MAX) as u32;
        let dishes: Vec<Dish> = v["dishes"].as_array().into_iter().flatten().take(10).map(|d| Dish {
            id: s(d, "id", 20),
            name: s(d, "name", NAME_MAX),
            servings: people(&d["servings"]),
            base: people(&d["base"]),
            guess: yes(d, "guess"),
        }).collect();
        let row = |r: &Value| Row {
            id: s(r, "id", 20),
            on: yes(r, "on"),
            name: s(r, "name", NAME_MAX),
            qty: s(r, "qty", QTY_MAX),
            base: s(r, "base", QTY_MAX),
            guess: yes(r, "guess"),
            mine: yes(r, "mine"),
            touched: yes(r, "touched"),
            aisle: s(r, "aisle", 40),
            by_user: r["aisle_by"] == "user",
            mark: r["mark"].as_str().and_then(mark).unwrap_or_default().into(),
            note: s(r, "note", NOTE_MAX),
            dish: r["dish"].as_str().filter(|d| dishes.iter().any(|o| o.id == *d)).map(String::from),
            home: r["home"].as_str().filter(|h| ["said", "likely"].contains(h)).unwrap_or_default().into(),
            have: Value::Null,
            ago: None,
        };
        let rows = raw.iter().filter(|r| r.is_object()).take(ROWS).map(row).collect();
        let text: String = v["text"].as_str().unwrap_or_default().chars().take(TEXT_MAX).collect();
        let unused = v["unused"].as_array().into_iter().flatten().filter_map(|u| Some((u["n"].as_i64()?, u["text"].as_str()?.chars().take(TEXT_MAX).collect())));
        Some(Preview { by_rules: v["by"] == "rules", sample: sample::is_memo(x, &text), text, unused: unused.collect(), dishes, rows })
    }

    pub fn json(&self) -> Value {
        let or_null = |s: &str| if s.is_empty() { Value::Null } else { json!(s) };
        let dish = |d: &Dish| json!({ "id": d.id, "name": d.name, "servings": d.servings, "base": d.base, "guess": d.guess });
        let row = |r: &Row| {
            json!({ "id": r.id, "on": r.on, "name": r.name, "qty": r.qty, "base": r.base, "guess": r.guess, "mine": r.mine, "touched": r.touched,
                "aisle": r.aisle, "aisle_by": if r.by_user { "user" } else { "" }, "mark": r.mark, "note": r.note, "dish": r.dish,
                "home": or_null(&r.home), "have": r.have, "ago": r.ago })
        };
        json!({ "by": if self.by_rules { "rules" } else { "model" }, "text": self.text, "sample": self.sample,
            "dishes": self.dishes.iter().map(dish).collect::<Vec<_>>(), "rows": self.rows.iter().map(row).collect::<Vec<_>>(),
            "unused": self.unused.iter().map(|(n, t)| json!({ "n": n, "text": t })).collect::<Vec<_>>() })
    }

    fn dish(&self, r: &Row) -> Option<&Dish> {
        self.dishes.iter().find(|d| Some(&d.id) == r.dish.as_ref())
    }

    /// Everything that depends on the servings and on what is on the list right now.
    pub fn count(&mut self, x: &Ctx) -> Out<()> {
        for n in 0..self.rows.len() {
            let mut r = self.rows[n].clone();
            if let Some(d) = self.dish(&r).filter(|_| !r.mine) {
                r.qty = amount::scale(&x.e.lang, &r.base, d.base, d.servings);
            }
            let key = x.key(&r.name);
            if !x.aisle_exists(&r.aisle)? {
                (r.aisle, r.by_user) = (x.place(&key, &r.name)?, false);
            }
            (r.have, r.ago) = (Value::Null, None);
            if !r.name.is_empty() {
                if let Some(old) = x.twin(&key, &r.note, 0)? {
                    let after = amount::plus(&x.e.lang, &old.qty, &r.qty);
                    r.have = json!({ "qty": old.qty, "long": letters(&after) > QTY_MAX, "after": after });
                }
                let last = x.bought_of(&key)?.into_iter().filter_map(|i| day::read(&i.on?.0)).filter(|d| *d <= x.now.today).max();
                r.ago = last.map(|d| (x.now.today - d).num_days()).filter(|n| *n <= LATELY);
            }
            self.rows[n] = r;
        }
        Ok(())
    }

    /// One row for the same thing with the same note in the same dish.
    pub fn fold(&mut self, x: &Ctx) {
        let mut out: Vec<Row> = vec![];
        for r in std::mem::take(&mut self.rows) {
            let same = |o: &&mut Row| o.dish == r.dish && o.note == r.note && x.key(&o.name) == x.key(&r.name);
            let into = out.iter_mut().find(same).and_then(|o| Some((sum(&x.e.lang, &o.base, &r.base)?, o)));
            let Some((base, o)) = into else {
                out.push(r);
                continue;
            };
            (o.qty, o.base) = (base.clone(), base);
            o.guess = o.guess || r.guess;
            o.mark = more_urgent(&o.mark, &r.mark);
            o.home = if o.home == "said" || r.home == "said" { "said".into() } else if o.home == r.home { r.home } else { String::new() };
            o.on = o.home.is_empty();
        }
        self.rows = out;
    }

    fn free_id(&self) -> usize {
        self.rows.iter().filter_map(|r| r.id.strip_prefix('r')?.parse::<u32>().ok()).max().unwrap_or(0) as usize + 1
    }

    /// Rows read by the simple rules, all of them chosen.
    pub fn by_rules(&self, x: &Ctx, text: &str) -> Out<Vec<Row>> {
        let [must, maybe] = x.marks();
        let first = self.free_id();
        let lines = amount::quick(&x.e.lang, text, [&must, &maybe]);
        let row = |(n, l): (usize, amount::Line)| {
            let aisle = x.place(&x.key(&l.name), &l.name)?;
            Ok(Row { id: format!("r{}", first + n), on: true, name: l.name, qty: l.qty.clone(), base: l.qty, note: l.note, mark: l.mark, aisle, ..Row::default() })
        };
        lines.into_iter().enumerate().map(row).collect()
    }
}

fn given(x: &Ctx, args: &Value) -> Out<Preview> {
    Preview::read(x, &args["preview"]).ok_or_else(|| user("error.nothing"))
}

/// Kept only while there is one: a late save must not bring back a preview that was put on the list.
fn keep(x: &Ctx, p: &Preview) -> Out<()> {
    let (text, old) = x.draft()?;
    if !old.is_null() {
        x.put_draft(&text, &p.json())?;
    }
    Ok(())
}

pub fn save(x: &Ctx, args: &Value) -> Rpc {
    let mut p = given(x, args)?;
    p.count(x)?;
    keep(x, &p)?;
    Ok(json!({ "preview": p.json() }))
}

/// Reads one line that was left out, by the simple rules, and puts it on top.
pub fn line(x: &Ctx, args: &Value) -> Rpc {
    let mut p = given(x, args)?;
    if let Some(at) = p.unused.iter().position(|u| Some(u.0) == args["n"].as_i64()) {
        let (_, text) = p.unused.remove(at);
        let mut rows = p.by_rules(x, &text)?;
        rows.append(&mut p.rows);
        p.rows = rows;
    }
    p.count(x)?;
    keep(x, &p)?;
    crate::db::bump(x.c)?;
    Ok(json!({ "preview": p.json() }))
}

/// Puts the chosen rows on the list, all or none.
pub fn put(ch: &mut Change, args: &Value) -> Rpc {
    let x = ch.x;
    let mut p = given(x, args)?;
    let user_rows: HashSet<String> = p.rows.iter().filter(|r| r.by_user).map(|r| r.id.clone()).collect();
    p.count(x)?;
    let bad = |row: &Row, field: &str, key: &str| json!({ "bad": { "row": row.id, "field": field, "key": key } });
    let chosen: Vec<&Row> = p.rows.iter().filter(|r| r.on).collect();
    if chosen.is_empty() {
        return Err(user("error.nothing"));
    }
    for r in &chosen {
        if r.name.is_empty() {
            return Ok(bad(r, "name", "error.name_empty"));
        }
        if amount::is_zero(&r.qty) {
            return Ok(bad(r, "qty", "error.qty_zero"));
        }
    }
    let mut tally = Tally::default();
    for r in chosen {
        let aisle = if r.by_user {
            Some((r.aisle.clone(), By::User))
        } else {
            // By the rules, or in an aisle deleted since, a thing goes where it would go now.
            (!p.by_rules && !user_rows.contains(&r.id)).then(|| (r.aisle.clone(), By::Ai))
        };
        let one = New {
            name: r.name.clone(),
            key: None,
            qty: r.qty.clone(),
            note: r.note.clone(),
            mark: r.mark.clone(),
            aisle,
            dish: p.dish(r).map(|d| d.name.clone()).unwrap_or_default(),
            sample: p.sample && !r.touched && !r.mine,
        };
        match put_one(ch, &mut tally, one) {
            Err(f) if f.1 == "error.qty_long" => {
                ch.void = true;
                return Ok(bad(r, "qty", "error.qty_long"));
            }
            done => done?,
        }
    }
    let (text, _) = x.draft()?;
    ch.draft = Some(json!({ "text": if text.trim().is_empty() { p.text.clone() } else { text }, "preview": p.json() }));
    x.put_draft("", &Value::Null)?;
    tally.json(x)
}
