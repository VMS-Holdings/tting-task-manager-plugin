//! Reports, tags and lists as files in `exports/`. The app saves the file where the person keeps theirs.
use crate::app;
use crate::clock;
use crate::docx;
use crate::paper::{self, Block, Picture, Tone};
use crate::pdf;
use crate::sheet;
use crate::store::{self, Cx};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};
use std::sync::Arc;

const PAGE: usize = 5000;

fn failed(e: impl std::fmt::Display) -> plugin_kit::rpc::Fault {
    eprintln!("export: {e}");
    user("error.export")
}

/// A safety paper with words missing is worse than none, so it is refused when this computer has no letters for it.
fn drawn(cx: &Cx, title: &str, pages: &[paper::Page]) -> Out<Vec<u8>> {
    if pdf::unreadable(&cx.env.lang, pages) {
        return Err(user("error.export_font"));
    }
    pdf::write(&cx.env.lang, title, pages).map_err(failed)
}

/// One record as the screen sees it.
fn record(cx: &Cx, kind: &str, id: &Value) -> Rpc {
    app::with(cx, "get", &json!({ "kind": kind, "id": id }))
}

// ---------- words ----------

pub fn day_time(v: &Value) -> String {
    v.as_i64().map(|ms| clock::local(ms).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default()
}

pub fn name(v: &Value) -> String {
    v["name"].as_str().or(v["title"].as_str()).unwrap_or_default().to_string()
}

fn names(v: &Value) -> String {
    v.as_array().into_iter().flatten().map(name).filter(|n| !n.is_empty()).collect::<Vec<_>>().join(", ")
}

/// A number the way people write it.
pub fn num(v: &Value) -> String {
    v.as_f64().map(|n| ((n * 1e6).round() / 1e6).to_string()).unwrap_or_default()
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn texts(v: &Value) -> String {
    list(v).filter_map(Value::as_str).collect::<Vec<_>>().join(", ")
}

struct Say<'a>(&'a Cx<'a>);

impl Say<'_> {
    fn w(&self, key: &str) -> String {
        self.0.t(key, &[])
    }

    fn of(&self, group: &str, key: &Value) -> String {
        key.as_str().filter(|k| !k.is_empty()).map(|k| self.w(&format!("{group}.{k}"))).unwrap_or_default()
    }

    /// The state of a record. A few words mean something else for another kind.
    fn status(&self, kind: &str, status: &str) -> String {
        let key = match (kind, status) {
            ("risk", "open") => "risk_open",
            ("job", "done") => "finished",
            ("permit", "closed") => "permit_closed",
            ("meeting", "draft") => "meeting_draft",
            ("control", "stopped") => "control_stopped",
            (_, "") => return String::new(),
            (_, other) => other,
        };
        self.w(&format!("status.{key}"))
    }

    /// A value of the history: words, or the key of words.
    fn plain(&self, v: &Value) -> String {
        let text = v.as_str().unwrap_or_default();
        let is_key = text.contains('.') && text.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.');
        if is_key { self.w(text) } else { text.to_string() }
    }

    fn who(&self, v: &Value) -> String {
        match v.as_str().unwrap_or_default() {
            store::ASSISTANT => self.w("common.ai_helper"),
            "" => self.w("common.me"),
            other => other.to_string(),
        }
    }

    fn level(&self, at: &Value) -> String {
        if at["score"].is_null() { return String::new() }
        format!("{} {}", at["score"], self.w(&format!("level.{}", at["level"].as_i64().unwrap_or(0))))
    }

    fn score(&self, score: &Value) -> String {
        match score["pct"].as_f64() {
            Some(_) => format!("{} / {} ({}%)", num(&score["got"]), num(&score["max"]), num(&score["pct"])),
            None => self.w("level.0"),
        }
    }

    /// The history as rows of a table, the oldest first.
    fn history(&self, id: i64) -> Out<Vec<Vec<String>>> {
        let mut rows = store::history(self.0.c, id)?;
        rows.reverse();
        let row = |r: &Value| {
            let vars: Vec<(&str, String)> = r["vars"].as_object().into_iter().flatten().map(|(k, v)| (k.as_str(), v.as_str().map_or_else(|| v.to_string(), String::from))).collect();
            let did = self.0.t(r["what"].as_str().unwrap_or_default(), &vars);
            let field = self.plain(&r["field"]);
            let (old, new) = (self.plain(&r["old"]), self.plain(&r["new"]));
            let change = match (old.is_empty(), new.is_empty()) {
                (true, true) => field,
                (true, false) => format!("{field}: {new}"),
                (false, _) => format!("{field}: {old} → {}", if new.is_empty() { "–" } else { &new }),
            };
            vec![day_time(&r["at"]), self.who(&r["who"]), did, change]
        };
        Ok(rows.iter().map(row).collect())
    }
}

/// What was answered, in words. Also what the model is shown.
pub fn said(cx: &Cx, item: &Value, answer: &Value, measured: &Value) -> String {
    let value = &answer["value"];
    let option = |id: &Value| list(&item["options"]).find(|o| o["id"] == *id).and_then(|o| o["text"].as_str()).unwrap_or_default().to_string();
    match item["type"].as_str().unwrap_or_default() {
        "choice" if !value.is_null() => option(value),
        "multi" => list(value).map(option).collect::<Vec<_>>().join(", "),
        "check" if *value == true => cx.t("common.yes", &[]),
        "number" | "slider" => num(value),
        "date" => value.as_str().unwrap_or_default().replace('T', " "),
        "signature" if value.is_object() => name(value),
        "photo" => list(&answer["photos"]).next().map(|_| format!("{} {}", cx.t("common.photo", &[]), list(&answer["photos"]).count())).unwrap_or_default(),
        "measure" => {
            let unit = item["spec"]["unit"].as_str().unwrap_or_default();
            let verdict = measured["verdict"].as_str().map(|v| cx.t(&format!("verdict.{v}"), &[])).unwrap_or_default();
            let mut last: Vec<&Value> = measured["last"].as_object().into_iter().flatten().map(|(_, r)| r).collect();
            last.sort_by_key(|r| r["sample"].as_i64());
            let each: Vec<String> = last.iter().map(|r| if r["value"].is_null() { cx.t("verdict.skipped", &[]) } else { num(&r["value"]) }).collect();
            format!("{} {unit} {verdict}", each.join(", ")).trim().to_string()
        }
        _ => value.as_str().unwrap_or_default().to_string(),
    }
}

pub struct Asked<'a> {
    pub page: &'a str,
    pub section: &'a str,
    pub item: &'a Value,
}

