//! Reading, finding, explaining, files and tools, on the made-up ship. The model is stood in for.
use crate::app::App;
use crate::reader::words;
use crate::rpc::lock;
use crate::time;
use crate::mcp::Server;
use crate::{app, contract, tools};
use serde_json::{Value, json};
use std::sync::Arc;

/// Wednesday, 10:00.
const TODAY: &str = "2026-12-30";

fn ship(lang: &str) -> Arc<App> {
    ship_on(lang, TODAY)
}
fn ship_on(lang: &str, day: &str) -> Arc<App> {
    time::fix(day, 600);
    let app = App::test(lang);
    app.call("sample.load", &json!({})).unwrap();
    app
}
fn answer(app: &App, value: Value) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": value }))));
}
fn person(app: &App, rank: &str) -> (i64, String) {
    let boot = app.call("boot", &json!({})).unwrap();
    let line = boot["crew"].as_array().unwrap().iter().find(|c| c["rank"] == format!("#{rank}")).unwrap().clone();
    (line["id"].as_i64().unwrap(), line["name"].as_str().unwrap().to_string())
}
fn read(app: &App, text: &str) -> Value {
    app.call("log.read", &json!({ "text": text, "date": time::text(app.now().day) })).unwrap()
}
/// `rank|date|spans|mode|checks|problem` of every row.
fn short(app: &App, v: &Value) -> Vec<String> {
    let boot = app.call("boot", &json!({})).unwrap();
    let rank = |id: &Value| boot["crew"].as_array().unwrap().iter().find(|c| c["id"] == *id).map_or("?".to_string(), |c| c["rank"].as_str().unwrap()[1..].to_string());
    let list = |v: &Value| v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect::<Vec<_>>().join("+");
    v["rows"].as_array().unwrap().iter().map(|r| format!("{}|{}|{}|{}|{}|{}", rank(&r["crew_id"]), r["date"].as_str().unwrap_or("-"), r["spans"], r["mode"].as_str().unwrap(), list(&r["checks"]), r["problem"].as_str().unwrap_or(""))).collect()
}

/// Language, what was written, and the hours in it: from, to, and whether that is a guess.
type Said<'a> = (&'a str, &'a str, &'a [(i32, i32, bool)]);

#[test]
fn hours_as_people_write_them() {
    let cases: &[Said] = &[
        ("ko", "08-12, 13-17", &[(32, 48, false), (52, 68, false)]),
        ("ko", "08:00-02:00", &[(32, 104, false)]),
        ("ko", "8시부터 5시까지", &[(32, 68, true)]),
        ("ko", "8-5", &[(32, 68, true)]),
        ("ko", "12-4", &[(48, 64, true)]),
        ("ko", "22-2", &[(88, 104, false)]),
        ("ko", "21시부터 2시간", &[(84, 92, false)]),
        ("ko", "오후 2시부터 6시까지", &[(56, 72, false)]),
        ("ko", "밤 10시~새벽 2시", &[(88, 104, false)]),
        ("ko", "08:07-12:10", &[(32, 49, false)]),
        ("ko", "20시~24시", &[(80, 96, false)]),
        ("ko", "9시 30분부터 1시간 반", &[(38, 44, false)]),
        ("en", "from 9pm for 2 hours", &[(84, 92, false)]),
        ("en", "9am-5pm", &[(36, 68, false)]),
        ("en", "0800-1200 1300-1700", &[(32, 48, false), (52, 68, false)]),
        ("ja", "21時から2時間", &[(84, 92, false)]),
        ("ja", "午後9時から11時まで", &[(84, 92, false)]),
        ("zh-Hans", "晚上9点到11点", &[(84, 92, false)]),
        ("zh-Hans", "从21点工作2小时", &[(84, 92, false)]),
        ("es", "de 21:00 a 23:00", &[(84, 92, false)]),
        ("es", "desde las 21h durante 2 horas", &[(84, 92, false)]),
        ("fr", "de 21h à 23h", &[(84, 92, false)]),
        ("fr", "à partir de 21h pendant 2 heures", &[(84, 92, false)]),
        ("pt-BR", "das 21h às 23h", &[(84, 92, false)]),
        ("pt-BR", "a partir das 21h por 2 horas", &[(84, 92, false)]),
        ("ko", "2시간 일함", &[]),
        ("ko", "21시부터", &[]),
    ];
    for (lang, text, want) in cases {
        let way = words::Way { lang, today: time::parse(TODAY).unwrap(), ahead: false, month: None };
        let got: Vec<_> = words::hours(text, &words::scan(text, &way)).iter().filter_map(words::cells).collect();
        assert_eq!(&got[..], *want, "{lang}: {text}");
    }
}

#[test]
fn days_as_people_write_them() {
    let cases = [
        ("ko", TODAY, "어제", "2026-12-29", false),
        ("ko", TODAY, "그저께", "2026-12-28", false),
        ("ko", TODAY, "12/28", "2026-12-28", false),
        ("ko", TODAY, "12월 28일", "2026-12-28", false),
        ("ko", TODAY, "1/3", "2027-01-03", false),
        ("ko", "2027-01-02", "12/31", "2026-12-31", false),
        ("ko", TODAY, "2026-12-01", "2026-12-01", false),
        ("ko", TODAY, "2026. 12. 1.", "2026-12-01", false),
        ("ko", TODAY, "월요일", "2026-12-28", true),
        ("en", TODAY, "yesterday", "2026-12-29", false),
        ("en", TODAY, "12/28", "2026-12-28", false),
        ("en", TODAY, "28 Dec", "2026-12-28", false),
        ("en", TODAY, "Dec 28, 2026", "2026-12-28", false),
        ("ja", TODAY, "昨日", "2026-12-29", false),
        ("ja", TODAY, "12月28日", "2026-12-28", false),
        ("zh-Hans", TODAY, "昨天", "2026-12-29", false),
        ("es", TODAY, "ayer", "2026-12-29", false),
        ("es", TODAY, "28/12", "2026-12-28", false),
        ("es", TODAY, "28 de diciembre", "2026-12-28", false),
        ("fr", TODAY, "hier", "2026-12-29", false),
        ("fr", TODAY, "28/12", "2026-12-28", false),
        ("pt-BR", TODAY, "ontem", "2026-12-29", false),
        ("pt-BR", TODAY, "28/12/2026", "2026-12-28", false),
    ];
    for (lang, today, text, day, guess) in cases {
        let way = words::Way { lang, today: time::parse(today).unwrap(), ahead: false, month: None };
        let got: Vec<_> = words::days(text, &words::scan(text, &way), &way).into_iter().map(|(d, g)| (time::text(d), g)).collect();
        assert_eq!(got, [(day.to_string(), guess)], "{lang}: {text}");
    }
}

#[test]
fn reads_without_the_model() {
    let app = ship("ko");
    let (_, name) = person(&app, "able_seaman");
    let (_, cook) = person(&app, "chief_cook");
    let cases: Vec<(String, Vec<&str>)> = vec![
        (format!("{name}, 12/29, 08-12, 13-17"), vec!["able_seaman|2026-12-29|[[32,48],[52,68]]|replace||"]),
        (format!("이름\t날짜\t시작\t끝\n{name}\t2026-12-28\t08:00\t12:00\n{cook}\t2026-12-28\t05:30\t08:30"), vec!["able_seaman|2026-12-28|[[32,48]]|replace||", "chief_cook|2026-12-28|[[22,34]]|replace||"]),
        ("어제 일항사랑 갑판수 입항으로 21시부터 2시간 더 일함".into(), vec!["chief_officer|2026-12-29|[[84,92]]|add||", "able_seaman|2026-12-29|[[84,92]]|add||"]),
        (format!("{name}, 12/29, 08-12\n{name}, 12/29, 13-17"), vec!["able_seaman|2026-12-29|[[32,48],[52,68]]|replace|overlap|"]),
        (format!("{name}\n12/28 08-12\n12/29 08-13"), vec!["able_seaman|2026-12-28|[[32,48]]|replace||", "able_seaman|2026-12-29|[[32,52]]|replace||"]),
        ("홍길동, 12/29, 08-12".into(), vec!["?|2026-12-29|[[32,48]]|replace||crew"]),
        ("일항사, 12/29, 2시간".into(), vec!["chief_officer|2026-12-29|[]|replace||time"]),
        ("일항사, 2026-09-01, 08-12".into(), vec!["chief_officer|2026-09-01|[[32,48]]|replace||off"]),
        ("일항사, 2027-02-15, 08-12".into(), vec!["chief_officer|2027-02-15|[[32,48]]|replace||far"]),
        ("갑판장 어제 08-12".into(), vec!["?|2026-12-29|[[32,48]]|replace||crew"]),
        ("일항사, 8-5".into(), vec!["chief_officer|2026-12-30|[[32,68]]|replace|half_day|"]),
        ("어제 22시부터 2시 일항사".into(), vec!["chief_officer|2026-12-29|[[88,104]]|replace||"]),
    ];
    for (text, want) in cases {
        let v = read(&app, &text);
        // Cells that leave nothing open are not sent at all.
        assert!(!text.contains(", 08-12, 13-17") || v["by"] == "model");
        assert_eq!(short(&app, &v), want, "{text}");
    }
    assert_eq!(read(&app, "어제 일항사 08-12")["by"], "rules");
    // A column for each day, and a month named once above.
    for text in ["\t12/27\t12/28\n갑판수\t06-12 13-19\t휴무\n조리장\t05:30-08:30\t10-13", "12월\n이름\t27일\t28일\n갑판수\t06-12 13-19\t\n조리장\t05:30-08:30\t10-13"] {
        let v = read(&app, text);
        assert_eq!(short(&app, &v), ["able_seaman|2026-12-27|[[24,48],[52,76]]|replace||", "chief_cook|2026-12-27|[[22,34]]|replace||", "chief_cook|2026-12-28|[[40,52]]|replace||"], "{text}");
    }
    assert_eq!(short(&app, &read(&app, "일항사 12월 근무\n1일 08-12\n2일 08-12")), ["chief_officer|2026-12-01|[[32,48]]|replace||", "chief_officer|2026-12-02|[[32,48]]|replace||"]);
    let long = "가".repeat(6001);
    assert_eq!(app.call("log.read", &json!({ "text": " \n " })).unwrap_err().1, "error.nothing");
    assert_eq!(app.call("log.read", &json!({ "text": long })).unwrap_err().1, "error.too_long");
    assert_eq!(app.call("log.read", &json!({ "text": "a\n".repeat(201) })).unwrap_err().1, "error.too_long");
}

