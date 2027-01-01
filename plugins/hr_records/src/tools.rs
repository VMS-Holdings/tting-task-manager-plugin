//! What an assistant can do here: the same data, actions and rules as the screen. What changes the records shows a card first. The
//! card is made by a dry run of the same call, and again when it runs: when that no longer comes out as on the card, nothing happens.
use crate::app::App;
use crate::book::{Book, COMPANY, LEAVES, Ref, WORKS};
use crate::contract::{self, Act, CHART, EDITS, INFO, MOST, MOVES, NOTICE, ORG, PEOPLE, PERSON, REGISTER, SAVED_NOTICE, SET, SETTINGS, STAFF, TODO, tell};
use crate::export::plural;
use crate::rpc::{Fault, Out, Rpc, s};
use crate::table::squeeze;
use crate::words::Say;
use crate::{day, share};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Enough for every move there is.
const ALL: usize = 1_000_000;
fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

// ---------- names ----------

/// An id, or a name that only one has.
fn one_of(v: &Value, what: &str, tool: &str, exists: impl Fn(i64) -> bool, found: impl Fn(&str) -> Vec<(i64, String)>) -> Out<i64> {
    let said = v.as_str().map(str::trim).unwrap_or_default();
    if let Some(id) = v.as_i64().or_else(|| said.parse().ok()).filter(|id| exists(*id)) {
        return Ok(id);
    }
    if said.is_empty() {
        return Err(tell(format!("No {what} {v}. Find ids with {tool}.")));
    }
    match &found(said)[..] {
        [(id, _)] => Ok(*id),
        [] => Err(tell(format!("No {what} \"{said}\". Look with {tool}."))),
        many => Err(tell(format!("{} are called \"{said}\". Ask the user which one, then use its id: {}", many.len(), many.iter().take(20).map(|(id, about)| format!("{id} ({about})")).chain((many.len() > 20).then(|| format!("and {} more", many.len() - 20))).collect::<Vec<_>>().join("; ")))),
    }
}

fn person_of(say: &Say, book: &Book, v: &Value) -> Out<i64> {
    let today = day::today();
    let about = |p: &crate::book::Person| {
        let org = book.attrs(p, today).org.map(|o| say.path(book, o)).unwrap_or_default();
        let all = [p.name.clone(), org, p.number.clone().unwrap_or_default(), say.status(&book.status(p, today))];
        all.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
    };
    one_of(v, "employee", PEOPLE, |id| book.person(id).is_some(), |said| {
        book.people.iter().filter(|p| squeeze(&p.name) == squeeze(said) || p.number.as_deref() == Some(said)).map(|p| (p.id, about(p))).collect()
    })
}

fn org_of(say: &Say, book: &Book, v: &Value) -> Out<i64> {
    if v.as_str().is_some_and(|said| say.is_unnamed_company(book, said)) {
        return Ok(COMPANY);
    }
    one_of(v, "org", CHART, |id| book.org(id).is_some(), |said| {
        book.orgs.iter().filter(|o| [squeeze(&o.name), squeeze(&say.path(book, o.id))].contains(&squeeze(said))).map(|o| (o.id, say.path(book, o.id))).collect()
    })
}

/// The day of `date`, or nothing. Anything else is a mistake to tell.
fn day_in(args: &Value, k: &str) -> Out<Value> {
    match args[k].as_str().map(str::trim) {
        None | Some("") => Ok(Value::Null),
        Some(d) => day::read(d).map(|d| json!(day::write(d))).ok_or_else(|| tell(format!("`{k}` must be a day as YYYY-MM-DD, not \"{d}\""))),
    }
}

