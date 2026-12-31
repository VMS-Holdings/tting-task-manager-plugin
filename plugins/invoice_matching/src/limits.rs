//! How much more than the order is still fine, the base currency, and whether AI reads.
use crate::model::Limits;
use crate::num::{self, Dec, money_text};
use crate::recheck::{self, Touch};
use crate::suppliers;
use crate::world;
use plugin_kit::db::count;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, json};

fn locked(c: &Connection) -> Out<bool> {
    Ok(count(c, "SELECT EXISTS (SELECT 1 FROM costs WHERE sample = 0)", [])? > 0)
}

pub fn get(c: &Connection) -> Rpc {
    let l = world::limits(c)?;
    Ok(json!({ "price_percent": l.price.to_string(), "amount_how": l.how, "amount_percent": l.percent.to_string(), "amount_money": money_text(l.money.into(), &l.base), "base": l.base, "ai": l.ai,
        "base_locked": locked(c)? }))
}

/// What is not sent stays.
fn parsed(c: &Connection, args: &Value) -> Out<Limits> {
    let mut l = world::limits(c)?;
    let text = |k: &str| args[k].as_str().map(String::from).or_else(|| args[k].is_number().then(|| args[k].to_string()));
    let percent = |t: String| -> Out<Dec> {
        let d = num::read(&t).map_or(if t.trim().is_empty() { Some(Dec::ZERO) } else { None }, |s| Some(s.value)).ok_or_else(|| user("error.percent"))?.trim();
        if d.is_neg() || d > Dec::int(100) || d.scale() > 3 { Err(user("error.percent")) } else { Ok(d) }
    };
    if let Some(t) = text("price_percent") {
        l.price = percent(t)?;
    }
    if let Some(t) = text("amount_percent") {
        l.percent = percent(t)?;
    }
    if let Some(how) = text("amount_how").filter(|h| ["percent", "money", "both"].contains(&h.as_str())) {
        l.how = how;
    }
    if let Some(t) = text("base") {
        let new = suppliers::currency(&t)?;
        if new.is_empty() {
            return Err(user("error.currency"));
        }
        if new != l.base {
            if locked(c)? {
                return Err(user("error.base_locked"));
            }
            l.money = num::money_dec(l.money.into(), &l.base).minor(num::digits(&new)).and_then(|n| i64::try_from(n).ok()).unwrap_or(0);
            l.base = new;
        }
    }
    if let Some(t) = text("amount_money") {
        l.money = num::typed(&t, |s| num::money(s, &l.base))?.unwrap_or(0);
        if l.money < 0 {
            return Err(user("error.number"));
        }
    }
    if let Some(on) = args["ai"].as_bool() {
        l.ai = Some(on);
    }
    Ok(l)
}

pub fn attempt(c: &Connection, args: &Value) -> Rpc {
    let l = parsed(c, args)?;
    let rates = if l.base == world::limits(c)?.base { 0 } else { count(c, "SELECT count(*) FROM invoices WHERE rate IS NOT NULL", [])? };
    Ok(json!({ "changes": recheck::would_change(c, &l)?, "rates": rates }))
}

pub fn save(c: &Connection, args: &Value) -> Rpc {
    let (l, was) = (parsed(c, args)?, world::limits(c)?);
    if l == was {
        return Ok(json!({}));
    }
    let every = Limits { ai: was.ai, ..l.clone() } != was;
    recheck::around(c, Touch { all: every, ..Touch::default() }, |c| {
        if l.base != was.base {
            c.execute("UPDATE invoices SET rate = NULL, rate_date = NULL, rev = rev + 1 WHERE rate IS NOT NULL", [])?;
            // Only the sample has costs here: amounts keep their number in the new smallest unit.
            let (from, to) = (num::digits(&was.base), num::digits(&l.base));
            let (times, by) = (10i64.pow(to.saturating_sub(from)), 10i64.pow(from.saturating_sub(to)));
            c.execute("UPDATE costs SET first = first * ?1 / ?2, revised = revised * ?1 / ?2, before = before * ?1 / ?2", params![times, by])?;
        }
        world::put_limits(c, &l)?;
        Ok(((), Touch::default()))
    })?;
    Ok(json!({}))
}
