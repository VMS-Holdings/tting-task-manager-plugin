//! The tools that only look. Amounts are in the usual notation of their currency, and what is left of a loan is above zero.
use crate::app::{App, Ctx};
use crate::changes::{self, Changes, Fact, Part, ending_soon, old_values};
use crate::dec::{self, Dec};
use crate::items::{Item, Kind, Mode, Vals, same};
use crate::money::{self, CURRENCIES, places};
use crate::records::{self, Book, Record};
use crate::rpc::{Out, Rpc, opt};
use crate::sums::{self, Rates, Sums};
use crate::tools::{MOST, tell};
use crate::{budget, day, db, look, sample};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub fn plain(minor: i64, cur: &str) -> Value {
    dec::json(dec::major(minor, places(cur)))
}

fn pct(d: Option<Dec>) -> Value {
    d.map_or(Value::Null, dec::json)
}

pub fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

/// The numbers of an item now or on a recorded day.
fn numbers(out: &mut Value, i: &Item, v: &Vals, rates: &Rates) {
    let money = |n: Option<i64>| n.map(|n| plain(n, &i.cur));
    if i.kind != Kind::Invest {
        out["amount"] = json!(money(v.amount));
        return;
    }
    out["counted_by"] = json!(if v.mode == Some(Mode::Units) { "qty" } else { "total" });
    (out["qty"], out["avg_price"], out["price"]) = (pct(v.qty), pct(v.avg), pct(v.price));
    (out["cost"], out["value"]) = (json!(money(v.cost(i.places()))), json!(money(v.market(i.places()))));
    out["gain"] = match sums::gain(v, &i.cur, rates) {
        Ok(g) => json!({ "amount": plain(g.own, &i.cur), "percent": dec::json(g.pct) }),
        Err(why) => json!(if why == "no_price" { "unknown: no price now, counted with its cost" } else { "unknown: the cost is not known" }),
    };
}

pub fn item(i: &Item, book: &Book, sums: &Sums, today: NaiveDate) -> Value {
    let own = i.worth();
    let base = book.rates.base(own, &i.cur);
    let mut out = json!({ "id": i.id, "kind": i.kind.id(), "name": i.name, "place": i.place, "memo": i.memo, "currency": i.cur });
    numbers(&mut out, i, &i.vals, &book.rates);
    (out["rate"], out["end_date"]) = (pct(i.rate), json!(i.end_date.map(day::write)));
    (out["checked_on"], out["checked_days_ago"], out["sample"]) = (json!(day::write(i.checked_on)), json!((today - i.checked_on).num_days()), json!(i.sample));
    if let Some(d) = i.closed_on {
        (out["closed_on"], out["value_when_closed"]) = (json!(day::write(d)), json!(i.closed_value.map(|n| plain(n, &i.cur))));
    } else {
        out["in_base_currency"] = json!(base.map(|n| plain(n, &book.rates.base)));
        out["percent_of_assets"] = pct(base.filter(|_| i.kind != Kind::Loan).and_then(|b| dec::percent(b, sums.assets, 1)));
    }
    out
}