/// Someone more on deck since a month ago, without a schedule.
fn hire(app: &App, name: &str, rank: &str) -> i64 {
    let a = json!({ "rank": rank, "start": "2026-12-01", "end": null, "watch": false, "may_vary": false, "note": "" });
    app.call("crew.save", &json!({ "name": name, "dept": "deck", "assignment": a })).unwrap()["id"].as_i64().unwrap()
}

#[test]
fn reads_the_same_shape_in_every_language() {
    let cases = [
        ("en", "12/29", "Maria Santos"),
        ("ja", "12/29", "山田 太郎"),
        ("zh-Hans", "12/29", "王小明"),
        ("ko", "12/29", "김도현"),
        ("es", "29/12", "José Núñez"),
        ("fr", "29/12", "Hélène Dupont"),
        ("pt-BR", "29/12", "João Conceição"),
    ];
    for (lang, day, name) in cases {
        let app = ship(lang);
        let id = hire(&app, name, "2nd pumpman");
        for sep in [", ", "\t", ";"] {
            let v = read(&app, &[name, day, "08-12", "13-17"].join(sep));
            let r = &v["rows"][0];
            assert_eq!((v["rows"].as_array().unwrap().len(), &r["crew_id"], &r["date"], &r["spans"], &r["problem"]), (1, &json!(id), &json!("2026-12-29"), &json!([[32, 48], [52, 68]]), &Value::Null), "{lang} {sep:?}");
        }
    }
}

#[test]
fn names_as_people_say_them() {
    let app = ship("ko");
    let ids = ["김준호", "김도현", "Maria Santos", "Jose Santos", "山田 太郎"].map(|n| hire(&app, n, "#oiler"));
    let bosun = hire(&app, "박선우", "#bosun");
    let who = |text: &str| {
        let v = read(&app, &format!("{text}, 12/29, 08-12"));
        let r = &v["rows"][0];
        (r["crew_id"].as_i64(), r["checks"].as_array().unwrap().iter().any(|c| c == "name"))
    };
    let officer = person(&app, "chief_officer").0;
    for (text, id) in [("김준호", ids[0]), ("준호", ids[0]), ("준호씨", ids[0]), ("김도현님", ids[1]), ("MARIA SANTOS", ids[2]), ("M. Santos", ids[2]), ("maria", ids[2]), ("山田", ids[4]), ("太郎", ids[4]), ("박", bosun), ("보선", bosun), ("갑판장", bosun), ("Bosun", bosun), ("C/O", officer), ("chief mate", officer), ("1항사", officer), ("서민재 일항사", officer), ("大副", officer)] {
        assert_eq!(who(text), (Some(id), false), "{text}");
    }
    for text in ["김", "Santos", "기관수"] {
        assert_eq!(who(text), (None, true), "{text}");
    }
    assert_eq!(who("홍길동"), (None, false));
    assert_eq!(app.call("boot", &json!({})).unwrap()["crew"].as_array().unwrap().len(), 13);
}

#[test]
fn the_code_checks_what_the_model_read() {
    let app = ship("ko");
    let (officer, _) = person(&app, "chief_officer");
    let row = |line: i64, who: &str, crew: i64, day: &str, day_is: &str, hours: Value, more: bool, task: &str| json!({ "line": line, "who": who, "crew": crew, "day": day, "day_to": "", "day_is": day_is, "hours": hours, "more": more, "task": task });
    let h = |from: &str, to: &str, minutes: i64| json!([{ "from": from, "to": to, "minutes": minutes }]);

    answer(&app, json!({ "rows": [row(1, "일항사", officer, "어제", "yesterday", h("21", "", 120), true, "입항"), row(1, "갑판수", 0, "어제", "yesterday", h("21시", "", 120), true, "입항")] }));
    let v = read(&app, "어제 일항사랑 갑판수 입항으로 21시부터 2시간 더 일함");
    assert_eq!(v["by"], "model");
    assert_eq!(short(&app, &v), ["chief_officer|2026-12-29|[[84,92]]|add||", "able_seaman|2026-12-29|[[84,92]]|add||"]);
    let r = &v["rows"][0];
    assert_eq!((&r["task"], &r["before"], &r["after"], &r["new_bad"]), (&json!("입항"), &json!([[16, 32], [64, 80]]), &json!([[16, 32], [64, 80], [84, 92]]), &json!(false)));

    // A time that is not in the text, a person it only guessed, a day it worked out itself.
    answer(&app, json!({ "rows": [row(1, "일항사", officer, "", "", h("19시", "", 120), false, "")] }));
    assert_eq!(short(&app, &read(&app, "일항사 21시부터 2시간")), ["chief_officer|2026-12-30|[[76,84]]|replace|time|"]);
    answer(&app, json!({ "rows": [row(1, "그 친구", officer, "이틀 전", "12-28", h("21시", "23시", 0), false, "")] }));
    assert_eq!(short(&app, &read(&app, "그 친구가 이틀 전 21시부터 23시까지")), ["chief_officer|2026-12-28|[[84,92]]|replace|name+date|"]);
    // No start: nothing is made up.
    answer(&app, json!({ "rows": [row(1, "일항사", officer, "어제", "yesterday", h("", "", 120), false, "")] }));
    assert_eq!(short(&app, &read(&app, "일항사 어제 2시간")), ["chief_officer|2026-12-29|[]|replace||time"]);
    // What it passes over is read by the rules, and nonsense is no row that can be saved.
    answer(&app, json!({ "rows": [] }));
    assert_eq!(short(&app, &read(&app, "일항사, 12/29, 08-12")), ["chief_officer|2026-12-29|[[32,48]]|replace||"]);
    answer(&app, json!({ "rows": [row(7, "", 999, "내일모레", "someday", h("99", "-3", -5), false, "")] }));
    assert!(read(&app, "아무 말")["rows"].as_array().unwrap().iter().all(|r| !r["problem"].is_null()));
    // It gets names and ranks, never the ship.
    let seen = Arc::new(std::sync::Mutex::new(String::new()));
    let kept = seen.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        *lock(&kept) = p.to_string();
        Err("no".into())
    }));
    read(&app, "일항사 08-12");
    let sent = lock(&seen).clone();
    assert!(sent.contains("서민재") && sent.contains("일등항해사") && !sent.contains("새벽별호"));
}

#[test]
fn saves_all_rows_or_none() {
    let app = ship("ko");
    let (cook, _) = person(&app, "chief_cook");
    let (sailor, _) = person(&app, "able_seaman");
    let mut v = read(&app, "조리장, 12/28, 22-2\n갑판수, 12/29, 08-12");
    for (r, task) in v["rows"].as_array_mut().unwrap().iter_mut().zip(["야식 준비", "새 메모"]) {
        r["task"] = json!(task);
    }
    let rows = v["rows"].clone();
    assert_eq!(rows[0]["next"]["after"], json!([[0, 8], [22, 34], [40, 54], [64, 76]]));
    // Somebody writes one of the days in between.
    app.call("days.save", &json!({ "items": [{ "crew_id": cook, "date": "2026-12-29", "spans": [[40, 44]] }] })).unwrap();
    let out = app.call("log.save", &json!({ "rows": rows })).unwrap();
    assert_eq!((&out["changed"], out["batch"].is_null()), (&json!(1), true));
    assert_eq!(app.call("sheet", &json!({ "crew_id": sailor, "date": "2026-12-29" })).unwrap()["day"]["spans"], json!([[24, 48], [52, 76], [80, 92]]));

    let out = app.call("log.save", &json!({ "rows": out["rows"] })).unwrap();
    assert_eq!(out["n"], 3);
    let day = |id: i64, d: &str| app.call("sheet", &json!({ "crew_id": id, "date": d })).unwrap()["day"].clone();
    assert_eq!((day(cook, "2026-12-28")["spans"].clone(), day(cook, "2026-12-29")["spans"].clone()), (json!([[88, 96]]), json!([[0, 8], [40, 44]])));
    assert_eq!((day(cook, "2026-12-28")["note"].clone(), day(sailor, "2026-12-29")["note"].clone()), (json!("야식 준비"), json!("선용품 싣기")));
    app.call("undo", &json!({ "batch": out["batch"] })).unwrap();
    assert_eq!((day(cook, "2026-12-29")["spans"].clone(), day(cook, "2026-12-28")["note"].clone()), (json!([[40, 44]]), json!("")));

    let bad = json!([{ "crew_id": cook, "date": "2026-12-28", "spans": [], "mode": "replace" }, { "crew_id": sailor, "date": "2026-12-29", "spans": [[0, 4]], "mode": "replace" }]);
    assert!(app.call("log.save", &json!({ "rows": bad })).is_err());
    // The same day twice: put together, and both rows show it.
    let two = json!([{ "crew_id": sailor, "date": "2026-12-28", "spans": [[0, 4]], "mode": "replace" }, { "crew_id": sailor, "date": "2026-12-28", "spans": [[8, 12]], "mode": "replace" }]);
    let v = app.call("log.preview", &json!({ "rows": two })).unwrap();
    assert_eq!((&v["rows"][0]["after"], &v["rows"][1]["after"]), (&json!([[0, 4], [8, 12]]), &json!([[0, 4], [8, 12]])));
}

