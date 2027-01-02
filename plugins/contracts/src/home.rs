//! What the frame and the first screen show, and the other parties.
use crate::app::Cx;
use crate::contracts::{self, Contract, cents, from_cents, party_key, status};
use crate::db::{count, one, rev};
use crate::rpc::{Out, Rpc, s, user};
use crate::{dates, fields, jobs, settings, works};
use chrono::{Datelike, NaiveDate};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Lines of a card at its largest size.
const GLANCED: usize = 20;

/// Contracts to look at before they count: read ones and ones that could not be read.
fn waiting(x: &Cx) -> Out<i64> {
    Ok(count(x.c, "SELECT count(*) FROM contracts WHERE state IN ('wait', 'fail')", [])?)
}

fn state(x: &Cx) -> Rpc {
    let (reviews, drafts) = (count(x.c, "SELECT count(*) FROM reviews", [])?, count(x.c, "SELECT count(*) FROM drafts", [])?);
    let first = reviews + drafts + count(x.c, "SELECT count(*) FROM contracts", [])? == 0;
    Ok(json!({ "rev": rev(x.c)?, "first": first, "sample": settings::samples(x)?, "today": dates::iso(x.today), "currency": settings::currency(x)?, "country": settings::country(x)?,
        "folders": fields::folders(x)?, "types": fields::types(x)?, "fields": fields::all(x)?.iter().map(fields::Field::json).collect::<Vec<_>>(),
        "wait": waiting(x)?, "works": works::waiting(x)?, "reviews": reviews, "drafts": drafts, "jobs": jobs::running(x.c)? }))
}

/// The biggest first; what is over `most` goes together. `id` is null there.
fn shares(x: &Cx, mut all: Vec<Value>, most: usize) -> Vec<Value> {
    all.retain(|v| v["n"] != 0);
    all.sort_by_key(|v| std::cmp::Reverse(v["n"].as_i64()));
    if all.len() > most {
        let n: i64 = all.split_off(most).iter().filter_map(|v| v["n"].as_i64()).sum();
        all.push(json!({ "id": null, "name": x.t("srv1.others", &[]), "n": n, "tone": 6 }));
    }
    all
}

/// Contracts that still end, the nearest first.
fn ending<'a>(x: &Cx, all: &'a [Contract]) -> Vec<(NaiveDate, &'a Contract)> {
    let mut soon: Vec<_> = all.iter().filter(|c| c.state == "ok" && !c.ended).filter_map(|c| Some((c.date("ends").filter(|d| *d >= x.today)?, c))).collect();
    soon.sort_by(|a, b| (a.0, &a.1.name, a.1.id).cmp(&(b.0, &b.1.name, b.1.id)));
    soon
}

/// What the cards on the desktop show. Others see a desktop too, so contracts go there by their type, without a name, a party or an amount.
fn glance(x: &Cx) -> Rpc {
    let all = contracts::all(x)?;
    let types = fields::types(x)?;
    let type_of = |id: i64| types.iter().find(|t| t["id"] == id).map(|t| t["name"].clone());
    let waiting_for = works::call(x, "works.list", &json!({ "tab": "wait", "sort": "due" }))?;
    let row = |w: &Value| {
        let c = all.iter().find(|c| w["contract"] == c.id)?;
        Some(json!({ "id": w["id"], "kind": w["kind"], "type": type_of(c.type_), "due": w["due"], "dleft": w["dleft"] }))
    };
    let works: Vec<Value> = waiting_for["rows"].as_array().into_iter().flatten().take(GLANCED).filter_map(row).collect();
    let soon = ending(x, &all);
    let ends: Vec<Value> = soon.iter().take(GLANCED).map(|(d, c)| json!({ "id": c.id, "type": type_of(c.type_), "ends": dates::iso(*d), "dleft": dates::left(x.today, *d) })).collect();
    Ok(json!({ "rev": rev(x.c)?, "today": dates::iso(x.today), "first": all.is_empty(), "wait": waiting(x)?, "works": works, "works_total": waiting_for["wait"], "next": waiting_for["next"]["date"], "ends": ends, "ends_total": soon.len() }))
}

