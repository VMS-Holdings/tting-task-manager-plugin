//! What a person does with an installment: handled, paid, an amount taken off, a difference put into a later one.
use crate::doc::text;
use crate::hire::Hire;
use crate::num;
use crate::period;
use crate::save::{By, with_undo};
use crate::store::{self, Cut, Mark, Rec};
use crate::view;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, from_str, json};
use plugin_kit::{db, now_ms};

const WHY: usize = 200;

struct Have {
    r: Rec,
    marks: Vec<Mark>,
    cuts: Vec<Cut>,
    settings: Value,
}

fn have(c: &Connection, id: i64) -> Out<Have> {
    let r = store::alive(c, id)?;
    if r.kind != "tc" || r.template.is_some() {
        return Err(user("error.failed"));
    }
    Ok(Have { marks: store::marks(c, id)?, cuts: store::cuts(c, id)?, settings: store::settings(c)?, r })
}

impl Have {
    fn hire(&self) -> Hire<'_> {
        Hire::new(&self.r.doc, &period::span(&self.r.doc), store::rules(&self.settings))
    }

    fn digits(&self) -> u32 {
        num::digits(text(&self.r.doc, "currency"))
    }

    fn cuts(&self, n: i64) -> Vec<&Cut> {
        self.cuts.iter().filter(|c| c.n == n).collect()
    }

    fn mark(&self, n: i64) -> Option<&Mark> {
        self.marks.iter().find(|m| m.n == n)
    }
}

/// The amounts of an installment moved: the screens that are open see it.
fn touched(c: &Connection, id: i64) -> Out<()> {
    c.execute("UPDATE contracts SET v = v + 1, changed = ?2 WHERE id = ?1", params![id, now_ms()])?;
    db::bump(c)?;
    Ok(())
}

fn put_mark(c: &Connection, id: i64, n: i64, state: &str, kept: &Value, carried: i64, at: i64) -> Out<()> {
    c.execute(
        "INSERT INTO turns (contract, n, state, kept, carried, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT (contract, n) DO UPDATE SET state = excluded.state, kept = excluded.kept, carried = excluded.carried, at = excluded.at",
        params![id, n, state, kept.to_string(), carried, at],
    )?;
    Ok(())
}

fn back(m: &Mark) -> Value {
    json!({ "state": m.state, "kept": m.kept, "carried": m.carried.to_string(), "at": m.at })
}

fn carried(v: &Value) -> i64 {
    v["carried"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0)
}

/// `state` empty: the installment is open again. `seen` is the total the person pressed on.
pub fn mark(c: &Connection, id: i64, n: i64, state: &str, seen: &Value, was: &Value, by: &By) -> Rpc {
    let h = have(c, id)?;
    let hire = h.hire();
    let at = usize::try_from(n - 1).ok().filter(|i| *i < hire.turns.len()).ok_or_else(|| user("error.turn_gone"))?;
    let now = hire.seen(at, h.mark(n), &h.cuts(n));
    let word = |state: &str| match state {
        "" => by.t("turn.plan", &[]),
        "paid" if h.r.side == "out" => by.t("turn.got", &[]),
        s => by.t(&format!("turn.{s}"), &[]),
    };
    let before = h.mark(n).map(|m| m.state.clone()).unwrap_or_default();
    match state {
        "" => {
            let Some(m) = h.mark(n) else { return view::of(c, id) };
            if m.carried != 0 {
                return Err(user("error.carried_first"));
            }
            c.execute("DELETE FROM turns WHERE contract = ?1 AND n = ?2", params![id, n])?;
        }
        "done" | "paid" if was["kept"].is_object() && h.mark(n).is_none() => put_mark(c, id, n, state, &was["kept"], carried(was), was["at"].as_i64().unwrap_or_else(now_ms))?,
        "done" | "paid" => {
            let Some(total) = now["total"].as_str() else { return Err(user("error.rate_open")) };
            if num::minor(seen.as_str().unwrap_or_default(), h.digits()) != num::minor(total, h.digits()) {
                return Ok(json!({ "changed": total, "view": view::of(c, id)? }));
            }
            match h.mark(n) {
                Some(m) => put_mark(c, id, n, state, &m.kept, i64::try_from(m.carried).unwrap_or(0), m.at)?,
                None => put_mark(c, id, n, state, &now, 0, now_ms())?,
            }
        }
        _ => return Err(user("error.failed")),
    }
    by.note(c, id, &format!("turns/{n}"), &word(&before), &word(state))?;
    touched(c, id)?;
    let undo = json!({ "id": id, "n": n, "state": h.mark(n).map(|m| m.state.clone()), "seen": now["total"], "back": h.mark(n).map(back) });
    with_undo(c, id, json!({ "method": "turn.mark", "args": undo }))
}

