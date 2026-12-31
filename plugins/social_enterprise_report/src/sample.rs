//! A made-up company with a report that is almost done. It looks the same on every day: src/checks.rs looks at it from March 2.
use crate::catalog;
use crate::day;
use crate::store::{self, From};
use plugin_kit::db;
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};

pub fn id(c: &Connection) -> Out<Option<i64>> {
    Ok(db::one(c, "SELECT id FROM reports WHERE sample = 1", [], |r| r.get(0))?)
}

/// Minutes to try reading with.
pub fn minutes(year: i32) -> String {
    format!("제3차 이사회 회의록\n일시: {year}년 10월 14일 오후 2시\n참석: 대표이사 가온, 근로자대표 나래, 사외이사 다솜(지역 복지관 관장), 감사 라온\n안건: 하반기 사업 점검")
}

fn staff(y: i32) -> Vec<Value> {
    let p = |name: &str, birth: String, gender: &str, group: &str, job: &str, joined: String, hours: i64, wage: i64, form: &str, social: &str, other: &str| {
        json!({ "name": name, "birth": birth, "gender": gender, "group": group, "job": job, "joined": joined, "hours": hours, "wage": wage, "form": form, "social_job": social, "other_support": other })
    };
    let mut all = vec![
        p("가람", format!("{}-04-02", y - 38), "f", "none", "expert", format!("{}-03-02", y - 5), 400, 2_600_000, "regular", "none", "no"),
        p("나래", format!("{}-07-19", y - 41), "f", "none", "craft", format!("{}-05-01", y - 6), 400, 2_450_000, "regular", "none", "no"),
        p("누리", format!("{}-11-20", y - 36), "m", "disabled", "craft", format!("{}-06-01", y - 4), 400, 2_150_000, "regular", "jobs", "no"),
        p("도담", format!("{}-08-14", y - 65), "f", "elder", "simple", format!("{}-01-02", y - 3), 200, 1_180_000, "irregular", "none", "no"),
        p("미르", format!("{}-02-27", y - 33), "m", "none", "service", format!("{}-09-04", y - 3), 400, 2_300_000, "regular", "none", "no"),
        p("보람", format!("{}-12-05", y - 47), "f", "low_income", "service", format!("{}-04-01", y - 1), 400, 2_160_000, "regular", "jobs", "yes"),
        p("새벽", format!("{}-05-30", y - 29), "m", "none", "office", format!("{}-02-03", y - 2), 400, 2_380_000, "regular", "none", "no"),
        p("아라", format!("{}-10-11", y - 39), "f", "single_parent", "office", format!("{}-07-15", y - 2), 400, 2_200_000, "regular", "none", "yes"),
        p("이든", format!("{}-01-23", y - 44), "m", "none", "manager", format!("{}-03-02", y - 7), 400, 2_700_000, "regular", "none", "no"),
        p("하람", format!("{}-06-08", y - 26), "f", "none", "sales", format!("{y}-05-12"), 240, 1_350_000, "irregular", "none", "no"),
        p("가온", format!("{}-02-09", y - 48), "f", "none", "manager", format!("{}-05-01", y - 8), 400, 3_500_000, "regular", "none", "no"),
        p("해솔", format!("{}-03-17", y - 31), "m", "none", "service", format!("{}-08-01", y - 1), 400, 2_250_000, "regular", "none", "no"),
        p("별하", format!("{}-09-25", y - 28), "f", "none", "craft", format!("{}-01-05", y + 1), 400, 2_400_000, "regular", "none", "no"),
    ];
    all[10]["excluded"] = json!("rep");
    all[11]["left"] = json!(format!("{y}-12-31"));
    all
}

