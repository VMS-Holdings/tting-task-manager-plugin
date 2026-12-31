//! What an assistant can change, each by the function the screen calls for the same.
use crate::doc::{find, rows, text};
use crate::reads::{affreightment, charter, need, open_liftings, short, template};
use crate::refuse::{english, settled};
use crate::save::{self, By};
use crate::store::{self, Rec};
use crate::{copy, files, list, options, period, plan, tasks, turns, view};
use plugin_kit::rpc::{Out, Rpc, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::{Asked, Plan, done, tell};
use plugin_kit::unique;

/// Lines of a card before the rest is only counted.
const LINES: usize = 8;

fn word(args: &Value, key: &str, about: &str) -> Out<String> {
    let v = s(args, key).trim().to_string();
    if v.is_empty() { Err(tell(format!("Send `{key}`: {about}."))) } else { Ok(v) }
}

/// Runs a change, and says it in words when it is refused.
fn does(work: impl FnOnce(&Connection) -> Rpc + 'static) -> Out<Plan> {
    Ok(Plan::quiet(move |c| work(c).map_err(english)))
}

/// A change of one charter: the answer is what the charter is after it.
fn on_charter(said: &'static str, work: impl FnOnce(&Connection) -> Rpc + 'static) -> Out<Plan> {
    does(move |c| done(said, short(&settled(work(c)?)?)))
}

/// The arguments that were sent, under the names of the fields they belong to.
fn picked(args: &Value, names: &[(&str, &str)]) -> Map<String, Value> {
    names.iter().filter_map(|(arg, field)| args.get(*arg).map(|v| (field.to_string(), v.clone()))).collect()
}

/// A new row, or changes of a row that is there.
fn row_set(c: &Connection, id: i64, list: &str, row: Option<&str>, cells: Map<String, Value>) -> Out<Value> {
    let Some(row) = row else { return Ok(json!([{ "at": format!("{list}/+"), "value": cells }])) };
    let r = charter(c, id)?;
    if find(&r.doc, list, row).is_none() {
        return Err(tell("There is no such row in this charter. Read the charter again and take its id from there."));
    }
    if cells.is_empty() {
        return Err(tell("Send at least one field to change."));
    }
    Ok(cells.into_iter().map(|(k, v)| json!({ "at": format!("{list}/{row}/{k}"), "value": v })).collect())
}

fn save_set(c: &Connection, id: i64, set: Value, by: &By) -> Rpc {
    save::save(c, &json!({ "id": id, "set": set }), by)
}

// ---------- charters ----------
const ELSEWHERE: &[(&str, &str)] = &[
    ("notices", "charter_parties_edit_notice"), ("follow", "charter_parties_edit_notice"), ("extensions", "charter_parties_edit_extension"), ("purchases", "charter_parties_edit_purchase"),
    ("noms", "charter_parties_edit_nomination"),
];

/// The changes as `save` takes them. `whole`: for new terms, where the rows of the other tools may come along, not used or sent yet.
fn changes(args: &Value, whole: bool) -> Out<Vec<Value>> {
    let mut out = vec![];
    for x in args["changes"].as_array().into_iter().flatten() {
        let at = x["at"].as_str().unwrap_or_default().trim();
        let head = at.split('/').next().unwrap_or_default();
        if at.is_empty() || at == "*" || at.ends_with("/ext") || (at.contains('/') && at.split('/').next_back() == Some("kept")) {
            return Err(tell(format!("`{at}` cannot be set. Each change is {{at, value}} with the name of a field, such as `delivery/est` or `hire/h1/rate`.")));
        }
        let mut value = x["value"].clone();
        if let Some((_, tool)) = ELSEWHERE.iter().find(|e| e.0 == head) {
            if !whole {
                return Err(tell(format!("Nothing was saved. `{head}` is changed with {tool}.")));
            }
            if FRESH.contains(&at.split('/').next_back().unwrap_or_default()) {
                return Err(tell(format!("Nothing was saved. `{at}` is set with {tool} once the charter is there.")));
            }
            value.as_array_mut().into_iter().flatten().for_each(fresh);
            fresh(&mut value);
        }
        let mut one = json!({ "at": at, "value": value });
        if let Some(old) = x.get("was") {
            one["old"] = old.clone();
        }
        out.push(one);
    }
    Ok(out)
}

/// What happens to a row later, which only the tool of its own writes.
const FRESH: &[&str] = &["state", "told", "sent", "kept"];

fn fresh(row: &mut Value) {
    if let Some(row) = row.as_object_mut() {
        for key in FRESH {
            row.remove(*key);
        }
    }
}

fn add_charter(c: &Connection, args: &Value, by: &By) -> Rpc {
    let (kind, side) = save::kind_side(args).map_err(|_| tell("Send `kind` (tc, voyage or coa) and `side` (in: the user pays, out: the user is paid)."))?;
    let mut set = vec![];
    if let Some(id) = args["template"].as_i64() {
        set.push(json!({ "at": "*", "value": copy::new(c, &kind, &side, Some(id))?["doc"] }));
    }
    set.extend(changes(args, true)?);
    save::save(c, &json!({ "id": null, "kind": kind, "side": side, "no": args["no"], "fix": args["agreed"] == true, "set": set }), by)
}

fn copy_charter(c: &Connection, id: i64, args: &Value, by: &By) -> Rpc {
    charter(c, id)?;
    let v = copy::copy(c, id, args["other_side"] == true)?;
    let mut set = vec![json!({ "at": "*", "value": v["doc"] })];
    set.extend(changes(args, true)?);
    save::save(c, &json!({ "id": null, "kind": v["kind"], "side": v["side"], "no": args["no"], "fix": args["agreed"] == true, "set": set }), by)
}

fn many(c: &Connection, args: &Value, by: &By) -> Rpc {
    let mut set = Map::new();
    for key in ["status", "coordinator", "area"] {
        if let Some(v) = args.get(key).filter(|v| v.is_string() && (key != "status" || **v != "")) {
            set.insert(key.into(), v.clone());
        }
    }
    if set.is_empty() || save::ids(args).is_empty() {
        return Err(tell("Send `ids`, and `status`, `coordinator` or `area` to set."));
    }
    let v = save::bulk(c, &json!({ "ids": args["ids"], "set": set }), by)?;
    let left: Vec<Value> = v["skipped"].as_array().into_iter().flatten().map(|x| json!({ "id": x["id"], "no": x["no"], "why": english(plugin_kit::rpc::user(text(x, "key"))).1 })).collect();
    done(format!("{} charters changed, {} left as they were.", v["n"], left.len()), json!({ "changed": v["n"], "skipped": left }))
}

fn make(c: &Connection, id: i64, args: &Value, by: &By) -> Rpc {
    let r = charter(c, id)?;
    let what = if r.kind == "coa" { "liftings" } else { "copies" };
    let v = need(args, "v")?;
    // The version stops a table from being used twice, so the key only has to be new.
    let ask = json!({ "id": id, "v": v, "once": unique(), "what": what, "rows": args["rows"], "template": args["template"] });
    let v = settled(plan::make(c, &ask, by)?)?;
    done(format!("{} {what} are made.", v["n"]), json!({ "ids": v["ids"] }))
}

// ---------- cards ----------
fn line(a: &Asked, key: &str, value: impl Into<String>) -> (String, String) {
    (a.t(key, &[]), value.into())
}

fn who(r: &Rec) -> String {
    [view::title(&r.kind, &r.doc), text(&r.doc, "party").to_string()].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" · ")
}