#[test]
fn reads_a_job() {
    let cases = [
        ("ko", "내일 20시부터 2시간 계류, 갑판 2명", json!(["2026-12-31", 80, 88, 2, "deck"])),
        ("ko", "오늘 22시-02시 기관 두 명", json!(["2026-12-30", 88, 104, 2, "engine"])),
        ("ko", "모레 급유", json!(["2027-01-01", null, null, null, null])),
        ("ko", "갑판 인원 보충 14:00부터", json!([null, 56, null, null, "deck"])),
        ("en", "mooring tomorrow 20:00 for 2 hours, 2 deck hands", json!(["2026-12-31", 80, 88, 2, "deck"])),
        ("ja", "明日20時から2時間 係留、甲板2名", json!(["2026-12-31", 80, 88, 2, "deck"])),
        ("zh-Hans", "明天20点到22点 系泊 甲板两名", json!(["2026-12-31", 80, 88, 2, "deck"])),
        ("es", "mañana a las 20:00 durante 2 horas, 2 personas de cubierta", json!(["2026-12-31", 80, 88, 2, "deck"])),
        ("fr", "demain à 20h pendant 2 heures, 2 personnes au pont", json!(["2026-12-31", 80, 88, 2, "deck"])),
        ("pt-BR", "amanhã às 20h por 2 horas, 2 pessoas do convés", json!(["2026-12-31", 80, 88, 2, "deck"])),
    ];
    for (lang, text, want) in cases {
        let app = ship(lang);
        let v = app.call("try.read", &json!({ "text": text })).unwrap();
        assert_eq!(json!([v["date"], v["from"], v["to"], v["n"], v["dept"]]), want, "{lang}: {text}");
        assert_eq!(v["by"], "rules");
    }
    let app = ship("ko");
    answer(&app, json!({ "day": "내일", "day_is": "tomorrow", "from": "20시", "to": "", "minutes": 120, "people": 2, "dept": "deck", "task": "계류" }));
    let v = app.call("try.read", &json!({ "text": "내일 20시부터 2시간 계류, 갑판 2명" })).unwrap();
    assert_eq!(v, json!({ "by": "model", "date": "2026-12-31", "from": 80, "to": 88, "n": 2, "dept": "deck", "crew": [], "task": "계류" }));
}

fn on_board(app: &App, name: &str, rank: &str, dept: &str) -> i64 {
    let job = json!({ "rank": format!("#{rank}"), "start": "2026-12-01", "end": null, "watch": false, "may_vary": false, "note": "" });
    app.call("crew.save", &json!({ "name": name, "dept": dept, "assignment": job })).unwrap()["id"].as_i64().unwrap()
}

#[test]
fn reads_who_is_to_do_a_job() {
    let app = ship("ko");
    let (two, one) = (on_board(&app, "박이등", "second_officer", "deck"), on_board(&app, "김일등", "chief_officer", "deck"));
    let (cook, engineer) = (person(&app, "chief_cook"), person(&app, "chief_engineer"));
    let read = |text: &str| app.call("try.read", &json!({ "text": text })).unwrap();
    let ids = |v: &Value| v["crew"].as_array().unwrap().iter().map(|c| c["ids"].clone()).collect::<Vec<_>>();
    // Without the model.
    let v = read("박이등이 내일 19시부터 2시간 화물 작업");
    assert_eq!((&v["by"], ids(&v), &v["n"], &v["from"], &v["to"]), (&json!("rules"), vec![json!([two])], &json!(1), &json!(76), &json!(84)));
    let v = read("내일 20시부터 2시간 계류, 김일등이랑 박이등");
    assert_eq!((ids(&v), &v["n"]), (vec![json!([one]), json!([two])], &json!(2)));
    let v = read(&format!("내일 20시부터 2시간 계류, {} 빼고 기관장", cook.1));
    assert_eq!((ids(&v), &v["crew"][0]["any"]), (vec![json!([engineer.0])], &json!(false)));
    assert_eq!(ids(&read("내일 9시부터 1시간 기관장실 청소")), Vec::<Value>::new());
    // 인 at the end of a name is no number of people.
    let person = on_board(&app, "이세인", "oiler", "engine");
    let v = read("이세인 내일 9시부터 1시간 청소");
    assert_eq!((ids(&v), &v["n"]), (vec![json!([person])], &json!(1)));
    // Two people of one name, and a rank that two have.
    let other = on_board(&app, "박이등", "oiler", "engine");
    let v = read("박이등이 내일 19시부터 2시간 화물 작업");
    let mut both = crate::store::ids(&v["crew"][0]["ids"]);
    both.sort();
    assert_eq!((both, &v["crew"][0]["any"], &v["n"]), (vec![two, other], &json!(false), &json!(1)));
    assert_eq!(read("내일 9시부터 1시간 이항사 점검")["crew"][0]["any"], true);
    // With it: what it copied is looked up here, and what is not in the text is dropped.
    answer(&app, json!({ "day": "내일", "day_is": "tomorrow", "from": "19시", "to": "", "minutes": 120, "people": 0, "dept": "", "crew": ["김일등", "홍길동", "최없음"], "task": "화물 작업" }));
    let v = read("김일등이랑 홍길동 내일 19시부터 2시간 화물 작업");
    assert_eq!((&v["by"], &v["crew"], &v["n"]), (&json!("model"), &json!([{ "who": "김일등", "any": false, "ids": [one] }, { "who": "홍길동", "any": false, "ids": [] }]), &json!(2)));
}

#[test]
fn puts_the_named_in_first() {
    let app = ship("ko");
    let (id, _) = person(&app, "chief_officer");
    let find = |more: Value| {
        let mut args = json!({ "date": "2026-12-31", "from": 80, "to": 88, "n": 1, "drafts": [] });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        app.call("try.find", &args).unwrap()
    };
    let first = |v: &Value| json!([v["options"][0]["crew_id"], v["options"][0]["ok"], v["options"][0]["why"], v["options"][0]["named"]]);
    let v = find(json!({ "crew": [id], "dept": "catering" }));
    assert_eq!((&v["picked"], &v["short"], first(&v)), (&json!([id]), &json!(false), json!([id, true, null, true])));
    // One who cannot is not put in, and nobody else in the place.
    let (sailor, watch) = (person(&app, "able_seaman").0, person(&app, "third_officer").0);
    let v = find(json!({ "crew": [sailor] }));
    assert_eq!((&v["picked"], &v["short"], first(&v)), (&json!([]), &json!(true), json!([sailor, false, "bad", true])));
    let v = find(json!({ "crew": [watch, id], "n": 1 }));
    assert_eq!((&v["picked"], &v["short"], first(&v)), (&json!([id]), &json!(true), json!([watch, false, "busy", true])));
    // More people than names: the least worked of the rest.
    let v = find(json!({ "crew": [id], "n": 2, "dept": "deck" }));
    assert_eq!((v["picked"].as_array().unwrap().len(), &v["picked"][0], &v["short"]), (2, &json!(id), &json!(false)));
    let cook = person(&app, "chief_cook").0;
    assert_eq!(find(json!({ "among": [cook] }))["picked"], json!([cook]));
    let gone = app.call("crew.save", &json!({ "name": "하선", "dept": "deck" })).unwrap()["id"].clone();
    let v = find(json!({ "crew": [gone] }));
    assert_eq!((&v["picked"], first(&v)), (&json!([]), json!([gone, false, "off", true])));
}

#[test]
fn finds_who_can_do_it() {
    let app = ship("ko");
    let args = json!({ "date": "2026-12-31", "from": 80, "to": 88, "n": 2, "dept": "deck", "drafts": [] });
    let v = app.call("try.find", &args).unwrap();
    let of = |rank: &str| v["options"].as_array().unwrap().iter().find(|o| o["rank"] == format!("#{rank}")).unwrap().clone();
    assert_eq!((v["short"].as_bool(), v["picked"].as_array().unwrap().len(), v["options"].as_array().unwrap().len()), (Some(false), 2, 5));
    let sailor = of("able_seaman");
    assert_eq!((&sailor["why"], &sailor["at"]), (&json!("bad"), &json!({ "date": "2026-12-31", "from": 84, "to": 88 })));
    assert_eq!((&of("third_officer")["why"], &of("third_officer")["at"]), (&json!("busy"), &Value::Null));
    let ok: Vec<&Value> = v["options"].as_array().unwrap().iter().filter(|o| o["ok"] == true).collect();
    assert!(ok.is_sorted_by_key(|o| o["week"].as_i64()));
    assert_eq!(v["picked"], json!([ok[0]["crew_id"], ok[1]["crew_id"]]));
    let more = app.call("try.find", &json!({ "date": "2026-12-31", "from": 80, "to": 88, "n": 5, "dept": "deck" })).unwrap();
    assert_eq!((more["short"].as_bool(), more["picked"].as_array().unwrap().len()), (Some(true), ok.len()));
    // Past midnight, and nobody is made up.
    let night = app.call("try.find", &json!({ "date": "2026-12-30", "from": 88, "to": 104, "dept": "catering" })).unwrap();
    let dates: Vec<&Value> = night["options"][0]["drafts"].as_array().unwrap().iter().map(|d| &d["date"]).collect();
    assert_eq!(dates, ["2026-12-30", "2026-12-31"]);
    for (key, bad, error) in [("n", json!(0), "error.job_people"), ("to", json!(80), "error.job_time"), ("from", Value::Null, "error.job_time"), ("date", json!("2027-03-01"), "error.far")] {
        let mut args = args.clone();
        args[key] = bad;
        assert_eq!(app.call("try.find", &args).unwrap_err().1, error);
    }
}