pub fn summary(ctx: &Ctx, c: &Connection) -> Rpc {
    let book = Book::read(c, &ctx.lang)?;
    let (s, base) = (book.sums(), book.rates.base.clone());
    let n = |x: i64| plain(x, &base);
    let by_kind: Vec<Value> = s.by_kind.iter().map(|(k, x)| json!({ "kind": k, "sum": n(*x), "percent_of_assets": pct(dec::percent(*x, s.assets, 1).filter(|_| *k != "loan")) })).collect();
    let mut places: BTreeMap<&str, (i64, i64)> = BTreeMap::new();
    for (i, x) in book.open().filter_map(|i| book.rates.base(i.worth(), &i.cur).map(|x| (i, x))) {
        let at = places.entry(&i.place).or_default();
        if i.kind == Kind::Loan { at.1 += x } else { at.0 += x }
    }
    let by_place: Vec<Value> = places.iter().map(|(p, (a, l))| json!({ "place": p, "assets": n(*a), "loans": n(*l), "percent_of_assets": pct(dec::percent(*a, s.assets, 1)) })).collect();
    let named = |i: &Item, more: Value| json!({ "id": i.id, "name": i.name, "about": more });
    let left_out: Vec<Value> = book.open().filter(|i| book.rates.get(&i.cur).is_none()).map(|i| named(i, json!(format!("no exchange rate for {}", i.cur)))).collect();
    let at_cost: Vec<Value> = book.open().filter(|i| i.kind == Kind::Invest && i.vals.market(i.places()).is_none()).map(|i| named(i, json!("no price now, counted with its cost"))).collect();
    let old: Vec<Value> = old_values(&book, ctx.today).iter().map(|(i, d)| json!({ "id": i.id, "name": i.name, "checked_on": day::write(i.checked_on), "days_ago": d })).collect();
    let soon: Vec<Value> =
        ending_soon(&book, ctx.today).iter().map(|(i, d)| json!({ "id": i.id, "name": i.name, "end_date": i.end_date.map(day::write), "in_days": d, "amount": plain(i.worth(), &i.cur), "currency": i.cur })).collect();
    let rates: Vec<Value> = book.rates.of.iter().map(|(cur, d)| json!({ "currency": cur, "rate": dec::json(*d), "written_on": book.rates_on.get(cur) })).collect();
    let gain = (s.invests > 0).then(|| json!({ "amount": s.gain().map(n), "percent": pct(s.gain_pct()), "investments_left_out": s.skipped }));
    let interest = (s.with_interest > 0).then(|| json!({ "amount": n(s.interest), "loans_without_a_rate": s.interest_missing }));
    done(format!("Net worth {}.", money::show(s.net(), &base, &ctx.lang)), json!({
        "today": day::write(ctx.today), "base_currency": base, "net_worth": n(s.net()), "assets": n(s.assets), "loans": n(s.loans), "by_kind": by_kind, "by_place": by_place,
        "investment_gain": gain, "monthly_interest": interest, "left_out_of_sums": left_out, "counted_with_cost": at_cost, "old_values": old, "ending_soon": soon, "rates": rates,
        "items": book.open().count(), "amounts_hidden": db::setting(c, "hide")? == true, "sample": sample::count(c)?.0 > 0 }))
}

pub fn items(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let book = Book::read(c, &ctx.lang)?;
    let sums = book.sums();
    let kind = opt(args, "kind").map(|k| Kind::read(&k).ok_or_else(|| tell("`kind` must be cash, invest, other or loan"))).transpose()?;
    let status = opt(args, "status").unwrap_or_else(|| "open".into());
    if !["open", "closed", "all"].contains(&status.as_str()) {
        return Err(tell("`status` must be open, closed or all"));
    }
    let has = |text: &str, key: &str| opt(args, key).is_none_or(|w| w.split_whitespace().all(|w| same(text).contains(&same(w))));
    let mut found: Vec<&Item> = book
        .items
        .iter()
        .filter(|i| kind.is_none_or(|k| k == i.kind) && (status == "all" || (status == "open") == i.open()) && has(&i.place, "place") && has(&i.name, "text"))
        .collect();
    found.sort_by_key(|i| (std::cmp::Reverse(book.rates.base(i.worth(), &i.cur)), i.id));
    let skip = args["skip"].as_u64().unwrap_or(0) as usize;
    let some: Vec<Value> = found.iter().skip(skip).take(MOST).map(|i| item(i, &book, &sums, ctx.today)).collect();
    let more = found.len().saturating_sub(skip + some.len());
    done(format!("{} items{}.", some.len(), if more > 0 { format!(", {more} more left out") } else { String::new() }), json!({ "base_currency": book.rates.base, "items": some, "more": more }))
}

pub fn rates(ctx: &Ctx, c: &Connection) -> Rpc {
    let book = Book::read(c, &ctx.lang)?;
    let used = |cur: &str| book.open().filter(|i| i.cur == cur).count();
    let some = CURRENCIES.into_iter().filter(|cur| *cur != book.rates.base).map(|cur| (cur, book.rates.of.get(cur), used(cur))).filter(|x| x.1.is_some() || x.2 > 0);
    let all: Vec<Value> = some.map(|(cur, d, n)| json!({ "currency": cur, "rate": pct(d.copied()), "written_on": book.rates_on.get(cur), "items": n })).collect();
    done(format!("{} foreign currencies.", all.len()), json!({ "base_currency": book.rates.base, "rates": all }))
}

fn recorded<'a>(d: &str, key: &str, records: &'a [Record]) -> Out<&'a Record> {
    records.iter().find(|r| day::write(r.date) == d).ok_or_else(|| tell(format!("There is no record of `{key}` {d}. It must be a day of net_worth_history, as YYYY-MM-DD.")))
}