/// Number, ship or cargo, counterparty and status. A line that would say nothing is left out.
fn about(a: &Asked, r: &Rec) -> Vec<(String, String)> {
    let all = [line(a, "card.no", &r.no), line(a, "card.who", view::title(&r.kind, &r.doc)), line(a, "card.party", text(&r.doc, "party")), line(a, "card.now", a.t(&format!("status.{}", r.status), &[]))];
    all.into_iter().filter(|x| !x.1.is_empty()).collect()
}

fn call_off(a: &Asked, by: By, status: &'static str) -> Out<Plan> {
    let id = need(a.args, "id")?;
    let r = charter(a.db, id)?;
    if r.dead() {
        return Err(english(plugin_kit::rpc::user("error.cancelled")));
    }
    if status == "withdrawn" && r.kind != "voyage" {
        return Err(tell("Only a voyage can be withdrawn. Use `cancel`."));
    }
    let too = r.kind == "coa" && a.args["liftings"] == true;
    let lifts = if too { store::liftings(a.db, id)? } else { vec![] };
    let open = open_liftings(&lifts);
    let mut lines = about(a, &r);
    lines.push(line(a, "f.status", a.t(&format!("status.{status}"), &[])));
    if !open.is_empty() {
        lines.push(line(a, &format!("status.{status}"), a.t("card.liftings", &[("n", open.len().to_string())])));
    }
    lines.push(line(a, if status == "withdrawn" { "card.withdraw" } else { "card.cancel" }, a.t("card.forever", &[])));
    let touches = (id, r.v, open.iter().map(|l| (l.id, l.v)).collect::<Vec<_>>());
    let title = a.t(if status == "withdrawn" { "card.withdraw" } else { "card.cancel" }, &[]);
    Ok(Plan::card(title, lines, &touches, move |c| done("Called off.", short(&save::cancel(c, id, status, too, &by).map_err(english)?))))
}

