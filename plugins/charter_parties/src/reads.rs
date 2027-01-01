//! Answers of the tools that only read, out of the same functions the screen asks.
use crate::doc::{find, rows, text};
use crate::refuse::{english, settled};
use crate::store::{self, Rec};
use crate::{cargo, clock, copy, csv, due, files, list, options, paper, period, plan, read, sample, schedule, share, view, write};
use plugin_kit::App;
use plugin_kit::rpc::{Out, Rpc, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::{done, tell};

/// Rows in one answer when the assistant asks for no number.
const FEW: i64 = 50;
const MANY: i64 = 200;

pub fn need(args: &Value, key: &str) -> Out<i64> {
    args[key].as_i64().ok_or_else(|| tell(format!("Send `{key}`, a number.")))
}

/// The value without what is empty, so that an answer holds only what is written.
pub fn brief(v: &Value) -> Value {
    let empty = |v: &Value| v.is_null() || *v == "" || v.as_array().is_some_and(Vec::is_empty) || v.as_object().is_some_and(Map::is_empty);
    match v {
        Value::Object(all) => Value::Object(all.iter().map(|(k, v)| (k.clone(), brief(v))).filter(|(_, v)| !empty(v)).collect()),
        Value::Array(all) => all.iter().map(brief).collect(),
        v => v.clone(),
    }
}

/// A charter after a change: what it is, what follows from its terms, and what is missing.
pub fn short(v: &Value) -> Value {
    let mut calc = v["calc"].clone();
    if let Some(hires) = calc["hires"].as_object_mut() {
        hires.remove("rows");
    }
    if let Some(calc) = calc.as_object_mut() {
        calc.remove("coa_freight");
    }
    let mut out = json!({ "id": v["id"], "no": v["no"], "template": v["template"], "kind": v["kind"], "side": v["side"], "status": v["status"], "title": v["title"], "party": v["sub"], "calc": calc, "missing": v["checks"]["must"] });
    out = brief(&out);
    out["open"] = json!(format!("contracts/{}", v["id"]));
    out
}

/// A charter that is no template.
pub fn charter(c: &Connection, id: i64) -> Out<Rec> {
    store::get(c, id)?.filter(|r| r.template.is_none()).ok_or_else(|| tell("There is no charter with this id. Take `id` from charter_parties_find; templates have charter_parties_templates."))
}

fn time_charter(c: &Connection, args: &Value) -> Out<Rec> {
    let r = charter(c, need(args, "id")?)?;
    if r.kind == "tc" { Ok(r) } else { Err(tell("Only a time charter (kind tc) has this.")) }
}

fn limit(args: &Value) -> usize {
    usize::try_from(args["limit"].as_i64().unwrap_or(FEW).clamp(1, MANY)).unwrap_or(1)
}

fn at(args: &Value) -> usize {
    usize::try_from(args["at"].as_i64().unwrap_or(0)).unwrap_or(0)
}

fn search(app: &App, args: &Value) -> Rpc {
    let mut filter = Map::new();
    for key in ["kind", "side", "status", "vessel", "party", "coordinator", "cp_from", "cp_to", "live"] {
        if let Some(v) = args.get(key).filter(|v| !v.is_null() && **v != "") {
            filter.insert(key.into(), v.clone());
        }
    }
    let mut ask = json!({ "q": s(args, "q"), "view": args["view"], "at": at(args), "limit": limit(args) });
    if !filter.is_empty() {
        ask["filter"] = Value::Object(filter);
    }
    if !s(args, "sort").is_empty() {
        ask["sort"] = json!([s(args, "sort"), args["descending"] == true]);
    }
    let page = list::page(app, &ask)?;
    let shown = page["rows"].as_array().map_or(0, Vec::len);
    done(format!("{} of {} charters that fit.", shown, page["total"]), json!({ "total": page["total"], "rows": brief(&page["rows"]) }))
}

pub fn finds(app: &App, args: &Value) -> Rpc {
    let Some(id) = args["id"].as_i64() else { return search(app, args) };
    let c = app.db()?;
    let r = charter(&c, id)?;
    if args["before"].is_i64() {
        let (rows, more) = store::log(&c, id, args["before"].as_i64(), FEW as usize)?;
        return done("Older changes.", json!({ "log": rows, "log_more": more }));
    }
    let v = view::build(&c, &r)?;
    let mut out = short(&v);
    let (log, more) = store::log(&c, id, None, 20)?;
    out["terms"] = brief(&v["doc"]);
    for key in ["coa", "seq", "firm", "sample", "locked", "steps", "liftings"] {
        out[key] = brief(&v[key]);
    }
    out["missing"] = v["checks"]["must"].clone();
    out["good_to_have"] = v["checks"]["some"].clone();
    out["tasks"] = json!(v["tasks"].as_array().map(Vec::len));
    out["files"] = json!(v["files"].as_array().map(Vec::len));
    (out["log"], out["log_more"]) = (json!(log), json!(more));
    done(format!("Charter {} ({}).", r.no, r.status), out)
}

pub fn hires(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let r = time_charter(&c, args)?;
    let v = view::build(&c, &r)?;
    let h = &v["calc"]["hires"];
    let rows = h["rows"].as_array().map(Vec::as_slice).unwrap_or_default();
    let from = args["n"].as_i64().unwrap_or(1).max(1);
    let shown: Vec<Value> = rows.iter().filter(|t| t["n"].as_i64().is_some_and(|n| n >= from)).take(limit(args)).map(brief).collect();
    let out = json!({ "no": r.no, "currency": r.doc["currency"], "side": r.side, "installments": rows.len(), "total": h["total"], "why_none": h["why"], "days_without_rate": h["gap"], "rows": shown, "gone": v["gone"] });
    done(format!("{} installments of {}.", rows.len(), r.no), brief(&out))
}

/// Which tool finishes a deadline, with its arguments.
fn finish(d: &Value) -> Value {
    let (id, row) = (&d["contract"], &d["row"]);
    let call = |tool: &str, args: Value| json!({ "tool": tool, "args": args });
    match text(d, "act") {
        "paid" => call("charter_parties_edit_hire", json!({ "action": "paid", "id": id, "n": row, "seen": d["amount"] })),
        "sent" => call("charter_parties_edit_notice", json!({ "action": "sent", "id": id, "notice": row })),
        "decide" if d["what"] == "buy_deadline" => call("charter_parties_edit_purchase", json!({ "action": "exercised", "id": id, "purchase": row })),
        "decide" => call("charter_parties_edit_extension", json!({ "action": "exercise", "id": id, "extension": row })),
        "done" => call("charter_parties_edit_task", json!({ "action": "state", "task": row, "state": "done" })),
        "ok" => call("charter_parties_edit", json!({ "action": "laycan_ok", "id": id })),
        _ => call("charter_parties_edit", json!({ "action": "change", "id": id, "changes": [{ "at": "redelivery/act", "value": "<actual time in GMT>" }] })),
    }
}

fn deadlines(app: &App, args: &Value, kind: &str) -> Rpc {
    let v = due::list(app, kind, &s(args, "q"), limit(args))?;
    let mut shown = vec![];
    for d in v["rows"].as_array().into_iter().flatten() {
        let mut x = brief(d);
        x["name"] = json!(due::named(|k, v| app.t(k, v), text(d, "what"), &d["vars"]));
        x["finish"] = finish(d);
        for key in ["vars", "what", "act", "place", "key"] {
            if let Some(x) = x.as_object_mut() {
                x.remove(key);
            }
        }
        shown.push(x);
    }
    Ok(json!({ "today": v["today"], "counts": v["counts"], "rows": shown, "more": v["more"] }))
}

pub fn dues(app: &App, args: &Value) -> Rpc {
    let mut out = deadlines(app, args, &s(args, "kind"))?;
    if args["hire_sums"] == true {
        out["this_month"] = brief(&due::month(app)?);
    }
    let late = out["rows"].as_array().into_iter().flatten().filter(|d| d["left"].as_i64().is_some_and(|n| n < 0)).count();
    done(format!("{} open deadlines; {late} of those shown are late.", out["counts"]["all"]), out)
}

pub fn notices(app: &App, args: &Value) -> Rpc {
    if args["id"].is_null() {
        let v = deadlines(app, args, "notice")?;
        return done("Notices that are not sent yet, in all charters.", json!({ "rows": v["rows"], "more": v["more"] }));
    }
    let c = app.db()?;
    let r = time_charter(&c, args)?;
    let span = period::span(&r.doc);
    let shown: Vec<Value> = rows(&r.doc, "notices")
        .iter()
        .map(|n| {
            let (day, time) = period::notice(&r.doc, &span, n);
            json!({ "notice": n["id"], "at": n["at"], "days": n["days"], "name": n["name"], "date": day, "time": time.map(clock::show), "send": n["send"], "sent": n["sent"] })
        })
        .collect();
    done(format!("{} notices of {}.", shown.len(), r.no), json!({ "no": r.no, "follow": r.doc["follow"], "rows": shown }))
}

pub fn choices(app: &App, args: &Value, what: &str) -> Rpc {
    let (list, name) = if what == "ext" { ("extensions", "extension") } else { ("purchases", "purchase") };
    let id = args["id"].as_i64();
    let v = options::list(&*store::all(app)?, &s(args, "state"), what, &s(args, "q"));
    let mut shown: Vec<Value> = v["rows"].as_array().into_iter().flatten().filter(|x| id.is_none_or(|id| x["contract"] == id)).map(brief).collect();
    let more = shown.len() > MANY as usize;
    shown.truncate(MANY as usize);
    let mut out = json!({ "rows": shown, "more": more });
    if let Some(row) = args[name].as_str().filter(|r| !r.is_empty()) {
        let r = time_charter(&app.db()?, args)?;
        out = json!({ "row": brief(find(&r.doc, list, row).ok_or_else(|| tell("There is no such option in this charter."))?) });
        if what == "ext" {
            out["if_exercised"] = options::look(&r, row)?;
        }
    }
    for x in out["rows"].as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut) {
        if let Some(row) = x.remove("row") {
            x.insert(name.into(), row);
        }
        x.remove("what");
    }
    done(if what == "ext" { "Options to extend." } else { "Options and duties to buy." }, out)
}

