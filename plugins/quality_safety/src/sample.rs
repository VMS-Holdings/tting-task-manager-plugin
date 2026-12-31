//! A made-up small metal shop to look around in. It is made with the same methods as the person's own records, each at its own
//! moment in the past, so that every rule and every number of it is real.
use crate::app;
use crate::clock::{self, DAY, MINUTE};
use crate::store::{self, Cx, Rec};
use crate::{actions, checklists, inspections};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};
use std::collections::HashSet;

const HOUR: i64 = 60 * MINUTE;
/// Two scribbles as PNG in base64.
const SIGNS: [&str; 2] = [
    "iVBORw0KGgoAAAANSUhEUgAAAPAAAABQAQMAAAAdh2o/AAAABlBMVEX///8bHyMqjOADAAAAAnRSTlMA/1uRIrUAAAHHSURBVHja7ZU7csMgEIYhFLjjAplwhZzAXMxj1KXMldzlGppJkVYzaciMIrJP2cRYB0hMYct8iN3992Fj7usfLrts4lSnrZdrrRvYAT7dxgGw3B47OFZXZzEzdDwb4QJ68j0jeX0t9vDMN+BBwqE5YwtuTWT6A0kcm7iQ+EKmPeLUiOTxsEULcaZ7c2kwmULZ8xTQQ4lSVSGcyP2IuBwazDENxi14CCI5XmP4DLPZ4+Nh32g6iIk4GXrv2GL1P58MWU0d7EZTWUATlw6ewDNDEYf5GtsJhCN9je/hAlJbktNdqLbTCinpxPJL4e5o92nFlfyj2sPPRy4VxV+LZEdqZi+iCM6zZidQYSZJCKsG6VKcXpdVTD8GwaMmLzusPH52k+JBsgOO1/UmWxRr8kCVvLppFinMRXEsVNAcpMlyy6wYnMCuEZxe2AfFFqOGnhQc3liLIpj6KUJXMvbv9B2KVCXKQz3N2H1SHmLhknHcy1lb3n7Tb2oNcIDbDHTXXq5njGNE5kjWiuKeyWQKaPnd/bRRx8bkRRtQafF2qlcjzi/nqdKZHo7x7amnGekvwoebGAvBPN+euMPmQA7b2G9P+4f7H95fWT+0UuUR9/OGuwAAAABJRU5ErkJggg==",
    "iVBORw0KGgoAAAANSUhEUgAAAPAAAABQAQMAAAAdh2o/AAAABlBMVEX///8bHyMqjOADAAAAAnRSTlMA/1uRIrUAAAIESURBVHja7ZXNbeMwEIUlEAgvC2gryLSwFWja2oMg6bZlpJSogy0hArYBHbmIQGbe0JTGtmzkbJgHItYnkW/e/KSqnuvx1q/7+Pd9vH4Dv97EERuPt/Cg23wLM7YU9KXpAOPcBAUuHcgkfPKZZPMpXUtogEOSvUkJEpp0hvEosOyUIKFOWchpeeCuWUTFNES9wn7uFmAnqnpBI85IJoJacS3fdRLBXA2C5dHPgnFTD3fkAF5gAQIs99cItpWL8cSvtVzcRPnDms4IQLCLECGv8Iahkyq/6Hnpz6Lu7sENil1QzH+hmv5B3QmLkzSK9KCWjdnePaPwc5RDgoLqIjnItRjPI7CLWc+ef4m18pNkbt1Lz6SOgxrv565Sg+BF3F1t5QM3i/ddCbNckXGvuF777VhvMHFOW2wVTxcVQTRq2oZ200xvBktUSBu/49cn7GIyGPUiuPnAr/+aX4vFbk2mqgrAncXIOIJTvCK8lQ2GFR2yDNEdwgutxaw4x9SBhN5iaZS+9GHflp7asBQSHqIVcky2EbSQgNEK2ZFhMZ5XUn6Q6kPxk2eLpVhxpNvKhaYzPIxUKt4Bv5gm69F8VCreVoIuCZkW2iplvZ5cPtI2Zs7WD82Gy3V9Pd0o93eKp3cv59KsZnA8nmqUxw3dmKxNnhQuHOPDWWYmS4p35zWH5z/Eh1lfSEz2/zGvL2UAAAAASUVORK5CYII=",
];