pub fn cut(c: &Connection, id: i64, args: &Value, by: &By) -> Rpc {
    let h = have(c, id)?;
    let old = match args["cut"].as_i64() {
        Some(cut) => Some(h.cuts.iter().find(|x| x.id == cut).ok_or_else(|| user("error.row_gone"))?),
        None => None,
    };
    let n = args["n"].as_i64().or_else(|| old.map(|o| o.n)).unwrap_or(0);
    if n < 1 || n > h.hire().turns.len() as i64 {
        return Err(user("error.turn_gone"));
    }
    let kind = args["kind"].as_str().or_else(|| old.map(|o| o.kind.as_str())).unwrap_or("other");
    let kind = if kind == "offhire" { "offhire" } else { "other" };
    let given = match &args["amount"] {
        Value::String(s) => s.replace(',', "").trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => old.map(|o| o.amount.clone()).unwrap_or_default(),
    };
    let minor = num::minor(&given, h.digits()).filter(|m| *m != 0).ok_or_else(|| user("error.amount"))?;
    let amount = num::money(minor, h.digits());
    let why: String = args["why"].as_str().or_else(|| old.map(|o| o.why.as_str())).unwrap_or_default().trim().chars().filter(|c| !c.is_control()).take(WHY).collect();
    if why.is_empty() {
        return Err(user("error.why"));
    }
    if old.is_some_and(|o| o.carries.is_some() && num::minor(&o.amount, h.digits()) != Some(minor)) {
        return Err(user("error.carried"));
    }
    let undo = match old {
        Some(o) => {
            c.execute("UPDATE cuts SET n = ?2, kind = ?3, amount = ?4, why = ?5 WHERE id = ?1", params![o.id, n, kind, amount, why])?;
            json!({ "method": "turn.cut", "args": { "id": id, "cut": o.id, "n": o.n, "kind": o.kind, "amount": o.amount, "why": o.why } })
        }
        None => {
            if h.cuts(n).len() >= 40 {
                return Err(user("error.limit_rows"));
            }
            c.execute("INSERT INTO cuts (contract, n, kind, amount, why, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![id, n, kind, amount, why, now_ms()])?;
            json!({ "method": "turn.uncut", "args": { "id": id, "cut": c.last_insert_rowid() } })
        }
    };
    by.note(c, id, &format!("turns/{n}/cut"), &old.map(|o| format!("{} {}", o.amount, o.why)).unwrap_or_default(), &format!("{amount} {why}"))?;
    touched(c, id)?;
    with_undo(c, id, undo)
}

/// Gives the installments back what a line took over from them.
fn uncarry(c: &Connection, id: i64, x: &Cut) -> Out<()> {
    let from: Value = x.carries.as_deref().and_then(|t| from_str(t).ok()).unwrap_or_default();
    for part in from.as_array().into_iter().flatten() {
        c.execute("UPDATE turns SET carried = carried - ?3 WHERE contract = ?1 AND n = ?2", params![id, part["n"].as_i64(), carried(part)])?;
    }
    Ok(())
}

pub fn uncut(c: &Connection, id: i64, cut: i64, by: &By) -> Rpc {
    let h = have(c, id)?;
    let x = h.cuts.iter().find(|x| x.id == cut).ok_or_else(|| user("error.row_gone"))?;
    uncarry(c, id, x)?;
    c.execute("DELETE FROM cuts WHERE id = ?1", [cut])?;
    by.note(c, id, &format!("turns/{}/cut", x.n), &format!("{} {}", x.amount, x.why), "")?;
    touched(c, id)?;
    let undo = if x.carries.is_some() {
        json!({ "method": "turn.carry", "args": { "id": id } })
    } else {
        json!({ "method": "turn.cut", "args": { "id": id, "n": x.n, "kind": x.kind, "amount": x.amount, "why": x.why } })
    };
    with_undo(c, id, undo)
}

/// Puts what handled installments would differ by today into the first open one.
pub fn carry(c: &Connection, id: i64, by: &By) -> Rpc {
    let h = have(c, id)?;
    let hire = h.hire();
    let most = hire.turns.len() as i64;
    let mut parts = vec![];
    let mut sum = 0_i128;
    for m in h.marks.iter().filter(|m| m.n <= most) {
        let now = hire.turn((m.n - 1).max(0) as usize, &h.cuts(m.n));
        if let Some(d) = hire.drift(m, &now).filter(|d| *d != 0) {
            parts.push((m.n, i64::try_from(d).map_err(|_| user("error.failed"))?));
            sum = sum.saturating_add(d);
        }
    }
    if parts.is_empty() {
        return Err(user("error.no_drift"));
    }
    let n = (1..=most).find(|n| h.mark(*n).is_none()).ok_or_else(|| user("error.no_turn"))?;
    let which = parts.iter().map(|p| p.0.to_string()).collect::<Vec<_>>().join(", ");
    let why: String = by.t("cut.carry_why", &[("n", which)]).chars().take(WHY).collect();
    for (from, d) in &parts {
        c.execute("UPDATE turns SET carried = carried + ?3 WHERE contract = ?1 AND n = ?2", params![id, from, d])?;
    }
    let carries: Vec<Value> = parts.iter().map(|(n, d)| json!({ "n": n, "carried": d.to_string() })).collect();
    let amount = num::money(-sum, h.digits());
    c.execute("INSERT INTO cuts (contract, n, kind, amount, why, carries, at) VALUES (?1, ?2, 'other', ?3, ?4, ?5, ?6)", params![id, n, amount, why, json!(carries).to_string(), now_ms()])?;
    let cut = c.last_insert_rowid();
    by.note(c, id, &format!("turns/{n}/cut"), "", &format!("{amount} {why}"))?;
    touched(c, id)?;
    with_undo(c, id, json!({ "method": "turn.uncut", "args": { "id": id, "cut": cut } }))
}

/// Removes what was kept of an installment there is no longer, or puts it back with `was`.
pub fn forget(c: &Connection, id: i64, n: i64, was: &Value, by: &By) -> Rpc {
    let h = have(c, id)?;
    if was.is_object() {
        let m = &was["mark"];
        if let Some(state @ ("done" | "paid")) = m["state"].as_str() {
            put_mark(c, id, n, state, &m["kept"], carried(m), m["at"].as_i64().unwrap_or_else(now_ms))?;
        }
        for x in was["cuts"].as_array().into_iter().flatten() {
            let kind = if x["kind"] == "offhire" { "offhire" } else { "other" };
            c.execute("INSERT INTO cuts (contract, n, kind, amount, why, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![id, n, kind, text(x, "amount"), text(x, "why"), now_ms()])?;
        }
        touched(c, id)?;
        return with_undo(c, id, json!({ "method": "turn.forget", "args": { "id": id, "n": n } }));
    }
    if n <= h.hire().turns.len() as i64 {
        return Err(user("error.turn_there"));
    }
    let undo = json!({ "mark": h.mark(n).map(back), "cuts": h.cuts(n).iter().map(|x| json!({ "kind": x.kind, "amount": x.amount, "why": x.why })).collect::<Vec<_>>() });
    for x in h.cuts(n) {
        uncarry(c, id, x)?;
    }
    c.execute("DELETE FROM turns WHERE contract = ?1 AND n = ?2", params![id, n])?;
    c.execute("DELETE FROM cuts WHERE contract = ?1 AND n = ?2", params![id, n])?;
    let state = h.mark(n).map(|m| by.t(&format!("turn.{}", m.state), &[])).unwrap_or_default();
    by.note(c, id, &format!("turns/{n}"), &state, "")?;
    touched(c, id)?;
    with_undo(c, id, json!({ "method": "turn.forget", "args": { "id": id, "n": n, "back": undo } }))
}