pub fn tasks(app: &App, args: &Value) -> Rpc {
    let all = store::all(app)?;
    let q = s(args, "q").to_lowercase();
    let state = s(args, "state");
    let mut found: Vec<Value> = all
        .tasks
        .iter()
        .filter(|t| args["contract"].as_i64().is_none_or(|id| t.contract == Some(id)))
        .filter(|t| if state.is_empty() { t.state != "done" || args["contract"].is_i64() } else { t.state == state })
        .filter_map(|t| {
            let r = t.contract.and_then(|id| all.get(id));
            let of = r.map(|r| format!("{} {}", r.no, view::title(&r.kind, &r.doc))).unwrap_or_default();
            if !format!("{} {of}", t.name).to_lowercase().contains(q.trim()) {
                return None;
            }
            let mut x = brief(&t.json(r));
            x["of"] = json!(of.trim());
            x["from_nomination"] = json!(t.nom.is_some());
            Some(x)
        })
        .collect();
    found.sort_by_key(|t| (t["date"].is_null(), t["date"].as_str().unwrap_or_default().to_string()));
    let total = found.len();
    let shown: Vec<Value> = found.into_iter().skip(at(args)).take(limit(args)).collect();
    done(format!("{} of {total} tasks.", shown.len()), json!({ "total": total, "rows": shown }))
}

