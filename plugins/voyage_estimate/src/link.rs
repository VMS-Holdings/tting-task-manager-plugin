//! Settled demurrage and despatch from the plugin that works out laytime. Shown to choose from, and put in only when the person
//! takes a row.
use chrono::{DateTime, Duration};
use plugin_kit::App;
use plugin_kit::db;
use plugin_kit::now_ms;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};

const PLUGIN: &str = "laytime_demurrage";
const METHOD: &str = "laytime_results";
/// The words the app refuses with, and what a process without an app says.
const NOT_THERE: [&str; 5] = ["is not running", "requires.plugins", "is not in range", "does not provide", "not in the app"];
/// The other side answers for this many days at most.
const DAYS: i64 = 366;

fn day(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms).unwrap_or_default().format("%Y-%m-%d").to_string()
}

/// From a day before the first departure to 60 days after the last one.
fn period(view: &Value) -> (String, String) {
    let calc = &view["calc"]["legs"];
    let times: Vec<i64> = legs(view).flat_map(|l| ["arrive", "sail"].map(|k| calc[l["id"].as_str().unwrap_or_default()][k].as_i64())).flatten().collect();
    let first = times.iter().min().copied().or(view["body"]["start"].as_i64()).unwrap_or_else(now_ms);
    let last = times.iter().max().copied().unwrap_or(first);
    let from = first - Duration::days(1).num_milliseconds();
    let to = (last + Duration::days(60).num_milliseconds()).min(from + Duration::days(DAYS).num_milliseconds());
    (day(from), day(to))
}

fn legs(view: &Value) -> impl Iterator<Item = &Value> {
    view["body"]["legs"].as_array().into_iter().flatten()
}

fn alike(a: &Value, b: &Value) -> bool {
    let plain = |v: &Value| v.as_str().unwrap_or_default().chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    !plain(a).is_empty() && plain(a) == plain(b)
}

fn taken(view: &Value, id: &Value) -> bool {
    legs(view).flat_map(|l| l["laytime"].as_array().into_iter().flatten()).any(|r| r["id"] == *id)
}

fn whole(r: &Value) -> bool {
    !r["id"].is_null()
        && r["amount"].as_i64().is_some_and(|n| n > 0)
        && r["currency"].as_str().is_some_and(|c| c.len() == 3)
        && ["demurrage", "despatch"].contains(&r["kind"].as_str().unwrap_or_default())
}

/// `{state, at, rows}`. `kept`: no answer in time, so these are the ones of `at`. `none`: the plugin is not there.
pub fn list(app: &App, view: &Value) -> Rpc {
    let (from, to) = period(view);
    let key = format!("laytime.{}", view["doc"].as_str().unwrap_or_default());
    let answer = app.host.plugin(PLUGIN, METHOD, json!({ "from": from, "to": to }));
    let c = app.db()?;
    let (state, got) = match answer {
        Ok(v) => {
            // It is the answer of a tool: the rows are in its `result`.
            let rows = if v["result"].is_object() { &v["result"]["rows"] } else { &v["rows"] };
            let rows: Vec<&Value> = rows.as_array().into_iter().flatten().filter(|r| whole(r)).collect();
            let got = json!({ "at": now_ms(), "rows": rows });
            db::put_setting(&c, &key, &got)?;
            db::put_setting(&c, "laytime_at", &got["at"])?;
            ("ok", got)
        }
        Err(e) if NOT_THERE.iter().any(|w| e.contains(w)) => ("none", Value::Null),
        Err(e) => {
            eprintln!("{PLUGIN} not read: {e}");
            let got = db::setting(&c, &key)?;
            (if got.is_null() { "none" } else { "kept" }, got)
        }
    };
    let (ship, no) = (&view["body"]["vessel"]["name"], &view["voyage"]["no"]);
    let mut rows: Vec<Value> = got["rows"].as_array().cloned().unwrap_or_default();
    for r in &mut rows {
        r["same"] = json!(alike(&r["vessel"], ship) && alike(&r["voyage"], no));
        r["taken"] = json!(taken(view, &r["id"]));
    }
    rows.sort_by_key(|r| r["same"] != true);
    Ok(json!({ "state": state, "at": got["at"], "rows": rows }))
}

/// The other side counts in the smallest unit of the currency.
fn minor_digits(cur: &str) -> i32 {
    match cur {
        "BIF" | "CLP" | "DJF" | "GNF" | "ISK" | "JPY" | "KMF" | "KRW" | "PYG" | "RWF" | "UGX" | "VND" | "VUV" | "XAF" | "XOF" | "XPF" => 0,
        "BHD" | "IQD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => 3,
        _ => 2,
    }
}