fn delete(a: &Asked) -> Out<Plan> {
    let ids = save::ids(a.args);
    let mut all = vec![];
    for id in &ids {
        all.push(charter(a.db, *id)?);
    }
    let Some(first) = all.first() else { return Err(tell("Send `ids`, the ids of the charters to delete.")) };
    let too = a.args["liftings"] == true;
    let mut lines = if all.len() == 1 { about(a, first) } else { all.iter().take(LINES).map(|r| (r.no.clone(), who(r))).collect() };
    if all.len() > LINES {
        lines.push((String::new(), a.t("card.more", &[("n", (all.len() - LINES).to_string())])));
    }
    let with = save::about(a.db, &ids)?;
    let count = |key: &str| with[key].as_i64().unwrap_or(0);
    let parts: Vec<String> = ["turns", "notices", "files", "liftings"].iter().filter(|k| count(k) > 0 && (**k != "liftings" || too)).map(|k| a.t(&format!("card.{k}"), &[("n", count(k).to_string())])).collect();
    if !parts.is_empty() {
        lines.push(line(a, "card.with", parts.join(", ")));
    }
    if count("liftings") > 0 && !too {
        lines.push(line(a, "sub.liftings", a.t("card.keep", &[])));
    }
    lines.push(line(a, "card.delete", a.t("card.forever", &[])));
    let touches = (all.iter().map(|r| (r.id, r.v)).collect::<Vec<_>>(), with.to_string(), too);
    Ok(Plan::card(a.t("card.delete", &[]), lines, &touches, move |c| {
        let n = save::delete(c, &ids, too).map_err(english)?;
        done(format!("{n} charters are deleted."), json!({ "deleted": n }))
    }))
}

fn exercise(a: &Asked, by: By) -> Out<Plan> {
    let id = need(a.args, "id")?;
    let row = word(a.args, "extension", "the id of the option, from charter_parties_extensions")?;
    let r = charter(a.db, id)?;
    if r.dead() {
        return Err(english(plugin_kit::rpc::user("error.cancelled")));
    }
    let look = options::look(&r, &row).map_err(english)?;
    let x = find(&r.doc, "extensions", &row).cloned().unwrap_or_default();
    if look["can"] != true {
        return Err(english(plugin_kit::rpc::user(look["why"].as_str().unwrap_or("error.failed"))));
    }
    let span = |a: &Value, b: &Value| format!("{} ~ {}", a.as_str().unwrap_or("…"), b.as_str().unwrap_or("…"));
    let mut lines = about(a, &r);
    lines.push(line(a, "option.ext", options::said(|k| a.t(k, &[]), text(&r.doc, "currency"), &x)));
    if look["adds"].is_object() {
        lines.push(line(a, "card.adds", format!("{} GMT", span(&look["adds"]["from"], &look["adds"]["to"]))));
    }
    for cut in look["cuts"].as_array().into_iter().flatten().take(LINES) {
        lines.push(line(a, "card.cuts", format!("{} → {} GMT", span(&cut["from"], &cut["to"]), text(cut, "new_to"))));
    }
    lines.push(line(a, "card.ends", format!("{} → {} GMT", look["last_was"].as_str().unwrap_or("…"), look["last"].as_str().unwrap_or("…"))));
    let args = json!({ "ext": row, "state": "used", "told": a.args["told"] });
    let touches = (id, r.v, args.to_string(), look.to_string());
    Ok(Plan::card(a.t("card.exercise", &[]), lines, &touches, move |c| done("The option is exercised: its row of hire is added and the latest redelivery moved.", short(&settled(options::set(c, id, &args, &by).map_err(english)?)?))))
}