pub fn affreightment(c: &Connection, args: &Value) -> Out<Rec> {
    let r = charter(c, need(args, "id")?)?;
    if r.kind == "coa" { Ok(r) } else { Err(tell("Only a contract of affreightment (kind coa) has nominations. A lifting has tasks: charter_parties_tasks.")) }
}

pub fn nominations(app: &App, args: &Value) -> Rpc {
    let r = affreightment(&app.db()?, args)?;
    let shown: Vec<Value> = rows(&r.doc, "noms").iter().map(|n| json!({ "nomination": n["id"], "name": n["name"], "due": n["due"], "start": n["start"], "important": n["important"], "note": n["note"] })).collect();
    done(format!("Every new lifting of {} gets these {} tasks.", r.no, shown.len()), json!({ "no": r.no, "rows": shown }))
}

pub fn template(c: &Connection, id: i64) -> Out<Rec> {
    store::get(c, id)?.filter(|r| r.template.is_some()).ok_or_else(|| tell("There is no such template. Take the id from charter_parties_templates."))
}

pub fn templates(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    if let Some(id) = args["template"].as_i64() {
        let r = template(&c, id)?;
        return done("A template.", json!({ "template": id, "name": r.template, "kind": r.kind, "side": r.side, "terms": brief(&r.doc) }));
    }
    let v = copy::templates(&c, &s(args, "kind"))?;
    done("Templates of charters.", v)
}

pub fn attached(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let r = charter(&c, need(args, "id")?)?;
    let shown = files::of(&c, r.id)?;
    done(format!("{} files and links of {}.", shown.len(), r.no), json!({ "no": r.no, "rows": shown }))
}

pub fn schedules(app: &App, args: &Value) -> Rpc {
    let v = schedule::read(app, args)?;
    let mut left = MANY as usize * 2;
    let mut lanes = vec![];
    for l in v["lanes"].as_array().into_iter().flatten() {
        let mut lane = brief(l);
        for part in ["bars", "back"] {
            if let Some(bars) = lane[part].as_array_mut() {
                bars.truncate(left);
                left -= bars.len();
            }
        }
        lanes.push(lane);
        if left == 0 {
            break;
        }
    }
    let more = left == 0;
    done(if more { "The first bars. Ask for fewer days to see the rest." } else { "The timetable." }, json!({ "today": v["today"], "lanes": lanes, "nearest": v["near"], "more": more }))
}

pub fn plans(app: &App, args: &Value) -> Rpc {
    let v = settled(plan::look(&app.db()?, args)?)?;
    let n = v["rows"].as_array().map_or(0, Vec::len);
    done(format!("{n} rows. Nothing is made yet: charter_parties_edit `make` makes them from these `rows` and `v`."), v)
}

