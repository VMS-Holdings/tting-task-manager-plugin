//! A made-up cooperative to look around with. Its year ended two months ago, so the deadline is always ahead.
use crate::edit::{self, Ed};
use crate::store::{self, Filing};
use crate::{dates, parse};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, json};

/// First and last day of its year.
fn period(today: &str) -> (String, String) {
    let first = format!("{}-01", &today[..7]);
    let end = dates::plus(&dates::months(&first, -1), -1);
    (dates::year_start(&end), end)
}

pub fn find(c: &Connection) -> Out<Option<Filing>> {
    Ok(store::filings(c)?.into_iter().find(|f| f.sample))
}

/// `(item, approved, book)`, the page of the closing report, the sheet of the books.
const MONEY: [(&str, i64, i64, i64, &str); 12] = [
    ("debt", 30_000_000, 30_000_000, 4, "sheet_bs"),
    ("equity", 45_000_000, 45_000_000, 4, "sheet_bs"),
    ("capital", 20_000_000, 20_000_000, 4, "sheet_bs"),
    ("reserve", 6_000_000, 6_000_000, 4, "sheet_bs"),
    ("sales", 120_000_000, 120_000_000, 5, "sheet_is"),
    ("cogs", 70_000_000, 70_000_000, 5, "sheet_is"),
    ("sga", 56_000_000, 56_000_000, 5, "sheet_is"),
    ("nonop_income", 12_000_000, 12_000_000, 5, "sheet_is"),
    ("nonop_cost", 1_000_000, 1_000_000, 5, "sheet_is"),
    ("tax", 500_000, 650_000, 5, "sheet_is"),
    ("carried", -500_000, -500_000, 6, "sheet_re"),
    ("reserve_put", 1_000_000, 1_000_000, 6, "sheet_re"),
];
const MEMBERS: [(&str, i64); 5] = [("members_producer", 4), ("members_consumer", 12), ("members_staff", 3), ("members_volunteer", 5), ("members_backer", 2)];
const STAFF: [(&str, i64); 7] = [("staff_total", 4), ("staff_male", 1), ("staff_female", 3), ("staff_regular", 3), ("staff_temp", 1), ("staff_vulnerable", 2), ("staff_other", 2)];
const BUSINESSES: [(&str, bool, i64, i64); 4] =
    [("biz_share", true, 40_000_000, 38_000_000), ("biz_kitchen", true, 14_000_000, 12_400_000), ("biz_sell", false, 70_000_000, 71_600_000), ("biz_teach", false, 4_000_000, 4_000_000)];

