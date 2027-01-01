//! Made-up charters to look around with. They stand around the day they are put in, and go together.
use crate::cargo::{share, starts};
use crate::clock::{self, DAY};
use crate::hire::Hire;
use crate::num::Frac;
use crate::period::span;
use crate::store::{self, New, rules};
use crate::{doc, tasks};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db, now_ms};

struct Put<'a> {
    kind: &'a str,
    side: &'a str,
    status: &'a str,
    coa: Option<(i64, i64)>,
    firm: bool,
}

fn put(c: &Connection, p: &Put, no: &str, terms: &Value) -> Out<i64> {
    let mut bad = vec![];
    let doc = doc::whole(p.kind, terms, &mut bad);
    if let Some(b) = bad.first() {
        eprintln!("sample: {} {}", b.at, b.key);
        return Err(user("error.failed"));
    }
    store::insert(c, &New { kind: p.kind, side: p.side, no, status: p.status, template: None, coa: p.coa, firm: p.firm, sample: true, doc: &doc })
}

fn paid(c: &Connection, id: i64, n: usize) -> Out<()> {
    let r = store::need(c, id)?;
    let settings = store::settings(c)?;
    let hire = Hire::new(&r.doc, &span(&r.doc), rules(&settings));
    for k in 0..n.min(hire.turns.len()) {
        c.execute("INSERT INTO turns (contract, n, state, kept, at) VALUES (?1, ?2, 'paid', ?3, ?4)", params![id, k as i64 + 1, hire.turn(k, &[]).to_string(), now_ms()])?;
    }
    Ok(())
}