pub fn history(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let book = Book::read(c, &ctx.lang)?;
    let base = &book.rates.base;
    let records = records::all(c, base)?;
    let one = |r: &Record| {
        let s = book.sums_of(r);
        json!({ "date": day::write(r.date), "net_worth": plain(s.net(), base), "assets": plain(s.assets, base), "loans": plain(s.loans, base), "investment_gain": s.gain().map(|g| plain(g, base)) })
    };
    if let Some(d) = opt(args, "date") {
        let r = recorded(&d, "date", &records)?;
        let mut record = one(r);
        record["items"] = r.vals.iter().filter_map(|(id, v)| book.item(*id).map(|i| (i, v))).map(|(i, v)| {
            let mut out = json!({ "id": i.id, "kind": i.kind.id(), "name": i.name, "place": i.place, "currency": i.cur });
            numbers(&mut out, i, v, &r.rates);
            out["in_base_currency"] = json!(r.rates.base(v.worth(i.places()), &i.cur).map(|n| plain(n, base)));
            out
        }).collect();
        record["rates"] = r.rates.of.iter().map(|(cur, d)| json!({ "currency": cur, "rate": dec::json(*d) })).collect();
        return done(format!("The record of {d}."), json!({ "base_currency": base, "record": record }));
    }
    let before = opt(args, "before").map(|d| day::read(&d).ok_or_else(|| tell("`before` must be a day as YYYY-MM-DD"))).transpose()?;
    let found: Vec<&Record> = records.iter().rev().filter(|r| before.is_none_or(|d| r.date < d)).collect();
    let some: Vec<Value> = found.iter().take(MOST).map(|r| one(r)).collect();
    done(format!("{} records.", some.len()), json!({ "base_currency": base, "more": found.len() - some.len(), "records": some }))
}

/// The explanation the person has on the screen.
fn on_screen(look: &Value) -> Value {
    let said: Vec<&Value> = look["cards"].as_array().into_iter().flatten().map(|c| &c["sentence"]).collect();
    if look.is_null() { Value::Null } else { json!({ "headline": look["headline"], "sentences": said, "outdated": look["changed"] }) }
}

fn fact(f: &Fact, base: &str) -> Value {
    let rows: Vec<Value> = f.rows.iter().map(|r| json!({ "id": r.id, "name": r.name, "amount": r.sum.map(|n| plain(n, base)), "days": r.days, "role": r.role })).collect();
    let rates: Vec<Value> = f.rates.iter().map(|(cur, a, b)| json!({ "currency": cur, "from": dec::json(*a), "to": dec::json(*b) })).collect();
    json!({ "fact": f.kind, "amount": f.sum.map(|n| plain(n, base)), "count": f.n, "items": rows, "rates": rates })
}

pub fn changes(app: &App, ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let book = Book::read(c, &ctx.lang)?;
    let base = &book.rates.base;
    let records = records::all(c, base)?;
    let date = |k: &str| opt(args, k).map(|d| recorded(&d, k, &records).map(|r| r.date)).transpose();
    let Some((a, b)) = changes::pick(&records, date("from")?, date("to")?)? else {
        return done("There are no two records to compare yet.", json!({ "records": records.len() }));
    };
    let ch = Changes::new(&book, a, b);
    let part = |p: Part| {
        let rows: Vec<Value> = ch
            .rows_of(p)
            .iter()
            .map(|(i, s, sum)| json!({ "id": i.id, "name": i.name, "place": i.place, "amount": plain(*sum, base), "how": s.how, "cost_unknown": p == Part::Price && s.unsplit }))
            .collect();
        (!rows.is_empty()).then(|| json!({ "part": p.id(), "amount": plain(ch.sum(p), base), "items": rows }))
    };
    let (from, to) = (day::write(a.date), day::write(b.date));
    let budget = budget::read(app, &ch)?;
    let facts = ch.facts(&book, ctx.today);
    let look = look::kept(c, &ch, &facts, budget.as_ref())?;
    let written = budget.map(|x| json!({ "from": x.from, "to": x.to, "income": plain(x.income, base), "expense": plain(x.expense, base), "left": plain(x.left(), base), "read_on": x.read_on }));
    done(format!("{from} to {to}: {}.", money::show(ch.diff(), base, &ctx.lang)), json!({
        "from": from, "to": to, "base_currency": base, "net_worth_before": plain(ch.a_net, base), "net_worth_after": plain(ch.b_net, base), "difference": plain(ch.diff(), base),
        "percent": pct(ch.pct()), "parts": Part::ALL.into_iter().filter_map(part).collect::<Vec<_>>(), "facts": facts.iter().map(|f| fact(f, base)).collect::<Vec<_>>(),
        "household_budget": written, "on_screen": on_screen(&look), "sample": sample::count(c)?.0 > 0 }))
}