fn home(x: &Cx) -> Rpc {
    let all: Vec<Contract> = contracts::all(x)?.into_iter().filter(|c| c.state == "ok").collect();
    let broken = || user("error.failed");
    let (first, last) = dates::month_ends(x.today.year(), x.today.month()).ok_or_else(broken)?;
    let in_month = |c: &&Contract, key: &str| c.date(key).is_some_and(|d| first <= d && d <= last);
    let signed: Vec<&Contract> = all.iter().filter(|c| in_month(c, "signed")).collect();
    let own = settings::currency(x)?;
    let amounts: Vec<_> = signed.iter().filter_map(|c| c.vals.get("amount")).filter_map(|v| Some((v.more["cur"].as_str().unwrap_or(&own), cents(&v.value)?))).collect();
    let mine: Vec<i128> = amounts.iter().filter(|a| a.0 == own).map(|a| a.1).collect();
    let money: Vec<Value> = if mine.is_empty() { vec![] } else { vec![json!({ "cur": own, "sum": from_cents(mine.iter().sum()) })] };
    let tops = fields::folders(x)?;
    let folders = tops.iter().map(|f| json!({ "id": f["id"], "name": f["name"], "n": f["count"] })).collect();
    let types = fields::types(x)?.iter().map(|t| json!({ "id": t["id"], "name": t["name"], "n": t["count"], "tone": t["tone"] })).collect();
    let mut months = vec![];
    for back in (0..6).rev() {
        let day = dates::add_months(first, -back).ok_or_else(broken)?;
        let n = all.iter().filter(|c| c.date("signed").is_some_and(|d| (d.year(), d.month()) == (day.year(), day.month()))).count();
        months.push(json!({ "month": day.format("%Y-%m").to_string(), "n": n }));
    }
    let soon = ending(x, &all);
    let rows: Vec<Value> = soon.iter().take(8).map(|(d, c)| json!({ "id": c.id, "name": c.name, "ends": dates::iso(*d), "dleft": dates::left(x.today, *d) })).collect();
    let sample: Option<i64> = one(x.c, "SELECT min(id) FROM reviews WHERE sample = 1", [], |r| r.get(0))?.flatten();
    Ok(json!({ "all": all.len(), "signed": signed.len(), "ended": all.iter().filter(|c| in_month(c, "ends")).count(), "money": money, "money_others": amounts.len() - mine.len(),
        "wait": waiting(x)?, "works": works::waiting(x)?, "folders": shares(x, folders, 6), "types": shares(x, types, 5), "months": months, "soon": rows, "soon_total": soon.len(), "sample_review": sample }))
}

fn parties(x: &Cx, q: &str) -> Rpc {
    let mut groups: BTreeMap<String, Vec<Contract>> = BTreeMap::new();
    for c in contracts::all(x)?.into_iter().filter(|c| c.state == "ok") {
        groups.entry(party_key(c.val("party"))).or_default().push(c);
    }
    let q = party_key(q);
    let own = settings::currency(x)?;
    let mut rows = vec![];
    for (key, list) in groups.into_iter().filter(|(k, _)| k.contains(&q)) {
        let mut sums: BTreeMap<String, i128> = BTreeMap::new();
        for v in list.iter().filter_map(|c| c.vals.get("amount")) {
            if let Some(n) = cents(&v.value) {
                *sums.entry(v.more["cur"].as_str().unwrap_or(&own).into()).or_default() += n;
            }
        }
        let mut sums: Vec<(String, i128)> = sums.into_iter().collect();
        sums.sort_by_key(|(cur, _)| *cur != own);
        let ends = list.iter().filter(|c| !c.ended).filter_map(|c| c.date("ends")).filter(|d| *d >= x.today).min();
        let on = list.iter().filter(|c| status(c, x.today) == "on").count();
        rows.push(json!({ "key": key, "name": list.last().map_or("", |c| c.val("party").trim()), "count": list.len(), "on": on,
            "sums": sums.iter().map(|(cur, sum)| json!({ "cur": cur, "sum": from_cents(*sum) })).collect::<Vec<_>>(), "ends": ends.map(dates::iso).unwrap_or_default(), "dleft": ends.map(|d| dates::left(x.today, d)) }));
    }
    rows.sort_by_key(|r| (r["key"] == "", std::cmp::Reverse(r["count"].as_u64())));
    Ok(json!({ "rows": rows }))
}