// ---------- by tool ----------
fn edit(a: &Asked, by: By) -> Out<Plan> {
    let args = a.args.clone();
    let id = if matches!(a.action, "add" | "bulk" | "delete") { 0 } else { need(&args, "id")? };
    match a.action {
        "add" => on_charter("The charter is added.", move |c| add_charter(c, &args, &by)),
        "change" => {
            let set = changes(&args, false)?;
            if set.is_empty() && s(&args, "no").is_empty() && s(&args, "side").is_empty() {
                return Err(tell("Send `changes`, a list of {at, value}."));
            }
            charter(a.db, id)?;
            on_charter("Saved.", move |c| save::save(c, &json!({ "id": id, "set": set, "no": args["no"], "side": args["side"], "fix": args["agreed"] == true }), &by))
        }
        "status" => {
            charter(a.db, id)?;
            let status = word(&args, "status", "one of `steps` of the charter")?;
            if matches!(status.as_str(), "cancelled" | "withdrawn") {
                return Err(tell("Use `cancel` or `withdraw`, which the user approves."));
            }
            on_charter("The status is set.", move |c| save::set_status(c, id, &status, args["liftings"] == true, &Value::Null, &by))
        }
        "copy" => on_charter("The copy is added, with a number of its own.", move |c| copy_charter(c, id, &args, &by)),
        "make" => does(move |c| make(c, id, &args, &by)),
        "bulk" => does(move |c| many(c, &args, &by)),
        "laycan_ok" => on_charter("Done.", move |c| save::laycan_ok(c, id, args["on"] != false)),
        "cancel" => call_off(a, by, "cancelled"),
        "withdraw" => call_off(a, by, "withdrawn"),
        _ => delete(a),
    }
}

/// The installment after a change, and the sums.
fn installment(v: &Value, n: i64) -> Value {
    let h = &v["calc"]["hires"];
    let row = h["rows"].as_array().into_iter().flatten().find(|t| t["n"] == n).map(crate::reads::brief);
    json!({ "id": v["id"], "no": v["no"], "installment": row, "total": h["total"] })
}

fn hire(a: &Asked, by: By) -> Out<Plan> {
    let args = a.args.clone();
    let id = need(&args, "id")?;
    charter(a.db, id)?;
    let n = match a.action {
        "done" | "paid" | "reopen" | "cut_add" | "cut_move" | "forget" => need(&args, "n")?,
        _ => 0,
    };
    let cut = if matches!(a.action, "cut_edit" | "cut_move" | "cut_remove") { need(&args, "cut")? } else { 0 };
    let act = a.action.to_string();
    if matches!(a.action, "done" | "paid") {
        word(&args, "seen", "the `total` of the installment from charter_parties_hires, so that nothing else is marked")?;
    }
    does(move |c| {
        let mut set = Value::Object(picked(&args, &[("kind", "kind"), ("amount", "amount"), ("why", "why")]));
        let v = match act.as_str() {
            "done" | "paid" => turns::mark(c, id, n, &act, &args["seen"], &Value::Null, &by)?,
            "reopen" => turns::mark(c, id, n, "", &Value::Null, &Value::Null, &by)?,
            "cut_add" => {
                set["n"] = json!(n);
                turns::cut(c, id, &set, &by)?
            }
            "cut_edit" => {
                set["cut"] = json!(cut);
                turns::cut(c, id, &set, &by)?
            }
            "cut_move" => turns::cut(c, id, &json!({ "cut": cut, "n": n }), &by)?,
            "cut_remove" => turns::uncut(c, id, cut, &by)?,
            "carry" => turns::carry(c, id, &by)?,
            _ => turns::forget(c, id, n, &Value::Null, &by)?,
        };
        let v = settled(v)?;
        let said = if act == "carry" { "The difference is a deduction of the first open installment now." } else { "Saved." };
        // A deduction knows its installment; the answer shows the one it is in.
        let n = if n > 0 { n } else { v["calc"]["hires"]["rows"].as_array().into_iter().flatten().find(|t| t["cuts"].as_array().is_some_and(|x| x.iter().any(|x| x["id"] == cut || (cut == 0 && x["carried"] == true)))).and_then(|t| t["n"].as_i64()).unwrap_or(0) };
        done(said, installment(&v, n))
    })
}