/// Every question that is asked now, in the order of the paper, with those that follow from an answer.
pub fn questions(rec: &Value) -> Vec<Asked<'_>> {
    fn add<'a>(out: &mut Vec<Asked<'a>>, page: &'a str, section: &'a str, items: &'a Value, seen: &dyn Fn(&Value) -> bool) {
        for item in list(items) {
            if seen(&item["id"]) {
                out.push(Asked { page, section, item });
            }
            for r in list(&item["rules"]) {
                add(out, page, section, &r["items"], seen);
            }
        }
    }
    let form = &rec["form"];
    let mut out = vec![];
    add(&mut out, "", "", &form["cover"], &|_| true);
    let seen = |id: &Value| list(&rec["visible"]).any(|v| v == id);
    for page in list(&form["pages"]) {
        for section in list(&page["sections"]) {
            add(&mut out, page["title"].as_str().unwrap_or_default(), section["title"].as_str().unwrap_or_default(), &section["items"], &seen);
        }
    }
    out
}

fn answer_of<'a>(rec: &'a Value, item: &Value) -> &'a Value {
    &rec["answers"][item["id"].as_str().unwrap_or_default()]
}

fn flagged(rec: &Value, item: &Value) -> bool {
    list(&rec["flagged"]).any(|f| *f == item["id"])
}

fn picture(cx: &Cx, id: &Value) -> Out<Option<Picture>> {
    let Some(id) = id.as_str() else { return Ok(None) };
    Ok(store::file(cx.c, id)?.map(|f| Arc::new(f.bytes)))
}

// ---------- papers ----------

struct Paper<'a> {
    cx: &'a Cx<'a>,
    say: Say<'a>,
    rec: Value,
    out: Vec<Block>,
}