pub fn load(app: &App) -> Rpc {
    let env = app.env();
    let t = |key: &str| env.texts.t(&env.lang, &format!("sample.{key}"), &[]);
    let today = clock::today();
    let day = |n: i64| clock::show_day(clock::plus(today, n));
    let at = |n: i64, time: &str| format!("{} {time}", day(n));
    app.write(|c| {
        let there = db::count(c, "SELECT count(*) FROM contracts WHERE sample = 1", [])?;
        if there > 0 {
            return Ok(json!({ "n": there }));
        }
        let ship = t("vessel");
        let notices = |days: &[i64], send: bool| days.iter().enumerate().map(|(i, n)| json!({ "id": format!("n{}", i + 1), "at": "redelivery", "days": n, "send": send })).collect::<Vec<_>>();
        let (start, back) = (at(-43, "06:00"), at(-18, "12:00"));
        let first = put(
            c,
            &Put { kind: "tc", side: "in", status: "delivered", coa: None, firm: true },
            &store::next_number(c, "tc", "in", &ship)?,
            &json!({
                "vessel": ship, "party": t("owner"), "cp_date": day(-62), "form": "NYPE 93", "laycan": { "from": at(-46, "00:00"), "to": at(-36, "23:59") },
                "comms": [{ "id": "c1", "name": t("address"), "address": true, "rate": "3.75" }, { "id": "c2", "name": t("broker"), "rate": "1.25" }],
                "delivery": { "port": t("port_1"), "tz": "Asia/Seoul", "est": start, "act": start }, "redelivery": { "port": t("port_2"), "tz": "Asia/Singapore" },
                "period": { "min": "5", "max": "7", "less": "15", "more": "15", "basis": "mid" }, "hire": [{ "id": "h1", "rate": "12500", "unit": "day" }],
                "extras": [{ "id": "x1", "name": t("comms_extra"), "unit": "per30", "amount": "1500" }],
                "fuels": [
                    { "id": "f1", "name": "VLSFO", "del_est": "620", "del_act": "620", "red_est": "620", "del_price": "560", "red_price": "560" },
                    { "id": "f2", "name": "MGO", "del_est": "85", "del_act": "85", "red_est": "85", "del_price": "780", "red_price": "780" },
                ],
                "sea": [{ "id": "s1", "speed": "13", "state": "laden", "fuels": [{ "name": "VLSFO", "qty": "28.5" }] }, { "id": "s2", "speed": "13.5", "state": "ballast", "fuels": [{ "name": "VLSFO", "qty": "24" }] }],
                "stay": [{ "id": "y1", "what": "load", "fuels": [{ "name": "MGO", "qty": "3.2" }] }], "limits": { "wind": "4", "wave": "3", "swell": "2" },
                "notices": notices(&[30, 20, 15, 10, 7, 5, 3, 2, 1], true), "extensions": [{ "id": "e1", "n": "5", "unit": "month", "rate": "13000", "rate_unit": "day", "deadline": day(5) }],
            }),
        )?;
        paid(c, first, 3)?;
        let second = put(
            c,
            &Put { kind: "tc", side: "out", status: "delivered", coa: None, firm: true },
            &store::next_number(c, "tc", "out", &ship)?,
            &json!({
                "vessel": ship, "party": t("charterer"), "cp_date": day(-29), "form": "NYPE 93", "laycan": { "from": at(-21, "00:00"), "to": at(-16, "23:59") },
                "comms": [{ "id": "c1", "name": t("address"), "address": true, "rate": "2.5" }], "delivery": { "port": t("port_3"), "tz": "Asia/Seoul", "est": back, "act": back },
                "redelivery": { "port": t("port_4"), "tz": "Asia/Seoul" }, "period": { "basis": "custom", "basis_days": "48" }, "hire": [{ "id": "h1", "rate": "14200", "unit": "day" }],
                "notices": notices(&[30, 20, 10], false),
            }),
        )?;
        paid(c, second, 1)?;
        let call = |id: &str, way: &str, port: &str, cargo: &str, qty: Option<&str>, rate: &str, terms: &str| json!({ "id": id, "way": way, "port": t(port), "cargo": cargo, "qty": qty, "rate": rate, "terms": terms, "turn": "12" });
        let wheat = t("wheat");
        put(
            c,
            &Put { kind: "voyage", side: "out", status: "confirmed", coa: None, firm: true },
            &store::next_number(c, "voyage", "out", "")?,
            &json!({
                "party": t("shipper"), "cp_date": day(-11), "cargo": wheat, "qty": "50000", "tol_pct": "10", "tol": "MOLOO", "laycan": { "from": at(12, "00:00"), "to": at(21, "23:59") },
                "ports": [call("p1", "load", "port_5", &wheat, Some("50000"), "10000", "SHINC"), call("p2", "dis", "port_3", &wheat, Some("50000"), "8000", "SHEX")],
                "freight": [{ "id": "r1", "load": t("port_5"), "dis": t("port_3"), "unit": "ton", "rate": "28.5" }, { "id": "r2", "dis": t("port_4"), "unit": "ton" }],
                "dem": { "load_dem": "18000", "load_des": "9000", "dis_dem": "18000", "dis_des": "9000" },
            }),
        )?;
        let coal = t("coal");
        let terms = json!({
            "party": t("energy"), "cp_date": day(-77), "cargo": coal, "qty": "360000", "tol_pct": "10", "tol": "MOLOO", "start": day(-60), "end": day(180), "firm": "6", "optional": "2", "per_lifting": "45000",
            "ports": [call("p1", "load", "port_5", &coal, None, "25000", "SHINC"), call("p2", "dis", "port_4", &coal, None, "20000", "SHINC")],
            "freight": [{ "id": "r1", "load": t("port_5"), "dis": t("port_4"), "cargo": coal, "unit": "ton", "rate": "19.8" }], "cargoes": [{ "id": "k1", "name": coal }],
            "dem": { "load_dem": "16000", "load_des": "8000", "dis_dem": "16000", "dis_des": "8000" }, "noms": [{ "id": "m1", "name": t("nomination"), "due": -20, "start": -25, "important": true }],
        });
        let no = store::next_number(c, "coa", "out", "")?;
        let coa = put(c, &Put { kind: "coa", side: "out", status: "confirmed", coa: None, firm: true }, &no, &terms)?;
        let mine = store::need(c, coa)?.doc;
        for (k, (from, qty)) in starts(clock::start_of(clock::plus(today, -60)), Frac::int(240), 8).into_iter().zip(share(Frac::int(360_000), 8)).enumerate() {
            let seq = k as i64 + 1;
            let mut doc = terms.clone();
            doc["use_coa"] = json!(true);
            doc["freight"] = json!([]);
            doc["qty"] = json!(qty.text(3));
            doc["laycan"] = json!({ "from": clock::show(from), "to": clock::show(from + 10 * DAY - 1) });
            doc["vessel"] = json!(if k == 0 { ship.as_str() } else { "" });
            let status = ["scheduled", "scheduled", "confirmed"].get(k).unwrap_or(&"enquiry");
            let id = put(c, &Put { kind: "voyage", side: "out", status, coa: Some((coa, seq)), firm: k < 6 }, &store::lifting_number(c, &no, seq)?, &doc)?;
            tasks::nominate(c, &mine, &store::need(c, id)?)?;
            if k < 3 {
                for task in tasks::of(c, id)? {
                    tasks::set_state(c, task.id, "done")?;
                }
            }
        }
        tasks::save(c, &json!({ "contract": first, "name": t("inspection"), "date": day(20), "important": true }))?;
        db::bump(c)?;
        Ok(json!({ "n": db::count(c, "SELECT count(*) FROM contracts WHERE sample = 1", [])? }))
    })
}

pub fn clear(c: &Connection) -> Rpc {
    let ids = db::all(c, "SELECT id FROM contracts WHERE sample = 1 ORDER BY id", [], |r| r.get::<_, i64>(0))?;
    // Nobody ever used these numbers, so they can be given again.
    c.execute("DELETE FROM numbers WHERE contract IN (SELECT id FROM contracts WHERE sample = 1)", [])?;
    store::delete(c, &ids)?;
    c.execute("DELETE FROM tasks WHERE sample = 1", [])?;
    Ok(json!({ "n": ids.len() }))
}