/// The rows of a list with their ids, after one of them changed.
fn with_rows(said: &'static str, v: &Value, list: &str) -> Rpc {
    let mut out = short(v);
    out["rows"] = crate::reads::brief(&v["doc"][list]);
    done(said, out)
}

fn notice(a: &Asked, by: By) -> Out<Plan> {
    let args = a.args.clone();
    let id = need(&args, "id")?;
    if charter(a.db, id)?.kind != "tc" {
        return Err(tell("Only a time charter (kind tc) has notices."));
    }
    let row = if matches!(a.action, "edit" | "sent" | "delete") { word(&args, "notice", "the id of the notice, from charter_parties_notices")? } else { String::new() };
    let port = if matches!(a.action, "make" | "add" | "follow") { word(&args, "at", "delivery or redelivery")? } else { String::new() };
    if !port.is_empty() && !["delivery", "redelivery"].contains(&port.as_str()) {
        return Err(tell("`at` must be delivery or redelivery."));
    }
    let act = a.action.to_string();
    let cells = picked(&args, &[("at", "at"), ("days", "days"), ("date", "date"), ("name", "name"), ("send", "send")]);
    does(move |c| {
        let v = match act.as_str() {
            "make" => save::make_notices(c, id, &port, &s(&args, "text"), args["send"].as_bool(), &by)?,
            "add" => {
                let mut cells = cells;
                let side = charter(c, id)?.side;
                cells.entry("send").or_insert_with(|| json!(save::sends(&side, &port)));
                save_set(c, id, row_set(c, id, "notices", None, cells)?, &by)?
            }
            "edit" => save_set(c, id, row_set(c, id, "notices", Some(&row), cells)?, &by)?,
            "sent" => save::notice_sent(c, id, &row, args["on"] != false, &by)?,
            "follow" => save_set(c, id, json!([{ "at": format!("follow/{port}"), "value": args["follow"] }]), &by)?,
            _ => save_set(c, id, row_gone(c, id, "notices", &row)?, &by)?,
        };
        let v = settled(v)?;
        let mut out = done("Saved.", json!({ "id": id, "no": v["no"], "follow": v["doc"]["follow"], "rows": [] }))?;
        let r = charter(c, id)?;
        let span = period::span(&r.doc);
        out["result"]["rows"] = rows(&r.doc, "notices").iter().map(|n| crate::reads::brief(&json!({ "notice": n["id"], "at": n["at"], "days": n["days"], "name": n["name"], "date": period::notice(&r.doc, &span, n).0, "send": n["send"], "sent": n["sent"] }))).collect();
        Ok(out)
    })
}

fn row_gone(c: &Connection, id: i64, list: &str, row: &str) -> Out<Value> {
    if find(&charter(c, id)?.doc, list, row).is_none() {
        return Err(plugin_kit::rpc::user("error.row_gone"));
    }
    Ok(json!([{ "at": format!("{list}/{row}"), "value": null }]))
}

