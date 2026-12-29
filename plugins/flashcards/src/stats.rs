//! The numbers of the history screen. Days are the dates on which cards were answered.
use crate::app::Now;
use crate::rpc::Out;
use crate::rules::{self, DAYS};
use crate::{day, db, store};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

/// How many the screen shows, and a practice has.
pub const OFTEN: usize = 10;

/// Cards missed twice or more in 30 days, with how many times.
pub fn often(c: &Connection, now: &Now, deck: Option<i64>, most: Option<usize>) -> Out<Vec<(i64, i64)>> {
    let sql = "SELECT c.id, count(*) AS n FROM answers a JOIN cards c ON c.id = a.card_id
        WHERE a.verdict = 'wrong' AND a.day > ?1 AND a.day <= ?2 AND (?3 IS NULL OR c.deck_id = ?3)
        GROUP BY c.id HAVING n >= 2 ORDER BY n DESC, max(a.day) DESC, max(a.at) DESC, c.at, c.id LIMIT ?4";
    Ok(db::all(c, sql, params![day::write(day::plus(now.date, -30)), now.day(), deck, most.map_or(-1, |n| n as i64)], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

/// Cards seen, answers decided and answers right on one day.
pub fn on(c: &Connection, date: &str, deck: Option<i64>) -> Out<(i64, i64, i64)> {
    let sql = "SELECT count(DISTINCT a.card_id), count(a.verdict), coalesce(sum(a.verdict = 'right'), 0) FROM answers a JOIN cards c ON c.id = a.card_id
        WHERE a.day = ?1 AND (?2 IS NULL OR c.deck_id = ?2)";
    Ok(db::one(c, sql, params![date, deck], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.unwrap_or_default())
}

/// Cards that come on each of the next 7 days. Today has the late ones too.
pub fn ahead(c: &Connection, now: &Now, deck: Option<i64>) -> Out<Vec<Value>> {
    (0..7)
        .map(|n| {
            let date = day::write(day::plus(now.date, n));
            let sql = "SELECT count(*) FROM cards WHERE (due = ?1 OR (?2 AND due < ?1)) AND (?3 IS NULL OR deck_id = ?3)";
            Ok(json!({ "date": date, "n": db::count(c, sql, params![date, n == 0, deck])? }))
        })
        .collect()
}

pub fn json(c: &Connection, now: &Now, deck: Option<i64>) -> Out<Value> {
    if let Some(d) = deck {
        store::kind_of(c, d)?;
    }
    let (mut week, mut answered, mut right) = (vec![], 0, 0);
    for n in (0..7).rev() {
        let date = day::write(day::plus(now.date, -n));
        let (seen, decided, ok) = on(c, &date, deck)?;
        answered += decided;
        right += ok;
        week.push(json!({ "date": date, "seen": seen, "percent": rules::percent(ok, decided) }));
    }
    let boxes = (1..=DAYS.len() as i64)
        .map(|b| Ok(db::count(c, "SELECT count(*) FROM cards WHERE box = ?1 AND (?2 IS NULL OR deck_id = ?2)", params![b, deck])?))
        .collect::<Out<Vec<i64>>>()?;
    let often = often(c, now, deck, Some(OFTEN))?
        .into_iter()
        .map(|(id, n)| store::card(c, id).map(|x| json!({ "id": id, "deck": x.deck, "front": x.front, "back": x.back, "wrong": n })))
        .collect::<Out<Vec<_>>>()?;
    let any = db::count(c, "SELECT count(*) FROM answers a JOIN cards c ON c.id = a.card_id WHERE ?1 IS NULL OR c.deck_id = ?1", [deck])? > 0;
    Ok(json!({ "answered": answered, "right": right, "percent": rules::percent(right, answered), "any": any, "week": week, "boxes": boxes, "days": DAYS,
        "ahead": ahead(c, now, deck)?, "often": often }))
}