impl<'a> Paper<'a> {
    fn open(cx: &'a Cx<'a>, kind: &str, id: &Value) -> Out<Self> {
        let rec = record(cx, kind, id)?;
        let say = Say(cx);
        let sub = [say.w(&format!("kind.{kind}")), s(&rec, "no")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
        let mut out = vec![Block::Title(s(&rec, "title"), sub)];
        if rec["sample"] == true {
            out.push(Block::Mark(say.w("paper.sample"), Tone::Quiet));
        }
        Ok(Paper { cx, say, rec, out })
    }

    fn head(&mut self, key: &str) {
        let words = self.say.w(key);
        self.out.push(Block::Head(words));
    }

    fn facts(&mut self, facts: Vec<(&str, String)>) {
        let facts = facts.into_iter().map(|(k, v)| (self.say.w(k), v)).collect();
        self.out.push(Block::Facts(facts));
    }

    fn table(&mut self, title: &str, parts: &[f32], head: &[&str], rows: Vec<Vec<String>>) {
        if rows.is_empty() {
            return;
        }
        self.head(title);
        let head: Vec<String> = head.iter().map(|k| self.say.w(k)).collect();
        self.out.push(Block::Table(parts.to_vec(), [vec![head], rows].concat()));
    }

    fn sign(&mut self, who: String, at: &Value, file: &Value) -> Out<()> {
        let drawn = picture(self.cx, file)?;
        self.out.push(Block::Sign { who, at: day_time(at), drawn });
        Ok(())
    }

    fn actions(&mut self) {
        let row = |a: &Value| vec![s(a, "no"), s(a, "title"), name(&a["assignee"]), s(a, "due"), self.say.status("action", a["status"].as_str().unwrap_or_default())];
        let rows = list(&self.rec["actions"]).map(row).collect();
        self.table("paper.actions", &[1.2, 3.0, 1.2, 1.1, 1.0], &["paper.no", "field.title", "field.assignee", "field.due", "field.status"], rows);
    }

    fn history(&mut self) -> Out<()> {
        let rows = self.say.history(self.rec["id"].as_i64().unwrap_or(0))?;
        self.table("common.history", &[1.3, 1.0, 1.4, 3.0], &["paper.when", "paper.who", "paper.what", "paper.change"], rows);
        Ok(())
    }
}

/// Head, score, flagged answers, every answer, photos, actions, signatures, history.
fn inspection<'a>(cx: &'a Cx<'a>, id: &Value) -> Out<Paper<'a>> {
    let mut p = Paper::open(cx, "inspection", id)?;
    let rec = p.rec.clone();
    let status = rec["status"].as_str().unwrap_or_default();
    if status != "done" {
        p.out.push(Block::Mark(p.say.status("inspection", status), Tone::Warn));
    }
    p.facts(vec![
        ("kind.checklist", name(&rec["checklist"])),
        ("field.place", s(&rec, "place")),
        ("field.at", day_time(&rec["at"])),
        ("field.inspector", name(&rec["inspector"])),
        ("field.doc_no", s(&rec, "doc_no")),
        ("paper.started", day_time(&rec["started"])),
        ("paper.finished", day_time(&rec["finished"])),
        ("paper.answered", format!("{} / {}", rec["done"], rec["total"])),
        ("paper.approval", if rec["approval"].is_object() { format!("{} {}", s(&rec["approval"], "date"), name(&rec["approval"]["by"])) } else { String::new() }),
        ("field.note", s(&rec, "note")),
    ]);
    p.head("paper.score");
    p.out.push(Block::Text(p.say.score(&rec["score"])));
    let sections: Vec<Vec<String>> = list(&rec["form"]["pages"])
        .flat_map(|page| list(&page["sections"]).map(move |x| (page, x)))
        .filter_map(|(page, x)| Some((page, x, rec["sections"].get(x["id"].as_str()?)?)))
        .filter(|(_, _, score)| score["pct"].is_number())
        .map(|(page, x, score)| vec![s(if s(x, "title").is_empty() { page } else { x }, "title"), p.say.score(score)])
        .collect();
    if sections.len() > 1 {
        p.out.push(Block::Facts(sections.into_iter().map(|mut r| (r.remove(0), r.remove(0))).collect()));
    }
    if rec["summary"].is_object() {
        for (key, part) in [("paper.bad", "bad"), ("paper.todo", "todo"), ("paper.next", "next")] {
            let words = s(&rec["summary"], part);
            if !words.is_empty() {
                p.head(key);
                p.out.push(Block::Text(words));
            }
        }
    }
    let all = questions(&rec);
    let answer = |q: &Asked| {
        let a = answer_of(&rec, q.item);
        let measured = &rec["measured"][q.item["id"].as_str().unwrap_or_default()];
        let words = said(cx, q.item, a, measured);
        let flag = flagged(&rec, q.item);
        let actions: Vec<String> = list(&rec["actions"]).filter(|x| list(&a["actions"]).any(|id| *id == x["id"])).map(|x| format!("{} {}", s(x, "no"), s(x, "title"))).collect();
        let skipped: Vec<String> = list(&a["readings"]).filter_map(|r| r["skip"].as_str()).filter(|x| !x.is_empty()).map(|x| format!("{}: {x}", cx.t("verdict.skipped", &[]))).collect();
        Block::Answer {
            ask: s(q.item, "ask"),
            tone: if flag { Tone::Bad } else if words.is_empty() { Tone::Quiet } else { Tone::Plain },
            said: if words.is_empty() { "–".into() } else { words },
            more: [vec![s(a, "note")], skipped, actions].concat(),
        }
    };
    let bad: Vec<Block> = all.iter().filter(|q| flagged(&rec, q.item)).map(answer).collect();
    p.head("paper.flagged");
    if bad.is_empty() {
        p.out.push(Block::Text(p.say.w("paper.no_flags")));
    }
    p.out.extend(bad);
    let mut part = None;
    for q in &all {
        if part != Some((q.page, q.section)) {
            part = Some((q.page, q.section));
            let title = [q.page, q.section].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
            p.out.push(Block::Head(if title.is_empty() { p.say.w("paper.cover") } else { title }));
        }
        p.out.push(answer(q));
    }
    let mut photos = vec![];
    for q in &all {
        for id in list(&answer_of(&rec, q.item)["photos"]) {
            photos.extend(picture(cx, id)?.map(|x| (x, s(q.item, "ask"))));
        }
    }
    if !photos.is_empty() {
        p.head("common.photo");
        p.out.push(Block::Photos(photos));
    }
    p.actions();
    let signed: Vec<&Asked> = all.iter().filter(|q| q.item["type"] == "signature" && answer_of(&rec, q.item)["value"].is_object()).collect();
    if !signed.is_empty() || rec["approval"].is_object() {
        p.head("paper.signatures");
        for q in signed {
            let v = &answer_of(&rec, q.item)["value"];
            p.sign(format!("{} · {}", s(q.item, "ask"), name(v)), &v["at"], &v["file"])?;
        }
        if let Some(a) = rec.get("approval").filter(|a| a.is_object()) {
            let who = format!("{} · {}", p.say.w("paper.approval"), name(&a["by"]));
            let drawn = picture(cx, &a["sign"])?;
            p.out.push(Block::Sign { who, at: s(a, "date"), drawn });
        }
    }
    p.history()?;
    Ok(p)
}

fn inspection_rows(cx: &Cx, id: &Value) -> Out<(String, Vec<Vec<String>>)> {
    let rec = record(cx, "inspection", id)?;
    let head = ["paper.page", "paper.section", "paper.ask", "paper.answer", "paper.flag", "field.note", "paper.actions"].map(|k| cx.t(k, &[])).to_vec();
    let mut out = vec![head];
    for q in questions(&rec) {
        let a = answer_of(&rec, q.item);
        let words = said(cx, q.item, a, &rec["measured"][q.item["id"].as_str().unwrap_or_default()]);
        let actions: Vec<String> = list(&rec["actions"]).filter(|x| list(&a["actions"]).any(|id| *id == x["id"])).map(|x| s(x, "no")).collect();
        let flag = if flagged(&rec, q.item) { cx.t("common.yes", &[]) } else { String::new() };
        out.push(vec![q.page.into(), q.section.into(), s(q.item, "ask"), words, flag, s(a, "note"), actions.join(", ")]);
    }
    Ok((s(&rec, "title"), out))
}

fn meeting<'a>(cx: &'a Cx<'a>, id: &Value) -> Out<Paper<'a>> {
    let mut p = Paper::open(cx, "meeting", id)?;
    let rec = p.rec.clone();
    if rec["status"] != "done" {
        p.out.push(Block::Mark(p.say.status("meeting", "draft"), Tone::Warn));
    }
    if rec["edited_after"] == true {
        p.out.push(Block::Mark(p.say.w("paper.edited_after"), Tone::Warn));
    }
    p.facts(vec![("paper.supervisor", name(&rec["lead"])), ("paper.team", s(&rec, "team")), ("paper.when", day_time(&rec["at"])), ("nav.jobs", names(&rec["jobs"]))]);
    p.head("field.topic");
    p.out.push(Block::Text(s(&rec, "topic")));
    p.out.push(Block::Text(s(&rec, "notes")));
    p.head("field.agenda");
    for a in list(&rec["agenda"]) {
        let answer = Block::Answer { ask: p.say.of("paper.agenda", &a["key"]), said: p.say.of("common", &a["answer"]), tone: Tone::Plain, more: vec![s(a, "note")] };
        p.out.push(answer);
    }
    p.head("paper.attended");
    for x in list(&rec["crew"]) {
        p.sign(name(&x["who"]), &x["sign"]["at"], &x["sign"]["file"])?;
    }
    p.history()?;
    Ok(p)
}

fn job<'a>(cx: &'a Cx<'a>, id: &Value) -> Out<Paper<'a>> {
    let mut p = Paper::open(cx, "job", id)?;
    let rec = p.rec.clone();
    let status = rec["status"].as_str().unwrap_or_default();
    if status == "stopped" || rec["halt"].is_object() {
        p.out.push(Block::Mark(p.say.w("paper.do_not_start"), Tone::Bad));
    }
    let hazards = list(&rec["hazards"]).map(|h| p.say.of("hazard", h)).collect::<Vec<_>>().join(", ");
    p.facts(vec![
        ("field.status", p.say.status("job", status)),
        ("paper.day", s(&rec, "day")),
        ("field.place", s(&rec, "place")),
        ("field.equipment", s(&rec, "equipment")),
        ("field.lead", name(&rec["lead"])),
        ("field.crew", names(&rec["crew"])),
        ("field.hazards", hazards),
        ("paper.started", day_time(&rec["started"])),
        ("paper.finished", day_time(&rec["finished"])),
        ("paper.lesson", s(&rec, "lesson")),
    ]);
    if rec["check"].is_object() {
        let check = &rec["check"];
        p.head("paper.check");
        p.facts(vec![("paper.who", name(&check["by"])), ("paper.when", day_time(&check["at"])), ("paper.differs", s(check, "differs_note"))]);
        for c in list(&rec["controls"]) {
            let ok = &check["answers"][c["key"].as_str().unwrap_or_default()];
            let (key, tone) = if *ok == true { ("paper.in_place", Tone::Good) } else if *ok == false { ("paper.not_in_place", Tone::Bad) } else { ("paper.unanswered", Tone::Quiet) };
            p.out.push(Block::Answer { ask: s(c, "name"), said: p.say.w(key), tone, more: vec![] });
        }
    }
    let step = |(i, t): (usize, &Value)| {
        let permits = list(&t["permits"]).map(|h| p.say.of("hazard", h)).collect::<Vec<_>>().join(", ");
        let hold = if t["hold"] != true { String::new() } else if t["released"].is_object() { format!("{} {}", name(&t["released"]["by"]), day_time(&t["released"]["at"])) } else { p.say.w("common.yes") };
        vec![format!("{}", i + 1), s(t, "title"), s(t, "hazard"), texts(&t["controls"]), permits, hold]
    };
    let steps = list(&rec["steps"]).enumerate().map(step).collect();
    p.table("field.steps", &[0.4, 2.0, 1.5, 2.2, 1.0, 1.1], &["paper.nth", "field.title", "field.hazard", "field.controls", "nav.permits", "paper.hold"], steps);
    let permit = |x: &Value| vec![s(x, "no"), p.say.of("hazard", &x["type"]), s(x, "title"), p.say.status("permit", x["status"].as_str().unwrap_or_default())];
    let permits = list(&rec["permits"]).map(permit).collect();
    p.table("nav.permits", &[1.2, 1.0, 3.0, 1.0], &["paper.no", "field.type", "field.title", "field.status"], permits);
    let signed: Vec<&Value> = list(&rec["crew"]).filter(|x| x["sign"].is_object()).collect();
    if !signed.is_empty() || rec["review"].is_object() {
        p.head("paper.signatures");
        for x in signed {
            p.sign(name(x), &x["sign"]["at"], &x["sign"]["file"])?;
        }
        if let Some(r) = rec.get("review").filter(|r| r.is_object()) {
            let who = format!("{} · {}", p.say.w("paper.review"), name(&r["who"]));
            let file = if r["sign"].is_object() { &r["sign"]["file"] } else { &r["sign"] };
            p.sign(who, &r["at"], file)?;
        }
    }
    p.actions();
    p.history()?;
    Ok(p)
}

fn permit<'a>(cx: &'a Cx<'a>, id: &Value) -> Out<Paper<'a>> {
    let mut p = Paper::open(cx, "permit", id)?;
    let rec = p.rec.clone();
    let status = rec["status"].as_str().unwrap_or_default();
    p.out.push(Block::Mark(p.say.status("permit", status), if status == "working" { Tone::Good } else if ["paused", "expired", "cancelled"].contains(&status) { Tone::Bad } else { Tone::Quiet }));
    p.facts(vec![
        ("field.type", p.say.of("hazard", &rec["type"])),
        ("field.description", s(&rec, "description")),
        ("field.zone", s(&rec, "zone")),
        ("field.place", s(&rec, "place")),
        ("field.equipment", s(&rec, "equipment")),
        ("field.start", day_time(&rec["start"])),
        ("field.end", day_time(&rec["end"])),
        ("field.holder", name(&rec["holder"])),
        ("paper.issuer", [name(&rec["issuer"]), day_time(&rec["issued"])].join(" ").trim().to_string()),
        ("paper.paused", s(&rec["pause"], "why")),
        ("field.note", s(&rec, "notes")),
    ]);
    let extra: Vec<(String, String)> = list(&rec["form"]["extra"]).map(|x| (s(x, "label"), s(&rec["extra"], x["key"].as_str().unwrap_or_default()))).collect();
    p.out.push(Block::Facts(extra));
    let point = |x: &Value| {
        let by = if x["ok"] == true { format!("{} {}", name(&x["by"]), day_time(&x["at"])) } else { p.say.w("paper.not_checked") };
        vec![s(x, "name"), s(x, "place"), p.say.of("energy", &x["energy"]), p.say.of("method", &x["method"]), s(x, "value"), by]
    };
    let points = list(&rec["points"]).map(point).collect();
    p.table("field.points", &[1.8, 1.4, 1.0, 1.2, 0.9, 1.7], &["field.title", "field.place", "paper.energy", "paper.method", "field.value", "paper.checked"], points);
    let lock = |x: &Value| vec![name(x), s(x, "lock"), if x["on"] == true { p.say.w("paper.lock_on") } else { "–".into() }, day_time(&x["at"])];
    let crew = list(&rec["crew"]).map(lock).collect();
    p.table("field.crew", &[2.0, 1.0, 1.0, 1.5], &["paper.name", "paper.lock", "field.status", "paper.when"], crew);
    if rec["issued"].is_i64() {
        p.head("paper.checks");
        for c in list(&rec["form"]["checks"]).filter_map(Value::as_str) {
            p.out.push(Block::Answer { ask: c.into(), said: p.say.w("common.yes"), tone: Tone::Good, more: vec![] });
        }
    }
    let passed = |ok: &Value| p.say.w(if *ok == true { "paper.pass" } else { "paper.fail" });
    let reading = |x: &Value| vec![day_time(&x["at"]), name(&x["by"]), passed(&x["ok"]), s(x, "value")];
    let readings = list(&rec["readings"]).map(reading).collect();
    let test = |x: &Value| vec![day_time(&x["at"]), name(&x["by"]), passed(&x["ok"]), s(x, "note")];
    let tests = list(&rec["tests"]).map(test).collect();
    p.table("paper.readings", &[1.3, 1.2, 0.8, 2.5], &["paper.when", "paper.who", "paper.result", "field.value"], readings);
    if rec["returned"].is_object() {
        p.head("paper.returned");
        p.out.push(Block::Text([day_time(&rec["returned"]["at"]), s(&rec["returned"], "note")].join(" ")));
    }
    p.table("paper.tests", &[1.3, 1.2, 0.8, 2.5], &["paper.when", "paper.who", "paper.result", "field.note"], tests);
    p.actions();
    p.history()?;
    Ok(p)
}

fn tag(cx: &Cx, id: &Value) -> Out<(String, Vec<paper::Page>)> {
    let rec = record(cx, "permit", id)?;
    let say = Say(cx);
    let status = rec["status"].as_str().unwrap_or_default();
    let kind = say.of("hazard", &rec["type"]);
    let place = [s(&rec, "zone"), s(&rec, "place")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
    let (from, until) = (day_time(&rec["start"]), day_time(&rec["end"]));
    let fact = |key: &str, value: String| (say.w(key), value);
    let code = [format!("{} {kind}", s(&rec, "no")), place.clone(), format!("{} {until}", say.w("field.end"))].join("\n");
    let t = paper::Tag {
        kind,
        no: s(&rec, "no"),
        title: s(&rec, "title"),
        facts: vec![fact("field.place", place), fact("field.start", from), fact("field.end", until), fact("field.holder", name(&rec["holder"])), fact("paper.issuer", name(&rec["issuer"]))],
        mark: (status != "working").then(|| say.status("permit", status)),
        code,
        under_code: say.w("paper.under_code"),
    };
    Ok((format!("{} {} {}", t.no, t.title, say.w("paper.tag")), vec![paper::tag(&cx.env.lang, &t)]))
}

// ---------- lists ----------

type Column = (&'static str, fn(&Say, &Value) -> String);

const NO: Column = ("paper.no", |_, r| s(r, "no"));
const TITLE: Column = ("field.title", |_, r| s(r, "title"));
const PLACE: Column = ("field.place", |_, r| s(r, "place"));
const ARCHIVED: Column = ("status.archived", |w, r| if r["archived"] == true { w.w("common.yes") } else { String::new() });
const SAMPLE: Column = ("common.sample", |w, r| if r["sample"] == true { w.w("common.yes") } else { String::new() });

fn status(w: &Say, r: &Value) -> String {
    w.status(r["kind"].as_str().unwrap_or_default(), r["status"].as_str().unwrap_or_default())
}

fn columns(kind: &str) -> &'static [Column] {
    match kind {
        "inspection" => &[
            NO, TITLE, ("kind.checklist", |_, r| name(&r["checklist"])), ("field.status", status), ("paper.score_pct", |_, r| num(&r["score"]["pct"])), ("paper.got", |_, r| num(&r["score"]["got"])),
            ("paper.max", |_, r| num(&r["score"]["max"])), ("paper.flagged", |_, r| num(&r["flags"])), PLACE, ("field.inspector", |_, r| name(&r["inspector"])), ("field.at", |_, r| day_time(&r["at"])),
            ("paper.finished", |_, r| day_time(&r["finished"])), ("paper.approver", |_, r| name(&r["approver"])), ARCHIVED, SAMPLE,
        ],
        "checklist" => &[
            TITLE, ("field.description", |_, r| s(r, "description")), ("paper.items", |_, r| num(&r["items"])), ("paper.approval", |w, r| w.w(if r["approval"] == true { "common.yes" } else { "common.no" })), ("paper.used", |_, r| num(&r["used"])), ARCHIVED, SAMPLE,
        ],
        "action" => &[
            NO, TITLE, ("field.type", |w, r| w.of("action_type", &r["type"])), ("field.status", status), ("field.priority", |w, r| w.of("priority", &r["priority"])), ("field.due", |_, r| [s(r, "due"), s(r, "time")].join(" ").trim().to_string()),
            ("paper.late", |w, r| if r["late"] == true { w.w("common.yes") } else { String::new() }), ("field.assignee", |_, r| name(&r["assignee"])), PLACE, ("field.labels", |_, r| texts(&r["labels"])),
            ("common.source", |_, r| [s(&r["source"], "no"), s(&r["source"], "title")].join(" ").trim().to_string()), ("paper.effect", |w, r| r["effect"].as_bool().map(|ok| w.w(if ok { "common.yes" } else { "common.no" })).unwrap_or_default()), ARCHIVED, SAMPLE,
        ],
        "risk" => &[
            NO, TITLE, ("kind.register", |_, r| name(&r["register"])), ("field.status", status), ("field.category", |_, r| s(r, "category")), PLACE, ("field.owner", |_, r| name(&r["owner"])), ("field.likelihood", |_, r| num(&r["now"]["likelihood"])),
            ("field.severity", |_, r| num(&r["now"]["severity"])), ("paper.now", |w, r| w.level(&r["now"])), ("paper.left", |w, r| w.level(&r["left"])), ("paper.over", |w, r| if r["over"] == true { w.w("common.yes") } else { String::new() }),
            ("paper.accepted_until", |_, r| s(r, "accepted_until")), ("field.controls", |_, r| num(&r["controls"])), ("paper.open_actions", |_, r| num(&r["open_actions"])), ("paper.next_review", |_, r| s(r, "next_review")), SAMPLE,
        ],
        "control" => &[
            NO, TITLE, ("field.type", |w, r| w.of("control_type", &r["type"])), ("field.state", |w, r| w.status("control", r["state"].as_str().unwrap_or_default())), ("paper.health", |w, r| w.of("health", &r["health"])),
            ("field.evidence", |w, r| w.of("risk_kind", &r["evidence"])), ("field.owner", |_, r| name(&r["owner"])), ("paper.risks", |_, r| num(&r["risks"])), ("paper.next_check", |_, r| s(r, "next_check")), SAMPLE,
        ],
        "job" => &[NO, TITLE, ("paper.day", |_, r| s(r, "day")), PLACE, ("field.hazards", |w, r| list(&r["hazards"]).map(|h| w.of("hazard", h)).collect::<Vec<_>>().join(", ")), ("field.status", status), ("field.lead", |_, r| name(&r["lead"])), SAMPLE],
        "meeting" => &[
            ("field.topic", |_, r| s(r, "topic")), ("paper.team", |_, r| s(r, "team")), ("paper.when", |_, r| day_time(&r["at"])), ("paper.supervisor", |_, r| name(&r["lead"])), ("paper.signed", |_, r| format!("{} / {}", num(&r["signed"]), num(&r["crew"]))), ("field.status", status), SAMPLE,
        ],
        "permit" => &[
            NO, TITLE, ("field.type", |w, r| w.of("hazard", &r["type"])), ("field.status", status), ("field.zone", |_, r| s(r, "zone")), PLACE, ("field.start", |_, r| day_time(&r["start"])), ("field.end", |_, r| day_time(&r["end"])),
            ("field.holder", |_, r| name(&r["holder"])), ("paper.overlaps", |_, r| num(&r["overlaps"])), ("paper.reading_late", |w, r| if r["reading_late"] == true { w.w("common.yes") } else { String::new() }), ARCHIVED, SAMPLE,
        ],
        "person" => &[("paper.name", |_, r| s(r, "title")), ("paper.dept", |_, r| s(r, "dept")), ("paper.hidden", |w, r| if r["hidden"] == true { w.w("common.yes") } else { String::new() }), SAMPLE],
        _ => &[],
    }
}

fn list_rows(cx: &Cx, args: &Value) -> Out<Vec<Vec<String>>> {
    let kind = args["kind"].as_str().unwrap_or_default();
    let columns = columns(kind);
    if columns.is_empty() {
        return Err(user("error.invalid"));
    }
    let say = Say(cx);
    let mut out = vec![columns.iter().map(|c| say.w(c.0)).collect::<Vec<_>>()];
    loop {
        let ask = json!({ "kind": kind, "f": args["f"], "q": args["q"], "sort": args["sort"], "offset": out.len() - 1, "limit": PAGE });
        let page = app::with(cx, "list", &ask)?;
        let before = out.len();
        out.extend(list(&page["rows"]).map(|r| columns.iter().map(|c| c.1(&say, r)).collect()));
        if out.len() == before || out.len() > page["total"].as_u64().unwrap_or(0) as usize {
            return Ok(out);
        }
    }
}

// ---------- files ----------

/// Yesterday's files were saved by the app long ago.
fn sweep(dir: &std::path::Path) {
    let old = |e: &std::fs::DirEntry| e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|d| d.as_secs() > 24 * 60 * 60));
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten().filter(old) {
        let _ = std::fs::remove_file(e.path());
    }
}