/// Options to extend and to buy: `list` holds the rows, `key` names one in the arguments.
fn option(a: &Asked, by: By, list: &'static str, key: &'static str) -> Out<Plan> {
    if a.action == "exercise" {
        return exercise(a, by);
    }
    let args = a.args.clone();
    let id = need(&args, "id")?;
    if charter(a.db, id)?.kind != "tc" {
        return Err(tell("Only a time charter (kind tc) has options."));
    }
    let row = if a.action == "add" { String::new() } else { word(&args, key, "the id of the option in this charter")? };
    let act = a.action.to_string();
    let cells = picked(&args, &[
        ("n", "n"), ("unit", "unit"), ("rate", "rate"), ("rate_unit", "rate_unit"), ("start", "start"), ("end", "end"), ("what", "what"), ("price", "price"), ("price_date", "price_date"),
        ("currency", "currency"), ("deadline", "deadline"), ("remind", "remind"), ("note", "note"),
    ]);
    does(move |c| {
        let used = || -> Out<bool> { Ok(find(&charter(c, id)?.doc, list, &row).is_some_and(|x| x["state"] == "used")) };
        let state = |to: &str| options::set(c, id, &json!({ (if list == "extensions" { "ext" } else { "buy" }): row, "state": to, "told": args["told"] }), &by);
        let v = match act.as_str() {
            "add" => save_set(c, id, row_set(c, id, list, None, cells)?, &by)?,
            "edit" => save_set(c, id, row_set(c, id, list, Some(&row), cells)?, &by)?,
            "delete" if list == "extensions" && used()? => return Err(tell("This option is exercised, and a row of hire came from it. Use `take_back` first.")),
            "delete" => save_set(c, id, row_gone(c, id, list, &row)?, &by)?,
            "exercised" => state("used")?,
            "decline" => {
                if list == "extensions" && used()? {
                    return Err(tell("This option is exercised. Use `take_back` first."));
                }
                state("declined")?
            }
            _ => state("open")?,
        };
        with_rows("Saved.", &settled(v)?, list)
    })
}

fn task(a: &Asked) -> Out<Plan> {
    let args = a.args.clone();
    if a.action == "add" {
        word(&args, "name", "what there is to do")?;
    } else {
        need(&args, "task")?;
    }
    let act = a.action.to_string();
    does(move |c| {
        let id = args["task"].as_i64().unwrap_or(0);
        let v = match act.as_str() {
            "add" | "edit" => {
                let mut ask = picked(&args, &[
                    ("name", "name"), ("contract", "contract"), ("base", "base"), ("days", "days"), ("start_days", "start_days"), ("date", "date"), ("start", "start"), ("state", "state"),
                    ("important", "important"), ("coordinator", "coordinator"), ("note", "note"),
                ]);
                if act == "edit" {
                    ask.insert("task".into(), json!(id));
                }
                tasks::save(c, &Value::Object(ask))?
            }
            "state" => tasks::set_state(c, id, &word(&args, "state", "todo, doing or done")?)?,
            _ => {
                let v = tasks::delete(c, id)?;
                return done("The task is deleted.", json!({ "deleted": v["undo"]["args"]["task"] }));
            }
        };
        let v = settled(v)?;
        done("Saved.", crate::reads::brief(&v["task"]))
    })
}

fn nomination(a: &Asked, by: By) -> Out<Plan> {
    let args = a.args.clone();
    let id = affreightment(a.db, &args)?.id;
    let row = if a.action == "add" { word(&args, "name", "the name of the task")? } else { word(&args, "nomination", "the id of the row, from charter_parties_nominations")? };
    let act = a.action.to_string();
    let cells = picked(&args, &[("name", "name"), ("due", "due"), ("start", "start"), ("important", "important"), ("note", "note")]);
    does(move |c| {
        let set = match act.as_str() {
            "add" => row_set(c, id, "noms", None, cells)?,
            "edit" => row_set(c, id, "noms", Some(&row), cells)?,
            _ => row_gone(c, id, "noms", &row)?,
        };
        let v = settled(save::save(c, &json!({ "id": id, "set": set, "noms_too": args["existing"] == true }), &by)?)?;
        with_rows(if args["existing"] == true { "Saved, also in the open tasks of the liftings there are." } else { "Saved for liftings made from now on." }, &v, "noms")
    })
}