struct Shop<'a> {
    cx: &'a Cx<'a>,
    people: Vec<Value>,
}

fn names(people: &[&Value]) -> Value {
    people.iter().map(|p| (*p).clone()).collect()
}

fn id(rec: &Value) -> i64 {
    rec["id"].as_i64().unwrap_or(0)
}

/// Typed local time, as the screen sends it.
fn typed(ms: i64) -> String {
    clock::local(ms).format("%Y-%m-%dT%H:%M").to_string()
}

impl Shop<'_> {
    fn t(&self, key: &str) -> String {
        self.cx.t(&format!("sample.{key}"), &[])
    }

    /// The parts of one text, kept as `a|b|c`.
    fn parts(&self, key: &str) -> Vec<String> {
        self.cx.list(&format!("sample.{key}"))
    }

    /// The same storage `ago` before now, in the hands of one of the people.
    fn at(&self, ago: i64, who: usize) -> Cx<'_> {
        Cx { c: self.cx.c, env: self.cx.env, who: s(&self.people[who], "name"), now: self.cx.now - ago }
    }

    fn day(&self, ahead: i64) -> String {
        clock::iso(clock::day(self.cx.now + ahead * DAY))
    }

    /// Does what the screen does. Something in the way would leave half a sample, so it is an error.
    fn go(&self, cx: &Cx, method: &str, mut args: Value) -> Out<Value> {
        // In a measurement `sample` is the number of the piece.
        if args.get("sample").is_none() {
            args["sample"] = json!(true);
        }
        let out = app::with(cx, method, &args).inspect_err(|e| eprintln!("sample: {method}: {}", e.1))?;
        if out["blocked"].is_array() || out["conflict"].is_object() {
            eprintln!("sample: {method}: {}", out["blocked"]);
            return Err(user("error.failed"));
        }
        Ok(if out["record"].is_object() { out["record"].clone() } else { out })
    }

    /// Drawn at the moment of `cx`. Every place that is signed has its own drawing.
    fn signature(&self, cx: &Cx, n: usize) -> Out<Value> {
        Ok(json!(store::put_file(cx, "sign", "sign.png", &store::decode(SIGNS[n % SIGNS.len()])?)?))
    }

    // ---------- risks ----------

    fn control(&self, ago_days: i64, key: &str, kind: &str, evidence: &str, checks: &[(i64, &str, &str)], more: Value) -> Out<i64> {
        let mut set = json!({ "title": self.t(&format!("control.{key}")), "type": kind, "state": "active", "verify": "direct", "every": 30, "evidence": evidence, "owner": self.people[4] });
        for (k, v) in more.as_object().into_iter().flatten() {
            set[k] = v.clone();
        }
        let c = self.go(&self.at(ago_days * DAY, 4), "control.save", json!({ "set": set }))?;
        for (ago, result, note) in checks {
            self.go(&self.at(ago * DAY, 4), "control.check", json!({ "id": id(&c), "result": result, "date": self.day(-ago), "by": self.people[4], "note": note }))?;
        }
        Ok(id(&c))
    }

    #[allow(clippy::too_many_arguments)]
    /// `score` is likelihood and severity. A risk without an owner stays a draft.
    fn risk(&self, ago_ms: i64, register: i64, key: &str, place: &str, owner: Option<usize>, score: (i64, i64), controls: &[(i64, &str)]) -> Out<i64> {
        let words = self.parts(&format!("risk.{key}"));
        let cx = self.at(ago_ms, 4);
        let set = json!({ "register": register, "title": words[0], "hazard": words[1], "category": words[2], "description": words[3], "place": self.t(&format!("place.{place}")),
            "owner": owner.map(|n| &self.people[n]), "likelihood": score.0, "severity": score.1, "cycle": 3, "target": { "likelihood": 1, "severity": score.1 } });
        let mut args = json!({ "set": set });
        args["draft"] = json!(owner.is_none());
        let r = self.go(&cx, "risk.save", args)?;
        for (n, (control, weight)) in controls.iter().enumerate() {
            self.go(&cx, "risk.link", json!({ "id": id(&r), "control": control, "set": { "side": "prevent", "key": n == 0, "weight": weight } }))?;
        }
        Ok(id(&r))
    }

    // ---------- actions ----------

    fn action(&self, ago: i64, key: &str, who: usize, set: Value) -> Out<Rec> {
        let words = self.parts(&format!("action.{key}"));
        let mut all = json!({ "title": words[0], "description": words[1], "assignee": self.people[who] });
        for (k, v) in set.as_object().into_iter().flatten() {
            all[k] = v.clone();
        }
        actions::create(&self.at(ago, who), &all, true)
    }

    fn done(&self, ago: i64, who: usize, action: &Rec, key: &str) -> Out<()> {
        self.go(&self.at(ago, who), "action.move", json!({ "id": action.id, "to": "done", "note": self.t(&format!("done.{key}")) }))?;
        Ok(())
    }

    // ---------- inspections ----------

    fn inspection(&self, ago: i64, who: usize, checklist: &Rec, place: &str) -> Out<i64> {
        let cx = self.at(ago, who);
        let r = inspections::start(&cx, &json!({ "checklist": checklist.id }), true)?;
        self.go(&cx, "inspection.edit", json!({ "id": r.id, "set": { "inspector": self.people[who], "place": self.t(&format!("place.{place}")) } }))?;
        Ok(r.id)
    }

    fn answer(&self, cx: &Cx, inspection: i64, item: &str, set: Value) -> Out<()> {
        self.go(cx, "inspection.answer", json!({ "id": inspection, "item": item, "set": set })).map(|_| ())
    }

    fn measure(&self, cx: &Cx, inspection: i64, item: &str, values: &[f64]) -> Out<()> {
        for (n, v) in values.iter().enumerate() {
            self.go(cx, "inspection.measure", json!({ "id": inspection, "item": item, "sample": n + 1, "value": v }))?;
        }
        Ok(())
    }

    /// Everything fine but `bad`, whose notes are at `round.<question>`.
    fn round(&self, ago: i64, who: usize, checklist: &Rec, place: &str, bad: &[&str]) -> Out<i64> {
        let it = self.inspection(ago, who, checklist, place)?;
        let cx = self.at(ago - 12 * MINUTE, who);
        for item in ["aisle", "exit", "exit_sign", "extinguisher", "panel", "cord", "guard", "stop", "ppe", "chemical", "sheet", "tidy"] {
            let wrong = bad.contains(&item);
            self.answer(&cx, it, item, json!({ "value": if wrong { "n" } else { "y" }, "note": if wrong { self.t(&format!("round.{item}")) } else { String::new() } }))?;
        }
        self.go(&self.at(ago - 14 * MINUTE, who), "inspection.finish", json!({ "id": it }))?;
        Ok(it)
    }

    /// A checklist that comes with the plugin, with limits for this shop's parts.
    fn checklist(&self, key: &str, sizes: &[(&str, &str, [f64; 5])]) -> Out<Rec> {
        fn fill(v: &mut Value, id: &str, ask: &str, spec: &Value) {
            if v["id"] == id && v["type"] == "measure" {
                (v["ask"], v["spec"]) = (json!(ask), spec.clone());
            }
            match v {
                Value::Array(a) => a.iter_mut().for_each(|x| fill(x, id, ask, spec)),
                Value::Object(o) => o.values_mut().for_each(|x| fill(x, id, ask, spec)),
                _ => {}
            }
        }
        let cx = self.at(60 * DAY, 4);
        let mut r = checklists::from_starter(&cx, key, true)?;
        for (item, name, [min, low, target, high, max]) in sizes {
            fill(&mut r.data["form"], item, &self.t(&format!("size.{name}")), &json!({ "unit": "mm", "target": target, "low": low, "high": high, "min": min, "max": max }));
        }
        if !sizes.is_empty() {
            store::save(&cx, &mut r)?;
        }
        Ok(r)
    }

    // ---------- the whole story ----------

    fn fill(&self) -> Out<()> {
        let round = self.checklist("round", &[])?;
        let process = self.checklist("process", &[("size1", "shaft", [9.5, 9.8, 10.0, 10.2, 10.5]), ("size2", "hole", [5.8, 5.9, 6.0, 6.1, 6.2])])?;
        let incoming = self.checklist("incoming", &[("size", "plate", [2.7, 2.9, 3.0, 3.1, 3.3])])?;

        let register = id(&self.go(&self.at(90 * DAY, 4), "register.save", json!({ "title": self.t("register.title"), "scope": self.t("register.scope"), "accept": 2, "cycle": 3 }))?);
        let none = || json!({});
        let hands = self.control(60, "hands", "engineer", "high", &[(31, "pass", ""), (1, "fail", &self.t("hands_note"))], none())?;
        let power = self.control(60, "power", "admin", "mid", &[(40, "pass", "")], none())?;
        let screen = self.control(60, "screen", "engineer", "high", &[(6, "pass", "")], none())?;
        let watched = self.control(60, "extinguisher", "admin", "mid", &[], json!({ "verify": "checklist", "checklist": round.id }))?;
        let lane = self.control(60, "lane", "isolate", "mid", &[(9, "pass", "")], none())?;
        let sling = self.control(60, "sling", "admin", "high", &[(4, "pass", "")], none())?;
        let harness = self.control(60, "harness", "ppe", "high", &[(3, "pass", "")], none())?;
        let fan = self.control(60, "fan", "engineer", "mid", &[(12, "pass", "")], none())?;
        let gas = self.control(60, "gas", "admin", "high", &[(2, "pass", "")], none())?;

        let ago = 40 * DAY;
        let press = self.risk(ago, register, "press", "shop", Some(0), (4, 5), &[(hands, "high"), (power, "mid")])?;
        let fire = self.risk(ago, register, "fire", "repair", Some(3), (3, 4), &[(screen, "mid"), (watched, "mid")])?;
        // Its review comes due in three days.
        let soon = clock::plus_days(self.cx.today(), 3).checked_sub_months(chrono::Months::new(3)).unwrap_or_default();
        let since = (self.cx.today() - soon).num_days() * DAY;
        let forklift = self.risk(since, register, "forklift", "store", Some(5), (3, 4), &[(lane, "high")])?;
        self.risk(ago, register, "crane", "shop", Some(6), (2, 5), &[(sling, "high")])?;
        let fall = self.risk(ago, register, "fall", "roof", Some(2), (3, 5), &[(harness, "high")])?;
        let vapor = self.risk(ago, register, "vapor", "paint", Some(4), (4, 5), &[(fan, "mid")])?;
        self.risk(ago, register, "air", "waste", Some(4), (3, 5), &[(gas, "high")])?;
        self.risk(DAY, register, "oil", "shop", None, (3, 2), &[])?;

        let from = |kind: &str, id: i64| json!({ "kind": kind, "id": id });
        let of = |inspection: i64, item: &str| json!({ "kind": "inspection", "id": inspection, "item": item });
        let lamp = self.action(20 * DAY, "lamp", 5, json!({ "type": "risk", "priority": "medium", "due": self.day(-12), "source": from("risk", forklift) }))?;
        self.done(13 * DAY, 5, &lamp, "lamp")?;
        self.go(&self.at(12 * DAY, 4), "action.effect", json!({ "id": lamp.id, "ok": true }))?;
        let goggles = self.action(15 * DAY, "goggles", 6, json!({ "type": "work", "priority": "low", "due": self.day(-5), "place": self.t("place.shop") }))?;
        self.done(6 * DAY, 6, &goggles, "goggles")?;
        let cover = self.action(6 * DAY, "cover", 0, json!({ "type": "risk", "priority": "high", "due": self.day(-2), "source": from("risk", press), "labels": [self.t("label")] }))?;
        self.go(&self.at(DAY, 0), "action.comment", json!({ "id": cover.id, "text": self.t("comment"), "photos": [] }))?;
        self.action(5 * DAY, "fan", 4, json!({ "type": "risk", "priority": "low", "due": self.day(9), "source": from("risk", vapor) }))?;
        self.action(4 * DAY, "chuck", 6, json!({ "type": "maintenance", "priority": "high", "due": self.day(3), "place": self.t("place.shop"), "labels": [self.t("label")], "repeat": "month" }))?;

        let store_round = self.round(5 * DAY, 5, &round, "store", &["aisle"])?;
        let aisle = self.action(5 * DAY - HOUR, "aisle", 5, json!({ "type": "work", "priority": "medium", "due": self.day(-1), "source": of(store_round, "aisle") }))?;
        self.go(&self.at(2 * DAY, 5), "action.move", json!({ "id": aisle.id, "to": "doing" }))?;
        self.round(3 * DAY, 3, &round, "repair", &[])?;
        let shop_round = self.round(DAY, 4, &round, "shop", &["exit", "extinguisher", "guard"])?;
        let exit = self.action(DAY - HOUR, "exit", 6, json!({ "type": "corrective", "priority": "medium", "source": of(shop_round, "exit") }))?;
        self.done(DAY - 3 * HOUR, 6, &exit, "exit")?;
        // The third problem of this round is still undecided.
        self.go(&self.at(DAY - HOUR, 4), "inspection.decide", json!({ "id": shop_round, "link": [{ "item": "guard", "action": cover.id }] }))?;

        self.incoming(&incoming)?;
        self.process(&process)?;
        self.work(fire, fall, screen)
    }

    /// Waits for approval.
    fn incoming(&self, checklist: &Rec) -> Out<()> {
        let it = self.inspection(5 * HOUR, 1, checklist, "store")?;
        let cx = self.at(5 * HOUR - 20 * MINUTE, 1);
        for item in ["supplier", "order", "material"] {
            self.answer(&cx, it, item, json!({ "value": self.t(&format!("incoming.{item}")) }))?;
        }
        self.answer(&cx, it, "amount", json!({ "value": 40 }))?;
        for item in ["spec", "color", "shape", "label", "package", "verdict"] {
            self.answer(&cx, it, item, json!({ "value": "pass" }))?;
        }
        self.measure(&cx, it, "size", &[3.01, 2.98, 3.02, 3.0, 2.99])?;
        self.answer(&cx, it, "minor", json!({ "value": "y", "note": self.t("incoming.minor") }))?;
        self.answer(&cx, it, "major", json!({ "value": "n" }))?;
        self.answer(&cx, it, "opinion", json!({ "value": self.t("incoming.opinion") }))?;
        self.answer(&cx, it, "sign", json!({ "value": { "file": self.signature(&cx, 0)?, "name": self.people[1]["name"] } }))?;
        self.go(&self.at(4 * HOUR, 1), "inspection.finish", json!({ "id": it }))?;
        let source = json!({ "kind": "inspection", "id": it, "item": "minor" });
        let plate = self.action(4 * HOUR, "plate", 1, json!({ "type": "nonconformity", "priority": "medium", "due": self.day(1), "source": source }))?;
        self.go(&self.at(3 * HOUR, 1), "action.move", json!({ "id": plate.id, "to": "doing" }))?;
        Ok(())
    }

    /// Two questions are left, so that anyone can finish it in a minute.
    fn process(&self, checklist: &Rec) -> Out<()> {
        let it = self.inspection(50 * MINUTE, 0, checklist, "shop")?;
        let cx = self.at(40 * MINUTE, 0);
        for item in ["product", "lot", "machine"] {
            self.answer(&cx, it, item, json!({ "value": self.t(&format!("process.{item}")) }))?;
        }
        for item in ["standard", "machine_ok", "material_ok"] {
            self.answer(&cx, it, item, json!({ "value": "y" }))?;
        }
        // The first sample was outside, was measured again and is fine now.
        self.measure(&cx, it, "size1", &[10.3])?;
        self.answer(&cx, it, "size1", json!({ "seen": true, "note": self.t("process.remeasure") }))?;
        self.measure(&cx, it, "size1", &[10.08, 10.02, 9.97, 10.05, 10.01])?;
        self.measure(&cx, it, "size2", &[6.02, 5.98, 6.01])?;
        self.answer(&cx, it, "scratch", json!({ "value": "n", "note": self.t("process.scratch") }))?;
        self.answer(&cx, it, "sign", json!({ "value": { "file": self.signature(&cx, 1)?, "name": self.people[0]["name"] } }))
    }

    fn steps(&self, all: &[(&str, &[&str], bool)]) -> Value {
        let step = |(key, permits, hold): &(&str, &[&str], bool)| {
            let words = self.parts(&format!("steps.{key}"));
            json!({ "title": words[0], "hazard": words[1], "controls": words[2].split(';').map(str::trim).collect::<Vec<_>>(), "permits": permits, "hold": hold })
        };
        all.iter().map(step).collect()
    }

    fn work(&self, fire: i64, fall: i64, screen: i64) -> Out<()> {
        let p = &self.people;
        let today = self.day(0);
        let place = |key: &str| self.t(&format!("place.{key}"));
        let answers = |job: &Value, wrong: Option<i64>| -> Value {
            let key = wrong.map(|c| format!("c{c}")).unwrap_or_default();
            Value::Object(job["controls"].as_array().into_iter().flatten().map(|c| (s(c, "key"), json!(c["key"] != key.as_str()))).collect())
        };

        let morning = self.at(3 * HOUR, 4);
        let pipe = self.go(&morning, "job.save", json!({ "set": { "title": self.t("job.pipe"), "place": place("boiler"), "equipment": self.t("job.boiler"), "lead": p[4], "crew": names(&[&p[1], &p[2]]),
            "hazards": ["hot", "isolation"], "risks": [fire], "day": today } }))?;
        let steps = self.steps(&[("pipe1", &["isolation"], false), ("pipe2", &["hot"], true), ("pipe3", &["hot"], false)]);
        self.go(&morning, "job.plan", json!({ "id": id(&pipe), "steps": steps }))?;
        self.go(&self.at(2 * HOUR, 1), "job.sign", json!({ "id": id(&pipe), "who": id(&p[1]), "sign": self.signature(&self.at(2 * HOUR, 1), 0)?, "role": "crew" }))?;
        self.go(&self.at(HOUR, 1), "job.check", json!({ "id": id(&pipe), "answers": answers(&pipe, Some(screen)), "differs": false, "by": p[1] }))?;
        self.action(HOUR, "screen", 3, json!({ "type": "work", "priority": "high", "due": self.day(2), "source": { "kind": "job", "id": id(&pipe) } }))?;

        let roof = self.go(&morning, "job.save", json!({ "set": { "title": self.t("job.fan"), "place": place("roof"), "equipment": self.t("job.vent"), "lead": p[2], "crew": names(&[&p[3]]),
            "hazards": ["high"], "risks": [fall], "day": today } }))?;
        self.go(&morning, "job.plan", json!({ "id": id(&roof), "steps": self.steps(&[("fan1", &[], false), ("fan2", &["high"], false)]) }))?;
        self.go(&self.at(2 * HOUR, 3), "job.sign", json!({ "id": id(&roof), "who": id(&p[3]), "sign": self.signature(&self.at(2 * HOUR, 3), 1)?, "role": "crew" }))?;
        self.go(&self.at(2 * HOUR, 2), "job.sign", json!({ "id": id(&roof), "who": id(&p[2]), "sign": self.signature(&self.at(2 * HOUR, 2), 0)?, "role": "lead" }))?;
        self.go(&self.at(90 * MINUTE, 3), "job.check", json!({ "id": id(&roof), "answers": answers(&roof, None), "differs": false, "by": p[3] }))?;

        let met = self.at(150 * MINUTE, 4);
        let signed = |who: usize, n: usize| -> Out<Value> { Ok(json!({ "who": p[who], "sign": self.signature(&met, n)? })) };
        self.go(&met, "meeting.save", json!({ "finish": true, "set": { "lead": p[4], "team": self.t("team"), "at": typed(self.cx.now - 150 * MINUTE), "topic": self.t("meeting.topic"),
            "notes": self.t("meeting.notes"), "jobs": [id(&pipe)], "crew": [signed(1, 0)?, signed(2, 1)?],
            "agenda": [{ "key": "past", "answer": "no" }, { "key": "new", "answer": "yes", "note": self.t("meeting.new") }, { "key": "general", "answer": "na" }] } }))?;
        self.permits(id(&pipe))
    }

    /// Asks for a permit that runs from `begin` to `end` around now, and confirms its points.
    fn permit(&self, asked: i64, (begin, end): (i64, i64), set: Value) -> Out<Value> {
        let cx = self.at(asked, 4);
        let end = clock::local(self.cx.now + end);
        let mut all = json!({ "start": typed(self.cx.now + begin), "end": end.format("%H:%M").to_string() });
        for (k, v) in set.as_object().into_iter().flatten() {
            all[k] = v.clone();
        }
        self.go(&cx, "permit.save", json!({ "set": all }))
    }

    fn point(&self, ago: i64, permit: &Value, n: usize, method: &str, value: &str) -> Out<()> {
        self.go(&self.at(ago, 4), "permit.point", json!({ "id": id(permit), "point": permit["points"][n]["id"], "method": method, "value": value, "by": self.people[4] })).map(|_| ())
    }

    fn issue(&self, ago: i64, permit: &Value, overlaps: &[i64]) -> Out<()> {
        let checks: Vec<bool> = permit["form"]["checks"].as_array().into_iter().flatten().map(|_| true).collect();
        self.go(&self.at(ago, 4), "permit.issue", json!({ "id": id(permit), "by": self.people[4], "checks": checks, "overlaps": overlaps })).map(|_| ())
    }

    fn permits(&self, pipe: i64) -> Out<()> {
        let p = &self.people;
        let place = |key: &str| self.t(&format!("place.{key}"));
        let w = |key: &str| self.t(&format!("permit.{key}"));

        let rail = self.permit(8 * HOUR, (-8 * HOUR, -30 * MINUTE), json!({ "type": "high", "title": w("rail"), "zone": place("roof"), "place": w("rail_place"), "holder": p[1], "crew": names(&[&p[1]]),
            "extra": { "height": w("height"), "fall": w("fall") } }))?;
        self.issue(8 * HOUR - 5 * MINUTE, &rail, &[])?;
        self.go(&self.at(HOUR, 1), "permit.return", json!({ "id": id(&rail), "note": w("rail_back") }))?;

        let point = json!({ "name": w("point"), "place": w("point_place"), "energy": "electric" });
        let mixer = self.permit(3 * HOUR, (-3 * HOUR, 3 * HOUR), json!({ "type": "isolation", "title": w("mixer"), "zone": place("waste"), "place": w("mixer_place"), "holder": p[3], "crew": names(&[&p[3]]), "points": [point] }))?;
        self.point(3 * HOUR - 5 * MINUTE, &mixer, 0, "dead", "0 V")?;
        self.issue(3 * HOUR - 10 * MINUTE, &mixer, &[])?;
        self.go(&self.at(45 * MINUTE, 4), "permit.pause", json!({ "ids": [id(&mixer)], "why": w("why") }))?;

        let valve = json!({ "name": w("valve"), "place": w("valve_place"), "energy": "valve" });
        let tank = self.permit(110 * MINUTE, (-100 * MINUTE, 130 * MINUTE), json!({ "type": "confined", "title": w("tank"), "description": w("tank_about"), "zone": place("waste"), "place": w("tank_place"), "holder": p[2],
            "crew": names(&[&p[2], &p[3]]), "points": [valve, point], "extra": { "vent": w("vent"), "watch": p[1]["name"], "rescue": w("rescue") } }))?;
        self.point(105 * MINUTE, &tank, 0, "tag", "")?;
        self.point(104 * MINUTE, &tank, 1, "dead", "0 V")?;
        self.issue(100 * MINUTE, &tank, &[id(&mixer)])?;
        self.go(&self.at(98 * MINUTE, 2), "permit.lock", json!({ "id": id(&tank), "who": id(&p[2]), "on": true, "lock": "07" }))?;
        // One reading an hour: the next one is 25 minutes late.
        self.go(&self.at(85 * MINUTE, 1), "permit.read", json!({ "id": id(&tank), "ok": true, "value": w("air"), "by": p[1] }))?;

        self.permit(30 * MINUTE, (2 * HOUR, 6 * HOUR), json!({ "type": "hot", "title": w("weld"), "zone": place("boiler"), "place": w("weld_place"), "equipment": self.t("job.boiler"), "holder": p[2], "crew": names(&[&p[1], &p[2]]),
            "extra": { "watch": p[1]["name"], "work": w("work") }, "job": pipe }))?;
        Ok(())
    }
}