#[test]
fn makes_a_day_safe() {
    let app = ship("ko");
    let (id, _) = person(&app, "able_seaman");
    let v = app.call("try.safe", &json!({ "crew_id": id, "date": TODAY, "drafts": [] })).unwrap();
    let day = app.call("sheet", &json!({ "crew_id": id, "date": TODAY, "drafts": [v["draft"]] })).unwrap()["day"].clone();
    assert_eq!(day["red"], json!([]));
    assert!(!v["removed"].as_array().unwrap().is_empty());
    // Only red hours went.
    assert_eq!(crate::calc::cut(&crate::store::spans_of(&v["removed"]), &[(24, 48), (52, 76)]), []);
    let ranks: Vec<&Value> = v["cover"].as_array().unwrap().iter().map(|c| &c["rank"]).collect();
    assert!(!ranks.contains(&&json!("#able_seaman")) && !ranks.contains(&&json!("#chief_cook")));
    // Work that is going on is no way around it.
    app.call("clock.start", &json!({ "crew_id": id })).unwrap();
    assert!(app.call("try.safe", &json!({ "crew_id": id, "date": TODAY })).is_ok());
    let cook = person(&app, "chief_cook").0;
    assert_eq!(app.call("try.safe", &json!({ "crew_id": cook, "date": TODAY })).unwrap()["removed"], json!([]));
}

const MONTH: (&str, &str) = ("2026-12-01", TODAY);

#[test]
fn fills_in_why() {
    let app = ship("ko");
    let (sailor, name) = person(&app, "able_seaman");
    let args = json!({ "from": MONTH.0, "to": MONTH.1 });
    let seen = Arc::new(std::sync::Mutex::new(String::new()));
    let kept = seen.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        *lock(&kept) = p["input"].as_str().unwrap().to_string();
        let input: Value = serde_json::from_str(p["input"].as_str().unwrap()).unwrap();
        let row = |d: &Value| match d["n"].as_i64().unwrap() {
            1 => json!({ "n": 1, "activity": "stores", "done": "선용품", "action": "fix_record", "remark": "선용품 30개를 실음", "notes": [1] }),
            2 => json!({ "n": 2, "activity": "lunch", "action": "", "remark": "", "notes": [1] }),
            n if !d["notes"].to_string().contains("발전기") => json!({ "n": n, "activity": "cleaning", "done": "교대함", "action": "relief", "remark": "", "notes": [1] }),
            n => json!({ "n": n, "activity": "berthing", "done": d["notes"][0]["text"], "action": "relief", "remark": "작업함", "notes": [1, 99] }),
        };
        Ok(json!({ "value": { "rows": input["days"].as_array().unwrap().iter().map(row).collect::<Vec<_>>() } }))
    }));
    let v = app.call("causes.fill", &args).unwrap();
    let rows = v["rows"].as_array().unwrap();
    assert_eq!((v["by"].as_str(), rows.len()), (Some("model"), 6));
    // Not an action of that activity; a number that is in no note; an activity that is not on the list.
    let stores = rows.iter().find(|r| r["activity"] == "stores").unwrap();
    assert_eq!((&stores["action"], &stores["remark"]), (&Value::Null, &json!("")));
    assert!(rows.iter().any(|r| r["activity"].is_null() && r["why"].is_null() && r["basis"] == json!([])));
    // No note says that anything was done.
    assert_eq!(rows.iter().find(|r| r["activity"] == "cleaning").unwrap()["action"], Value::Null);
    let done = rows.iter().find(|r| r["activity"] == "berthing").unwrap();
    assert_eq!((&done["action"], done["basis"].as_array().unwrap().len()), (&json!("relief"), 1));
    assert!(!["새벽별호", "서민재", "문가온", "차은율"].iter().any(|n| lock(&seen).contains(n)), "no names go out");

    // Names in notes are hidden on the way out and back in the remark.
    app.call("note.save", &json!({ "crew_id": sailor, "date": "2026-12-29", "text": format!("{name}님과 선용품 싣기, {name}님과 교대") })).unwrap();
    answer(&app, json!({ "rows": [{ "n": 1, "activity": "stores", "done": format!("#{sailor}님과 교대"), "action": "relief", "remark": format!("#{sailor}와 선용품을 실음"), "notes": [1] }] }));
    let v = app.call("causes.fill", &json!({ "crew_id": sailor, "date": "2026-12-29" })).unwrap();
    assert_eq!((&v["rows"][0]["remark"], &v["rows"][0]["action"]), (&json!(format!("{name}와 선용품을 실음")), &json!("relief")));

    // Without a note there is nothing to ask.
    for d in ["2026-12-28", "2026-12-29", TODAY] {
        for c in app.call("boot", &json!({})).unwrap()["crew"].as_array().unwrap() {
            app.call("note.save", &json!({ "crew_id": c["id"], "date": d, "text": "" })).unwrap();
        }
    }
    *lock(&app.host.stand_in) = Some(Arc::new(|_| panic!("nothing to ask")));
    let v = app.call("causes.fill", &json!({ "crew_id": sailor, "date": TODAY })).unwrap();
    assert_eq!((&v["rows"][0]["why"], &v["rows"][0]["activity"]), (&json!("no_note"), &Value::Null));
}

#[test]
fn offers_what_others_wrote_when_the_model_is_silent() {
    let app = ship("ko");
    let (sailor, _) = person(&app, "able_seaman");
    let (hand, name) = person(&app, "ordinary_seaman");
    let save = json!({ "rows": [{ "crew_id": hand, "date": TODAY, "activity": "cleaning", "action": "postpone", "remark": "" }, { "crew_id": sailor, "date": TODAY, "activity": null, "action": null, "remark": "" }] });
    assert_eq!(app.call("causes.save", &save).unwrap()["n"], 1);
    app.call("days.save", &json!({ "items": [{ "crew_id": hand, "date": TODAY, "spans": [[0, 32]] }] })).unwrap();
    let v = app.call("causes.fill", &json!({ "crew_id": sailor, "date": TODAY })).unwrap();
    assert_eq!((v["by"].as_str(), &v["rows"][0]["near"][0]["name"], &v["rows"][0]["near"][0]["activity"]), (Some("rules"), &json!(name), &json!("cleaning")));
    let bad = json!({ "rows": [{ "crew_id": sailor, "date": TODAY, "activity": "drill", "action": "relief" }] });
    assert_eq!(app.call("causes.save", &bad).unwrap_err().1, "error.cause");
}

#[test]
fn explains_with_the_right_numbers() {
    let app = ship("ko");
    let args = json!({ "from": MONTH.0, "to": MONTH.1 });
    let v = app.call("violations", &args).unwrap();
    let (bad, days, missing) = (v["bad_people"].to_string(), v["bad_days"].to_string(), v["missing"].to_string());
    let plain = app.call("explain", &args).unwrap();
    assert_eq!(plain["by"], "rules");
    assert!(plain["text"].as_str().unwrap().starts_with(&format!("2026년 12월 1일부터 2026년 12월 30일까지 7명 중 {bad}명, {days}일에 위반이 있었습니다.")));
    let good = format!("2026년 12월 1일부터 2026년 12월 30일까지 승선한 7명 중 {bad}명이 {days}일 동안 기준을 지키지 못했습니다. 주된 작업은 고장 수리였습니다. 까닭을 적지 않은 날이 {missing}일 있습니다.");
    answer(&app, json!({ "text": good }));
    assert_eq!(app.call("explain", &args).unwrap(), json!({ "by": "model", "text": good }));
    // A wrong number: asked once more, then the counted words.
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let n = asked.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        n.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(json!({ "value": { "text": good.replace("7명", "95명") } }))
    }));
    assert_eq!(app.call("explain", &args).unwrap(), plain);
    assert_eq!(asked.load(std::sync::atomic::Ordering::Relaxed), 2);
    assert_eq!(app.call("explain", &json!({ "from": "2026-12-01", "to": "2026-12-10" })).unwrap()["text"], "2026년 12월 1일부터 2026년 12월 10일까지 승선한 7명에게 위반이 없었습니다.");
    assert_eq!(app.call("explain", &json!({ "from": "2026-12-10", "to": "2026-12-01" })).unwrap_err().1, "error.range");
}

fn file(app: &App, v: &Value) -> String {
    std::fs::read_to_string(crate::export::folder(app).join(v["files"][0].as_str().unwrap())).unwrap()
}

#[test]
fn writes_files() {
    let app = ship("ko");
    let (id, _) = person(&app, "able_seaman");
    let line = app.call("crew", &json!({ "id": id })).unwrap();
    app.call("crew.save", &json!({ "id": id, "name": "<b>김/갑\"", "dept": "deck", "rev": line["rev"] })).unwrap();
    app.call("note.save", &json!({ "crew_id": id, "date": "2026-12-29", "text": "=1+1,\"<script>\"" })).unwrap();
    let html = app.call("record.save", &json!({ "crew_id": id, "month": "2026-12", "kind": "html" })).unwrap();
    assert!(html["files"][0].as_str().unwrap().starts_with("tmp/export/"));
    assert_eq!(html["names"][0], "근로휴식기록부__b_김_갑__2026-12.html");
    let page = file(&app, &html);
    assert!(page.contains("&lt;b&gt;김/갑&quot;") && page.contains("&lt;script&gt;") && !page.contains("<script") && !page.contains("http"));
    assert_eq!((page.matches("<tr").count(), page.matches("print-color-adjust").count() > 0, page.contains("class=\"n bad\"")), (32, true, true));
    let csv = file(&app, &app.call("record.save", &json!({ "crew_id": id, "month": "2026-12", "kind": "csv" })).unwrap());
    assert!(csv.starts_with("\u{feff}날짜,선원,직급,근무"));
    assert!(csv.contains("\"'=1+1,\"\"<script>\"\"\"") && csv.contains("2026-12-29,\"<b>김/갑\"\"\",갑판수,06:00-12:00 13:00-19:00 20:00-23:00,9,"));
    // A day ahead stays empty.
    assert!(csv.contains("2026-12-31,\"<b>김/갑\"\"\",갑판수,,,,,,,,,,\r\n"));
    let list = app.call("violations.save", &json!({ "from": MONTH.0, "to": "2027-01-20", "text": "@설명" })).unwrap();
    assert_eq!(list["names"][0], "위반목록_2026-12-01_2027-01-20.csv");
    let list = file(&app, &list);
    assert!(list.ends_with("설명,'@설명\r\n") && list.contains("고장 수리,보상 휴식") && !list.contains("2027-"));
    // Off board is hatched.
    let old = file(&app, &app.call("record.save", &json!({ "crew_id": id, "month": "2026-11", "kind": "html" })).unwrap());
    assert!(old.contains("<tr class=\"off\">"));
}