fn templates(a: &Asked, by: By) -> Out<Plan> {
    let args = a.args.clone();
    match a.action {
        "save" => {
            let id = need(&args, "id")?;
            charter(a.db, id)?;
            word(&args, "name", "the name of the template")?;
            does(move |c| {
                let v = copy::save_template(c, &json!({ "id": id, "name": args["name"] }), &by)?;
                done("The terms are kept as a template, without dates.", json!({ "template": v["id"], "name": v["name"] }))
            })
        }
        "rename" => {
            let id = need(&args, "template")?;
            does(move |c| {
                let v = copy::save_template(c, &json!({ "template": id, "name": args["name"] }), &by)?;
                done("Renamed.", json!({ "template": v["id"], "name": v["name"] }))
            })
        }
        "edit" => {
            let id = template(a.db, need(&args, "template")?)?.id;
            let set = changes(&args, true)?;
            if set.is_empty() {
                return Err(tell("Send `changes`, a list of {at, value}."));
            }
            does(move |c| {
                let v = settled(save_set(c, id, json!(set), &by)?)?;
                done("Saved. Charters made from it before stay as they are.", json!({ "template": id, "name": v["template"], "terms": crate::reads::brief(&v["doc"]) }))
            })
        }
        _ => {
            let r = template(a.db, need(&args, "template")?)?;
            let kind = format!("{} · {}", a.t(&format!("kind.{}", r.kind), &[]), a.t(&format!("side.{}_{}", r.kind, r.side), &[]));
            let lines = vec![line(a, "card.name", r.template.clone().unwrap_or_default()), line(a, "col.kind", kind), line(a, "card.template", a.t("card.forever", &[]))];
            let id = r.id;
            Ok(Plan::card(a.t("card.template", &[]), lines, &(id, r.v), move |c| {
                copy::delete_template(c, id).map_err(english)?;
                done("The template is deleted. Charters made from it stay.", json!({ "deleted": id }))
            }))
        }
    }
}

fn attached(a: &Asked) -> Out<Plan> {
    let args = a.args.clone();
    let after = |v: Value| done("Saved.", json!({ "id": v["id"], "no": v["no"], "files": v["files"] }));
    match a.action {
        "add_link" => {
            let id = need(&args, "id")?;
            charter(a.db, id)?;
            does(move |c| after(files::link(c, id, &s(&args, "url"), &s(&args, "name"))?))
        }
        "rename" => {
            let file = need(&args, "file")?;
            does(move |c| after(files::rename(c, file, &s(&args, "name"))?))
        }
        _ => {
            let file = need(&args, "file")?;
            let (id, name) = files::about(a.db, file).map_err(english)?;
            let r = store::need(a.db, id).map_err(english)?;
            let mut lines = vec![line(a, "card.name", &name)];
            lines.extend(about(a, &r).into_iter().take(2));
            lines.push(line(a, "card.file", a.t("card.forever", &[])));
            Ok(Plan::card(a.t("card.file", &[]), lines, &(file, name), move |c| after(files::delete(c, file).map_err(english)?)))
        }
    }
}

fn table(a: &Asked) -> Out<Plan> {
    let args = a.args.clone();
    let mut ask = Value::Object(picked(&args, &[("name", "name"), ("filter", "filter"), ("group", "group"), ("cols", "cols")]));
    if args["sort"].is_string() {
        ask["sort"] = if args["sort"] == "" { json!([]) } else { json!([args["sort"], args["descending"] == true]) };
    }
    let act = a.action.to_string();
    if act == "save" {
        word(&args, "name", "the name of the view")?;
    } else {
        ask["view"] = json!(need(&args, "view")?);
    }
    does(move |c| {
        let v = if act == "delete" { list::delete_view(c, args["view"].as_i64().unwrap_or(0))? } else { list::save_view(c, &ask)? };
        let own: Vec<&Value> = v["rows"].as_array().into_iter().flatten().filter(|v| v["own"] == true).collect();
        done(if act == "delete" { "The view is deleted. The charters stay." } else { "Saved." }, json!({ "view": v["id"], "rows": own }))
    })
}

pub fn plan(a: &Asked) -> Out<Plan> {
    let by = By::new(a.app, "ai");
    match a.tool {
        "charter_parties_edit" => edit(a, by),
        "charter_parties_edit_hire" => hire(a, by),
        "charter_parties_edit_notice" => notice(a, by),
        "charter_parties_edit_extension" => option(a, by, "extensions", "extension"),
        "charter_parties_edit_purchase" => option(a, by, "purchases", "purchase"),
        "charter_parties_edit_task" => task(a),
        "charter_parties_edit_nomination" => nomination(a, by),
        "charter_parties_edit_template" => templates(a, by),
        "charter_parties_edit_file" => attached(a),
        "charter_parties_edit_view" => table(a),
        _ => Err(tell(format!("unknown tool: {}", a.tool))),
    }
    .map_err(english)
}