fn load(cx: &Cx) -> Rpc {
    if db::count(cx.c, "SELECT EXISTS (SELECT 1 FROM records WHERE sample = 1)", [])? > 0 {
        return Ok(json!({ "added": false }));
    }
    // Whole five minutes look like times a person writes down.
    let cx = &Cx { c: cx.c, env: cx.env, who: String::new(), now: cx.now - cx.now % (5 * MINUTE) };
    let early = Cx { c: cx.c, env: cx.env, who: String::new(), now: cx.now - 90 * DAY };
    let mut people = vec![];
    for one in cx.list("sample.people") {
        let (name, dept) = one.split_once(':').unwrap_or((one.as_str(), ""));
        let r = store::insert(&early, "person", "", name, &json!({ "dept": dept, "from": null, "hidden": false }), true)?;
        people.push(json!({ "id": r.id, "name": name }));
    }
    if people.len() < 7 {
        return Err(user("error.failed"));
    }
    Shop { cx, people }.fill()?;
    Ok(json!({ "added": true }))
}

/// Takes the ids of what is gone out of the person's own records. The names stay as text.
fn forget(v: &mut Value, gone: &HashSet<i64>) -> bool {
    match v {
        Value::Array(a) => a.iter_mut().map(|x| forget(x, gone)).filter(|hit| *hit).count() > 0,
        Value::Object(o) => {
            let mut hit = false;
            if o.get("name").is_some_and(Value::is_string) && o.get("id").and_then(Value::as_i64).is_some_and(|id| gone.contains(&id)) {
                o.insert("id".into(), Value::Null);
                hit = true;
            }
            o.values_mut().fold(hit, |hit, x| forget(x, gone) || hit)
        }
        _ => false,
    }
}

