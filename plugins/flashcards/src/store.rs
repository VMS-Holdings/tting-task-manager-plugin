//! Decks and cards.
use crate::app::Now;
use crate::rpc::{Fault, Out, s, user};
use crate::rules::{self, BACK_MAX, EXAMPLE_MAX, FRONT_MAX, front_key, squash};
use crate::{db, make};
use rusqlite::{Connection, Row, params};
use serde_json::{Value, json};
use std::collections::HashSet;

pub const DECK_CARDS: i64 = 2000;
const NAME_MAX: usize = 60;

#[derive(Debug, Clone, Hash)]
pub struct Deck {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub cards: i64,
    pub due: i64,
    pub top: i64,
    pub sample: bool,
}

impl Deck {
    pub fn json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "kind": self.kind, "cards": self.cards, "due": self.due,
            "learned": rules::percent(self.top, self.cards), "sample": self.sample })
    }
}

#[derive(Debug, Clone, Hash)]
pub struct Card {
    pub id: i64,
    pub deck: i64,
    pub front: String,
    pub back: String,
    pub example: String,
    pub back_ai: bool,
    pub example_ai: bool,
    pub box_: i64,
    pub due: String,
    pub sample: bool,
    pub wrong: i64,
}

const CARD: &str = "SELECT c.id, c.deck_id, c.front, c.back, c.example, c.back_ai, c.example_ai, c.box, c.due, c.sample,
    (SELECT count(*) FROM answers a WHERE a.card_id = c.id AND a.verdict = 'wrong') AS wrong FROM cards c";

impl Card {
    fn of(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Card {
            id: r.get(0)?,
            deck: r.get(1)?,
            front: r.get(2)?,
            back: r.get(3)?,
            example: r.get(4)?,
            back_ai: r.get(5)?,
            example_ai: r.get(6)?,
            box_: r.get(7)?,
            due: r.get(8)?,
            sample: r.get(9)?,
            wrong: r.get(10)?,
        })
    }

    pub fn json(&self, now: &Now) -> Value {
        json!({ "id": self.id, "deck": self.deck, "front": self.front, "back": self.back, "example": self.example, "back_ai": self.back_ai,
            "example_ai": self.example_ai, "box": self.box_, "due": self.due, "due_now": self.due.as_str() <= now.day(), "wrong": self.wrong, "sample": self.sample })
    }
}

pub fn decks(c: &Connection, now: &Now) -> Out<Vec<Deck>> {
    let sql = "SELECT d.id, d.name, d.kind, count(c.id), coalesce(sum(c.due <= ?1), 0), coalesce(sum(c.box = 5), 0), d.sample
        FROM decks d LEFT JOIN cards c ON c.deck_id = d.id GROUP BY d.id ORDER BY d.at DESC, d.id DESC";
    Ok(db::all(c, sql, [now.day()], |r| {
        Ok(Deck { id: r.get(0)?, name: r.get(1)?, kind: r.get(2)?, cards: r.get(3)?, due: r.get(4)?, top: r.get(5)?, sample: r.get(6)? })
    })?)
}

pub fn deck(c: &Connection, now: &Now, id: i64) -> Out<Deck> {
    decks(c, now)?.into_iter().find(|d| d.id == id).ok_or_else(|| user("error.no_deck"))
}

pub fn kind_of(c: &Connection, deck: i64) -> Out<String> {
    Ok(deck_name(c, deck)?.1)
}

/// Name and kind.
pub fn deck_name(c: &Connection, deck: i64) -> Out<(String, String)> {
    db::one(c, "SELECT name, kind FROM decks WHERE id = ?1", [deck], |r| Ok((r.get(0)?, r.get(1)?)))?.ok_or_else(|| user("error.no_deck"))
}

pub fn read_kind(v: &str) -> &'static str {
    if v == "term" { "term" } else { "word" }
}

fn same_name(name: &str) -> String {
    squash(name).to_lowercase()
}