fn fields(y: i32) -> Vec<(&'static str, Value)> {
    vec![
        ("company.name", json!("㈜가상온마루 (예시)")), ("company.rep_name", json!("가온")), ("company.rep_gender", json!("f")), ("company.biz_no", json!("000-00-00000")),
        ("company.insurance_no", json!("00000000000")), ("company.rep_birth", json!(y - 48)), ("company.cert_no", json!("제0000-000호")), ("company.cert_date", json!(format!("{}-06-20", y - 6))),
        ("company.address", json!("가상시 온마루구 나무길 1")), ("company.labor_office", json!("가상고용노동지청")), ("company.local_gov", json!("가상시")), ("company.cert_type", json!("mixed")),
        ("company.cert_status", json!("certified")), ("company.org_form", json!("company")), ("company.is_unit", json!(false)), ("company.has_branches", json!(false)),
        ("company.phone", json!("02-0000-0000")), ("company.main_industry", json!("C")), ("company.sub_industry", json!("P")), ("company.main_class", json!("제조업")), ("company.sub_class", json!("서비스업")),
        ("company.main_item", json!("목재 가구")), ("company.sub_item", json!("목공 교육")), ("company.main_work", json!("폐목재를 되살린 가구 제작")), ("company.sub_work", json!("방과후 목공 교실, 집수리 방문")),
        ("company.purpose", json!("일자리를 구하기 어려운 이웃에게 목공 일자리를 주고, 되살린 나무로 만든 가구와 교육을 지역에 나눈다.")), ("company.articles_changed", json!("yes")),
        ("contact.name", json!("새벽")), ("contact.rank", json!("대리")), ("contact.email", json!("report@example.com")), ("contact.work_phone", json!("02-0000-0001")),
        ("profit.prev_net", json!(33_000_000)), ("profit.prev_reserve", json!(3_000_000)), ("profit.reserve", json!(3_000_000)), ("profit.undistributed", json!(27_000_000)), ("profit.dividend", json!(0)),
        ("finance.sales", json!(300_000_000)), ("finance.public_sales", json!(120_000_000)), ("finance.cogs", json!(140_000_000)), ("finance.goods_cogs", json!(0)), ("finance.sga", json!(130_000_000)),
        ("finance.staff_cost", json!(90_000_000)), ("finance.other_income", json!(5_000_000)), ("finance.other_cost", json!(2_000_000)), ("finance.tax", json!(3_000_000)),
        ("finance.materials", json!(50_000_000)), ("finance.expenses", json!(30_000_000)), ("finance.labor", json!(60_000_000)),
        ("plan.memo", json!("목공 교실을 두 곳에서 세 곳으로 늘린다. 취약계층 두 명을 새로 뽑는다. 폐목재 거두는 곳을 다섯 군데로 늘린다.")),
        ("plan.reinvest", json!("이윤의 3분의 2 이상을 취약계층 채용과 마을 공방 운영에 쓴다.")),
        ("ask.cert_same", json!("yes")), ("ask.outside_ok", json!("yes")), ("ask.registered", json!("yes")), ("ask.no_bonus", json!("yes")), ("ask.mixed", json!("no")),
        ("doc.biz_reg", json!("ready")), ("doc.statements", json!("ready")), ("doc.payroll", json!("ready")), ("doc.contracts", json!("ready")), ("doc.minutes", json!("ready")), ("doc.registry", json!("ready")), ("doc.service", json!("ready")),
    ]
}

/// False when it is there already.
pub fn load(c: &Connection) -> Out<Value> {
    if let Some(id) = id(c)? {
        return Ok(json!({ "id": id, "added": false }));
    }
    let y = day::suggested_year(day::today());
    let id = store::insert_report(c, y, true)?;
    let (from, today) = (From::hand(), day::ymd(y + 1, 3, 2));
    for (key, v) in fields(y) {
        store::write_field(c, id, key, &catalog::clean_field(key, &v)?, &from)?;
    }
    let add = |kind: &str, v: Value| store::insert_line(c, id, kind, &catalog::clean_line(kind, &v, y, today)?, &from);
    for (name, org, title, share) in [("가온", "㈜가상온마루", "대표이사", 6000), ("마루", "㈜가상온마루", "사내이사", 3000), ("한결", "가상나눔재단", "", 1000)] {
        add("owner", json!({ "name": name, "org": org, "title": title, "share": share }))?;
    }
    add("article", json!({ "kind": "purpose", "changed": format!("{y}-09-10"), "reported": true, "reported_on": format!("{y}-09-20") }))?;
    add("support", json!({ "kind": "priv_company", "what": "가상나눔재단 후원금", "amount": 3_000_000 }))?;
    add("support", json!({ "kind": "priv_etc", "what": "이자와 잡이익", "amount": 1_500_000 }))?;
    add("partner", json!({ "kind": "company", "name": "가상나눔재단", "finance": 3_000_000 }))?;
    let board = add("body", json!({ "kind": "board", "main": true }))?;
    let who = |list: &[(&str, &str)]| list.iter().map(|(n, r)| json!({ "name": n, "role": r })).collect::<Vec<_>>();
    add("meeting", json!({ "body": board, "date": format!("{y}-03-12"), "people": who(&[("가온", "exec"), ("나래", "worker"), ("다솜", "other")]) }))?;
    add("meeting", json!({ "body": board, "date": format!("{y}-05-20"), "people": who(&[("가온", "exec"), ("마루", "exec"), ("나래", "worker"), ("라온", "skip"), ("다솜", "other")]) }))?;
    for (kind, what, people, amount) in [("jobs", "새로 뽑은 직원 한 명의 인건비", 1, 9_000_000), ("workers", "명절 상여와 건강검진", 10, 5_000_000), ("community", "마을 공방에 공구 기부", 40, 3_000_000)] {
        add("reinvest", json!({ "kind": kind, "what": what, "people": people, "amount": amount }))?;
    }
    add("service", json!({ "name": "방과후 목공 교실", "types": ["education"], "from": format!("{y}-03-08"), "to": format!("{y}-12-06"), "by": "times", "times": 12, "confirmed": true,
        "targets": [{ "who": "low_income", "n": 5 }, { "who": "none", "n": 10 }] }))?;
    add("service", json!({ "name": "어르신 집수리 방문", "types": ["welfare"], "from": format!("{y}-03-02"), "to": format!("{y}-12-18"), "by": "months", "times": 10, "confirmed": true, "targets": [{ "who": "elder", "n": 8 }] }))?;
    for p in staff(y) {
        add("staff", p)?;
    }
    db::bump(c)?;
    Ok(json!({ "id": id, "added": true }))
}