fn items(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

/// Leaves out what is empty, to keep answers short.
fn lean(v: Value) -> Value {
    let Value::Object(m) = v else { return v };
    m.into_iter().filter(|(_, v)| !(v.is_null() || v == "" || v == &json!([]) || v == &json!({}) || v == &json!(false))).collect::<Map<_, _>>().into()
}

/// `{ "org": ["디자인팀", "마케팅팀"] }`
fn changes(row: &Value) -> Value {
    items(&row["diffs"]).chain(items(&row["lines"])).map(|d| (d["f"].as_str().unwrap_or_default().to_string(), json!([d["from"], d["to"]]))).collect::<Map<_, _>>().into()
}

// ---------- reading ----------

fn people(app: &App, say: &Say, book: &Book, args: &Value) -> Rpc {
    let state = app.call("state", &json!({ "date": day_in(args, "date")? }))?;
    let inside = if args["org"].is_null() { None } else { Some(book.under(org_of(say, book, &args["org"])?)) };
    let wanted: Vec<&str> = items(&args["status"]).filter_map(Value::as_str).collect();
    let find = squeeze(&s(args, "find"));
    let same = |p: &Value, k: &str| args[k].as_str().is_none_or(|v| v.trim().is_empty() || squeeze(v) == squeeze(p[k].as_str().unwrap_or_default()));
    let fits = |p: &&Value| {
        let status = p["status"].as_str().unwrap_or_default();
        (if wanted.is_empty() { !["planned", "left"].contains(&status) } else { wanted.contains(&status) })
            && inside.as_ref().is_none_or(|i| p["org"].as_i64().is_some_and(|o| i.contains(&o) || i.contains(&COMPANY)) || (i.contains(&COMPANY) && p["org"].is_null()))
            && ["post", "rank", "job", "work"].iter().all(|k| same(p, k))
            && (find.is_empty() || ["name", "number", "email"].iter().any(|k| squeeze(p[*k].as_str().unwrap_or_default()).contains(&find)))
    };
    let found: Vec<&Value> = items(&state["people"]).filter(fits).collect();
    let mut by_status: HashMap<&str, usize> = HashMap::new();
    found.iter().for_each(|p| *by_status.entry(p["status"].as_str().unwrap_or_default()).or_default() += 1);
    let offset = args["offset"].as_u64().unwrap_or(0) as usize;
    let rows: Vec<Value> = found
        .iter()
        .skip(offset)
        .take(MOST)
        .map(|p| {
            let mut row = json!({ "id": p["id"], "name": p["name"], "number": p["number"], "status": p["status"], "org": p["org_path"], "lead": p["lead"], "post": p["post"], "rank": p["rank"], "job": p["job"],
                "work": p["work"], "joined": p["joined"], "months_of_service": p["tenure"], "last_day": p["exit"], "probation_ends": p["probation"], "contract_ends": p["contract"] });
            if args["contacts"] == true {
                (row["email"], row["phone"]) = (p["email"].clone(), p["phone"].clone());
            }
            lean(row)
        })
        .collect();
    let next = (offset + rows.len() < found.len()).then_some(offset + rows.len());
    done(format!("{} employees on {}.", found.len(), state["date"].as_str().unwrap_or_default()),
        json!({ "date": state["date"], "headcount_of_company": state["total"], "found": found.len(), "by_status": by_status, "people": rows, "next_offset": next, "sample": state["sample"] }))
}

/// One line of the history or the list of moves.
fn move_line(r: &Value, private: bool) -> Value {
    let mut row = json!({ "id": r["id"], "date": r["date"], "kind": r["kind"], "state": r["state"], "changes": changes(r), "title": r["title"], "labels": r["labels"], "last_day_of_leave": r["until"], "batch": r["batch"], "follows_from": r["from_move"], "corrected": r["edited"], "changes_nothing": r["noop"] });
    if private {
        (row["reason"], row["body"]) = (r["reason"].clone(), r["body"].clone());
    }
    lean(row)
}

fn person(app: &App, say: &Say, book: &Book, args: &Value) -> Rpc {
    let id = person_of(say, book, &args["person"])?;
    let v = app.call("person.view", &json!({ "id": id }))?;
    let private = args["memo"] == true;
    let mut out = json!({ "id": id, "name": v["person"]["name"], "status": v["status_text"], "org": v["now"]["org"].as_i64().map(|o| say.path(book, o)), "months_of_service": v["tenure"], "last_day": v["exit"], "same_name": v["person"]["same"],
        "moves": items(&v["history"]).map(|r| move_line(r, private)).collect::<Vec<_>>() });
    for k in ["lead", "post", "rank", "job", "work"] {
        out[k] = v["now"][k].clone();
    }
    for k in ["number", "joined", "email", "phone", "probation", "contract"] {
        out[k] = v["person"][k].clone();
    }
    if private {
        out["memo"] = v["person"]["memo"].clone();
    }
    done(format!("{}: {}.", v["person"]["name"].as_str().unwrap_or_default(), v["status_text"].as_str().unwrap_or_default()), lean(out))
}

fn chart(app: &App, say: &Say, book: &Book, args: &Value) -> Rpc {
    let state = app.call("state", &json!({ "date": day_in(args, "date")? }))?;
    let top = if args["org"].is_null() { COMPANY } else { org_of(say, book, &args["org"])? };
    let inside = book.under(top);
    let names = |ids: &Value| items(ids).filter_map(|p| book.person(p.as_i64()?)).map(|p| p.name.clone()).collect::<Vec<_>>();
    let orgs: Vec<Value> = items(&state["orgs"])
        .filter(|o| o["on"] == true && o["id"].as_i64().is_some_and(|id| inside.contains(&id)))
        .map(|o| {
            let mut row = lean(json!({ "id": o["id"], "path": o["path"], "lead": o["lead"]["name"], "lead_on_leave": o["lead"]["leave"], "on_leave": o["leave"].as_i64().filter(|n| *n > 0), "came": names(&o["came"]), "gone": names(&o["gone"]), "lead_changed": o["lead_changed"], "ends": o["ends"] }));
            (row["direct"], row["total"]) = (o["direct"].clone(), o["total"].clone());
            row
        })
        .collect();
    let mut out = json!({ "date": state["date"], "today": state["today"], "headcount": state["total"], "headcount_today": state["total_today"], "orgs": orgs, "sample": state["sample"] });
    if top == COMPANY {
        out["without_org"] = json!(names(&state["no_org"]));
        out["next_changes"] = state["dates"].clone();
    }
    done(format!("{} orgs and {} people on {}.", orgs.len(), state["total"], state["date"].as_str().unwrap_or_default()), out)
}

fn org(app: &App, say: &Say, book: &Book, args: &Value) -> Rpc {
    let id = org_of(say, book, &args["org"])?;
    let date = day_in(args, "date")?;
    let state = app.call("state", &json!({ "date": date }))?;
    let view = app.call("org.view", &json!({ "id": id, "date": state["date"] }))?;
    let o = items(&state["orgs"]).find(|o| o["id"] == id).ok_or_else(|| tell("That org is gone."))?;
    let of: HashMap<i64, &Value> = items(&state["people"]).filter_map(|p| Some((p["id"].as_i64()?, p))).collect();
    let members: Vec<Value> = items(&o["members"]).filter_map(|m| of.get(&m.as_i64()?)).map(|p| lean(json!({ "id": p["id"], "name": p["name"], "status": p["status"], "lead": p["lead"], "post": p["post"], "rank": p["rank"], "job": p["job"] }))).collect();
    let coming: Vec<Value> = items(&view["coming"]).map(come).collect();
    done(format!("{}: {} people, {} with the orgs under it.", o["path"].as_str().unwrap_or_default(), o["direct"], o["total"]),
        json!({ "date": state["date"], "id": id, "path": o["path"], "about": o["about"], "starts": o["starts"], "ends": o["ends"], "used_on_this_day": o["on"], "lead": o["lead"], "direct": o["direct"], "total": o["total"], "on_leave": o["leave"], "members": members,
            "under": items(&state["orgs"]).filter(|x| x["parent"] == id).map(|x| json!({ "id": x["id"], "name": x["name"] })).collect::<Vec<_>>(), "jobs": view["jobs"], "ranks": view["ranks"], "months": view["months"], "coming_30_days": coming }))
}

fn come(x: &Value) -> Value {
    lean(json!({ "date": x["date"], "kind": x["kind"], "person": x["person"], "name": x["name"], "move": x["id"], "years": x["years"].as_i64().filter(|y| *y > 0), "changes": changes(x) }))
}

fn moves(app: &App, say: &Say, book: &Book, args: &Value) -> Rpc {
    let mut ask = json!({ "limit": ALL, "from": day_in(args, "from")?, "to": day_in(args, "to")? });
    for k in ["state", "kind", "label"] {
        ask[k] = args[k].clone();
    }
    if !args["org"].is_null() {
        ask["org"] = json!(org_of(say, book, &args["org"])?);
    }
    let who = if args["person"].is_null() { None } else { Some(person_of(say, book, &args["person"])?) };
    let found = app.call("moves", &ask)?;
    let all: Vec<(&Value, &Value)> = items(&found["batches"]).flat_map(|b| items(&b["rows"]).map(move |r| (b, r))).filter(|(_, r)| who.is_none_or(|w| r["person"] == w)).collect();
    let offset = args["offset"].as_u64().unwrap_or(0) as usize;
    let page: Vec<&(&Value, &Value)> = all.iter().skip(offset).take(MOST).collect();
    let mut batches: Vec<Value> = vec![];
    for (b, _) in &page {
        if batches.last().is_none_or(|x| x["id"] != b["id"]) {
            batches.push(lean(json!({ "id": b["id"], "title": b["title"], "note": b["note"], "has_notice": b["has_notice"], "notice_is_out_of_date": b["stale"], "sample": b["sample"] })));
        }
    }
    let rows: Vec<Value> = page
        .iter()
        .map(|(_, r)| {
            let mut row = move_line(r, false);
            (row["person"], row["name"]) = (r["person"].clone(), r["name"].clone());
            row
        })
        .collect();
    let next = (offset + rows.len() < all.len()).then_some(offset + rows.len());
    done(format!("{} moves.", all.len()), json!({ "found": all.len(), "batches": batches, "moves": rows, "next_offset": next }))
}

fn todo(app: &App) -> Rpc {
    let v = app.call("state", &json!({}))?;
    let todo: Vec<Value> = items(&v["todo"])
        .map(|t| {
            let what = match t["kind"].as_str() {
                Some("lead") if t["date"].is_null() => "has no lead",
                Some("lead") => "has no lead from this date",
                Some("org") => "is in no org",
                Some("probation") => "probation ends",
                _ => "contract ends",
            };
            lean(json!({ "what": what, "name": t["name"], "org": t["org"], "person": t["person"], "date": t["date"] }))
        })
        .collect();
    let coming: Vec<Value> = items(&v["coming"]).map(come).collect();
    done(format!("{} to check, {} in the next 30 days.", todo.len(), coming.len()), json!({ "today": v["today"], "todo": todo, "coming_30_days": coming, "moves_not_registered_yet": v["draft"]["left"], "sample": v["sample"] }))
}

fn notice(app: &App, args: &Value) -> Rpc {
    let batch = args["batch"].as_i64();
    if batch.is_none() && items(&args["ids"]).next().is_none() {
        return Err(tell("Give `batch` or `ids`, from hr_records_moves"));
    }
    let open = app.call("notice.open", &if batch.is_some() { json!({ "batch": batch }) } else { json!({ "ids": args["ids"] }) })?;
    let (rows, left): (Vec<&Value>, Vec<&Value>) = items(&open["rows"]).partition(|r| batch.is_none() || r["private"] == false);
    let left: Vec<Value> = left.into_iter().map(|r| json!({ "id": r["id"], "name": r["name"], "kind": r["kind"] })).collect();
    if rows.is_empty() {
        return Err(tell(format!("Nothing to announce. These may show personal matters, so ask the user and then give their `ids`: {}", json!(left))));
    }
    let ids: Vec<&Value> = rows.iter().map(|r| &r["id"]).collect();
    let words = app.call("notice.write", &json!({ "ids": ids, "tone": args["tone"].as_str().unwrap_or("polite") }))?;
    let say = app.say();
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let mut table = String::new();
    let mut last = Value::Null;
    for r in &rows {
        if r["date"] != last {
            table += &format!("\n{}\n", date_text(&say, &text(&r["date"])));
            last = r["date"].clone();
        }
        let lines = items(&r["lines"]).map(|l| match (l["f"] == "status", text(&l["from"]).is_empty()) {
            (true, true) => text(&l["to"]),
            (true, false) => arrow(&say, l, "-"),
            _ => format!("{} {}", field(&say, &l["f"]), arrow(&say, l, "-")),
        });
        table += &format!("{} ({}): {}\n", text(&r["name"]), say.w(&format!("kind.{}", text(&r["kind"]))), lines.collect::<Vec<_>>().join(", "));
    }
    let all = [text(&words["title"]), text(&words["open"]), table.trim().to_string(), text(&words["close"])];
    let private = rows.iter().any(|r| r["private"] == true);
    let said = if words["by"] == "model" { "The notice is written. It is not sent: show it to the user." } else { "The notice is ready with fixed words, as AI did not write any. It is not sent: show it to the user." };
    done(said, json!({ "title": words["title"], "text": all.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n"), "open": words["open"], "close": words["close"], "written_by": words["by"], "left_out": left, "may_show_personal_matters": private }))
}

/// The notice of a batch, the ids in its table and the rows that are left out of it.
fn notice_now(app: &App, args: &Value) -> Out<(Value, Vec<Value>, Vec<Value>)> {
    let open = app.call("notice.open", &json!({ "batch": args["batch"] }))?;
    let (on, off): (Vec<&Value>, Vec<&Value>) = items(&open["rows"]).partition(|r| r["on"] == true);
    let short = |r: &Value| json!({ "id": r["id"], "name": r["name"], "kind": r["kind"] });
    let out = (on.into_iter().map(|r| r["id"].clone()).collect(), off.into_iter().map(short).collect());
    Ok((open, out.0, out.1))
}

fn saved_notice(app: &App, args: &Value) -> Rpc {
    let (open, ids, left) = notice_now(app, args)?;
    if open["saved"] != true {
        return done(format!("No notice is kept with this batch. {NOTICE} writes one."), json!({ "batch": args["batch"], "saved": false }));
    }
    done("The notice that is kept.", json!({ "batch": args["batch"], "saved": true, "title": open["title"], "open": open["open"], "close": open["close"], "tone": open["tone"], "ids": ids, "left_out": left, "out_of_date": open["stale"] }))
}

// ---------- words on a card ----------

fn date_text(say: &Say, s: &str) -> String {
    day::read(s).map_or_else(|| s.to_string(), |d| day::long(&say.lang, d))
}

/// `디자인팀 → 마케팅팀`
fn arrow(say: &Say, d: &Value, none: &str) -> String {
    let side = |k: &str| Some(date_text(say, d[k].as_str().unwrap_or_default())).filter(|s| !s.is_empty()).unwrap_or_else(|| none.into());
    say.t("common.arrow", &[("from", side("from")), ("to", side("to"))])
}

fn field(say: &Say, f: &Value) -> String {
    say.w(&format!("field.{}", f.as_str().unwrap_or_default()))
}

/// `조직: 디자인팀 → 마케팅팀`, one line for each value.
fn diff_lines(say: &Say, row: &Value) -> Vec<String> {
    items(&row["diffs"]).map(|d| format!("{}: {}", field(say, &d["f"]), arrow(say, d, &say.w("card.empty")))).collect()
}

/// What will be different for whom.
fn effect_lines(say: &Say, dry: &Value) -> Vec<String> {
    let mut out: Vec<String> = items(&dry["effects"]).flat_map(|e| diff_lines(say, e).into_iter().map(move |l| format!("{} · {l}", e["name"].as_str().unwrap_or_default()))).collect();
    if let Some(n) = dry["later"].as_i64().filter(|n| *n > 0) {
        out.push(plural(say, "person.later", n));
    }
    out
}

/// `한다솜 · 변경 · 2027년 1월 4일` and what it changes.
fn move_text(say: &Say, r: &Value) -> String {
    let kind = say.w(&format!("kind.{}", r["kind"].as_str().unwrap_or_default()));
    let head = format!("{} · {kind} · {}", r["name"].as_str().unwrap_or_default(), date_text(say, r["date"].as_str().unwrap_or_default()));
    let more = diff_lines(say, r).into_iter().chain(r["title"].as_str().filter(|t| !t.is_empty()).map(String::from));
    [head].into_iter().chain(more).collect::<Vec<_>>().join("\n")
}

/// Why a rule stops it, in the language of the app.
fn why(app: &App, out: &Value) -> Fault {
    let say = app.say();
    let mut lines: Vec<String> = items(&out["problems"])
        .map(|p| {
            let vars = p["vars"].as_object().cloned().unwrap_or_default();
            let vars: Vec<(&str, String)> = vars.iter().map(|(k, v)| (k.as_str(), if k == "field" { field(&say, v) } else { date_text(&say, v.as_str().unwrap_or_default()) })).collect();
            let row = p["row"].as_u64().map(|n| format!("moves[{n}]: ")).unwrap_or_default();
            let fix = if p["fix"].is_object() { format!(" (To solve it, also register a change of employee {} on {} with `lead` false and `post` empty.)", p["fix"]["person"], p["fix"]["date"].as_str().unwrap_or_default()) } else { String::new() };
            format!("{row}{}{fix}", say.t(&format!("block.{}", p["code"].as_str().unwrap_or_default()), &vars))
        })
        .collect();
    let people: Vec<String> = items(&out["people"]).map(|p| format!("{} ({})", p["name"].as_str().unwrap_or_default(), p["id"])).collect();
    if !people.is_empty() {
        lines.push(format!("Move these employees first: {}", people.join(", ")));
    }
    if out["used"] == true {
        lines.push("The org had employees or has orgs under it, so it cannot be deleted. Set its last day with `ends` of `save_org` in hr_records_edit_orgs instead.".into());
    }
    tell(format!("Nothing was changed. {}", lines.join("\n")))
}

/// Calls what the screen calls. What a rule stops becomes an error.
fn ask(app: &App, method: &str, args: &Value) -> Rpc {
    let out = app.call(method, args)?;
    if out["ok"] == false { Err(why(app, &out)) } else { Ok(out) }
}

// ---------- what needs a card ----------

struct Plan {
    title: String,
    rows: Vec<(String, String)>,
    method: &'static str,
    args: Value,
    /// What the card tells, before it is put in words. When this differs, the card was about something else.
    facts: Value,
}

impl Plan {
    fn stamp(&self) -> String {
        let mut h = DefaultHasher::new();
        (self.method, self.args.to_string(), self.facts.to_string()).hash(&mut h);
        format!("{:x}", h.finish())
    }
}

/// The keys of `args` that are given, as a patch for the screen's methods. Orgs become ids and days are checked.
fn patch(say: &Say, book: &Book, args: &Value, keys: &[&str]) -> Out<Map<String, Value>> {
    let mut out = Map::new();
    for k in keys.iter().filter(|k| args.get(**k).is_some()) {
        let v = &args[*k];
        let v = match *k {
            "org" if v.is_null() => Value::Null,
            "org" | "parent" => json!(org_of(say, book, v)?),
            // Empty is not null: it would take the day away without a word.
            "date" | "until" | "joined" | "probation" | "contract" | "starts" | "ends" if v.as_str().is_some_and(|d| d.trim().is_empty()) => return Err(tell(format!("`{k}` must be a day as YYYY-MM-DD, or left out"))),
            "date" | "until" | "joined" | "probation" | "contract" | "starts" | "ends" => day_in(args, k)?,
            "work" if !v.as_str().is_some_and(|w| WORKS.contains(&w)) => return Err(tell(format!("`work` must be one of: {}", WORKS.join(", ")))),
            "leave" if !v.as_str().is_some_and(|l| LEAVES.contains(&l)) => return Err(tell(format!("`leave` must be one of: {}", LEAVES.join(", ")))),
            "lead" | "auto" if !v.is_boolean() => return Err(tell(format!("`{k}` must be true or false"))),
            _ => v.clone(),
        };
        out.insert(k.to_string(), v);
    }
    Ok(out)
}

/// Takes the values a move sets out of `from` and puts them under `set`.
fn under_set(from: &mut Map<String, Value>) -> Value {
    SET.iter().filter_map(|k| Some((k.to_string(), from.remove(*k)?))).collect::<Map<_, _>>().into()
}

/// Fields that go with a kind of move, besides `kind`, `date` and `labels`.
fn fields_of(kind: &str) -> Option<Vec<&'static str>> {
    Some(match kind {
        "hire" => ["name"].into_iter().chain(SET).chain(INFO).collect(),
        "change" => ["person"].into_iter().chain(SET).collect(),
        "leave" => vec!["person", "leave", "until"],
        "return" => vec!["person"],
        "exit" => vec!["person", "reason"],
        "note" => vec!["person", "title", "body"],
        _ => return None,
    })
}

/// A move of the call as a row of the check table.
fn row_in(say: &Say, book: &Book, m: &Value, hired: &[String]) -> Out<Value> {
    let kind = m["kind"].as_str().unwrap_or_default();
    let keys = fields_of(kind).ok_or_else(|| tell("`kind` must be hire, change, leave, return, exit or note"))?;
    let given = m.as_object().into_iter().flatten().filter(|(_, v)| !v.is_null()).map(|(k, _)| k.as_str());
    if let Some(k) = given.into_iter().find(|k| !keys.contains(k) && !["kind", "date", "labels"].contains(k)) {
        return Err(tell(format!("`{k}` does not go with `{kind}`")));
    }
    let mut row = patch(say, book, m, &keys)?;
    let set = under_set(&mut row);
    row.insert("kind".into(), json!(kind));
    row.insert("labels".into(), if m["labels"].is_array() { m["labels"].clone() } else { json!([]) });
    let date = day_in(m, "date")?;
    if date.is_null() {
        return Err(tell("`date` is missing"));
    }
    row.insert("date".into(), date);
    if ["hire", "change"].contains(&kind) {
        row.insert("set".into(), set);
    }
    if kind == "hire" {
        let name = s(m, "name");
        if name.is_empty() {
            return Err(tell("a `hire` needs `name`"));
        }
        let info: Map<String, Value> = INFO.iter().filter_map(|k| Some((k.to_string(), row.remove(*k).filter(|v| !v.is_null())?))).collect();
        row.insert("info".into(), Value::Object(info));
        row.insert("said".into(), json!(name));
        row.insert("name".into(), json!(name));
        return Ok(Value::Object(row));
    }
    let who = row.remove("person").ok_or_else(|| tell(format!("a `{kind}` needs `person`")))?;
    let new = who.as_str().map(str::trim).filter(|n| hired.contains(&squeeze(n)));
    match (person_of(say, book, &who), new) {
        (Ok(_), Some(n)) => return Err(tell(format!("\"{n}\" is hired in this call and is also the name of an employee. Use the id of the employee, or register the new one first."))),
        (Ok(id), None) => {
            row.insert("person".into(), json!(id));
            row.insert("name".into(), json!(book.person(id).map(|p| &p.name)));
        }
        (Err(_), Some(n)) => {
            row.insert("said".into(), json!(n));
            row.insert("name".into(), json!(n));
        }
        (Err(e), None) => return Err(e),
    }
    Ok(Value::Object(row))
}

fn plan_register(app: &App, say: &Say, book: &Book, args: &Value) -> Out<Plan> {
    let given = args["moves"].as_array().filter(|m| (1..=MOST).contains(&m.len())).ok_or_else(|| tell(format!("`moves` must hold 1 to {MOST} moves")))?;
    // Left out, the server would make one up that the card cannot show.
    if s(args, "title").is_empty() {
        return Err(tell("`title` is missing: say what these moves are together"));
    }
    let hired: Vec<String> = given.iter().filter(|m| m["kind"] == "hire").map(|m| squeeze(&s(m, "name"))).collect();
    let rows = given.iter().enumerate().map(|(n, m)| row_in(say, book, m, &hired).map_err(|e| tell(format!("moves[{n}]: {}", e.1)))).collect::<Out<Vec<Value>>>()?;
    let labels: Vec<&str> = items(&args["labels"]).filter_map(Value::as_str).collect();
    let mut call = json!({ "rows": rows, "title": s(args, "title"), "note": s(args, "note"), "labels": labels, "dry": true });
    let mut dry = ask(app, "register", &call)?;
    call["dry"] = json!(false);
    // The next free id: anything else that was registered moves it.
    dry["batch"] = Value::Null;

    let mut out: Vec<(String, String)> = [("card.title", s(args, "title")), ("field.note", s(args, "note")), ("field.labels", labels.join(", "))].into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (say.w(k), v)).collect();
    for (r, d) in rows.iter().zip(items(&dry["rows"])) {
        let mut lines = vec![date_text(say, r["date"].as_str().unwrap_or_default())];
        lines.extend(diff_lines(say, d));
        // Everything that is saved is on the card, also what is not a before and after.
        let mut add = |key: &str, v: &Value| {
            let v = v.as_str().map(|v| date_text(say, v)).unwrap_or_else(|| items(v).filter_map(Value::as_str).collect::<Vec<_>>().join(", "));
            if !v.is_empty() {
                lines.push(format!("{}: {v}", say.w(&format!("field.{key}"))));
            }
        };
        for (key, k) in [("until", "until"), ("reason", "reason"), ("note_title", "title"), ("note_body", "body"), ("labels", "labels")] {
            add(key, &r[k]);
        }
        INFO.iter().for_each(|k| add(k, &r["info"][*k]));
        out.push((format!("{} · {}", d["name"].as_str().unwrap_or_default(), say.w(&format!("kind.{}", r["kind"].as_str().unwrap_or_default()))), lines.join("\n")));
    }
    Ok(Plan { title: say.w("card.register"), rows: out, method: "register", args: call, facts: dry })
}

/// The row of a move as the history shows it.
fn move_now(app: &App, book: &Book, id: &str) -> Out<Value> {
    let gone = || tell(format!("No move \"{id}\", or it is canceled. Find ids with {MOVES}."));
    let person = match Ref::of(id) {
        Some(Ref::Hire(p)) => book.person(p).map(|p| p.id),
        Some(Ref::Move(m)) => book.get(m).filter(|m| !m.canceled).map(|m| m.person),
        _ => None,
    };
    let view = app.call("person.view", &json!({ "id": person.ok_or_else(gone)? }))?;
    items(&view["history"]).find(|r| r["id"] == id).cloned().ok_or_else(gone)
}

fn batch_now(app: &App, id: i64) -> Out<Value> {
    let all = app.call("moves", &json!({ "limit": ALL, "from": "1900-01-01" }))?;
    items(&all["batches"]).find(|b| b["id"] == id).cloned().ok_or_else(|| tell(format!("No batch {id} with moves that are not canceled. Find ids with {MOVES}.")))
}

fn given_or(args: &Value, was: &Value, k: &str) -> Value {
    args.get(k).unwrap_or(&was[k]).clone()
}

/// What an action with a card would do now. The card is in the language of `say`.
fn plan(app: &App, say: &Say, book: &Book, act: &Act, args: &Value) -> Out<Plan> {
    let title = say.w(&format!("card.{}", act.name));
    let none = || say.w("card.empty");
    let dried = |method: &str, call: &Value| {
        let mut call = call.clone();
        call["dry"] = json!(true);
        ask(app, method, &call)
    };
    let line = |key: &str, lines: Vec<String>| (say.w(key), lines.join("\n"));
    let forever = || (say.w("card.forever"), say.w("card.forever_text"));
    Ok(match act.name {
        "edit_move" => {
            let id = s(args, "move");
            let was = move_now(app, book, &id)?;
            let kind = was["kind"].as_str().unwrap_or_default();
            let fits: Vec<&str> = fields_of(kind).unwrap_or_default().into_iter().filter(|k| !["person", "name"].contains(k) && !INFO.contains(k)).chain(["date", "labels"]).chain((kind == "change").then_some("unset")).collect();
            if let Some(k) = act.may.iter().find(|k| !args[**k].is_null() && !fits.contains(k)) {
                return Err(tell(format!("`{k}` does not go with a `{kind}`")));
            }
            if let Some(k) = items(&args["unset"]).filter_map(Value::as_str).find(|k| args.get(*k).is_some()) {
                return Err(tell(format!("`{k}` is given and in `unset`: leave one of them out")));
            }
            let mut change = patch(say, book, args, &fits)?;
            if change.is_empty() {
                return Err(tell("Give what to correct"));
            }
            let mut rows = vec![(say.w("card.which"), move_text(say, &was))];
            let mut to_from: Vec<(&str, Value, Value)> = vec![];
            for k in ["date", "until", "reason", "title", "body", "labels"] {
                if let Some(v) = change.get(k) {
                    to_from.push((match (k, kind) { ("title", _) => "note_title", ("body", _) => "note_body", _ => k }, was[k].clone(), v.clone()));
                }
            }
            if let Some(v) = change.get("leave") {
                let word = |v: &Value| json!(say.w(&format!("leave.{}", v.as_str().unwrap_or_default())));
                to_from.push(("leave", word(&was["leave"]), word(v)));
            }
            let set = under_set(&mut change);
            let word = |k: &str, v: Option<&Value>| match (k, v) {
                (_, None) => json!(say.w("hand.keep")),
                ("org", Some(o)) => json!(o.as_i64().map_or_else(|| say.w("hand.no_org"), |o| say.path(book, o))),
                ("lead", Some(l)) => json!(say.w(if l == true { "common.yes" } else { "common.no" })),
                ("work", Some(w)) => json!(say.work(w.as_str().unwrap_or_default())),
                (_, Some(v)) => v.clone(),
            };
            for (k, v) in set.as_object().into_iter().flatten() {
                to_from.push((k, word(k, was["set"].get(k)), word(k, Some(v))));
            }
            for k in items(&args["unset"]).filter_map(Value::as_str).filter(|k| was["set"].get(k).is_some()) {
                to_from.push((k, word(k, was["set"].get(k)), word(k, None)));
            }
            let flat = |v: Value| if v.is_array() { json!(items(&v).filter_map(Value::as_str).collect::<Vec<_>>().join(", ")) } else { v };
            rows.extend(to_from.into_iter().map(|(f, a, b)| (field(say, &json!(f)), arrow(say, &json!({ "from": flat(a), "to": flat(b) }), &none()))));
            change.insert("set".into(), set);
            let call = json!({ "id": id, "patch": change });
            let dry = dried("move.edit", &call)?;
            let back = effect_lines(say, &dry);
            if !back.is_empty() {
                rows.push(line("card.back", back));
            }
            Plan { title, rows, method: "move.edit", args: call, facts: json!([was, dry]) }
        }
        "edit_batch" => {
            let b = batch_now(app, args["batch"].as_i64().unwrap_or_default())?;
            let new = |k: &str| args.get(k).filter(|v| v.is_string()).unwrap_or(&b[k]).clone();
            let call = json!({ "id": b["id"], "title": new("title"), "note": new("note") });
            dried("batch.edit", &call)?;
            let rows: Vec<(String, String)> = ["title", "note"].iter().filter(|k| b[**k] != call[**k]).map(|k| (field(say, &json!(k)), arrow(say, &json!({ "from": b[*k], "to": call[*k] }), &none()))).collect();
            if rows.is_empty() {
                return Err(tell("Nothing would change"));
            }
            let rows = [(say.w("card.which"), b["title"].as_str().unwrap_or_default().to_string())].into_iter().chain(rows).collect();
            Plan { title, rows, method: "batch.edit", args: call, facts: json!([b["title"], b["note"]]) }
        }
        "cancel" => {
            let ids: Vec<&str> = items(&args["ids"]).filter_map(Value::as_str).collect();
            let (which, call, head) = match args["batch"].as_i64() {
                Some(_) if !ids.is_empty() => return Err(tell("Give `ids` or `batch`, not both")),
                Some(b) => {
                    let batch = batch_now(app, b)?;
                    (items(&batch["rows"]).filter(|r| !r["id"].is_null()).cloned().collect::<Vec<_>>(), json!({ "batch": b }), Some(batch["title"].clone()))
                }
                None if ids.is_empty() || ids.len() > MOST => return Err(tell(format!("Give a `batch`, or 1 to {MOST} `ids`"))),
                None => (ids.iter().map(|id| move_now(app, book, id)).collect::<Out<Vec<_>>>()?, json!({ "ids": ids }), None),
            };
            let dry = dried("cancel", &call)?;
            let mut rows: Vec<(String, String)> = head.iter().filter_map(Value::as_str).map(|t| (say.w("card.title"), t.to_string())).collect();
            rows.push((say.w("card.which"), which.iter().map(|r| move_text(say, r)).collect::<Vec<_>>().join("\n\n")));
            let back = effect_lines(say, &dry);
            rows.push(line("card.back", if back.is_empty() { vec![say.w("moves.cancel_none")] } else { back }));
            let n = |k: &str| dry[k].as_i64().unwrap_or(0);
            let gone = [("people", "moves.cancel_people"), ("orgs", "moves.cancel_orgs")].into_iter().filter(|(k, _)| n(k) > 0);
            // Said of a batch on the screen. For single moves the count alone is right.
            rows.extend(gone.map(|(k, key)| (say.w(&format!("card.{k}")), if head.is_some() { plural(say, key, n(k)) } else { plural(say, "common.people", n(k)) })));
            if n("moves") > 0 {
                rows.push((say.w("card.gone"), plural(say, "common.count", n("moves"))));
            }
            if n("people") + n("orgs") > 0 {
                rows.push(forever());
            }
            Plan { title, rows, method: "cancel", args: call, facts: json!([which, dry]) }
        }
        "change_person" => {
            let id = person_of(say, book, &args["person"])?;
            let was = app.call("person.view", &json!({ "id": id }))?["person"].clone();
            let change = patch(say, book, args, act.may)?;
            let text = |v: &Value| v.as_str().unwrap_or_default().trim().to_string();
            let diffs: Vec<(String, String)> = change.iter().filter(|(k, v)| text(v) != text(&was[*k])).map(|(k, v)| (field(say, &json!(k)), arrow(say, &json!({ "from": was[k], "to": text(v) }), &none()))).collect();
            if diffs.is_empty() {
                return Err(tell("Nothing would change"));
            }
            let call = json!({ "id": id, "patch": change });
            let dry = dried("person.edit", &call)?;
            let mut rows = vec![(say.w("card.which"), who_text(say, book, id))];
            rows.extend(diffs);
            if let Some(n) = dry["later"].as_i64().filter(|n| *n > 0) {
                rows.push((say.w("card.back"), plural(say, "person.later", n)));
            }
            Plan { title, rows, method: "person.edit", args: call, facts: json!([was, dry]) }
        }
        "delete_person" => {
            let id = person_of(say, book, &args["person"])?;
            let was = app.call("person.view", &json!({ "id": id }))?;
            let call = json!({ "id": id });
            let dry = dried("person.delete", &call)?;
            let mut rows = vec![(say.w("card.which"), who_text(say, book, id))];
            let gone: Vec<String> = items(&was["history"]).filter(|r| !r["id"].is_null() && r["kind"] != "hire").map(|r| move_text(say, r)).collect();
            if !gone.is_empty() {
                rows.push((format!("{} ({})", say.w("card.gone"), gone.len()), gone.join("\n\n")));
            }
            rows.push(forever());
            Plan { title, rows, method: "person.delete", args: call, facts: json!([was, dry]) }
        }
        "delete_org" => {
            let id = org_of(say, book, &args["org"])?;
            let call = json!({ "id": id });
            let dry = dried("org.delete", &call)?;
            let o = book.org(id).map(|o| json!([o.name, o.about, o.parent])).unwrap_or_default();
            Plan { title, rows: vec![(say.w("card.which"), say.path(book, id)), forever()], method: "org.delete", args: call, facts: json!([say.path(book, id), o, dry]) }
        }
        "set_settings" => {
            let was = app.call("state", &json!({}))?["settings"].clone();
            let mut change = patch(say, book, args, act.may)?;
            if say.is_unnamed_company(book, &s(args, "company")) {
                change.remove("company");
            }
            let word = |v: &Value| if v.is_boolean() { say.w(if v == true { "common.yes" } else { "common.no" }) } else { v.as_str().unwrap_or_default().trim().to_string() };
            let rows: Vec<(String, String)> = change.iter().filter(|(k, v)| word(v) != word(&was[*k])).map(|(k, v)| (say.w(&format!("set.{k}")), arrow(say, &json!({ "from": word(&was[k]), "to": word(v) }), &none()))).collect();
            if rows.is_empty() {
                return Err(tell("Nothing would change"));
            }
            // These have no dry run, so what would be refused is told before the card.
            if s(args, "prefix").len() > 10 || !s(args, "prefix").chars().all(|c| c.is_ascii_alphanumeric()) || s(args, "company").chars().count() > 40 {
                return Err(tell("`prefix` may have up to 10 letters and digits, and `company` up to 40 characters"));
            }
            Plan { title, rows, method: "settings.set", args: Value::Object(change), facts: json!([was["company"], was["auto"], was["prefix"]]) }
        }
        "save_notice" => {
            let (was, on, _) = notice_now(app, args)?;
            let batch = batch_now(app, args["batch"].as_i64().unwrap_or_default())?;
            let all: Vec<&Value> = items(&was["rows"]).collect();
            let ids: Vec<Value> = args["ids"].as_array().cloned().unwrap_or_else(|| on.clone());
            if let Some(id) = ids.iter().find(|id| !all.iter().any(|r| r["id"] == **id)) {
                return Err(tell(format!("{id} is no move of this batch that a notice can show. Find ids with {MOVES}.")));
            }
            if ids.is_empty() {
                return Err(tell("Give `ids`: every move of this batch shows personal matters, so ask the user which ones may be in the notice"));
            }
            let mut call = json!({ "batch": args["batch"], "ids": ids, "tone": given_or(args, &was, "tone"), "by": Value::Null });
            let mut rows = vec![(say.w("card.which"), batch["title"].as_str().unwrap_or_default().to_string())];
            let saved = was["saved"] == true;
            for (k, label) in [("title", "card.title"), ("open", "card.notice_open"), ("close", "card.notice_close")] {
                let new = given_or(args, &was, k).as_str().unwrap_or_default().trim().to_string();
                if new.chars().count() > crate::notice::KEPT_MAX {
                    return Err(tell(format!("`{k}` may have up to {} characters", crate::notice::KEPT_MAX)));
                }
                let old = if saved { was[k].as_str().unwrap_or_default() } else { "" };
                if old != new {
                    rows.push((say.w(label), arrow(say, &json!({ "from": old, "to": new }), &none())));
                }
                call[k] = json!(new);
            }
            let names = |ids: &[Value]| all.iter().filter(|r| ids.contains(&r["id"])).map(|r| format!("{} · {}", r["name"].as_str().unwrap_or_default(), say.w(&format!("kind.{}", r["kind"].as_str().unwrap_or_default())))).collect::<Vec<_>>().join("\n");
            if !saved || !(ids.len() == on.len() && ids.iter().all(|i| on.contains(i))) {
                rows.push((say.w("card.notice_moves"), names(&ids)));
            }
            if saved && was["stale"] != true && rows.len() == 1 && call["tone"] == was["tone"] {
                return Err(tell("Nothing would change"));
            }
            if ["title", "open", "close"].iter().all(|k| call[*k] == was[*k]) {
                call["by"] = was["by"].clone();
            }
            Plan { title, rows, method: "notice.save", args: call, facts: was }
        }
        _ => {
            if app.call("state", &json!({}))?["sample"] != true {
                return Err(tell("There is nothing made up to remove."));
            }
            let dry = dried("sample.clear", &json!({}))?;
            let n = |k: &str| dry[k].as_i64().unwrap_or(0);
            let lines = [("people", "sample.clear_body"), ("moved", "sample.clear_moved"), ("orgs", "sample.clear_orgs")];
            let mut rows = vec![line("card.which", lines.into_iter().filter(|(k, _)| n(k) > 0).map(|(k, key)| plural(say, key, n(k))).collect())];
            rows.retain(|(_, v)| !v.is_empty());
            rows.push(forever());
            Plan { title, rows, method: "sample.clear", args: json!({}), facts: dry }
        }
    })
}

/// `한다솜 (제품본부 > 디자인팀, 2025001)`
fn who_text(say: &Say, book: &Book, id: i64) -> String {
    let Some(p) = book.person(id) else { return String::new() };
    let org = book.attrs(p, day::today()).org.map(|o| say.path(book, o)).unwrap_or_default();
    let more = [org, p.number.clone().unwrap_or_default()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
    if more.is_empty() { p.name.clone() } else { format!("{} ({more})", p.name) }
}

// ---------- changes without a card ----------

fn free(app: &App, say: &Say, book: &Book, act: &Act, args: &Value) -> Rpc {
    match act.name {
        "save_org" => {
            let mut change = patch(say, book, args, &["name", "parent", "about", "starts", "ends"])?;
            let company = say.is_unnamed_company(book, &s(args, "name"));
            let Some(org) = args.get("org").filter(|o| !o.is_null()) else {
                if s(args, "name").is_empty() {
                    return Err(tell("Give `name` to make an org, or `org` to correct one"));
                }
                if company {
                    return Err(tell(format!("The company is there already: it is org {COMPANY}")));
                }
                let out = ask(app, "org.add", &Value::Object(change))?;
                return done("The org is made.", json!({ "id": out["id"] }));
            };
            let id = org_of(say, book, org)?;
            if company && id == COMPANY {
                change.remove("name");
            }
            let shift = args["shift"].as_i64().filter(|n| [-1, 1].contains(n));
            if change.is_empty() && shift.is_none() {
                return Err(tell("Give what to correct"));
            }
            if !change.is_empty() {
                ask(app, "org.edit", &json!({ "id": id, "patch": change }))?;
            }
            if let Some(by) = shift {
                ask(app, "org.shift", &json!({ "id": id, "by": by }))?;
            }
            done("The org is corrected.", json!({ "id": id }))
        }
        "fill_person" => {
            let id = person_of(say, book, &args["person"])?;
            let was = &app.call("person.view", &json!({ "id": id }))?["person"];
            let mut change = patch(say, book, args, act.may)?;
            change.retain(|_, v| !v.is_null() && v != "");
            let text = |v: &Value| v.as_str().unwrap_or_default().trim().to_string();
            let taken: Vec<&str> = change.iter().filter(|(k, v)| !text(&was[*k]).is_empty() && text(&was[*k]) != text(v)).map(|(k, _)| k.as_str()).collect();
            if !taken.is_empty() {
                return Err(tell(format!("Nothing was changed: `{}` has a value already. Use `change_person` to change it.", taken.join("`, `"))));
            }
            if change.is_empty() {
                return Err(tell("Give what to fill in"));
            }
            ask(app, "person.edit", &json!({ "id": id, "patch": change }))?;
            done("Filled in.", json!({ "id": id, "filled": change.keys().collect::<Vec<_>>() }))
        }
        _ => {
            let out = ask(app, "sample.load", &json!({}))?;
            done("A made-up company is there. The memo is something to try.", json!({ "memo": out["memo"] }))
        }
    }
}

// ---------- calls ----------

/// None for what needs no card.
fn plan_of(app: &App, say: &Say, book: &Book, name: &str, args: &Value, outside: bool) -> Out<(Option<Plan>, Option<&'static Act>)> {
    if name == REGISTER {
        if outside {
            return Err(tell("This works only in a conversation inside the app, where the user can approve it"));
        }
        contract::may_register(args)?;
        return Ok((Some(plan_register(app, say, book, args)?), None));
    }
    let act = EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?.act(args, outside)?;
    Ok((if act.asks { Some(plan(app, say, book, act, args)?) } else { None }, Some(act)))
}

fn own_staff(app: &App, args: &Value) -> Rpc {
    if let Some(k) = args.as_object().and_then(|a| a.keys().next()) {
        return Err(tell(format!("{STAFF} takes nothing, not `{k}`")));
    }
    let found = share::staff(app)?;
    done(format!("{} employees.", items(&found["people"]).count()), found)
}

fn read(app: &App, say: &Say, book: &Book, name: &str, args: &Value) -> Rpc {
    match name {
        PEOPLE => people(app, say, book, args),
        PERSON => person(app, say, book, args),
        CHART => chart(app, say, book, args),
        ORG => org(app, say, book, args),
        MOVES => moves(app, say, book, args),
        TODO => todo(app),
        SETTINGS => {
            let v = app.call("state", &json!({}))?["settings"].clone();
            done("Settings.", json!({ "company": v["company"], "numbers_given_by_itself": v["auto"], "letters_before_the_number": v["prefix"], "example": v["example"] }))
        }
        NOTICE => notice(app, args),
        SAVED_NOTICE => saved_notice(app, args),
        _ => Err(tell(format!("unknown tool: {name}"))),
    }
}

fn run(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let args = &contract::meant_for(name, args);
    if name == STAFF {
        return own_staff(app, args);
    }
    let (book, say) = (app.book(&app.db()?)?, app.say());
    if contract::reads(name) {
        contract::may_read(name, args)?;
        return read(app, &say, &book, name, args);
    }
    let (plan, act) = plan_of(app, &say, &book, name, args, outside)?;
    let Some(plan) = plan else {
        return act.map_or_else(|| Err(tell(format!("unknown tool: {name}"))), |act| free(app, &say, &book, act, args));
    };
    if given != Some(&json!(plan.stamp())) {
        return Err(tell(if given.is_some() {
            "What this would change is no longer what the user approved, so nothing was done. Call it again to show a new card."
        } else {
            "This needs the user's approval on a card in the app. Nothing was done."
        }));
    }
    let out = ask(app, plan.method, &plan.args)?;
    if name == REGISTER {
        return done(format!("Registered: {} in effect today, {} planned.", out["today"], out["planned"]), json!({ "batch": out["batch"], "in_effect": out["today"], "planned": out["planned"], "first_planned": out["first"], "without_a_number": out["unnumbered"] }));
    }
    done("Done.", json!({ "action": args["action"], "effects": items(&out["effects"]).map(|e| json!({ "name": e["name"], "changes": changes(e) })).collect::<Vec<_>>() }))
}

/// The screen's own faults are keys of texts for people: the assistant gets them as words.
fn plain(app: &App, f: Fault) -> Fault {
    if !f.1.starts_with("error.") {
        return f;
    }
    let (key, n) = f.1.split_once(':').unwrap_or((&f.1, ""));
    Fault(f.0, app.env().texts.t("en", key, &[("n", n.into())]))
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, args, stamp, outside).map_err(|f| plain(app, f))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = || -> Rpc {
        let (book, say) = (app.book(&app.db()?)?, Say { lang: lang.into(), ..app.say() });
        let args = &contract::meant_for(name, args);
        let plan = plan_of(app, &say, &book, name, args, false)?.0.ok_or_else(|| tell("This needs no approval."))?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp() }))
    };
    make().map_err(|f| plain(app, f))
}
