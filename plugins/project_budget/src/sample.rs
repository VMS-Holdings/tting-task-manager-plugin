//! What the plugin starts with, and the made-up projects to look around in. The days lie between the first day of the year and today.
use crate::app::Env;
use crate::book::{Base, IN, OUT};
use crate::edit::{add_fund, ensure, paths, usage, wipe};
use crate::journal::{Pen, next_no, stop};
use crate::rpc::{Out, Rpc, now_ms, user};
use crate::views::{currency, flag};
use crate::db;
use chrono::{Duration, Local, NaiveDate, TimeZone};
use rusqlite::Connection;
use serde_json::{Value, json};

/// Places in `seed.funds`, `seed.out` and `seed.in`.
const GRANT: usize = 0;
const OWN: usize = 1;
const GIFT: usize = 2;
const TRADE: usize = 3;
const PROGRAM: usize = 0;
const TEACHER: usize = 1;
const MATERIAL: usize = 2;
const PROMOTE: usize = 3;
const RENT: usize = 4;
const SUPPLY: usize = 5;
const MACHINE: usize = 6;
const CARE: usize = 0;
const CAFE: usize = 1;
const FESTIVAL: usize = 2;

/// Project, item, fund, amount.
const BUDGET: [(usize, usize, usize, i64); 11] = [
    (CARE, PROGRAM, GIFT, 16_000_000),
    (CARE, TEACHER, GRANT, 24_000_000),
    (CARE, RENT, GRANT, 12_000_000),
    (CARE, SUPPLY, OWN, 1_800_000),
    (CAFE, MATERIAL, TRADE, 18_000_000),
    (CAFE, MACHINE, GRANT, 9_000_000),
    (CAFE, RENT, OWN, 8_400_000),
    (CAFE, SUPPLY, OWN, 600_000),
    (FESTIVAL, PROGRAM, GRANT, 10_000_000),
    (FESTIVAL, PROMOTE, GIFT, 3_000_000),
    (FESTIVAL, TEACHER, GIFT, 4_000_000),
];
const INCOME: [(usize, usize, usize, i64); 8] = [
    (CARE, 0, GRANT, 36_000_000),
    (CAFE, 0, GRANT, 9_000_000),
    (FESTIVAL, 0, GRANT, 10_000_000),
    (CARE, 1, GIFT, 16_000_000),
    (FESTIVAL, 1, GIFT, 7_000_000),
    (CARE, 2, OWN, 1_800_000),
    (CAFE, 2, OWN, 9_000_000),
    (CAFE, 3, TRADE, 18_000_000),
];

struct Paper {
    /// Hundredths of the way from the first day to today.
    at: i64,
    cell: (usize, usize, usize),
    amount: i64,
    what: &'static str,
    vendor: &'static str,
}

const fn paper(at: i64, cell: (usize, usize, usize), amount: i64, what: &'static str, vendor: &'static str) -> Paper {
    Paper { at, cell, amount, what, vendor }
}