// ---------- tools ----------

fn tool(app: &App, name: &str, args: Value) -> Result<Value, String> {
    tools::call(app, name, &args, None, false).map_err(|e| e.1)
}
/// The tool that has this action.
fn has(args: &Value) -> String {
    let all = contract::list(false);
    let found = all.iter().find(|t| t["inputSchema"]["properties"]["action"]["enum"].as_array().is_some_and(|l| l.contains(&args["action"])));
    found.map_or(contract::EDIT_DAY, |t| t["name"].as_str().unwrap()).to_string()
}
fn edit(app: &App, args: Value) -> Result<Value, String> {
    tool(app, &has(&args), args)
}
fn card(app: &App, args: &Value) -> Value {
    tools::card(app, &has(args), args, "ko").unwrap_or_else(|e| panic!("{args}: {}", e.1))
}
/// Shows the card and says yes to it.
fn agree(app: &App, args: Value) -> Result<Value, String> {
    let c = card(app, &args);
    tools::call(app, &has(&args), &args, Some(&c["stamp"]), false).map_err(|e| e.1)
}
fn values(card: &Value) -> Vec<String> {
    card["rows"].as_array().unwrap().iter().map(|r| format!("{}: {}", r["label"].as_str().unwrap(), r["value"].as_str().unwrap())).collect()
}

const ASKING: [&str; 9] = ["delete_crew", "shorten_assignment", "delete_assignment", "drop_clock", "set_schedule", "change_rule", "apply_rule", "delete_rule", "clear_sample"];

fn words(v: &Value) -> Vec<&str> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str).collect()
}

#[test]
fn outside_the_app_nothing_that_needs_a_card() {
    let app = ship("ko");
    let inside = contract::list(false);
    assert_eq!(inside.iter().flat_map(|t| words(&t["ask"])).collect::<Vec<_>>(), ASKING);
    for t in &inside {
        let props = t["inputSchema"]["properties"].as_object().unwrap();
        assert!(props.values().all(Value::is_object), "{t}");
    }
    let server = Server(app.clone());
    let out = server.handle(&json!({ "id": 1, "method": "tools/list" })).unwrap()["result"]["tools"].clone();
    // Its one action needs a card.
    assert!(!out.to_string().contains("\"rest_hours_edit_schedule\""));
    for t in out.as_array().unwrap() {
        assert!(t["ask"].is_null() && t["covers"].is_null(), "{t}");
        assert!(words(&t["inputSchema"]["properties"]["action"]["enum"]).iter().all(|a| !ASKING.contains(a)), "{t}");
    }
    for a in ASKING {
        assert!(!out.to_string().contains(&format!("`{a}`: ")), "{a}");
        let said = server.call(&has(&json!({ "action": a })), &json!({ "action": a }));
        assert!(said["isError"] == true && said.to_string().contains("only in a conversation inside the app"), "{a} {said}");
    }
    let said = server.call("rest_hours_record", &json!({ "kind": "violations", "from": "2026-12-01", "to": TODAY }));
    let result: Value = serde_json::from_str(said["content"][1]["text"].as_str().unwrap()).unwrap();
    assert!(std::path::Path::new(result["saved_files"][0].as_str().unwrap()).is_file(), "{said}");
}

#[test]
fn tools_read_what_the_screen_shows() {
    let app = ship("ko");
    let (id, name) = person(&app, "able_seaman");
    let found = tool(&app, "rest_hours_crew", json!({ "query": "갑판수" })).unwrap();
    assert_eq!((&found["result"]["count"], &found["result"]["crew"][0]["crew_id"]), (&json!(1), &json!(id)));
    let one = tool(&app, "rest_hours_crew", json!({ "id": id })).unwrap()["result"].clone();
    assert_eq!(one["name"], json!(name));
    assert!(one["assignments"][0]["id"].is_i64() && one["schedule"]["week"]["mon"][0].is_string(), "{one}");
    let now = tool(&app, "rest_hours_now", json!({})).unwrap()["result"].clone();
    assert_eq!(now["crew"].as_array().unwrap().len(), 7);
    assert!(now["crew"][0]["last_24_hours"]["work"].is_number() && now["crew"][0]["last_7_days"]["rest"].is_number(), "{now}");
    let days = tool(&app, "rest_hours_days", json!({ "crew": [id], "from": "2026-12-01", "to": "2026-12-31" })).unwrap();
    assert_eq!(days["result"]["crew"][0]["days"].as_array().unwrap().len(), 31);
    let range = json!({ "from": "2026-12-01", "to": TODAY });
    let (shown, said) = (app.call("violations", &range).unwrap(), tool(&app, "rest_hours_violations", range).unwrap()["result"].clone());
    assert_eq!((&said["bad_days"], &said["reasons_missing"]), (&shown["bad_days"], &shown["missing"]));
    assert!(said["days"][0]["violations"][0]["what"].is_string() && said["people"][0]["bad_days"].is_number(), "{said}");
    for (tool_name, args) in [
        ("rest_hours_days", json!({ "crew": (1..=16).collect::<Vec<_>>(), "from": TODAY })),
        ("rest_hours_days", json!({ "crew": [id], "from": "2026-12-01", "to": "2027-01-01" })),
        ("rest_hours_days", json!({ "crew": [id] })),
        ("rest_hours_crew", json!({ "id": 999 })),
        ("rest_hours_try", json!({})),
        ("rest_hours_record", json!({ "kind": "month", "crew_id": id, "month": "2026-13" })),
        ("rest_hours_what", json!({})),
    ] {
        let e = tool(&app, tool_name, args.clone()).unwrap_err();
        assert!(!e.starts_with("error."), "{tool_name} {args} {e}");
    }
}

#[test]
fn tools_try_without_saving() {
    let app = ship("ko");
    let (id, _) = person(&app, "able_seaman");
    let read = || tool(&app, "rest_hours_days", json!({ "crew": [id], "from": TODAY, "to": "2027-01-02" })).unwrap();
    let before = read();
    let out = tool(&app, "rest_hours_try", json!({ "days": [{ "crew_id": id, "date": "2026-12-31", "work": ["00:00-20:00"] }], "job": { "date": "2026-12-31", "time": "20:00-22:00", "people": 1 } })).unwrap()["result"].clone();
    assert!(out["crew"][0]["new_bad_days"].as_i64().unwrap() > 0 && out["crew"][0]["violations"][0]["violations"][0]["what"].is_string(), "{out}");
    assert!(out["job"]["picked"].is_array() && !out["job"]["people"].as_array().unwrap().is_empty(), "{out}");
    assert_eq!(read(), before);
}

#[test]
fn tools_change_days_and_take_them_back() {
    let app = ship("ko");
    let (id, _) = person(&app, "able_seaman");
    let work = |d: &str| tool(&app, "rest_hours_days", json!({ "crew": [id], "from": d })).unwrap()["result"]["crew"][0]["days"][0]["work"].clone();
    let (was, next) = (work("2026-12-30"), work("2026-12-31"));
    let set = |mode: &str, list: Value| edit(&app, json!({ "action": "set_days", "mode": mode, "days": list }));
    let day = |hours: Value| json!([{ "crew_id": id, "date": TODAY, "work": hours }]);

    let out = set("replace", day(json!(["08:07-11:50", "22:00-02:00"]))).unwrap();
    assert_eq!(work(TODAY), json!(["08:00-12:00", "22:00-24:00"]));
    assert_eq!(work("2026-12-31")[0].as_str().unwrap().split('-').next(), Some("00:00"));
    assert!(out["result"]["bad_days"].is_number() && out["result"]["violations"].is_array(), "{out}");
    edit(&app, json!({ "action": "undo", "batch": out["result"]["batch"] })).unwrap();
    assert_eq!((work(TODAY), work("2026-12-31")), (was, next));

    set("replace", day(json!(["08:00-12:00"]))).unwrap();
    set("add", day(json!(["13:00-24:00"]))).unwrap();
    assert_eq!(work(TODAY), json!(["08:00-12:00", "13:00-24:00"]));
    let twice = json!([{ "crew_id": id, "date": TODAY, "work": ["01:00-02:00"] }, { "crew_id": id, "date": TODAY, "work": ["03:00-04:00"] }]);
    let first = set("replace", twice).unwrap();
    assert_eq!(work(TODAY), json!(["01:00-02:00", "03:00-04:00"]));
    edit(&app, json!({ "action": "clear_days", "crew_id": id, "dates": [TODAY] })).unwrap();
    assert_eq!(work(TODAY), json!([]));
    assert!(edit(&app, json!({ "action": "undo", "batch": first["result"]["batch"] })).unwrap_err().contains("Nothing was undone"));
    edit(&app, json!({ "action": "revert_days", "crew_id": id, "dates": [TODAY] })).unwrap();

    let kept = work(TODAY);
    let many: Vec<Value> = (0..201).map(|_| json!({ "crew_id": id, "date": TODAY, "work": [] })).collect();
    for list in [json!(many), json!([]), day(json!(["08:00-08:00"])), day(json!(["25:00-26:00"])), day(json!("08:00-12:00")), json!([{ "crew_id": id, "date": "2020-01-01", "work": [] }]), json!([{ "crew_id": id, "date": TODAY, "work": [] }, { "crew_id": 999, "date": TODAY, "work": [] }])] {
        let e = set("replace", list).unwrap_err();
        assert!(!e.starts_with("error."), "{e}");
    }
    assert!(edit(&app, json!({ "action": "clear_days", "crew_id": id, "dates": vec![TODAY; 201] })).is_err());
    assert_eq!(work(TODAY), kept);
}

