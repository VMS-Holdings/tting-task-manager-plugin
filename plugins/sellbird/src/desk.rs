//! What a person looks at every day: how far the work is, emails waiting for a yes, answers, and new companies.
use crate::app::App;
use crate::engine::{Phase, Who, get, post};
use crate::rpc::{Out, Rpc, lock, s, user};
use serde_json::{Value, json};
use std::fs;

/// The free source: the map of OpenStreetMap. It needs no key and costs nothing.
const SOURCE: &str = "osm";
const CITIES_TOP: usize = 10;
const FIND_TOP: i64 = 200;
/// The steps of `/api/live-status` in Sellbird's order.
const STEPS: [&str; 7] = ["find", "read", "contacts", "check", "write", "sent", "answers"];

fn rows(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn is_paused(status: &Value) -> bool {
    status["sending_paused"].as_str().is_some_and(|x| !x.is_empty())
}

fn name(first: &Value, last: &Value) -> String {
    [first, last].iter().filter_map(|x| x.as_str()).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ")
}

fn email(x: &Value) -> Value {
    let about = &x["context"];
    json!({
        "id": x["id"], "to": x["to_email"], "subject": x["subject"], "body": x["body"], "status": x["status"], "reply": x["kind"] == "reply", "step": x["step"],
        "why": x["error"], "at": if x["sent_at"].is_null() { &x["send_at"] } else { &x["sent_at"] },
        "who": about["contact"], "job": about["contact_title"], "company": about["company"], "site": about["website"], "checked": about["email_status"], "about": about["description"],
        "notes": about["notes"], "facts": about["signals"].as_object().into_iter().flatten().map(|(k, v)| json!({ "label": k, "value": v })).collect::<Vec<_>>(),
    })
}

fn talk(x: &Value) -> Value {
    let ours = rows(&x["emails"]).map(|e| json!({ "us": true, "subject": e["subject"], "text": e["body"], "at": e["sent_at"] }));
    let thread = rows(&x["thread"]).map(|m| json!({ "us": m["sender"] != "prospect", "text": m["content"], "at": m["timestamp"] }));
    let draft = &x["draft"];
    json!({
        "id": x["id"], "who": name(&x["first_name"], &x["last_name"]), "email": x["prospect_email"], "company": x["company"], "status": x["status"], "at": x["updated_at"],
        "messages": ours.chain(thread).collect::<Vec<_>>(), "draft": if draft.is_null() { Value::Null } else { json!({ "id": draft["id"], "subject": draft["subject"], "body": draft["body"] }) },
    })
}

impl App {
    pub fn today(&self, who: Who) -> Rpc {
        let paths = ["/api/today", "/api/live-status", "/api/sellbird/status", "/api/sending-mode", "/api/outbox"];
        let v = self.ask(who, paths.map(get).into())?;
        let company = self.company(who)?;
        let [today, live, status, mode, outbox] = [0, 1, 2, 3, 4].map(|i| &v[i]);
        let steps: Vec<Value> = rows(&live["steps"]).zip(STEPS).map(|(x, key)| json!({ "key": key, "state": x["state"], "done": x["done"], "total": x["total"] })).collect();
        let count = |k: &str| today["stats"][k].as_i64().unwrap_or(0);
        let held = |key: &str| ["brain-paused", "email-rules", "sends-held", "precleared-hold"].contains(&key);
        Ok(json!({
            "running": status["running"], "paused": is_paused(status), "steps": steps,
            // With this on, emails go out without a yes. The plugin has no switch for it, Sellbird's own dashboard has.
            "autopilot": mode["mode"] == "autopilot",
            "waiting": outbox["pending_total"], "handed_over": count("needs_human"), "talks": count("open_conversations"), "companies": count("companies"), "people": count("prospects"),
            "company_known": company["known"], "address_missing": company["form"]["address"] == "", "signals": count("signals_confirmed"),
            "held": rows(&today["items"]).filter(|x| held(x["key"].as_str().unwrap_or_default())).map(|x| json!({ "title": x["title"], "detail": x["detail"] })).collect::<Vec<_>>(),
        }))
    }

    /// Opens Sellbird's own dashboard in the browser, signed in once.
    pub fn dashboard(&self) -> Rpc {
        let code = s(&self.one(Who::Person, post("/api/pane/code", json!({})))?, "code");
        let run: Value = fs::read(self.place("link").join("run.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        match run["port"].as_i64() {
            Some(port) if !code.is_empty() => Ok(json!({ "url": format!("http://127.0.0.1:{port}/#code={code}") })),
            _ => Err(user("error.failed")),
        }
    }

    pub fn emails(&self, who: Who) -> Rpc {
        let v = self.one(who, get("/api/outbox"))?;
        let part = |k: &str| rows(&v[k]).map(email).collect::<Vec<_>>();
        Ok(json!({ "waiting": part("pending"), "waiting_total": v["pending_total"], "queued": part("approved"), "sent": part("sent"), "failed": part("failed"), "footer": v["footer"] }))
    }

    pub fn waiting(&self, id: &str) -> Rpc {
        let v = self.emails(Who::Person)?;
        rows(&v["waiting"]).find(|x| x["id"] == id).cloned().ok_or_else(|| user("error.no_email"))
    }

    /// Sellbird approves by id alone, so what the person read is compared with what is there now.
    pub fn approve(&self, args: &Value) -> Rpc {
        let id = s(args, "id");
        let there = self.waiting(&id)?;
        if there["subject"] != args["subject"] || there["body"] != args["body"] {
            return Err(user("error.changed"));
        }
        if format!("{} {}", s(&there, "subject"), s(&there, "body")).contains("{{") {
            return Err(user("error.unfilled"));
        }
        self.one(Who::Person, post(format!("/api/outbox/{}/approve", path(&id)?), json!({})))
    }

    /// `was`: the text the person had before them. Another one in its place is not written over.
    pub fn rewrite(&self, args: &Value) -> Rpc {
        let id = s(args, "id");
        let there = self.waiting(&id)?;
        let was = &args["was"];
        if was.is_object() && (there["subject"] != was["subject"] || there["body"] != was["body"]) {
            return Err(user("error.changed_edit"));
        }
        self.one(Who::Person, post(format!("/api/outbox/{}/edit", path(&id)?), json!({ "subject": args["subject"], "body": args["body"] })))?;
        self.waiting(&id)
    }

    pub fn reject(&self, args: &Value) -> Rpc {
        let id = s(args, "id");
        self.waiting(&id)?;
        self.one(Who::Person, post(format!("/api/outbox/{}/reject", path(&id)?), json!({})))
    }

    pub fn replies(&self, who: Who) -> Rpc {
        let v = self.one(who, get("/api/conversations"))?;
        Ok(json!({ "rows": rows(&v).map(talk).collect::<Vec<_>>() }))
    }

    /// `closed`: done. `open`: Sellbird goes on with it.
    pub fn mark(&self, args: &Value) -> Rpc {
        let (id, status) = (s(args, "id"), s(args, "status"));
        if !["open", "closed"].contains(&status.as_str()) {
            return Err(user("error.failed"));
        }
        self.one(Who::Person, post(format!("/api/conversations/{}/status", path(&id)?), json!({ "status": status })))
    }

    pub fn found(&self, who: Who) -> Rpc {
        let v = self.ask(who, vec![get("/api/discover/providers"), get("/api/companies"), get("/api/prospects")])?;
        let companies: Vec<Value> = rows(&v[1])
            .map(|c| json!({ "name": c["name"], "site": c["website"], "place": c["location"], "trade": c["industry"], "people": c["contact_count"] }))
            .collect();
        let people: Vec<Value> = rows(&v[2])
            .map(|p| json!({ "who": name(&p["first_name"], &p["last_name"]), "email": p["email"], "job": p["title"], "company": p["company"], "status": p["status"], "checked": p["email_status"] }))
            .collect();
        let last = &v[0]["last_report"];
        Ok(json!({ "running": v[0]["running"], "found": last["found"], "added": last["new_companies"], "failed": rows(&last["errors"]).filter_map(Value::as_str).collect::<Vec<_>>().join(" "), "companies": companies, "people": people }))
    }

    fn search(args: &Value) -> Out<Value> {
        let cities: Vec<String> = rows(&args["cities"]).filter_map(Value::as_str).map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).take(CITIES_TOP).collect();
        if cities.is_empty() {
            return Err(user("error.no_city"));
        }
        Ok(json!({ "provider": SOURCE, "cities": cities, "limit": args["limit"].as_i64().unwrap_or(50).clamp(1, FIND_TOP) }))
    }

    /// The searches it would make. Nothing runs yet.
    pub fn look_up(&self, who: Who, args: &Value) -> Rpc {
        let v = self.one(who, post("/api/discover/estimate", App::search(args)?))?;
        Ok(json!({ "searches": v["queries"], "free": v["free"] }))
    }

    pub fn find(&self, args: &Value) -> Rpc {
        let search = App::search(args)?;
        let v = self.one(Who::Person, post("/api/discover/estimate", search.clone()))?;
        if v["free"] != true {
            return Err(user("error.not_free"));
        }
        self.one(Who::Person, post("/api/discover/run", search))
    }

    fn now_waiting(&self) -> Rpc {
        let v = self.ask(Who::Person, vec![get("/api/outbox"), get("/api/today"), get("/api/sellbird/status")])?;
        Ok(json!({ "emails": v[0]["pending_total"], "replies": v[1]["stats"]["needs_human"], "running": v[2]["running"], "paused": is_paused(&v[2]) }))
    }

    /// The widget: what waits for the person, and whether Sellbird is at work.
    pub fn waits(&self) -> Rpc {
        let rev = self.rev();
        let phase = self.phase();
        let mut out = json!({});
        if phase == Phase::On {
            out = self.now_waiting()?;
            *lock(&self.seen) = out.clone();
        }
        out["phase"] = json!(phase.name());
        out["installed"] = json!(self.installed());
        out["rev"] = json!(rev);
        Ok(out)
    }

    /// A notice when more is waiting for the person than the last time.
    pub fn tell_new(&self) -> Out<()> {
        let now = self.now_waiting()?;
        if std::mem::replace(&mut *lock(&self.seen), now.clone()) != now {
            self.changed();
        }
        if !self.wants("notify") {
            return Ok(());
        }
        let is = json!({ "emails": now["emails"], "replies": now["replies"] });
        let was = self.setting("told");
        if is == was {
            return Ok(());
        }
        self.put("told", is.clone())?;
        for kind in ["replies", "emails"] {
            let n = is[kind].as_i64().unwrap_or(0);
            if n > was[kind].as_i64().unwrap_or(0) {
                self.host.notify(&format!("notice.{kind}"), json!({ "count": n }), "info");
            }
        }
        Ok(())
    }
}

/// Ids come from Sellbird, and from an assistant. One must not turn into another address.
fn path(id: &str) -> Out<&str> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if !id.is_empty() && id.chars().all(plain) { Ok(id) } else { Err(user("error.no_email")) }
}