/// The value of 1 unit of `cur` in the sheet's own currency.
fn worth(body: &Value, cur: &Value) -> f64 {
    cur.as_str().map_or(1.0, |c| body["rates"][c]["rate"].as_f64().unwrap_or(0.0))
}

/// What to put into the voyage for one row at one port, as `[{path, old, new}]`. `rate` is needed when the sheet has none for the
/// currency of the row, and is not used when it has one.
pub fn take(row: &Value, view: &Value, leg: &str, rate: Option<f64>) -> Out<Vec<Value>> {
    if !whole(row) {
        return Err(user("error.no_link"));
    }
    if taken(view, &row["id"]) {
        return Err(user("error.taken"));
    }
    let at = legs(view).find(|l| l["id"] == leg).ok_or_else(|| user("bad.path"))?;
    let (body, code) = (&view["body"], row["currency"].as_str().unwrap_or_default());
    let mut sets = vec![];
    let cur = if body["currency"] == code { Value::Null } else { json!(code) };
    if !cur.is_null() && worth(body, &cur) <= 0.0 {
        let rate = rate.ok_or_else(|| user("bad.no_currency"))?;
        if !rate.is_finite() || rate <= 0.0 {
            return Err(user("bad.rate"));
        }
        sets.push(json!({ "path": format!("rates/{code}"), "old": body["rates"][code], "new": { "rate": rate, "date": day(now_ms()), "by": "hand" } }));
    }
    let amount = row["amount"].as_i64().unwrap_or(0) as f64 / 10f64.powi(minor_digits(code));
    let money = json!({ "v": amount, "cur": cur });
    let name = [&row["vessel"], &row["voyage"], &row["party"]].iter().filter_map(|v| v.as_str()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
    let demurrage = row["kind"] == "demurrage";

    // The party of the row is the owner: we chartered the ship, so demurrage is what we pay and despatch what we get.
    if row["role"] == "owner" {
        let mut other = body["other"].as_array().cloned().unwrap_or_default();
        other.push(json!({ "id": format!("lt{}", plugin_kit::unique()), "name": name, "amount": money, "side": if demurrage { "out" } else { "in" } }));
        sets.push(json!({ "path": "other", "old": body["other"], "new": other }));
    } else {
        let field = if demurrage { "dem" } else { "des" };
        let old = &at["record"][field];
        let earlier = at["laytime"].as_array().into_iter().flatten().any(|r| r["kind"] == row["kind"]) && old["amount"]["v"].is_number();
        let agreed = row["agreed"] == true && (!earlier || old["state"] == "done");
        let sum = if !earlier {
            money.clone()
        } else if old["amount"]["cur"] == cur {
            json!({ "v": old["amount"]["v"].as_f64().unwrap_or(0.0) + amount, "cur": cur })
        } else {
            let mine = if cur.is_null() { 1.0 } else if worth(body, &cur) > 0.0 { worth(body, &cur) } else { rate.unwrap_or(0.0) };
            json!({ "v": old["amount"]["v"].as_f64().unwrap_or(0.0) * worth(body, &old["amount"]["cur"]) + amount * mine, "cur": null })
        };
        sets.push(json!({ "path": format!("legs/{leg}/record/{field}"), "old": old, "new": { "amount": sum, "state": if agreed { json!("done") } else { Value::Null } } }));
    }
    let mut kept = at["laytime"].as_array().cloned().unwrap_or_default();
    kept.push(json!({ "id": row["id"], "name": name, "kind": row["kind"], "amount": money }));
    sets.push(json!({ "path": format!("legs/{leg}/laytime"), "old": at["laytime"], "new": kept }));
    Ok(sets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::tests::view;
    use std::sync::Arc;

    fn row(id: i64) -> Value {
        json!({ "id": id, "vessel": "한빛 스타", "voyage": "2601", "party": "가온 상사", "role": "charterer", "ended_on": "2026-12-30", "kind": "demurrage", "amount": 1250000, "currency": "USD", "agreed": true })
    }

    fn app() -> Arc<App> {
        App::test(crate::app::This, env!("CARGO_MANIFEST_DIR"), "ko")
    }

    #[test]
    fn shows_the_answer_with_this_voyage_first() {
        let (app, view) = (app(), view("voyage:1"));
        app.host.stand_in(|method, p| {
            assert_eq!((method, &p["id"], &p["method"]), ("host.plugins.call", &json!(PLUGIN), &json!(METHOD)));
            let (from, to) = (p["args"]["from"].as_str().unwrap(), p["args"]["to"].as_str().unwrap());
            assert!(from.len() == 10 && to.len() == 10 && from < to);
            let mut other = row(8);
            other["voyage"] = json!("2512");
            Ok(json!({ "summary": "2 settled", "result": { "rows": [other, row(7), { "id": 9, "amount": "x" }], "more": false } }))
        });
        let got = list(&app, &view).unwrap();
        assert_eq!((&got["state"], got["rows"].as_array().unwrap().len()), (&json!("ok"), 2));
        assert_eq!((&got["rows"][0]["id"], &got["rows"][0]["same"], &got["rows"][1]["same"]), (&json!(7), &json!(true), &json!(false)));
    }

    #[test]
    fn a_late_answer_shows_the_last_one_and_a_missing_plugin_nothing() {
        let (app, view) = (app(), view("voyage:1"));
        let late = |_: &str, _: &Value| Err("host.plugins.call timed out".to_string());
        app.host.stand_in(late);
        assert_eq!(list(&app, &view).unwrap()["state"], "none", "there is no earlier answer yet");
        app.host.stand_in(|_, _| Ok(json!({ "result": { "rows": [row(7)] } })));
        let at = list(&app, &view).unwrap()["at"].clone();
        app.host.stand_in(late);
        let kept = list(&app, &view).unwrap();
        assert_eq!((&kept["state"], &kept["at"], &kept["rows"][0]["id"]), (&json!("kept"), &at, &json!(7)));
        for gone in ["laytime_demurrage is not running", "it is not in requires.plugins", "0.0.1 is not in range", "does not provide laytime_results"] {
            app.host.stand_in(move |_, _| Err(gone.to_string()));
            assert_eq!(list(&app, &view).unwrap(), json!({ "state": "none", "at": null, "rows": [] }));
        }
    }

    #[test]
    fn never_asks_for_more_than_a_year() {
        let mut v = view("voyage:1");
        v["calc"]["legs"]["l3"]["sail"] = json!(v["body"]["start"].as_i64().unwrap() + 500 * 86_400_000i64);
        let (from, to) = period(&v);
        let d = |s: &str| s.parse::<chrono::NaiveDate>().unwrap();
        assert_eq!((d(&to) - d(&from)).num_days(), 366);
    }

    #[test]
    fn puts_a_row_into_the_port_once() {
        let mut v = view("voyage:1");
        let sets = take(&row(7), &v, "l3", None).unwrap();
        assert_eq!(sets[0]["path"], "legs/l3/record/dem");
        assert_eq!(sets[0]["new"], json!({ "amount": { "v": 12500.0, "cur": null }, "state": "done" }));
        assert_eq!((&sets[1]["path"], &sets[1]["new"][0]["id"]), (&json!("legs/l3/laytime"), &json!(7)));
        v["body"]["legs"][2]["laytime"] = sets[1]["new"].clone();
        v["body"]["legs"][2]["record"] = json!({ "dem": sets[0]["new"] });
        assert_eq!(take(&row(7), &v, "l2", None).unwrap_err().1, "error.taken");
        let mut open = row(8);
        open["agreed"] = json!(false);
        assert_eq!(take(&open, &v, "l3", None).unwrap()[0]["new"], json!({ "amount": { "v": 25000.0, "cur": null }, "state": null }), "two rows add up, and one is still open");
        assert_eq!(take(&row(8), &v, "l9", None).unwrap_err().1, "bad.path");
    }

    #[test]
    fn turns_the_side_and_the_currency() {
        let v = view("voyage:1");
        let mut r = row(7);
        (r["role"], r["currency"]) = (json!("owner"), json!("JPY"));
        assert_eq!(take(&r, &v, "l3", None).unwrap_err().1, "bad.no_currency");
        assert_eq!(take(&r, &v, "l3", Some(0.0)).unwrap_err().1, "bad.rate");
        let sets = take(&r, &v, "l3", Some(0.0066)).unwrap();
        assert_eq!((&sets[0]["path"], &sets[0]["new"]["rate"]), (&json!("rates/JPY"), &json!(0.0066)));
        let line = &sets[1]["new"][0];
        assert_eq!((&sets[1]["path"], &line["side"], &line["amount"]), (&json!("other"), &json!("out"), &json!({ "v": 1250000.0, "cur": "JPY" })), "yen has no smaller unit");
        r["kind"] = json!("despatch");
        assert_eq!(take(&r, &v, "l3", Some(0.0066)).unwrap()[1]["new"][0]["side"], "in");
    }
}
