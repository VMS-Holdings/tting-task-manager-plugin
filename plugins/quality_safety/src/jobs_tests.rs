use crate::guard::bench::{Bench, whys};
use crate::jobs::{call, detail};
use crate::store::{self, Cx};
use crate::{permits, risks};
use plugin_kit::serde_json::{Value, json};

const DAY: &str = "2026-12-30T08:00";

fn job(cx: &Cx, more: Value) -> Value {
    let mut set = json!({ "title": "배관 교체", "place": "기계실", "lead": { "name": "한도윤" }, "crew": [{ "name": "정예린" }, { "name": "윤하람" }] });
    set.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    call(cx, "job.save", &json!({ "set": set })).unwrap()["record"].clone()
}

fn see(cx: &Cx, j: &Value) -> Value {
    detail(cx, &json!({ "kind": "job", "id": j["id"] })).unwrap()
}

fn act(cx: &Cx, method: &str, j: &Value, more: Value) -> Value {
    let mut args = json!({ "id": j["id"] });
    args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    call(cx, method, &args).unwrap()
}

/// Answers every control with yes but the ones named.
fn check(cx: &Cx, j: &Value, missing: &[&str]) -> Value {
    let mut answers = json!({});
    for c in see(cx, j)["controls"].as_array().unwrap() {
        let key = c["key"].as_str().unwrap();
        answers[key] = json!(!missing.contains(&key));
    }
    act(cx, "job.check", j, json!({ "answers": answers, "differs": false, "by": { "name": "정예린" } }))
}

fn states(j: &Value) -> Vec<&str> {
    j["stages"].as_array().unwrap().iter().map(|x| x["state"].as_str().unwrap()).collect()
}

fn permit(cx: &Cx, j: &Value) -> Value {
    let set = json!({ "type": "hot", "title": "용접", "zone": "기계실", "start": DAY, "end": "12:00", "holder": { "name": "윤하람" }, "crew": [{ "name": "윤하람" }],
        "extra": { "watch": "정예린" }, "points": [{ "name": "V-1" }], "job": j["id"] });
    let p = permits::call(cx, "permit.save", &json!({ "set": set })).unwrap()["record"].clone();
    permits::call(cx, "permit.point", &json!({ "id": p["id"], "point": "p1", "method": "tag", "by": { "name": "한도윤" } })).unwrap();
    permits::call(cx, "permit.issue", &json!({ "id": p["id"], "by": { "name": "한도윤" }, "checks": vec![true; 5] })).unwrap()["record"].clone()
}

#[test]
fn a_safe_job_needs_only_its_check() {
    let b = Bench::new();
    let cx = &b.at(DAY);
    let j = job(cx, json!({}));
    assert_eq!(states(&j), ["next", "skip", "skip", "skip", "wait"]);
    assert_eq!(j["controls"].as_array().unwrap().len(), 5);
    let half = act(cx, "job.check", &j, json!({ "answers": { "b1": true, "b2": true } }));
    assert_eq!(half["blocked"][0], json!({ "why": "block.answers", "vars": { "n": 4 } }), "three controls and whether today differs");
    let differs = act(cx, "job.check", &j, json!({ "answers": { "b1": true, "b2": true, "b3": true, "b4": true, "b5": true }, "differs": true }));
    assert_eq!(whys(&differs), ["differs"]);
    assert_eq!(whys(&act(cx, "job.go", &j, json!({ "to": "start" }))), ["check"]);
    assert_eq!(states(&check(cx, &j, &[])["record"]), ["done", "skip", "skip", "skip", "next"]);
    assert_eq!(act(cx, "job.go", &j, json!({ "to": "start" }))["record"]["status"], "working");
    let end = act(cx, "job.go", &j, json!({ "to": "finish", "lesson": "긴 렌치를 챙기세요" }))["record"].clone();
    assert_eq!((&end["status"], states(&end)[4]), (&json!("done"), "done"));
    assert_eq!(call(cx, "job.delete", &json!({ "ids": [j["id"]] })).unwrap()["failed"][0]["no"], "JOB-0001");
    assert_eq!(job(cx, json!({ "place": "옥상" }))["lessons"][0]["text"], "긴 렌치를 챙기세요", "the same name");
    assert_eq!(job(cx, json!({ "title": "다른 일" }))["lessons"], json!([]), "the same place without the same danger");
}