pub fn text_read(app: &App, args: &Value) -> Rpc {
    let mut v = read::read(app, args)?;
    let items = v["items"].take();
    let mut out = json!({ "read_by": v["by"], "kind": v["kind"], "side": v["side"], "only_first_part": v["cut"], "items": brief(&items) });
    if matches!(s(args, "what").as_str(), "" | "terms") {
        let chosen = json!({ "id": args["id"], "kind": v["kind"], "side": v["side"], "items": items });
        out["changes"] = if args["id"].is_i64() {
            let set = read::changes(&app.db()?, &chosen)?;
            set["set"].as_array().into_iter().flatten().map(|x| json!({ "at": x["at"], "was": x["old"], "value": x["value"] })).collect()
        } else {
            read::given(&chosen).into()
        };
    }
    let tail = if v["none"] == true { "Nothing was found." } else { "Nothing is saved. Show the user what has a `check` before you use it; save `changes` with charter_parties_edit." };
    done(tail, out)
}

pub fn text_write(app: &App, args: &Value) -> Rpc {
    let v = write::write(app, args)?;
    done("A draft. It is not saved and not sent.", json!({ "text": v["text"], "written_by": v["by"] }))
}

pub fn export(app: &App, args: &Value) -> Rpc {
    let v = match s(args, "what").as_str() {
        "list" => csv::save(app, args)?,
        "file" => files::out(app, need(args, "file")?)?,
        "report" => {
            charter(&app.db()?, need(args, "id")?)?;
            paper::save(app, args)?
        }
        _ => return Err(tell("`what` must be report, list or file.")),
    };
    let mut out = done(format!("{} is made.", text(&v, "name")), json!({ "name": v["name"], "rows": v["n"] }))?;
    out["files"] = json!([v["file"]]);
    Ok(out)
}

pub fn settings(app: &App, args: &Value) -> Rpc {
    if let Some(set) = args.get("set").filter(|s| s.as_object().is_some_and(|s| !s.is_empty())) {
        let v = app.write(|c| Ok(json!({ "refused": store::save_settings(c, set)?, "settings": store::settings(c)? })))?;
        if v["refused"].as_array().is_some_and(|r| !r.is_empty()) {
            return done(format!("These did not fit and stayed as they were: {}. The others are saved.", v["refused"]), v["settings"].clone());
        }
        return done("Saved.", v["settings"].clone());
    }
    done("The first values and the days before which the user is told.", store::settings(&app.db()?)?)
}

pub fn samples(app: &App, args: &Value) -> Rpc {
    match s(args, "action").as_str() {
        "load" => done("The sample is there.", sample::load(app)?),
        "clear" => {
            let v = app.write(sample::clear)?;
            files::sweep(app);
            done("Only the sample is removed. The user's own charters stay.", v)
        }
        _ => Err(tell("`action` must be load or clear.")),
    }
}

pub fn views(app: &App) -> Rpc {
    let shown: Vec<Value> = list::views(&app.db()?)?
        .into_iter()
        .map(|mut v| {
            if v["own"] == false {
                v["name"] = json!(app.t(&format!("view.{}", text(&v, "id")), &[]));
            }
            v
        })
        .collect();
    done("Views of the table of charters. Only those with `own` can be changed.", json!({ "rows": shown }))
}

/// Everything behind the names of the tools.
pub fn answer(app: &App, name: &str, args: &Value) -> Rpc {
    match name {
        "charter_parties_find" => finds(app, args),
        "charter_parties_hires" => hires(app, args),
        "charter_parties_notices" => notices(app, args),
        "charter_parties_extensions" => choices(app, args, "ext"),
        "charter_parties_purchases" => choices(app, args, "buy"),
        "charter_parties_tasks" => tasks(app, args),
        "charter_parties_nominations" => nominations(app, args),
        "charter_parties_templates" => templates(app, args),
        "charter_parties_files" => attached(app, args),
        "charter_parties_views" => views(app),
        "charter_parties_due" => dues(app, args),
        "charter_parties_schedule" => schedules(app, args),
        "charter_parties_plan" => plans(app, args),
        "charter_parties_read_text" => text_read(app, args),
        "charter_parties_write_text" => text_write(app, args),
        "charter_parties_export" => export(app, args),
        "charter_parties_settings" => settings(app, args),
        "charter_parties_sample" => samples(app, args),
        "charter_parties_dates" => share::dates(app, args),
        "charter_parties_terms" => share::terms(app, args),
        _ => Err(tell(format!("unknown tool: {name}"))),
    }
    .map_err(english)
}

/// Whether liftings would be called off with their contract.
pub fn open_liftings(lifts: &[Rec]) -> Vec<&Rec> {
    lifts.iter().filter(|l| !l.dead() && !cargo::settled(&l.status)).collect()
}