fn clear(cx: &Cx) -> Rpc {
    let kinds = ["checklist", "inspection", "action", "register", "risk", "control", "job", "meeting", "permit", "person"];
    let all = kinds.iter().map(|k| store::all(cx.c, k)).collect::<Out<Vec<_>>>()?.concat();
    let (gone, own): (Vec<Rec>, Vec<Rec>) = all.into_iter().partition(|r| r.sample);
    let ids: HashSet<i64> = gone.iter().map(|r| r.id).collect();
    let files = db::all(cx.c, "SELECT id FROM files WHERE EXISTS (SELECT 1 FROM records WHERE sample = 1 AND instr(data, files.id) > 0)", [], |r| r.get::<_, String>(0))?;
    // A risk of the person's own keeps a register to stand in.
    let mut moved: Vec<(i64, i64)> = vec![];
    for mut r in own {
        let mut hit = forget(&mut r.data, &ids);
        if let Some(old) = r.data["register"].as_i64().filter(|id| r.kind == "risk" && ids.contains(id)) {
            let new = match moved.iter().find(|m| m.0 == old) {
                Some(m) => m.1,
                None => {
                    let from = store::get(cx.c, "register", old)?;
                    let made = store::insert(cx, "register", "", &from.title, &from.data, false)?.id;
                    moved.push((old, made));
                    made
                }
            };
            r.data["register"] = json!(new);
            hit = true;
        }
        if hit {
            store::save(cx, &mut r)?;
        }
    }
    let mut prefs = store::prefs(cx.c)?;
    if forget(&mut prefs, &ids) {
        store::put_prefs(cx.c, &prefs)?;
    }
    for r in &gone {
        store::delete(cx, &r.kind, r.id)?;
    }
    for f in files {
        cx.c.execute("DELETE FROM files WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM records WHERE instr(data, ?1) > 0)", params![f])?;
    }
    Ok(json!({ "n": gone.len() }))
}

pub fn call(cx: &Cx, method: &str, _args: &Value) -> Rpc {
    match method {
        "sample.load" => load(cx),
        "sample.clear" => clear(cx),
        _ => Err(not_found(method)),
    }
}