#[test]
fn a_missing_control_stops_the_job_and_is_told_the_next_time() {
    let b = Bench::new();
    let cx = &b.at(DAY);
    let r = risks::call(cx, "risk.save", &json!({ "set": { "title": "화재", "likelihood": 3, "severity": 4 } })).unwrap()["record"].clone();
    let c = risks::call(cx, "control.save", &json!({ "set": { "title": "불티막 설치" }, "risk": r["id"] })).unwrap()["record"]["id"].clone();
    risks::call(cx, "control.save", &json!({ "set": { "title": "아직 예정", "state": "planned" }, "risk": r["id"] })).unwrap();
    let key = format!("c{c}");
    let j = job(cx, json!({ "risks": [r["id"]] }));
    assert_eq!((j["controls"].as_array().unwrap().len(), &j["controls"][0]["key"]), (6, &json!(key)));
    let kept = act(cx, "job.draftcheck", &j, json!({ "answers": { &key: false }, "differs": null }));
    assert_eq!((&kept["ok"], &see(cx, &j)["rev"], &see(cx, &j)["draft"]["answers"][&key]), (&json!(true), &j["rev"], &json!(false)));
    let bad = check(cx, &j, &[&key])["record"].clone();
    assert_eq!((&bad["status"], &bad["halt"]["why"], states(&bad)[0], states(&bad)[4]), (&json!("stopped"), &json!("block.check_failed"), "stop", "wait"));
    assert_eq!(bad["halt"]["vars"]["names"], "불티막 설치");
    assert_eq!(whys(&act(cx, "job.go", &j, json!({ "to": "start" }))), ["check_failed"]);
    let later = &b.at("2026-12-31T08:00");
    assert_eq!(job(later, json!({ "risks": [r["id"]] }))["controls"][0]["failed_at"], cx.now, "before anyone answers");
    let good = check(later, &j, &[])["record"].clone();
    assert_eq!((&good["check"]["round"], good["rounds"].as_array().unwrap().len(), &good["status"]), (&json!(2), 1, &json!("ready")));
    assert_eq!(job(&b.at("2027-01-01T08:00"), json!({ "risks": [r["id"]] }))["controls"][0]["failed_at"], Value::Null, "it was there the last time");
}