#[test]
fn tools_write_the_rest_without_a_card() {
    let app = ship("ko");
    let id = edit(&app, json!({ "action": "add_crew", "name": "김준호", "rank": "#oiler", "start": "2026-12-01" })).unwrap()["result"]["crew_id"].clone();
    edit(&app, json!({ "action": "update_crew", "crew_id": id, "dept": "engine" })).unwrap();
    let one = tool(&app, "rest_hours_crew", json!({ "id": id })).unwrap()["result"].clone();
    assert_eq!((&one["name"], &one["dept"], &one["rank"]), (&json!("김준호"), &json!("engine"), &json!("#oiler")));
    let a = one["assignments"][0]["id"].clone();
    edit(&app, json!({ "action": "update_assignment", "assignment_id": a, "end": "2027-03-01", "watch": true })).unwrap();
    assert!(edit(&app, json!({ "action": "add_assignment", "crew_id": id, "rank": "#bosun", "start": "2027-02-01" })).unwrap_err().contains("overlaps"));
    edit(&app, json!({ "action": "add_assignment", "crew_id": id, "rank": "#bosun", "start": "2027-04-01" })).unwrap();
    edit(&app, json!({ "action": "start_work", "crew_id": id })).unwrap();
    time::fix(TODAY, 720);
    let out = edit(&app, json!({ "action": "stop_work", "crew_id": id, "at": "2026-12-30 11:00" })).unwrap();
    assert!(out["result"]["batch"].is_string(), "{out}");
    edit(&app, json!({ "action": "set_note", "crew_id": id, "date": TODAY, "text": "기관실 점검" })).unwrap();
    assert!(edit(&app, json!({ "action": "set_cause", "crew_id": id, "date": TODAY, "activity": "repair", "measure": "nothing_like_it" })).is_err());
    edit(&app, json!({ "action": "set_cause", "crew_id": id, "date": TODAY, "activity": "repair", "measure": "comp_rest", "remark": "" })).unwrap();
    edit(&app, json!({ "action": "set_ship", "name": "가나다호", "imo": "1234567" })).unwrap();
    edit(&app, json!({ "action": "set_ship", "flag": "KR" })).unwrap();
    let all = tool(&app, "rest_hours_crew", json!({})).unwrap()["result"].clone();
    assert_eq!(all["ship"], json!({ "name": "가나다호", "imo": "1234567", "flag": "KR" }));
    assert!(edit(&app, json!({ "action": "set_ship", "imo": "12" })).unwrap_err().contains("7 digits"));
    edit(&app, json!({ "action": "save_rule", "rule": { "name": "우리 기준", "continuous": 8, "day": 11, "week": 80 } })).unwrap();
    assert!(edit(&app, json!({ "action": "save_rule", "rule": { "name": "틀린 기준", "day": 10.1 } })).is_err());
    assert_eq!(edit(&app, json!({ "action": "load_sample" })).unwrap()["result"]["added"], false);
    assert!(edit(&app, json!({ "action": "fly" })).is_err() && edit(&app, json!({ "action": "set_note", "crew_id": id })).is_err());
}

#[test]
fn a_change_that_would_lose_records_is_refused() {
    let app = ship("ko");
    let (id, name) = person(&app, "able_seaman");
    let one = tool(&app, "rest_hours_crew", json!({ "id": id })).unwrap()["result"].clone();
    let a = one["assignments"][0]["id"].clone();
    edit(&app, json!({ "action": "set_note", "crew_id": id, "date": TODAY, "text": "메모" })).unwrap();
    edit(&app, json!({ "action": "set_days", "days": [{ "crew_id": id, "date": TODAY, "work": ["08:00-12:00"] }] })).unwrap();
    let e = edit(&app, json!({ "action": "update_assignment", "assignment_id": a, "end": "2026-12-29" })).unwrap_err();
    assert!(e.contains("shorten_assignment"), "{e}");
    let shorten = json!({ "action": "shorten_assignment", "assignment_id": a, "end": "2026-12-29" });
    assert!(edit(&app, shorten.clone()).unwrap_err().contains("approval"));
    let c = card(&app, &shorten);
    assert!(values(&c)[0].contains(&name) && values(&c)[1].contains("2026-12-29") && values(&c).contains(&"지워지는 메모: 1".to_string()), "{c}");
    let out = agree(&app, shorten).unwrap();
    assert_eq!(out["result"]["lost_notes"], 1);
    assert_eq!(tool(&app, "rest_hours_days", json!({ "crew": [id], "from": TODAY })).unwrap()["result"]["crew"][0]["days"][0]["off_board"], true);
}

#[test]
fn a_card_holds_only_for_what_it_showed() {
    let app = ship("ko");
    let (id, _) = person(&app, "able_seaman");
    let a = tool(&app, "rest_hours_crew", json!({ "id": id })).unwrap()["result"]["assignments"][0]["id"].clone();
    let rule = edit(&app, json!({ "action": "save_rule", "rule": { "name": "우리 기준", "day": 11 } })).unwrap()["result"]["rule_id"].clone();
    let note = |n: i32| edit(&app, json!({ "action": "set_note", "crew_id": id, "date": TODAY, "text": format!("메모 {n}") })).unwrap();
    let changes = |r: i32| edit(&app, json!({ "action": "set_ship", "name": format!("배 {r}") })).unwrap();
    changes(0);
    let days: Vec<(Value, Box<dyn Fn()>)> = vec![
        (json!({ "action": "delete_crew", "crew_id": id }), Box::new(|| drop(note(1)))),
        (json!({ "action": "delete_assignment", "assignment_id": a }), Box::new(|| drop(note(2)))),
        (json!({ "action": "clear_sample" }), Box::new(|| drop(note(3)))),
        (json!({ "action": "set_schedule", "crew_id": id, "week": { "sun": ["08:00-12:00"] } }), Box::new(|| drop(agree(&app, json!({ "action": "set_schedule", "crew_id": id, "week": { "sat": ["09:00-12:00"] } })).unwrap()))),
        (json!({ "action": "change_rule", "rule_id": rule, "rule": { "day": 12 } }), Box::new(|| drop(agree(&app, json!({ "action": "change_rule", "rule_id": rule, "rule": { "week": 78 } })).unwrap()))),
        (json!({ "action": "apply_rule", "rule_id": rule }), Box::new(|| drop(agree(&app, json!({ "action": "change_rule", "rule_id": rule, "rule": { "day": 13 } })).unwrap()))),
        (json!({ "action": "delete_rule", "rule_id": rule }), Box::new(|| drop(agree(&app, json!({ "action": "change_rule", "rule_id": rule, "rule": { "day": 14 } })).unwrap()))),
    ];
    for (args, meanwhile) in &days {
        let c = card(&app, args);
        assert_eq!(c["stamp"], card(&app, args)["stamp"]);
        let rows = c["rows"].as_array().unwrap();
        assert!((1..=12).contains(&rows.len()) && !c.to_string().contains("card."), "{c}");
        println!("{} {:?}", c["title"], values(&c));
        meanwhile();
        let e = tools::call(&app, &has(args), args, Some(&c["stamp"]), false).unwrap_err().1;
        assert!(e.contains("nothing was done"), "{args} {e}");
        assert!(edit(&app, args.clone()).unwrap_err().contains("approval"));
    }
    for (args, _) in days.iter().rev().filter(|x| x.0["action"] != "delete_rule" && x.0["action"] != "clear_sample" && x.0["action"] != "delete_crew") {
        agree(&app, args.clone()).unwrap_or_else(|e| panic!("{args} {e}"));
    }
    assert!(edit(&app, json!({ "action": "delete_rule", "rule_id": rule })).unwrap_err().contains("in use"));
    agree(&app, json!({ "action": "delete_crew", "crew_id": id })).unwrap();
    assert!(tool(&app, "rest_hours_crew", json!({ "id": id })).is_err());
    agree(&app, json!({ "action": "clear_sample" })).unwrap();
    assert_eq!(tool(&app, "rest_hours_crew", json!({})).unwrap()["result"]["count"], 0);
}

#[test]
fn a_schedule_that_breaks_the_rule_names_the_weekday() {
    let app = ship("ko");
    let (id, _) = person(&app, "able_seaman");
    let args = json!({ "action": "set_schedule", "crew_id": id, "week": { "mon": [], "tue": [], "wed": ["00:00-20:00"], "thu": [], "fri": [], "sat": [], "sun": [] } });
    let e = tools::card(&app, &has(&args), &args, "ko").unwrap_err().1;
    assert!(e.contains("wed: ") && !e.contains("mon: "), "{e}");
}