fn keep(cx: &Cx, title: &str, end: &str, bytes: &[u8]) -> Rpc {
    let safe: String = title.chars().map(|c| if c.is_alphanumeric() || "-_.".contains(c) { c } else { ' ' }).collect();
    let safe: String = safe.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches('.').chars().take(60).collect();
    let day = clock::iso(cx.today());
    let safe = safe.replace(&day, " ").split_whitespace().collect::<Vec<_>>().join(" ");
    let file = if safe.trim().is_empty() { format!("{day}.{end}") } else { format!("{} {day}.{end}", safe.trim()) };
    let dir = cx.env.data.join("exports");
    std::fs::create_dir_all(&dir).map_err(failed)?;
    sweep(&dir);
    std::fs::write(dir.join(&file), bytes).map_err(failed)?;
    Ok(json!({ "file": format!("exports/{file}") }))
}

pub fn call(cx: &Cx, _method: &str, args: &Value) -> Rpc {
    let (id, kind) = (&args["id"], args["as"].as_str().unwrap_or_default());
    let what = args["what"].as_str().unwrap_or_default();
    let paper = match (what, kind) {
        ("inspection", "csv") => {
            let (title, rows) = inspection_rows(cx, id)?;
            return keep(cx, &title, "csv", &sheet::csv(&rows));
        }
        ("list", _) => {
            let title = cx.t(&format!("kind.{}", s(args, "kind")), &[]);
            return keep(cx, &title, "csv", &sheet::csv(&list_rows(cx, args)?));
        }
        ("photo", _) => {
            let id = s(args, "photo");
            let kept: Option<(String, String)> = db::one(cx.c, "SELECT name, mime FROM files WHERE id = ?1 AND kind = 'photo'", [&id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            let ((name, mime), file) = kept.zip(store::file(cx.c, &id)?).ok_or_else(|| user("error.gone"))?;
            let end = match mime.as_str() { "image/png" => "png", "image/webp" => "webp", _ => "jpg" };
            return keep(cx, name.rsplit_once('.').map_or(name.as_str(), |(first, _)| first), end, &file.bytes);
        }
        ("form", _) => {
            let csv = kind == "csv";
            return keep(cx, &cx.t("paper.form", &[]), if csv { "csv" } else { "xlsx" }, &sheet::form(cx, csv)?);
        }
        ("tag", _) => {
            let (title, pages) = tag(cx, id)?;
            return keep(cx, &title, "pdf", &drawn(cx, &title, &pages)?);
        }
        ("inspection", _) => inspection(cx, id)?,
        ("meeting", _) => meeting(cx, id)?,
        ("job", _) => job(cx, id)?,
        ("permit", _) => permit(cx, id)?,
        _ => return Err(user("error.invalid")),
    };
    let title = [s(&paper.rec, "no"), s(&paper.rec, "title")].join(" ");
    let foot = format!("{} · {}", title.trim(), cx.t("paper.made", &[("at", day_time(&json!(cx.now)))]));
    if kind == "docx" {
        return keep(cx, &title, "docx", &docx::write(&paper.out).map_err(failed)?);
    }
    let pages = paper::pages(&cx.env.lang, &paper.out, &foot);
    keep(cx, &title, "pdf", &drawn(cx, title.trim(), &pages)?)
}