/// The orders, each with its payment and whether it is done.
/// The paper, its first payment (days after, amount, note), and whether it is closed.
type Ordered = (Paper, Option<(i64, i64, &'static str)>, bool);
const ORDERS: [Ordered; 5] = [
    (paper(46, (CARE, PROGRAM, GIFT), 4_000_000, "tent", "v_tent"), Some((50, 1_500_000, "tent_pay")), false),
    (paper(66, (CARE, PROGRAM, GIFT), 2_500_000, "kit", "v_kit"), None, false),
    (paper(68, (CAFE, MACHINE, GRANT), 6_600_000, "machine", "v_machine"), Some((72, 3_300_000, "machine_pay")), false),
    (paper(78, (FESTIVAL, PROMOTE, GIFT), 1_200_000, "banner", "v_banner"), None, false),
    (paper(20, (CARE, SUPPLY, OWN), 500_000, "chair", "v_chair"), Some((24, 420_000, "chair_pay")), true),
];

const SPENDS: [Paper; 12] = [
    paper(38, (CARE, PROGRAM, GIFT), 5_000_000, "camp", "v_camp"),
    paper(35, (CARE, TEACHER, GRANT), 7_200_000, "teacher_1", "v_teacher"),
    paper(85, (CARE, TEACHER, GRANT), 7_200_000, "teacher_2", "v_teacher"),
    paper(12, (CARE, RENT, GRANT), 9_000_000, "rent", "v_rent"),
    paper(30, (CARE, SUPPLY, OWN), 640_000, "supply", "v_supply"),
    paper(40, (CAFE, MATERIAL, TRADE), 11_300_000, "beans", "v_machine"),
    // Money that came back.
    paper(44, (CAFE, MATERIAL, TRADE), -300_000, "beans_back", "v_machine"),
    paper(14, (CAFE, RENT, OWN), 6_300_000, "cafe_rent", "v_cafe_rent"),
    paper(55, (CAFE, SUPPLY, OWN), 210_000, "cafe_supply", "v_supply"),
    paper(70, (FESTIVAL, PROGRAM, GRANT), 4_100_000, "stage", "v_stage"),
    paper(60, (FESTIVAL, PROMOTE, GIFT), 2_250_000, "poster", "v_banner"),
    paper(74, (FESTIVAL, TEACHER, GIFT), 1_500_000, "host", "v_host"),
];

/// The five funds and the currency, in the language of the first visit. A ledger always keeps at least one fund.
pub fn begin(c: &mut Connection, env: &Env) -> Out<()> {
    if db::count(c, "SELECT EXISTS (SELECT 1 FROM funds)", [])? == 1 {
        return Ok(());
    }
    let tx = c.transaction()?;
    if db::count(&tx, "SELECT EXISTS (SELECT 1 FROM funds)", [])? == 0 {
        let pen = Pen::new(&tx);
        for name in &paths(env, "seed.funds") {
            add_fund(&pen, &Base::load(&tx)?, &name[0], false)?;
        }
        db::put_setting(&tx, "currency", &json!(currency(&tx, &env.lang)?))?;
        // Nobody did this, so there is nothing to take back.
        tx.execute("DELETE FROM journal", [])?;
    }
    Ok(tx.commit()?)
}

fn word(env: &Env, key: &str) -> String {
    env.texts.t(&env.lang, &format!("sample.{key}"), &[])
}

/// A name nobody uses yet: `name`, `name 2`, …
fn free(name: String, taken: impl Fn(&str) -> bool) -> String {
    let others = (2..).map(|n| format!("{name} {n}"));
    std::iter::once(name.clone()).chain(others).find(|n| !taken(n)).unwrap_or(name)
}

pub fn load(pen: &Pen, env: &Env, today: &str) -> Rpc {
    let c = pen.c;
    let base = Base::load(c)?;
    let year: i64 = today.get(..4).and_then(|y| y.parse().ok()).ok_or_else(|| user("error.failed"))?;
    if base.projects.iter().any(|p| p.sample) {
        return Ok(json!({ "added": false, "project": 0, "year": year }));
    }
    let first = NaiveDate::from_ymd_opt(year as i32, 1, 1).unwrap_or_default();
    let past = NaiveDate::parse_from_str(today, "%Y-%m-%d").map_or(0, |d| (d - first).num_days());
    let day = |at: i64| (first + Duration::days(past * at / 100)).to_string();

    let mut funds = vec![];
    for name in paths(env, "seed.funds").iter().take(TRADE + 1) {
        let base = Base::load(c)?;
        funds.push(match base.funds.iter().find(|f| f.name == name[0]) {
            Some(f) => f.id,
            None => add_fund(pen, &base, &name[0], true)?,
        });
    }
    let make = |side: &str, key: &str| paths(env, key).iter().map(|p| ensure(pen, side, p, true, true)).collect::<Out<Vec<i64>>>();
    let (outs, ins) = (make(OUT, "seed.out")?, make(IN, "seed.in")?);
    if (outs.len(), ins.len(), funds.len()) != (MACHINE + 1, 4, TRADE + 1) {
        return Err(user("error.failed"));
    }
    let mut projects = vec![];
    for key in ["care", "cafe", "festival"] {
        let name = free(word(env, key), |n| base.projects.iter().any(|p| p.name == n));
        let pos = db::count(c, "SELECT coalesce(max(pos), 0) + 1 FROM projects", [])?;
        projects.push(pen.insert("projects", json!({ "name": name, "start_month": 1, "pos": pos, "sample": true }))?);
    }

    for (items, rows) in [(&outs, &BUDGET[..]), (&ins, &INCOME[..])] {
        for (p, x, f, v) in rows {
            pen.insert("budgets", json!({ "project": projects[*p], "year": year, "account": items[*x], "fund": funds[*f], "amount": v * 100, "sample": true }))?;
        }
    }
    let noon = |d: &str| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok().and_then(|d| Local.from_local_datetime(&d.and_hms_opt(12, 0, 0)?).earliest()).map_or_else(now_ms, |t| t.timestamp_millis());
    let gift = |v: i64| vec![(outs[PROGRAM], GIFT, v), (ins[1], GIFT, v)];
    let swap = vec![(outs[MATERIAL], TRADE, -1_000_000), (outs[SUPPLY], TRADE, 1_000_000)];
    for (n, p, kind, at, ok, lines) in [(1, CARE, "adjust", 20, true, gift(2_000_000)), (3, CAFE, "move", 36, true, swap), (2, CARE, "adjust", 84, false, gift(3_000_000))] {
        let on = day(at);
        let mut row = json!({ "project": projects[p], "year": year, "kind": kind, "title": word(env, &format!("change_{n}")), "reason": word(env, &format!("change_{n}_why")), "made": noon(&on), "sample": true });
        if ok {
            (row["status"], row["approved_on"], row["approve_note"]) = (json!("ok"), json!(on), json!(word(env, &format!("change_{n}_note"))));
        }
        let id = pen.insert("changes", row)?;
        for (account, f, v) in lines {
            pen.insert("change_lines", json!({ "change": id, "account": account, "fund": funds[f], "amount": v * 100 }))?;
        }
    }
    let row = |(p, x, f): (usize, usize, usize), at: i64, v: i64, what: &str, vendor: &str| {
        json!({ "project": projects[p], "year": year, "account": outs[x], "fund": funds[f], "day": day(at), "amount": v.abs() * 100, "what": word(env, what), "vendor": word(env, vendor), "sample": true })
    };
    let mut paid: Vec<(i64, usize, Value)> = SPENDS.iter().map(|x| (x.at, x.cell.0, { let mut r = row(x.cell, x.at, x.amount, x.what, x.vendor); r["refund"] = json!(x.amount < 0); r })).collect();
    for (o, pay, done) in &ORDERS {
        let mut r = row(o.cell, o.at, o.amount, o.what, o.vendor);
        r["status"] = json!(if *done { "closed" } else { "open" });
        let id = pen.insert("orders", r)?;
        if let Some((at, v, what)) = pay {
            let mut r = row(o.cell, *at, *v, what, o.vendor);
            r["order_id"] = json!(id);
            paid.push((*at, o.cell.0, r));
        }
    }
    paid.sort_by_key(|(at, ..)| *at);
    for (_, p, mut r) in paid {
        r["no"] = json!(next_no(c, projects[p], year)?);
        pen.insert("spends", r)?;
    }
    Ok(json!({ "added": true, "project": 0, "year": year }))
}

/// Rows the person put into the made-up projects.
pub fn own(c: &Connection) -> Out<i64> {
    let of = |t: &str| format!("(SELECT count(*) FROM {t} x JOIN projects p ON p.id = x.project WHERE p.sample AND NOT x.sample)");
    Ok(db::count(c, &format!("SELECT {}", ["budgets", "changes", "orders", "spends"].map(of).join(" + ")), [])?)
}

/// Items and funds the person's own projects use stay, and are the person's from then on.
pub fn clear(pen: &Pen, a: &Value) -> Rpc {
    let c = pen.c;
    let base = Base::load(c)?;
    let n = own(c)?;
    if n > 0 && !flag(a, "force") {
        return Err(stop(json!({ "stop": "own", "n": n })));
    }
    for p in base.projects.iter().filter(|p| p.sample) {
        wipe(pen, p.id)?;
    }
    for x in base.accounts.iter().rev().filter(|x| x.sample) {
        let under = db::count(c, "SELECT count(*) FROM accounts WHERE parent = ?1", [x.id])?;
        if under == 0 && usage(c, "account", x.id)?.is_empty() {
            pen.delete("accounts", x.id)?;
        } else {
            pen.update("accounts", x.id, json!({ "sample": false }), false)?;
        }
    }
    for f in base.funds.iter().filter(|f| f.sample) {
        if usage(c, "fund", f.id)?.is_empty() && db::count(c, "SELECT count(*) FROM funds", [])? > 1 {
            pen.delete("funds", f.id)?;
        } else {
            pen.update("funds", f.id, json!({ "sample": false }), false)?;
        }
    }
    Ok(json!({}))
}