pub fn load(ed: &Ed) -> Rpc {
    if let Some(f) = find(ed.c)? {
        return Ok(json!({ "added": false, "id": f.id }));
    }
    let t = |key: &str| ed.env.texts.t(&ed.env.lang, &format!("sample.{key}"), &[]);
    let page = |n: i64| ed.env.texts.t(&ed.env.lang, "sample.spot_page", &[("page", n.to_string())]);
    let line = |sheet: &str, n: usize| ed.env.texts.t(&ed.env.lang, "sample.spot_sheet", &[("sheet", t(sheet)), ("line", n.to_string())]);
    let (start, end) = period(ed.today);
    let f = ed.new_filing("social", true, &start, &end, true)?;
    let id = f.id;

    let mut rows = vec![];
    let mut cell = |item: &str, side: &str, value: i64, doc: String, spot: String, around: String| rows.push(json!({ "item": item, "side": side, "value": value, "doc": doc, "spot": spot, "around": around, "by": "rules" }));
    for (n, (item, approved, book, at, sheet)) in MONEY.into_iter().enumerate() {
        let name = ed.env.texts.t(&ed.env.lang, &format!("item.{item}"), &[]);
        cell(item, "approved", approved, t("closing_doc"), page(at), format!("{name}  {}", crate::sheet::commas(approved)));
        cell(item, "book", book, t("books_doc"), line(sheet, n + 4), format!("{name}  {}", crate::sheet::commas(book)));
    }
    cell("capital", "roster", 19_500_000, t("roster_doc"), String::new(), String::new());
    for (item, n) in MEMBERS {
        cell(item, "approved", n, t("closing_doc"), page(2), String::new());
        cell(item, "roster", n, t("roster_doc"), String::new(), String::new());
    }
    for (item, n) in STAFF {
        cell(item, "only", n, ed.env.texts.t(&ed.env.lang, "doc.typed", &[]), String::new(), String::new());
    }
    ed.change("table.set", &json!({ "id": id, "type": "local", "basis": "cost", "on": true }))?;
    for (key, main, plan, done) in BUSINESSES {
        let row = ed.business_put(id, &json!({ "type": "local", "main": main, "name": t(key) }))?["id"].as_i64().unwrap_or_default();
        cell(&format!("biz.{row}.plan"), "approved", plan, t("plan_doc"), page(3), String::new());
        cell(&format!("biz.{row}.plan"), "result", plan, t("result_doc"), page(1), String::new());
        cell(&format!("biz.{row}.done"), "result", done, t("result_doc"), page(1), String::new());
    }
    ed.value_put(id, &json!({ "rows": rows }))?;

    for (key, value, doc, spot) in [
        ("name", t("name"), "registry_doc", 1),
        ("founded", "2019-03-14".into(), "registry_doc", 1),
        ("trade_kind", t("trade_kind"), "bizno_doc", 0),
        ("trade_type", t("trade_type"), "bizno_doc", 0),
        ("bizno", "none".into(), "bizno_doc", 0),
        ("permit", t("permit"), "permit_doc", 1),
        ("address", t("address"), "registry_doc", 1),
        ("phone", t("phone"), "", 0),
        ("purpose", t("purpose"), "bylaws_doc", 1),
        ("targets", "low_income,senior".into(), "", 0),
        ("organs", "general,board".into(), "bylaws_doc", 6),
    ] {
        ed.text_put(id, &json!({ "key": key, "value": value, "doc": if doc.is_empty() { String::new() } else { t(doc) }, "spot": if spot > 0 { page(spot) } else { String::new() } }))?;
    }
    for (post, who, employee) in [("chair", "chair", true), ("director", "director1", true), ("director", "director2", false), ("director", "director3", false), ("auditor", "auditor", false)] {
        ed.officer_put(id, &json!({ "post": post, "name": t(who), "career": t(&format!("{who}_career")), "employee": employee }))?;
    }
    for (kind, day, body) in [("history", "2019-03-14".to_string(), "founded_note"), ("history", "2020-05-02".into(), "kitchen_note"), ("community", dates::plus(&start, 85), "community_note")] {
        ed.record_put(id, &json!({ "kind": kind, "day": day, "body": t(body) }))?;
    }
    meetings(ed, &f, &t)?;
    for (key, file, cleaned) in [("bylaws", "file_bylaws", true), ("closing_report", "file_closing", false), ("statements", "file_statements", true), ("minutes_plan", "file_plan", false)] {
        ed.change("attachment.put", &json!({ "id": id, "key": key, "ready": true, "file": t(file), "cleaned": cleaned }))?;
    }
    for key in ["founded", "purpose"] {
        ed.change("check.put", &json!({ "id": id, "key": key, "on": true }))?;
    }
    db::bump(ed.c)?;
    Ok(json!({ "added": true, "id": id }))
}

fn meetings(ed: &Ed, f: &Filing, t: &impl Fn(&str) -> String) -> Out<()> {
    for (side, doc) in [("minutes", "minutes_doc"), ("activity", "activity_doc")] {
        let put = |kind: &str, day: String, more: Value| {
            let mut row = json!({ "side": side, "kind": kind, "day": day, "time": "14:00", "place": t("hall"), "doc": t(doc), "by": "rules" });
            for (k, v) in more.as_object().into_iter().flatten() {
                row[k] = v.clone();
            }
            ed.meeting_put(f.id, &row).map(drop)
        };
        put("general", dates::plus(&f.start, 40), json!({ "total": 26, "present": 19, "decided": t("plan_decided"), "note": "special", "plan_ok": true }))?;
        put("general", dates::plus(&f.end, 25), json!({ "total": 26, "present": 21, "decided": t("closing_decided"), "note": "regular", "closing_ok": true }))?;
        for n in [60, 150, 240, 330] {
            // The third has no minutes.
            if side == "activity" || n != 240 {
                put("board", dates::plus(&f.start, n), json!({ "total": 5, "present": 5, "decided": t("board_decided") }))?;
            }
        }
    }
    Ok(())
}

pub fn clear(c: &Connection) -> Rpc {
    let ids = db::all(c, "SELECT id FROM filings WHERE sample = 1", params![], |r| r.get::<_, i64>(0))?;
    for id in &ids {
        edit::remove(c, *id)?;
    }
    db::bump(c)?;
    Ok(json!({ "n": ids.len() }))
}

/// The example text to paste, with the days of the sample's own year.
pub fn text(side: &str, today: &str) -> String {
    let (start, end) = period(today);
    let held = dates::parse(&dates::plus(&end, 25)).unwrap_or_default();
    parse::sample(side).replace("2026년 1월 25일", &format!("{}년 {}월 {}일", held.0, held.1, held.2)).replace("2025년도", &format!("{}년도", &start[..4]))
}