pub fn call(x: &Cx, name: &str, a: &Value) -> Rpc {
    match name {
        "state" => state(x),
        "rev" => Ok(json!({ "rev": rev(x.c)?, "today": dates::iso(x.today), "jobs": jobs::running(x.c)? })),
        "home" => home(x),
        "glance" => glance(x),
        "parties" => parties(x, &s(a, "q")),
        _ => Err(user("error.failed")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::tests::{app, made};

    #[test]
    fn counts_the_month() {
        let a = app("ko");
        let today = chrono::Local::now().date_naive();
        let day = |n: i64| dates::iso(dates::add_days(today, n).unwrap());
        let first = dates::iso(today.with_day(1).unwrap());
        let empty = a.call("home", &json!({})).unwrap();
        assert_eq!((&empty["all"], &empty["money"], &empty["types"], &empty["soon_total"]), (&json!(0), &json!([]), &json!([]), &json!(0)));
        made(&a, "나", &[("signed", &first), ("amount", "0.10"), ("ends", &day(0)), ("party", "모아")]);
        made(&a, "가", &[("signed", &first), ("amount", "0.20"), ("ends", &day(0)), ("party", "모아 ")]);
        made(&a, "금액 없음", &[("signed", &first), ("ends", &day(-40))]);
        let usd = made(&a, "달러", &[("signed", &first)]);
        a.call("contracts.set", &json!({ "id": usd, "key": "amount", "value": "50", "cur": "USD" })).unwrap();
        let h = a.call("home", &json!({})).unwrap();
        assert_eq!((&h["all"], &h["signed"], &h["ended"], &h["money"], &h["money_others"]), (&json!(4), &json!(4), &json!(2), &json!([{ "cur": "KRW", "sum": "0.3" }]), &json!(1)));
        assert_eq!((&h["soon_total"], &h["soon"][0]["name"], &h["soon"][0]["dleft"]), (&json!(2), &json!("가"), &json!(0)));
        assert_eq!((h["months"].as_array().unwrap().len(), &h["months"][5]["n"]), (6, &json!(4)));
        let p = a.call("parties", &json!({ "q": "모아" })).unwrap()["rows"].clone();
        assert_eq!((p.as_array().unwrap().len(), &p[0]["count"], &p[0]["sums"], &p[0]["dleft"]), (1, &json!(2), &json!([{ "cur": "KRW", "sum": "0.3" }]), &json!(0)));
        let all = a.call("parties", &json!({})).unwrap()["rows"].clone();
        assert_eq!((&all[1]["key"], &all[1]["ends"], &all[1]["sums"]), (&json!(""), &json!(""), &json!([{ "cur": "USD", "sum": "50" }])));
        a.write(|x| {
            for n in 0..8 {
                let f = fields::add_folder(x, &format!("분류 {n}"), None)?;
                contracts::add(x, "계약", f, contracts::type_by_key(x, "etc")?, "ok")?;
            }
            Ok(Value::Null)
        })
        .unwrap();
        let h = a.call("home", &json!({})).unwrap();
        assert_eq!((h["folders"].as_array().unwrap().len(), &h["folders"][6]), (7, &json!({ "id": null, "name": "그 밖", "n": 3, "tone": 6 })));
    }
}