#[test]
fn the_watch_of_a_read_day_is_the_whole_schedule() {
    let app = ship("ko");
    let (id, _) = person(&app, "chief_officer");
    let row = json!({ "crew_id": id, "date": "2026-12-27", "spans": [[32, 48], [52, 68]], "mode": "replace" });
    let v = app.call("log.preview", &json!({ "rows": [row] })).unwrap()["rows"][0].clone();
    assert_eq!((&v["before"], &v["watch"]), (&json!([[16, 32], [64, 80]]), &json!([[16, 32], [64, 80]])));
    let (cook, _) = person(&app, "chief_cook");
    let row = json!({ "crew_id": cook, "date": "2026-12-27", "spans": [[32, 48]], "mode": "replace" });
    assert_eq!(app.call("log.preview", &json!({ "rows": [row] })).unwrap()["rows"][0]["watch"], json!([]));
}

#[test]
fn every_method_and_table_is_answered_for() {
    let told = contract::all();
    let tools = told["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    let covered: Vec<&str> = tools.iter().flat_map(|t| words(&t["covers"])).collect();
    let left = told["left_out"].as_object().unwrap();
    for m in app::METHODS {
        assert!(covered.contains(m) != left.contains_key(*m), "{m}");
    }
    assert!(covered.iter().copied().chain(left.keys().map(String::as_str)).all(|m| app::METHODS.contains(&m)));
    assert_eq!(told["asks"], json!(["assignment.delete", "assignment.save", "clock.drop", "crew.delete", "rule.apply", "rule.delete", "rule.save", "sample.clear", "schedule.save"]));
    let sql = include_str!("../migrations/0001_init.sql");
    let tables: Vec<&str> = sql.lines().filter_map(|l| l.strip_prefix("CREATE TABLE ")?.split([' ', '(']).next()).collect();
    let data = told["data"].as_object().unwrap();
    assert_eq!(tables.len(), data.len());
    for t in tables {
        assert!(words(&data[t]["reads"]).iter().chain(&words(&data[t]["changes"])).all(|n| names.contains(n)), "{t}");
        assert!(!words(&data[t]["reads"]).is_empty() || data[t]["why"] != "", "{t}");
    }
}

#[test]
fn a_tool_refuses_what_it_does_not_take() {
    let app = ship("ko");
    let (id, _) = person(&app, "able_seaman");
    for (name, args, said) in [
        ("rest_hours_crew", json!({ "name": "x" }), "takes no `name`"),
        ("rest_hours_try", json!({ "job": { "date": TODAY, "time": "20:00-22:00", "people": 51 } }), "`job.people` is 51"),
        ("rest_hours_record", json!({ "kind": "year" }), "must be one of: month, violations"),
        ("rest_hours_edit_crew", json!({ "action": "delete_rule", "rule_id": 1 }), "must be one of: add_crew"),
        ("rest_hours_edit_crew", json!({ "action": "update_crew", "crew_id": id, "rank": "#bosun" }), "takes no `rank`"),
        ("rest_hours_edit_assignment", json!({ "action": "add_assignment", "crew_id": id, "rank": "#bosun" }), "needs `start`"),
        ("rest_hours_edit_day", json!({ "action": "set_days", "days": [{ "crew_id": id, "date": TODAY, "work": [], "note": "x" }] }), "takes no `note`"),
        ("rest_hours_edit_schedule", json!({ "action": "set_schedule", "crew_id": id, "week": { "monday": [] } }), "takes no `monday`"),
        ("rest_hours_edit_rule", json!({ "action": "save_rule", "rule": { "name": "x", "day": "10" } }), "`rule.day` must be of type number"),
        ("rest_hours_edit_ship", json!({ "action": "set_ship", "call_sign": "x" }), "takes no `call_sign`"),
        ("rest_hours_sample", json!({ "action": "load_sample", "n": 3 }), "takes no `n`"),
        ("rest_hours_edit", json!({ "action": "set_days" }), "unknown tool"),
    ] {
        let e = tool(&app, name, args).unwrap_err();
        assert!(e.contains(said), "{name}: {e}");
    }
}

#[test]
fn tools_reach_the_rest_of_the_screen() {
    let app = ship("ko");
    let ((sailor, _), (cook, _)) = (person(&app, "able_seaman"), person(&app, "chief_cook"));
    let all = || tool(&app, "rest_hours_crew", json!({})).unwrap()["result"].clone();
    let rev = app.call("rev", &json!({})).unwrap();
    edit(&app, json!({ "action": "show_together", "crew": [sailor, cook] })).unwrap();
    assert_ne!(app.call("rev", &json!({})).unwrap(), rev);
    let mut both = vec![sailor, cook];
    both.sort_unstable();
    let mut shown: Vec<i64> = all()["shown_together"].as_array().unwrap().iter().filter_map(Value::as_i64).collect();
    shown.sort_unstable();
    assert_eq!(shown, both);
    assert!(edit(&app, json!({ "action": "show_together", "crew": [999] })).is_err());
    assert_eq!(app.call("team", &json!({})).unwrap()["crew"].as_array().unwrap().len(), 2);
    edit(&app, json!({ "action": "show_together", "crew": [] })).unwrap();
    assert_eq!(all()["shown_together"], json!([]));

    let rule = json!({ "name": "근로 기준", "about": "회사", "basis": "work", "day": 14, "split": 9.5, "opa": true, "opa_day": 14.5, "opa_three": 35 });
    let id = edit(&app, json!({ "action": "save_rule", "rule": rule })).unwrap()["result"]["rule_id"].clone();
    let of = |id: &Value| all()["rules"].as_array().unwrap().iter().find(|r| r["id"] == *id).unwrap().clone();
    let r = of(&id);
    assert_eq!((&r["split"], &r["opa_day"], &r["opa_three"], &r["about"], &r["used_by"], &r["people"]), (&json!(9.5), &json!(14.5), &json!(35.0), &json!("회사"), &json!([]), &json!(0)));
    let change = json!({ "action": "change_rule", "rule_id": id, "rule": { "split": 9, "opa_day": 14 } });
    assert!(values(&card(&app, &change)).iter().any(|v| v.contains("9시간 30분 → 9시간") && v.contains("14시간 30분 → 14시간")), "{:?}", values(&card(&app, &change)));
    agree(&app, change).unwrap();
    assert_eq!(of(&id)["split"], 9.0);
    assert!(edit(&app, json!({ "action": "save_rule", "rule": { "name": "휴식", "day": 10, "split": 9 } })).unwrap_err().contains("same as `day`"));

    let one = |args: Value| tool(&app, "rest_hours_try", json!({ "safe": args }));
    let work = json!([{ "crew_id": sailor, "date": TODAY, "work": ["00:00-24:00"] }]);
    let safe = tool(&app, "rest_hours_try", json!({ "days": work, "safe": { "crew_id": sailor, "date": TODAY } })).unwrap()["result"]["safe"].clone();
    let shown = app.call("try.safe", &json!({ "crew_id": sailor, "date": TODAY, "drafts": [{ "crew_id": sailor, "date": TODAY, "spans": [[0, 96]] }] })).unwrap();
    assert!(!safe["to_rest"].as_array().unwrap().is_empty() && safe["to_rest"].as_array().unwrap().len() == shown["removed"].as_array().unwrap().len(), "{safe} {shown}");
    assert_eq!(safe["who_could_work_them"].as_array().unwrap().len(), shown["cover"].as_array().unwrap().len());
    assert!(one(json!({ "crew_id": sailor, "date": "2026-12-29" })).unwrap_err().contains("today and later"));
}

#[test]
fn a_clock_goes_only_after_a_card() {
    let app = ship("ko");
    let id = hire(&app, "김준호", "#oiler");
    let drop = json!({ "action": "drop_clock", "crew_id": id });
    assert!(edit(&app, drop.clone()).unwrap_err().contains("No clock"));
    edit(&app, json!({ "action": "start_work", "crew_id": id })).unwrap();
    assert!(edit(&app, drop.clone()).unwrap_err().contains("approval"));
    assert!(values(&card(&app, &drop)).contains(&"시작한 시각: 2026-12-30 10:00".to_string()));
    agree(&app, drop.clone()).unwrap();
    assert!(edit(&app, drop).unwrap_err().contains("No clock"));
}

#[test]
fn what_is_empty_is_empty_when_the_tool_says_so() {
    let app = ship("ko");
    let (id, _) = person(&app, "able_seaman");
    let day = || tool(&app, "rest_hours_days", json!({ "crew": [id], "from": TODAY })).unwrap()["result"]["crew"][0]["days"][0].clone();
    edit(&app, json!({ "action": "set_cause", "crew_id": id, "date": TODAY, "activity": "stores", "measure": "relief" })).unwrap();
    edit(&app, json!({ "action": "set_days", "days": [{ "crew_id": id, "date": TODAY, "work": ["00:00-24:00"] }] })).unwrap();
    assert_eq!(day()["reason"]["activity"], "stores");
    edit(&app, json!({ "action": "set_days", "days": [{ "crew_id": id, "date": TODAY, "work": [] }] })).unwrap();
    assert!(day().get("reason").is_none(), "{}", day());

    let last = || tool(&app, "rest_hours_now", json!({})).unwrap()["result"]["crew"].as_array().unwrap().iter().find(|r| r["crew_id"] == id).unwrap()["last_7_days"].clone();
    assert!(last()["work"].is_number());
    let rule = edit(&app, json!({ "action": "save_rule", "rule": { "name": "하루만", "day": 10 } })).unwrap()["result"]["rule_id"].clone();
    agree(&app, json!({ "action": "apply_rule", "rule_id": rule })).unwrap();
    assert!(last()["work"].is_null() && last()["rest"].is_null(), "{}", last());
}

/// The arguments with null for everything else the tool could take and does not give a meaning to.
fn with_nulls(args: &Value) -> Value {
    let all = contract::list(false);
    let props = all.iter().find(|t| t["name"] == has(args)).unwrap()["inputSchema"]["properties"].clone();
    let mut out = args.clone();
    for (k, p) in props.as_object().unwrap() {
        if out.get(k).is_none() && !p["type"].is_array() {
            out[k] = Value::Null;
        }
    }
    out
}

#[test]
fn null_for_what_is_not_meant_erases_nothing() {
    let app = ship("ko");
    let id = edit(&app, json!({ "action": "add_crew", "name": "김준호", "dept": "engine", "rank": "#oiler", "start": "2026-12-01", "end": "2027-03-01", "watch": true, "may_vary": true, "note": "지어낸 메모" })).unwrap()["result"]["crew_id"].clone();
    let one = || tool(&app, "rest_hours_crew", json!({ "id": id, "query": null })).unwrap()["result"].clone();
    let a = one()["assignments"][0].clone();
    edit(&app, with_nulls(&json!({ "action": "update_assignment", "assignment_id": a["id"], "rank": "#fitter" }))).unwrap();
    let b = one()["assignments"][0].clone();
    for k in ["start", "end", "watch", "may_vary", "note"] {
        assert_eq!(a[k], b[k], "{k}");
    }
    agree(&app, with_nulls(&json!({ "action": "shorten_assignment", "assignment_id": a["id"], "end": "2027-02-01" }))).unwrap();
    assert_eq!((&one()["assignments"][0]["start"], &one()["assignments"][0]["note"]), (&a["start"], &a["note"]));
    edit(&app, with_nulls(&json!({ "action": "update_crew", "crew_id": id, "name": "김준서" }))).unwrap();
    assert_eq!(one()["dept"], "engine");

    let ship = || tool(&app, "rest_hours_crew", json!({})).unwrap()["result"]["ship"].clone();
    edit(&app, json!({ "action": "set_ship", "name": "가나다호", "imo": "1234567", "flag": "KR" })).unwrap();
    edit(&app, with_nulls(&json!({ "action": "set_ship", "flag": "PA" }))).unwrap();
    assert_eq!(ship(), json!({ "name": "가나다호", "imo": "1234567", "flag": "PA" }));

    let (sailor, _) = person(&app, "able_seaman");
    agree(&app, json!({ "action": "set_schedule", "crew_id": sailor, "week": { "sat": ["09:00-12:00"], "sun": null }, "from": null, "watch": null })).unwrap();
    let rule = edit(&app, json!({ "action": "save_rule", "rule": { "name": "우리 기준", "about": "회사", "basis": "work", "day": 12, "opa": true, "opa_day": 14.5 } })).unwrap()["result"]["rule_id"].clone();
    agree(&app, json!({ "action": "change_rule", "rule_id": rule, "rule": { "day": 13, "name": null, "about": null, "basis": null, "opa": null, "opa_day": null } })).unwrap();
    let all = tool(&app, "rest_hours_crew", json!({})).unwrap()["result"]["rules"].clone();
    let r = all.as_array().unwrap().iter().find(|r| r["id"] == rule).unwrap().clone();
    assert_eq!((&r["name"], &r["about"], &r["basis"], &r["opa"], &r["opa_day"], &r["day"]), (&json!("우리 기준"), &json!("회사"), &json!("work"), &json!(true), &json!(14.5), &json!(13.0)));
}

#[test]
fn a_reason_keeps_its_remark_unless_another_is_given() {
    let app = ship("ko");
    let (id, _) = person(&app, "able_seaman");
    let set = |more: Value| {
        let mut args = json!({ "action": "set_cause", "crew_id": id, "date": TODAY, "activity": "repair", "measure": "comp_rest" });
        more.as_object().unwrap().iter().for_each(|(k, v)| args[k] = v.clone());
        edit(&app, args).unwrap();
        app.call("sheet", &json!({ "crew_id": id, "date": TODAY })).unwrap()["day"]["cause"]["remark"].clone()
    };
    assert_eq!(set(json!({ "remark": "지어낸 비고" })), "지어낸 비고");
    assert_eq!(set(json!({})), "지어낸 비고");
    assert_eq!(set(json!({ "remark": null })), "지어낸 비고");
    assert_eq!(set(json!({ "remark": "" })), "");
}

#[test]
fn what_comes_with_the_plugin_is_known_by_its_name_in_any_language() {
    let app = ship("ko");
    let id = edit(&app, json!({ "action": "add_crew", "name": "김준호", "rank": "Chief Cook", "start": "2026-12-01" })).unwrap()["result"]["crew_id"].clone();
    let one = || tool(&app, "rest_hours_crew", json!({ "id": id })).unwrap()["result"].clone();
    assert_eq!(one()["rank"], "#chief_cook");
    let a = one()["assignments"][0]["id"].clone();
    edit(&app, json!({ "action": "update_assignment", "assignment_id": a, "rank": "chief_officer" })).unwrap();
    assert_eq!(one()["rank"], "#chief_officer");
    let rules = || tool(&app, "rest_hours_crew", json!({})).unwrap()["result"].clone();
    let rule = rules()["rules"][0]["id"].clone();
    agree(&app, json!({ "action": "apply_rule", "rule_id": rule, "rank": "Chief Officer" })).unwrap();
    assert!(rules()["ranks_with_own_rule"].to_string().contains("#chief_officer"), "{}", rules()["ranks_with_own_rule"]);

    // A rank a person typed before stays that rank.
    let typed = hire(&app, "이서준", "Chief Mate X");
    edit(&app, json!({ "action": "add_crew", "name": "박도윤", "rank": "Chief Mate X", "start": "2026-12-01" })).unwrap();
    assert_eq!(tool(&app, "rest_hours_crew", json!({ "id": typed })).unwrap()["result"]["rank"], "Chief Mate X");

    let n = rules()["rules"].as_array().unwrap().len();
    for lang in ["en", "fr"] {
        for key in ["stcw", "mlc_work"] {
            let name = app.env().texts.t(lang, &format!("rule.name.{key}"), &[]);
            if !name.starts_with("rule.") {
                let e = edit(&app, json!({ "action": "save_rule", "rule": { "name": name, "day": 10 } })).unwrap_err();
                assert!(e.contains("comes with"), "{e}");
            }
        }
    }
    assert_eq!(rules()["rules"].as_array().unwrap().len(), n);
}

#[test]
fn a_filter_that_would_not_be_followed_is_refused() {
    let app = ship("ko");
    let (id, _) = person(&app, "able_seaman");
    let of = |name: &str, more: Value| {
        let mut args = json!({ "from": "2026-12-01", "to": TODAY });
        more.as_object().unwrap().iter().for_each(|(k, v)| args[k] = v.clone());
        tool(&app, name, args)
    };
    let all = of("rest_hours_violations", json!({})).unwrap()["result"]["people"].as_array().unwrap().len();
    for rank in ["#able_seaman", "갑판수", "Able seaman"] {
        let some = of("rest_hours_violations", json!({ "ranks": [rank] })).unwrap()["result"]["people"].clone();
        assert!(some.as_array().unwrap().len() < all && some[0]["crew_id"] == id, "{rank}: {some}");
    }
    for more in [json!({ "ranks": ["#no_such_rank"] }), json!({ "crew": [999] }), json!({ "crew": [null] })] {
        assert!(of("rest_hours_violations", more.clone()).is_err(), "{more}");
        let mut file = more.clone();
        file["kind"] = json!("violations");
        assert!(of("rest_hours_record", file).is_err(), "{more}");
    }
    let e = of("rest_hours_record", json!({ "kind": "violations", "crew_id": id })).unwrap_err();
    assert!(e.contains("takes no `crew_id`"), "{e}");
    for more in [json!({ "crew": [id] }), json!({ "from": TODAY }), json!({ "text": "x" })] {
        let mut args = json!({ "kind": "month", "crew_id": id });
        more.as_object().unwrap().iter().for_each(|(k, v)| args[k] = v.clone());
        assert!(tool(&app, "rest_hours_record", args).unwrap_err().contains("takes no"), "{more}");
    }
    assert!(tool(&app, "rest_hours_crew", json!({ "id": id, "query": "없는 사람" })).unwrap_err().contains("`query`"));
    assert!(tool(&app, "rest_hours_try", json!({ "job": { "date": TODAY, "time": "20:00-22:00", "crew": [999] } })).is_err());
}

#[test]
fn a_cut_list_says_how_many_there_are() {
    let app = ship("ko");
    for i in 0..205 {
        app.call("crew.save", &json!({ "name": format!("시험 {i}"), "dept": "deck" })).unwrap();
    }
    let crew = tool(&app, "rest_hours_crew", json!({})).unwrap();
    assert_eq!((crew["result"]["crew"].as_array().unwrap().len(), &crew["result"]["count"], &crew["summary"]), (200, &json!(212), &json!("212 seafarers.")));

    let id = edit(&app, json!({ "action": "add_crew", "name": "김준호", "rank": "#oiler", "start": "2026-01-01" })).unwrap()["result"]["crew_id"].clone();
    let days: Vec<Value> = (0..230).map(|n| json!({ "crew_id": id, "date": time::text(app.now().day - n), "work": ["00:00-20:00"] })).collect();
    let tried = tool(&app, "rest_hours_try", json!({ "days": days[..60] })).unwrap()["result"]["crew"][0].clone();
    assert_eq!(tried["bad_days"], json!(tried["violations"].as_array().unwrap().len()));
    edit(&app, json!({ "action": "set_days", "days": days[..200] })).unwrap();
    edit(&app, json!({ "action": "set_days", "days": days[200..] })).unwrap();
    let v = tool(&app, "rest_hours_violations", json!({ "from": "2026-01-02", "to": TODAY, "crew": [id] })).unwrap();
    let r = &v["result"];
    assert_eq!((r["days"].as_array().unwrap().len(), &r["days_in_all"]), (200, &r["bad_days"]), "{}", v["summary"]);
    assert!(r["bad_days"].as_i64().unwrap() >= 230 && v["summary"].as_str().unwrap().contains(&format!("on {} days", r["bad_days"])), "{}", v["summary"]);
}