#[test]
fn dangerous_work_goes_through_every_stage() {
    let b = Bench::new();
    let cx = &b.at(DAY);
    let j = job(cx, json!({ "hazards": ["hot"] }));
    check(cx, &j, &[]);
    assert_eq!(whys(&act(cx, "job.go", &j, json!({ "to": "start" }))), ["plan", "permit"]);
    let steps = json!([{ "title": "물 빼기", "controls": ["밸브 잠그기"], "permits": [], "hold": true }, { "title": "자르기", "controls": ["불티막", "소화기"], "permits": ["hot"], "hold": true }]);
    let j = act(cx, "job.plan", &j, json!({ "steps": steps }))["record"].clone();
    assert_eq!(whys(&json!({ "blocked": j["blocks"] })), ["crew_sign", "lead_sign", "permit", "confirm"]);
    assert_eq!((states(&j), &j["stages"][1]["vars"]), (vec!["done", "next", "wait", "wait", "wait"], &json!({ "n": 0, "of": 2 })));
    let sign = |who: &Value, role: &str| act(cx, "job.sign", &j, json!({ "who": who, "sign": b.sign(cx), "role": role }));
    let all = || {
        j["crew"].as_array().unwrap().iter().for_each(|p| { sign(p, "crew"); });
        sign(&j["lead"], "lead")
    };
    assert_eq!(call(cx, "job.sign", &json!({ "id": j["id"], "who": j["crew"][0], "sign": "없음", "role": "crew" })).unwrap_err().1, "error.sign");
    assert_eq!(whys(&sign(&j["lead"], "lead")), ["crew_sign"]);
    assert_eq!(all()["record"]["stages"][1]["state"], "done");

    let same = act(cx, "job.plan", &j, json!({ "steps": j["steps"] }))["record"].clone();
    assert!(same["review"].is_object(), "nothing changed");
    let mut other = j["steps"].clone();
    other[1]["controls"] = json!(["불티막"]);
    let undone = act(cx, "job.plan", &j, json!({ "steps": other }))["record"].clone();
    assert_eq!((&undone["review"], &undone["crew"][0]["sign"], &undone["steps"][1]["id"]), (&Value::Null, &Value::Null, &json!("t2")));
    assert_eq!(store::history(cx.c, j["id"].as_i64().unwrap()).unwrap()[0]["what"], "did.unsigned");
    assert_eq!(whys(&act(cx, "job.confirm", &j, json!({ "done": { "t1:0": true } }))), ["crew_sign", "lead_sign"]);
    all();

    let p = permit(cx, &j);
    act(cx, "job.confirm", &j, json!({ "done": { "t1:0": true, "t2:0": false } }));
    assert_eq!(whys(&act(cx, "job.go", &j, json!({ "to": "start" }))), ["confirm"]);
    act(cx, "job.confirm", &j, json!({ "done": { "t2:0": true } }));
    assert_eq!(act(cx, "job.go", &j, json!({ "to": "start" }))["record"]["status"], "working");

    permits::call(cx, "permit.pause", &json!({ "ids": [p["id"]], "why": "비" })).unwrap();
    let seen = see(cx, &j);
    assert_eq!((&seen["status"], seen["halt"]["vars"]["no"].as_str()), (&json!("stopped"), Some("P-0001")));
    assert_eq!(whys(&act(cx, "job.go", &j, json!({ "to": "release", "step": "t1" }))), ["permit_paused"]);
    permits::call(cx, "permit.resume", &json!({ "id": p["id"], "by": { "name": "한도윤" }, "rechecked": true })).unwrap();
    assert_eq!(see(cx, &j)["status"], "working");
    assert_eq!(see(&b.at("2026-12-30T12:00"), &j)["status"], "stopped", "the permit is over");

    permits::call(cx, "permit.lock", &json!({ "id": p["id"], "who": p["crew"][0]["id"], "on": true, "lock": "3" })).unwrap();
    assert_eq!(whys(&act(cx, "job.go", &j, json!({ "to": "release", "step": "t2" }))), ["hold"]);
    act(cx, "job.go", &j, json!({ "to": "release", "step": "t1" }));
    let end = act(cx, "job.go", &j, json!({ "to": "finish" }));
    assert_eq!(whys(&end), ["hold", "locks", "locks_off"]);
    let released = act(cx, "job.go", &j, json!({ "to": "release", "step": "t2" }))["record"].clone();
    assert_eq!((&released["steps"][1]["released"]["by"]["name"], &released["open_locks"]), (&json!("한도윤"), &json!(1)));
    permits::call(cx, "permit.lock", &json!({ "id": p["id"], "who": p["crew"][0]["id"], "on": false })).unwrap();
    permits::call(cx, "permit.return", &json!({ "id": p["id"] })).unwrap();
    assert_eq!(see(cx, &j)["need_permits"], json!([]), "handed back while the job ends");
    assert_eq!(act(cx, "job.go", &j, json!({ "to": "finish", "locks_off": true, "lesson": "밸브 뒤 볼트" }))["record"]["status"], "done");
    let rows = call(cx, "job.lessons", &json!({ "title": "x", "place": " 기계실", "hazards": ["hot", "high"] })).unwrap();
    assert_eq!((&rows["rows"][0]["text"], &rows["rows"][0]["job"]), (&json!("밸브 뒤 볼트"), &json!("배관 교체")));
}

#[test]
fn a_meeting_ends_when_everyone_has_signed() {
    let b = Bench::new();
    let cx = &b.at(DAY);
    let j = job(cx, json!({}));
    let agenda = json!([{ "key": "past", "answer": "no" }, { "key": "new", "answer": "yes", "note": "통로에 호스" }, { "key": "general", "answer": "na" }]);
    let set = json!({ "lead": { "name": "한도윤" }, "team": "설비팀", "topic": "화기 작업", "notes": "불티막 먼저", "agenda": agenda, "jobs": [j["id"]],
        "crew": [{ "who": { "name": "정예린" }, "sign": b.sign(cx) }, { "who": { "name": "윤하람" }, "sign": null }] });
    let no = call(cx, "meeting.save", &json!({ "set": set, "finish": true })).unwrap();
    assert_eq!(no["blocked"][0], json!({ "why": "block.crew_sign", "vars": { "names": "윤하람" } }));
    let m = call(cx, "meeting.save", &json!({ "set": set })).unwrap()["record"].clone();
    assert_eq!((&m["status"], &m["signed"], &m["jobs"][0]["title"]), (&json!("draft"), &json!(1), &json!("배관 교체")));
    let mut crew = m["crew"].clone();
    crew[1]["sign"] = json!(b.sign(cx));
    let done = call(cx, "meeting.save", &json!({ "id": m["id"], "rev": m["rev"], "set": { "crew": crew }, "finish": true })).unwrap()["record"].clone();
    assert_eq!((&done["status"], &done["signed"], &done["edited_after"]), (&json!("done"), &json!(2), &json!(false)));
    let late = call(&b.at("2026-12-30T09:00"), "meeting.save", &json!({ "id": m["id"], "set": { "notes": "소화기도" } })).unwrap()["record"].clone();
    assert_eq!((&late["edited_after"], &late["crew"][0]["sign"]), (&json!(true), &done["crew"][0]["sign"]));
}