pub fn deck_named(c: &Connection, name: &str) -> Out<Option<i64>> {
    let all = db::all(c, "SELECT id, name FROM decks ORDER BY id", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    Ok(all.into_iter().find(|(_, n)| same_name(n) == same_name(name)).map(|(id, _)| id))
}

/// `name`, with a number after it when it is taken.
pub fn free_name(c: &Connection, name: &str) -> Out<String> {
    let name = rules::clip(&squash(name), NAME_MAX);
    if deck_named(c, &name)?.is_none() {
        return Ok(name);
    }
    for n in 2.. {
        let next = format!("{} {n}", rules::clip(&name, NAME_MAX - 5));
        if deck_named(c, &next)?.is_none() {
            return Ok(next);
        }
    }
    Ok(name)
}

fn checked_name(c: &Connection, name: &str, but: Option<i64>) -> Out<String> {
    let name = squash(name);
    match name.chars().count() {
        0 => Err(user("bad.name")),
        n if n > NAME_MAX => Err(user("bad.name_long")),
        _ if deck_named(c, &name)?.is_some_and(|id| Some(id) != but) => Err(user("bad.name_taken")),
        _ => Ok(name),
    }
}

pub fn add_deck(c: &Connection, now: &Now, name: &str, kind: &str, sample: bool) -> Out<i64> {
    let name = checked_name(c, name, None)?;
    c.execute("INSERT INTO decks (name, kind, at, sample) VALUES (?1, ?2, ?3, ?4)", params![name, read_kind(kind), now.ms, sample])?;
    let id = c.last_insert_rowid();
    db::bump(c)?;
    Ok(id)
}

/// What is not given stays.
pub fn update_deck(c: &Connection, id: i64, name: Option<&str>, kind: Option<&str>) -> Out<()> {
    let was = kind_of(c, id)?;
    if let Some(name) = name {
        c.execute("UPDATE decks SET name = ?2 WHERE id = ?1", params![id, checked_name(c, name, Some(id))?])?;
    }
    c.execute("UPDATE decks SET kind = ?2 WHERE id = ?1", params![id, kind.map_or(read_kind(&was), read_kind)])?;
    Ok(db::bump(c)?)
}

pub fn answers_of(c: &Connection, cards: &[i64]) -> Out<i64> {
    cards.iter().try_fold(0, |n, id| Ok(n + db::count(c, "SELECT count(*) FROM answers WHERE card_id = ?1", [id])?))
}

pub fn ids_of(c: &Connection, deck: i64) -> Out<Vec<i64>> {
    Ok(db::all(c, "SELECT id FROM cards WHERE deck_id = ?1 ORDER BY at, id", [deck], |r| r.get(0))?)
}

/// Cards and answers that went with it.
pub fn delete_deck(c: &Connection, id: i64) -> Out<(i64, i64)> {
    kind_of(c, id)?;
    let cards = ids_of(c, id)?;
    let answers = answers_of(c, &cards)?;
    c.execute("DELETE FROM decks WHERE id = ?1", [id])?;
    make::recheck(c)?;
    db::bump(c)?;
    Ok((cards.len() as i64, answers))
}

#[derive(Default)]
pub struct Filter {
    pub deck: Option<i64>,
    pub find: String,
    pub due_only: bool,
    pub ids: Option<HashSet<i64>>,
    pub sort: String,
}

/// The cards asked for, and how many there are in all.
pub fn cards(c: &Connection, now: &Now, f: &Filter, most: usize) -> Out<(Vec<Card>, usize)> {
    let order = match f.sort.as_str() {
        "due" => "c.due, c.box, c.at, c.id",
        "wrong" => "wrong DESC, c.at, c.id",
        _ => "c.at, c.id",
    };
    let find = squash(&f.find).to_lowercase();
    let has = |s: &str| squash(s).to_lowercase().contains(&find);
    let mut all = db::all(c, &format!("{CARD} WHERE ?1 IS NULL OR c.deck_id = ?1 ORDER BY {order}"), [f.deck], Card::of)?;
    all.retain(|x| {
        (!f.due_only || x.due.as_str() <= now.day()) && f.ids.as_ref().is_none_or(|ids| ids.contains(&x.id)) && (find.is_empty() || has(&x.front) || has(&x.back) || has(&x.example))
    });
    let n = all.len();
    all.truncate(most);
    Ok((all, n))
}

pub fn card(c: &Connection, id: i64) -> Out<Card> {
    db::one(c, &format!("{CARD} WHERE c.id = ?1"), [id], Card::of)?.ok_or_else(|| user("error.no_card"))
}

/// Front, back and example as they are kept.
pub fn read_card(v: &Value) -> Out<[String; 3]> {
    let lines = |k: &str| s(v, k).replace("\r\n", "\n");
    let card = [squash(&s(v, "front")), lines("back"), lines("example")];
    check(&card)?;
    Ok(card)
}

pub fn check([front, back, example]: &[String; 3]) -> Out<()> {
    let over = |s: &str, max: usize| s.chars().count() > max;
    let bad = match () {
        _ if front.is_empty() => "bad.front",
        _ if back.is_empty() => "bad.back",
        _ if over(front, FRONT_MAX) => "bad.front_long",
        _ if over(back, BACK_MAX) => "bad.back_long",
        _ if over(example, EXAMPLE_MAX) => "bad.example_long",
        _ => return Ok(()),
    };
    Err(user(bad))
}

pub fn is_there(c: &Connection, deck: i64, key: &str) -> Out<bool> {
    Ok(db::count(c, "SELECT count(*) FROM cards WHERE deck_id = ?1 AND front_key = ?2", params![deck, key])? > 0)
}

pub struct New {
    pub card: [String; 3],
    pub back_ai: bool,
    pub example_ai: bool,
    pub sample: bool,
}

pub fn insert(c: &Connection, now: &Now, deck: i64, new: &New) -> Out<i64> {
    let [front, back, example] = &new.card;
    c.execute(
        "INSERT INTO cards (deck_id, front, back, example, front_key, back_ai, example_ai, due, at, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![deck, front, back, example, front_key(front), new.back_ai, new.example_ai, now.day(), now.ms, new.sample],
    )?;
    Ok(c.last_insert_rowid())
}

pub fn room(c: &Connection, deck: i64, more: usize) -> Out<()> {
    let n = db::count(c, "SELECT count(*) FROM cards WHERE deck_id = ?1", [deck])?;
    if n + more as i64 > DECK_CARDS { Err(user("error.deck_full")) } else { Ok(()) }
}

/// Ids of the new cards, and the numbers of the rows left out because the deck has them already.
pub fn add_cards(c: &Connection, now: &Now, deck: i64, rows: &[Value], duplicates: bool) -> Out<(Vec<i64>, Vec<usize>)> {
    kind_of(c, deck)?;
    let cards = rows.iter().map(read_card).collect::<Out<Vec<_>>>()?;
    let (mut ids, mut left) = (vec![], vec![]);
    for (n, card) in cards.into_iter().enumerate() {
        if !duplicates && is_there(c, deck, &front_key(&card[0]))? {
            left.push(n);
            continue;
        }
        ids.push(insert(c, now, deck, &New { card, back_ai: false, example_ai: false, sample: false })?);
    }
    room(c, deck, 0)?;
    make::recheck(c)?;
    db::bump(c)?;
    Ok((ids, left))
}

/// The box and the day stay. A made-up card the person changed is theirs from then on.
pub fn update_card(c: &Connection, id: i64, v: &Value) -> Out<Card> {
    let was = card(c, id)?;
    let old = json!({ "front": was.front, "back": was.back, "example": was.example });
    let merged: Value = ["front", "back", "example"].iter().map(|k| (k.to_string(), v.get(*k).filter(|x| x.is_string()).unwrap_or(&old[*k]).clone())).collect();
    let [front, back, example] = read_card(&merged)?;
    if (&front, &back, &example) != (&was.front, &was.back, &was.example) {
        c.execute(
            "UPDATE cards SET front = ?2, back = ?3, example = ?4, front_key = ?5, back_ai = ?6, example_ai = ?7, sample = 0 WHERE id = ?1",
            params![id, front, back, example, front_key(&front), was.back_ai && back == was.back, was.example_ai && example == was.example],
        )?;
        make::recheck(c)?;
        db::bump(c)?;
    }
    card(c, id)
}

/// How many moved, and the ids left behind because the other deck has them already.
pub fn move_cards(c: &Connection, ids: &[i64], deck: i64, duplicates: bool) -> Out<(usize, Vec<i64>)> {
    kind_of(c, deck)?;
    let (mut n, mut left) = (0, vec![]);
    for id in ids {
        let card = card(c, *id)?;
        if card.deck == deck {
            continue;
        }
        if !duplicates && is_there(c, deck, &front_key(&card.front))? {
            left.push(*id);
            continue;
        }
        n += c.execute("UPDATE cards SET deck_id = ?2 WHERE id = ?1", [*id, deck])?;
    }
    room(c, deck, 0)?;
    make::recheck(c)?;
    db::bump(c)?;
    Ok((n, left))
}

pub fn delete_cards(c: &Connection, ids: &[i64]) -> Out<(usize, i64)> {
    let answers = answers_of(c, ids)?;
    let mut n = 0;
    for id in ids {
        n += c.execute("DELETE FROM cards WHERE id = ?1", [id])?;
    }
    make::recheck(c)?;
    db::bump(c)?;
    Ok((n, answers))
}

pub fn ids(v: &Value) -> Vec<i64> {
    let mut seen = HashSet::new();
    v.as_array().into_iter().flatten().filter_map(Value::as_i64).filter(|id| seen.insert(*id)).collect()
}

pub fn id(v: &Value, missing: &str) -> Result<i64, Fault> {
    v.as_i64().ok_or_else(|| user(missing))
}
