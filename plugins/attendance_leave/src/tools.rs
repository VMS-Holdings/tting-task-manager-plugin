//! What an assistant can do here: the same data and actions as the screen, with the same checks. What cannot be taken back shows a
//! card first. The card and the work are one plan, made again when it runs: when what it would touch is no longer what the card
//! showed, nothing happens.
use crate::accrual::{self, Balance};
use crate::app::App;
use crate::book::{Basis, Book, Kind, Leave, Rules, Staff, Stage};
use crate::contract::{self, ACCRUAL, Act, BALANCE, EDITS, FROM_HR, MONTH, MONTH_WORK, RECORDS, REQUESTS, SETUP, TIDY, tell};
use crate::export::kind_name;
use crate::form::{self, Bad, given, number};
use crate::judge::{self, Month, cell};
use crate::record::{self, Rec, Records};
use crate::rpc::{Fault, Out, Rpc, s};
use crate::text::Texts;
use crate::leave::LABEL;
use crate::{day, hr, issue, leave, review, sample, setup, share, staff, state, words};
use chrono::{NaiveDate, NaiveDateTime};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

/// Days of one look at the records.
const PERIOD: i64 = 92;
/// Requests of one look.
const SHOWN: usize = 300;
/// Things named on a card.
const NAMED: usize = 5;
/// Names in an error.
const NAMES: usize = 20;

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

// ---------- arguments ----------

fn a_day(args: &Value, k: &str) -> Out<Option<NaiveDate>> {
    given(args, k).map(|v| form::date(v).ok_or_else(|| tell(format!("`{k}` must be a real day as YYYY-MM-DD")))).transpose()
}

fn names<'a>(of: impl Iterator<Item = &'a Staff>) -> String {
    let mut all: Vec<String> = of.map(|s| format!("{} (id {})", s.name, s.id)).collect();
    let more = all.len().saturating_sub(NAMES);
    all.truncate(NAMES);
    if more > 0 {
        all.push(format!("and {more} more"));
    }
    if all.is_empty() { "nobody yet".into() } else { all.join(", ") }
}

/// Refuses a text that would be cut.
fn short(args: &Value, k: &str, most: usize) -> Out<()> {
    if args[k].as_str().is_some_and(|x| x.trim().chars().count() > most) { Err(tell(format!("`{k}` may have at most {most} characters. Nothing was changed."))) } else { Ok(()) }
}

/// Refuses an argument that nothing would read here.
fn only(args: &Value, k: &str, so: bool, when: &str) -> Out<()> {
    if so || given(args, k).is_none() { Ok(()) } else { Err(tell(format!("`{k}` is only for {when}. Nothing was changed."))) }
}

/// By id, by the whole name, or by a part of it that only one person has.
fn person<'a>(b: &'a Book, v: &Value) -> Out<&'a Staff> {
    let name = v.as_str().unwrap_or_default().trim();
    let by_id = v.as_i64().and_then(|id| b.person(id));
    if let Some(s) = by_id.or_else(|| words::person(&b.staff, name)).or_else(|| b.person(name.parse().ok()?)) {
        return Ok(s);
    }
    let part = words::key(words::bare(name));
    let like: Vec<&Staff> = b.staff.iter().filter(|s| !part.is_empty() && words::key(&s.name).contains(&part)).collect();
    match like[..] {
        [one] => Ok(one),
        [] => Err(tell(format!("There is no `staff` {v}. There are: {}", names(b.staff.iter())))),
        _ => Err(tell(format!("`staff` {v} can be more than one person: {}. Ask the user who is meant, or give the id.", names(like.into_iter())))),
    }
}

fn someone<'a>(b: &'a Book, args: &Value) -> Out<Option<&'a Staff>> {
    given(args, "staff").map(|v| person(b, v)).transpose()
}

/// A text key of the screen, in English.
fn reason(key: &str, vars: &Value) -> String {
    let n = &vars["n"];
    match key {
        "bad.name_empty" => "a name is needed".into(),
        "bad.name_long" => "at most 40 characters".into(),
        "bad.name_taken" => "another person has this name. Add something to tell them apart".into(),
        "bad.day" => "must be a real day as YYYY-MM-DD".into(),
        "bad.future" => "this day has not come yet".into(),
        "bad.last_before_joined" => "is before the first day at the company".into(),
        "bad.weekdays" => "needs at least one number from 1 (Monday) to 7 (Sunday)".into(),
        "bad.time" => "must be HH:MM".into(),
        "bad.no_times" => "needs `came` or `went`".into(),
        "bad.stay_long" => "leaving is more than 24 hours after coming".into(),
        "bad.went_early" => "is not later than `came`: set `next` to true if it was on the next day".into(),
        "bad.rest" => "must be minutes, 0 or more".into(),
        "bad.rest_long" => "the rest is as long as the stay or longer".into(),
        "bad.note_long" => "at most 200 characters".into(),
        "bad.staff_empty" | "bad.person" => "must be a person of the staff".into(),
        "bad.label_empty" => "an `other` leave needs a `label`, such as sick leave".into(),
        "bad.range" => "the last day is before the first".into(),
        "bad.range_long" => "at most 366 days at once".into(),
        "bad.no_workday" => "there is no workday of this person in these days".into(),
        "bad.overlap" => format!("it meets a leave from {} to {}", s(vars, "from"), s(vars, "to")),
        "bad.short" => format!("{n} days of annual leave are missing for it"),
        "bad.not_pending" => "it is not waiting any more".into(),
        "bad.days" => "must be from 0.01 to 365 with at most two decimals".into(),
        "bad.grace" => "must be from 0 to 120 minutes".into(),
        "bad.week_limit" => "must be from 0 to 168 hours".into(),
        "error.gone" => "it is not there (any more)".into(),
        "error.has_staff" => "there is staff already, so the sample was not added".into(),
        "error.storage" => "it could not be saved on this computer".into(),
        "error.take" => "a row was taken over already, is gone, or has no such field or option. Look with attendance_leave_from_hr again".into(),
        "error.busy" => "a text is being read now. Try again when it is done".into(),
        "error.failed" => "it did not work. Check the arguments, or try again later".into(),
        other => other.into(),
    }
}

fn reasons(bad: &Bad) -> String {
    bad.iter().map(|(k, v)| format!("`{k}`: {}", reason(v["key"].as_str().unwrap_or_default(), &v["vars"]))).collect::<Vec<_>>().join("; ")
}

/// What a function of the screen returned, unless it named a wrong field.
fn right(out: Value) -> Rpc {
    match out["bad"].as_object() {
        Some(bad) => Err(tell(format!("{}. Nothing was changed.", reasons(bad)))),
        None => Ok(out),
    }
}

fn in_english(e: Fault) -> Fault {
    if e.1.starts_with("error.") || e.1.starts_with("bad.") {
        let said = reason(&e.1, &Value::Null);
        return tell(said[..1].to_uppercase() + &said[1..] + ".");
    }
    e
}

// ---------- looking ----------

fn month(app: &App, args: &Value, now: NaiveDateTime) -> Rpc {
    if given(args, "month").is_some_and(|m| m.as_str().and_then(day::read_month).is_none()) {
        return Err(tell("`month` must be YYYY-MM"));
    }
    let c = app.db()?;
    let first = state::month(&c, args["month"].as_str(), now)?;
    let b = Book::load(&c)?;
    let only = someone(&b, args)?.map(|s| s.id);
    let r = judge::records(&c, &b, first)?;
    let m = Month::of(&b, &r, first, now);
    let mut issues = issue::list(&b, &r, &m, now);
    issues.retain(|i| only.is_none_or(|id| i["staff"] == id || i["staff"].is_null()));
    for i in issues.iter_mut().filter(|i| i["kind"] == "week") {
        i["worked"] = json!(day::write_length(i["worked"].as_i64().unwrap_or(0)));
    }
    let rows: Vec<Value> = m.lines.iter().filter(|l| only.is_none_or(|id| l.staff.id == id)).map(|l| {
        let mut v = l.sum.json();
        v["staff"] = json!(l.staff.id);
        v["name"] = json!(l.staff.name);
        v["worked"] = json!(day::write_length(l.sum.worked));
        v["overtime"] = json!(day::write_length(l.sum.extra));
        v.as_object_mut().map(|o| o.remove("extra"));
        v
    }).collect();
    let said = format!("{} in {}, {} to look into.", count(rows.len(), "person").replace("persons", "people"), day::write_month(first), count(issues.len(), "issue"));
    done(said, json!({
        "month": day::write_month(first), "today": day::write(now.date()), "judged_until": r.judged(first, now.date()).map(|x| day::write(x.1)), "sums": rows, "issues": issues, "sample": sample::there(&c)?,
    }))
}

fn month_work(app: &App, args: &Value, now: NaiveDateTime) -> Rpc {
    let month = args["month"].as_str().and_then(day::read_month).ok_or_else(|| tell("`month` must be YYYY-MM"))?;
    let found = share::month_work(app, month, now)?;
    let n = found["people"].as_array().map_or(0, Vec::len);
    done(format!("{} in {}, without the sample.", count(n, "person").replace("persons", "people"), s(&found, "month")), found)
}

fn records(app: &App, args: &Value, now: NaiveDateTime) -> Rpc {
    let c = app.db()?;
    let b = Book::load(&c)?;
    let who = someone(&b, args)?.ok_or_else(|| tell("`staff` is needed: a name or an id"))?;
    let (from, to) = a_day(args, "from")?.zip(a_day(args, "to")?).ok_or_else(|| tell("`from` and `to` are needed, as YYYY-MM-DD"))?;
    if to < from || day::days(from, to) >= PERIOD {
        return Err(tell(format!("`to` must be the same day as `from` or later, and the period at most {PERIOD} days")));
    }
    let r = Records::load(&c, from, to)?;
    let days: Vec<Value> = day::each(from, to).map(|d| {
        let x = cell(&b, &r, who, d, now);
        let mut v = x.json();
        v["weekday"] = json!(day::weekday_name(d));
        v["worked"] = json!(x.worked.map(day::write_length));
        v["overtime"] = json!((x.extra > 0).then(|| day::write_length(x.extra)));
        v["holiday"] = json!(b.holidays.get(&d).map(|h| &h.0));
        if let Some(o) = v.as_object_mut() {
            o.retain(|k, x| !["has", "extra"].contains(&k.as_str()) && !x.is_null() && x != "" && x != false && *x != 0 && x.as_array().is_none_or(|a| !a.is_empty()));
        }
        v
    }).collect();
    done(format!("{} from {} to {}.", who.name, day::write(from), day::write(to)), json!({ "staff": who.id, "name": who.name, "days": days }))
}

fn balance(app: &App, args: &Value, now: NaiveDateTime) -> Rpc {
    let b = Book::load(&app.db()?)?;
    let as_of = a_day(args, "as_of")?.unwrap_or(now.date());
    let only = someone(&b, args)?;
    let rows: Vec<Value> = b.staff.iter().filter(|s| only.is_none_or(|o| o.id == s.id)).map(|s| Balance::of(&b, s, as_of).json(b.rules.basis)).collect();
    let said = match (&rows[..], only) {
        ([one], Some(s)) => format!("{} has {} days left on {}, {} free to ask for.", s.name, one["left"], day::write(as_of), one["free"]),
        _ => format!("Annual leave of {} on {}.", count(rows.len(), "person").replace("persons", "people"), day::write(as_of)),
    };
    done(said, json!({ "as_of": day::write(as_of), "basis": b.rules.basis.name(), "balances": rows }))
}

fn accrue(app: &App, args: &Value, now: NaiveDateTime) -> Rpc {
    let joined = a_day(args, "joined")?.ok_or_else(|| tell("`joined` is needed, as YYYY-MM-DD"))?;
    let as_of = a_day(args, "as_of")?.unwrap_or(now.date());
    let kept = Book::load(&app.db()?)?.rules;
    let basis = match given(args, "basis") {
        Some(v) => v.as_str().and_then(Basis::read).filter(|b| *b != Basis::None).ok_or_else(|| tell("`basis` must be joined or fiscal"))?,
        None if kept.basis == Basis::None => Basis::Joined,
        None => kept.basis,
    };
    only(args, "round", basis == Basis::Fiscal, "`basis` fiscal")?;
    let rules = Rules { basis, half: args["round"].as_str().map_or(kept.half, |r| r == "half"), ..kept };
    let days = number(accrual::granted(joined, None, &rules, as_of));
    done(format!("{days} days on {}.", day::write(as_of)), json!({ "joined": day::write(joined), "as_of": day::write(as_of), "basis": basis.name(), "granted": days }))
}

fn requests(app: &App, args: &Value) -> Rpc {
    let b = Book::load(&app.db()?)?;
    let only = someone(&b, args)?.map(|s| s.id);
    let stage = given(args, "state").map(|v| v.as_str().and_then(Stage::read).ok_or_else(|| tell("`state` must be pending, approved, rejected or cancelled"))).transpose()?;
    let (from, to) = (a_day(args, "from")?, a_day(args, "to")?);
    if from.zip(to).is_some_and(|(from, to)| to < from) {
        return Err(tell("`to` must be the same day as `from` or later"));
    }
    let wanted = |l: &&Leave| only.is_none_or(|id| l.staff == id) && stage.is_none_or(|s| l.stage == s) && from.is_none_or(|d| l.last >= d) && to.is_none_or(|d| l.first <= d);
    let found: Vec<&Leave> = state::leaves(&b).into_iter().filter(wanted).collect();
    let shown: Vec<Value> = found.iter().take(SHOWN).map(|l| b.leave_json(l)).collect();
    let more = found.len() - shown.len();
    let cut = if more > 0 { format!(" Only the first {SHOWN} are listed.") } else { String::new() };
    done(format!("{}.{cut}", count(found.len(), "request")), json!({ "requests": shown, "total": found.len(), "more": more }))
}

fn setup_of(app: &App, now: NaiveDateTime) -> Rpc {
    let c = app.db()?;
    let b = Book::load(&c)?;
    let staff = b.staff.iter().map(|s| staff::json(&c, &b, s, now)).collect::<Out<Vec<Value>>>()?;
    done(format!("{} on the staff.", count(staff.len(), "person").replace("persons", "people")), json!({ "staff": staff, "holidays": state::holidays(&b), "settings": b.rules.json(), "sample": sample::there(&c)? }))
}

fn from_hr(app: &App, now: NaiveDateTime) -> Rpc {
    let v = hr::read(app, now)?;
    let rows = v["rows"].as_array().cloned().unwrap_or_default();
    let mut out = json!({ "people": rows, "same": v["same"], "read_on": v["read_on"] });
    let mut said = if rows.len() == 1 { "1 person differs from HR records.".to_string() } else { format!("{} people differ from HR records.", rows.len()) };
    if v["old"] == true {
        let why = "HR records and this plugin are of versions that do not fit together, so it could not be read now. The user can update both plugins.";
        out["note"] = json!(why);
        said = format!("{said} {why}");
    }
    done(said, out)
}

fn tidy(app: &App, args: &Value, now: NaiveDateTime) -> Rpc {
    if given(args, "month").is_some_and(|m| m.as_str().and_then(day::read_month).is_none()) {
        return Err(tell("`month` must be YYYY-MM"));
    }
    let month = day::write_month(state::month(&app.db()?, args["month"].as_str(), now)?);
    let v = review::wait(app, &json!({ "month": month })).map_err(|_| tell(format!("{month} could not be summed up: there is no staff in it, or the AI did not answer. attendance_leave_month still has the sums and the issues.")))?;
    let mut said = json!({ "month": month, "summary": v["summary"], "todos": v["todos"], "messages": v["messages"] });
    if v["hidden"] == true {
        said["note"] = json!("The summary was left out: it had numbers that are not in the data.");
    }
    done(format!("{month} is summed up. The messages are not sent."), said)
}

// ---------- changing ----------

/// The rows of a list the schema has looked at.
fn rows<'a>(args: &'a Value, k: &str) -> &'a [Value] {
    args[k].as_array().map_or(&[], Vec::as_slice)
}

/// Writes only where nothing is. A day with another value is told and left.
fn put_records(c: &Connection, args: &Value, now: NaiveDateTime) -> Rpc {
    let b = Book::load(c)?;
    let (mut put, mut same, mut conflicts) = (vec![], 0, vec![]);
    for (n, v) in rows(args, "records").iter().enumerate() {
        let wrong = |why: String| tell(format!("`records[{n}]`: {why}. Nothing was written."));
        next_of(v).map_err(&wrong)?;
        let who = person(&b, &v["staff"]).map_err(|e| wrong(e.1))?;
        let (on, g) = read_record(v, now).map_err(|bad| wrong(reasons(&bad)))?;
        let was = record::get(c, who.id, on)?;
        let (state, after) = record::over(was.as_ref(), who.id, on, &g).map_err(|bad| wrong(reasons(&bad)))?;
        match state {
            "same" => same += 1,
            "change" => conflicts.push(json!({ "name": who.name, "kept": was.map(|w| w.json()), "asked": after.json() })),
            _ => {
                record::put(c, &after)?;
                put.push(json!({ "name": who.name, "record": after.json() }));
            }
        }
    }
    let left = if conflicts.is_empty() { String::new() } else { format!(" {} already with other values: left as they are. Ask the user, then use replace_records.", count(conflicts.len(), "day")) };
    done(format!("{} written.{left}", count(put.len(), "record")), json!({ "written": put, "already_there": same, "conflicts": conflicts }))
}

/// `next` says which day `went` is on, and nothing without it.
fn next_of(v: &Value) -> Result<(), String> {
    if v["next"] == true && given(v, "went").is_none() { Err("`next` is only for `went`".into()) } else { Ok(()) }
}

fn read_record(v: &Value, now: NaiveDateTime) -> Result<(NaiveDate, record::Given), Bad> {
    let (g, mut wrong) = record::read_fields(v);
    if g.note.chars().count() > record::NOTE {
        wrong.extend(form::bad("note", "bad.note_long"));
    }
    match record::read_day(&v["day"], now) {
        Ok(on) if wrong.is_empty() => Ok((on, g)),
        Ok(_) => Err(wrong),
        Err(bad) => {
            wrong.extend(bad);
            Err(wrong)
        }
    }
}

/// A leave with the names of the tools in place of ids.
fn leave_args(b: &Book, args: &Value) -> Out<Value> {
    let mut v = args.clone();
    if let Some(s) = someone(b, args)? {
        v["staff"] = json!(s.id);
    }
    if given(args, "kind").is_some_and(|k| k.as_str().and_then(Kind::read).is_none()) {
        return Err(tell("`kind` must be annual, am, pm or other"));
    }
    Ok(v)
}

fn save_leave(c: &Connection, args: &Value, now: NaiveDateTime) -> Rpc {
    let b = Book::load(c)?;
    let mut v = leave_args(&b, args)?;
    let whole = |v: &Value| v["kind"].as_str().and_then(Kind::read).is_none_or(Kind::whole);
    short(args, "label", LABEL)?;
    if let Some(id) = args["id"].as_i64() {
        let l = b.leaves.iter().find(|l| l.id == id).ok_or_else(|| tell(format!("There is no request {id}. Find it with attendance_leave_requests.")))?;
        let old = b.leave_json(l);
        for k in ["staff", "kind", "label", "from", "to", "reason"] {
            // An empty reason takes the reason away. An empty anything else is one that was not given.
            if given(&v, k).is_none() && (k != "reason" || v.get(k).is_none()) {
                v[k] = old[k].clone();
            }
        }
        if !whole(&v) && l.first < l.last && given(args, "from").is_none() {
            return Err(tell(format!("`from` is needed: the leave is from {} to {}, and half a day is on one of these days. Ask the user which. Nothing was changed.", day::write(l.first), day::write(l.last))));
        }
        // Only the first day moves: the leave keeps its length.
        if let Some(from) = a_day(args, "from")?.filter(|_| given(args, "to").is_none()) {
            v["to"] = json!(day::write(day::plus(from, day::days(l.first, l.last))));
        }
    }
    only(args, "to", whole(&v) || a_day(args, "to")? == a_day(&v, "from")?, "leave of whole days")?;
    only(args, "label", v["kind"] == "other", "`kind` other")?;
    let out = right(leave::save(c, &v, now, Stage::Pending)?)?;
    let after = Book::load(c)?;
    let l = after.leaves.iter().find(|l| Some(l.id) == out["id"].as_i64()).map(|l| after.leave_json(l));
    done(format!("The request waits for approval. Days free to ask for: {} before, {} after, on {}.", out["before"], out["after"], s(&out, "as_of")), json!({ "request": l, "before": out["before"], "after": out["after"], "as_of": out["as_of"] }))
}

/// Runs a change that tells whose days left it moves.
fn weighed(c: &Connection, v: &Value, work: impl Fn(&Connection, &Value) -> Rpc) -> Out<(Value, Value)> {
    let mut dry = v.clone();
    dry["dry"] = json!(true);
    let changes = right(work(c, &dry)?)?["changes"].clone();
    Ok((right(work(c, v)?)?, changes))
}

fn change(app: &App, act: &Act, c: &Connection, args: &Value, now: NaiveDateTime) -> Rpc {
    let e = app.env();
    let b = Book::load(c)?;
    match act.name {
        "put_records" => put_records(c, args, now),
        "request_leave" | "change_leave" => save_leave(c, args, now),
        "adjust" => {
            let who = person(&b, &args["staff"])?;
            if !["add", "used"].contains(&args["sign"].as_str().unwrap_or_default()) {
                return Err(tell("`sign` must be add or used"));
            }
            only(args, "until", args["sign"] == "add", "`sign` add")?;
            let mut v = args.clone();
            v["staff"] = json!(who.id);
            if given(args, "day").is_none() {
                v["day"] = json!(day::write(now.date()));
            }
            let id = right(setup::save_adjustment(c, &v)?)?["id"].clone();
            let after = Book::load(c)?;
            let x = after.person(who.id).map(|s| Balance::of(&after, s, now.date()).left()).unwrap_or(0);
            done(format!("Corrected. {} has {} days left today.", who.name, number(x)), json!({ "id": id, "left": number(x) }))
        }
        "save_staff" => {
            let mut v = args.clone();
            let old = someone(&b, args)?;
            if let Some(s) = old {
                v["id"] = json!(s.id);
                if given(args, "used").is_some() {
                    return Err(tell("`used` is only for a new person. Use `adjust` of attendance_leave_edit_adjustments with `sign` used."));
                }
                if args["last_day"].as_str().is_some_and(|x| x.trim().is_empty()) {
                    return Err(tell("`last_day` must be a real day as YYYY-MM-DD, or null to take back the one that is set. Nothing was changed."));
                }
            }
            let note = e.texts.t(&e.lang, "sample.used_note", &[]);
            let (out, changes) = weighed(c, &v, |c, v| staff::save(c, v, now, &note))?;
            let back = old.and_then(|s| s.last).filter(|_| args.get("last_day").is_some_and(Value::is_null)).map(|d| format!(" The last day {} was taken back.", day::write(d)));
            done(format!("{}{}", if old.is_some() { "Person changed." } else { "Person added." }, back.unwrap_or_default()), json!({ "id": out["id"], "days_left_changed": changes }))
        }
        "take_hr" => {
            for (n, p) in rows(args, "people").iter().enumerate() {
                let new = p["staff"] == "new";
                only(p, "name", new, "someone `new`").and_then(|_| only(p, "fields", !new || p["fields"] == json!([]), "someone on the staff already")).map_err(|e| tell(format!("`people[{n}]`: {}", e.1)))?;
            }
            let picked: Vec<Value> = rows(args, "people").iter().map(|p| json!({ "id": p["id"], "as": p["staff"], "fields": p["fields"], "name": given(p, "name") })).collect();
            let (out, changes) = weighed(c, &json!({ "rows": picked }), |c, v| hr::take(c, v, now))?;
            done(format!("{} added, {} changed.", out["added"], out["changed"]), json!({ "matched": out["matched"], "days_left_changed": changes }))
        }
        "put_holidays" => {
            for (n, h) in rows(args, "holidays").iter().enumerate() {
                a_day(h, "day").and_then(|_| short(h, "name", setup::HOLIDAY)).map_err(|e| tell(format!("`holidays[{n}]`: {}", e.1)))?;
            }
            let (_, changes) = weighed(c, &json!({ "rows": args["holidays"] }), |c, v| setup::save_holidays(c, v, now, &e.lang))?;
            let after = Book::load(c)?.holidays;
            let renamed: Vec<Value> = b.holidays.iter().filter(|(d, was)| after.get(d).is_some_and(|x| x.0 != was.0)).map(|(d, was)| json!({ "day": day::write(*d), "before": was.0, "after": after[d].0 })).collect();
            let added: Vec<Value> = after.iter().filter(|(d, _)| !b.holidays.contains_key(d)).map(|(d, x)| json!({ "day": day::write(*d), "name": x.0 })).collect();
            let days = |n: usize| count(n, "day off").replace("day offs", "days off");
            done(format!("{} added, {} renamed.", days(added.len()), renamed.len()), json!({ "added": added, "renamed": renamed, "days_left_changed": changes }))
        }
        "remove_holiday" => {
            let on = a_day(args, "day")?;
            let day = on.map(day::write);
            let (_, changes) = weighed(c, &json!({ "day": day }), |c, v| setup::delete_holiday(c, v, now))?;
            done("It is a normal day again.", json!({ "removed": { "day": day, "name": on.and_then(|d| b.holidays.get(&d)).map(|h| &h.0) }, "days_left_changed": changes }))
        }
        "seen" => {
            let on = args["on"].as_bool().ok_or_else(|| tell("`on` must be true or false"))?;
            let id = s(args, "issue");
            if issue::seen_staff(&id).is_none() {
                return Err(tell("`issue` must be the id of an issue of the kind absent, leave_work, week or holiday, from attendance_leave_month"));
            }
            setup::seen(c, &id, on)?;
            done(if on { "Hidden from the issues." } else { "Shown again." }, json!({ "issue": id, "on": on }))
        }
        _ => {
            let month = sample::load(c, &e.texts, &e.lang, now)?["month"].clone();
            done("The sample was added. The people in it are made up.", json!({ "month": month }))
        }
    }
}

type Work = Box<dyn FnOnce(&Connection) -> Rpc>;

struct Plan {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
    work: Work,
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

/// What an action that asks would do now. The card is in `lang`, the language the person reads.
fn plan(act: &Act, c: &Connection, args: &Value, texts: &Texts, lang: &str, now: NaiveDateTime) -> Out<Plan> {
    let say = |key: &str| texts.t(lang, key, &[]);
    let b = Book::load(c)?;
    let today = now.date();
    let named = |mut lines: Vec<String>| {
        let more = lines.len().saturating_sub(NAMED);
        lines.truncate(NAMED);
        if more > 0 {
            lines.push(texts.t(lang, "card.more", &[("n", more.to_string())]));
        }
        lines.join("\n")
    };
    let times = |r: &Rec| {
        let next = if r.went.is_some_and(|w| w >= day::DAY) { format!(" {}", say("common.next_day_short")) } else { String::new() };
        let time = |t: Option<i64>| t.map_or_else(|| say("draft.empty_time"), day::write_time);
        let rest = r.rest.map(|n| format!(", {} {n}", say("record.rest"))).unwrap_or_default();
        let note = if r.note.is_empty() { String::new() } else { format!(", {}", r.note) };
        format!("{} – {}{next}{rest}{note}", time(r.came), time(r.went))
    };
    let kept = Book::clone(&b);
    let left = |of: &Book, id: i64| of.person(id).map_or(0, |s| Balance::of(of, s, today).left());
    // Whose days left would change, one on a line.
    let moved = |after: &Book| {
        let changes = accrual::changes(&b, after, today);
        named(changes.iter().map(|x| format!("{}: {} → {}", s(x, "name"), x["before"], x["after"])).collect())
    };
    match act.name {
        "replace_records" => {
            let mut found: Vec<(Option<Rec>, Rec)> = vec![];
            for (n, v) in rows(args, "records").iter().enumerate() {
                let wrong = |why: String| tell(format!("`records[{n}]`: {why}. Nothing was changed."));
                let who = person(&b, &v["staff"]).map_err(|e| wrong(e.1))?;
                next_of(v).map_err(&wrong)?;
                if let Some(k) = ["came", "went"].into_iter().find(|k| v[*k].as_str().is_some_and(|x| x.trim().is_empty())) {
                    return Err(wrong(format!("`{k}` must be HH:MM, or null to remove it")));
                }
                let (on, g) = read_record(v, now).map_err(|bad| wrong(reasons(&bad)))?;
                let was = record::get(c, who.id, on)?;
                let left_out = |k: &str| v.get(k).is_none();
                let old = was.clone().unwrap_or(Rec { staff: who.id, day: on, came: None, went: None, rest: None, note: String::new(), sample: false });
                let after = Rec {
                    came: if left_out("came") { old.came } else { g.came },
                    went: if left_out("went") { old.went } else { g.went },
                    rest: if left_out("rest") { old.rest } else { g.rest },
                    note: if left_out("note") { old.note.clone() } else { g.note.clone() },
                    ..old
                };
                let after = record::settle(after, g.same_day).map_err(|bad| wrong(reasons(&bad)))?;
                if found.iter().any(|(_, x)| (x.staff, x.day) == (after.staff, after.day)) {
                    return Err(wrong("the same person and day is there twice".into()));
                }
                found.push((was, after));
            }
            found.retain(|(was, after)| was.as_ref() != Some(after));
            if found.is_empty() {
                return Err(tell("Every record is already as asked. Nothing was changed."));
            }
            let line = |(was, after): &(Option<Rec>, Rec)| format!("{} {}: {} → {}", b.name(after.staff), day::write(after.day), was.as_ref().map_or_else(|| say("common.none"), &times), times(after));
            let rows = vec![(say("card.count"), found.len().to_string()), (say("card.which"), named(found.iter().map(line).collect()))];
            let stamp = stamp(&(&found, found.iter().map(|x| kept.name(x.1.staff)).collect::<Vec<_>>()));
            let work: Work = Box::new(move |c| {
                for (_, r) in &found {
                    record::put(c, r)?;
                }
                done(format!("{} changed.", count(found.len(), "record")), json!({ "records": found.iter().map(|(was, r)| json!({ "before": was.as_ref().map(Rec::json), "after": r.json() })).collect::<Vec<_>>() }))
            });
            Ok(Plan { title: say("card.replace_records"), rows, stamp, work })
        }
        "delete_record" => {
            let who = person(&b, &args["staff"])?;
            let on = a_day(args, "day")?.ok_or_else(|| tell("`day` is needed"))?;
            let r = record::get(c, who.id, on)?.ok_or_else(|| tell(format!("{} has no record on {}. Nothing was removed.", who.name, day::write(on))))?;
            let rows = vec![(say("card.staff"), who.name.clone()), (say("card.which"), format!("{} {}", day::write(on), times(&r)))];
            let stamp = stamp(&(&r, &who.name));
            let work: Work = Box::new(move |c| {
                record::delete(c, r.staff, r.day)?;
                done("Record removed.", json!({ "removed": r.json() }))
            });
            Ok(Plan { title: say("card.delete_record"), rows, stamp, work })
        }
        "decide_leave" => {
            let to = args["decision"].as_str().and_then(Stage::read).filter(|x| *x != Stage::Pending).ok_or_else(|| tell("`decision` must be approved, rejected or cancelled"))?;
            only(args, "why", to == Stage::Rejected, "`decision` rejected")?;
            short(args, "why", leave::REASON)?;
            let ids: Vec<i64> = rows(args, "ids").iter().filter_map(Value::as_i64).collect();
            let mut after = b.clone();
            let (found, failed) = leave::decide(&mut after, &ids, to);
            let failed: Vec<Value> = failed.iter().map(|f| json!({ "id": f.id, "name": f.name, "from": f.from.map(day::write), "why": reason(f.say["key"].as_str().unwrap_or_default(), &f.say["vars"]) })).collect();
            if found.is_empty() {
                return Err(tell(format!("None of them can be {}: {}", to.name(), failed.iter().map(|f| format!("{} {}", f["id"], s(f, "why"))).collect::<Vec<_>>().join("; "))));
            }
            let line = |l: &Leave| {
                let until = if l.last > l.first { format!(" – {}", day::write(l.last)) } else { String::new() };
                format!("{}: {} {}{until}", b.name(l.staff), kind_name(texts, lang, l), day::write(l.first))
            };
            let mut rows = vec![(say("card.count"), found.len().to_string()), (say("card.which"), named(found.iter().map(line).collect()))];
            let mut who: Vec<i64> = found.iter().map(|l| l.staff).collect();
            who.sort_unstable();
            who.dedup();
            let lefts: Vec<(i64, i64, i64)> = who.iter().map(|id| (*id, left(&b, *id), left(&after, *id))).filter(|x| x.1 != x.2).collect();
            if !lefts.is_empty() {
                rows.push((say("card.balance"), named(lefts.iter().map(|(id, x, y)| format!("{}: {} → {}", b.name(*id), number(*x), number(*y))).collect())));
            }
            let why = s(args, "why");
            let stamp = stamp(&(&found, found.iter().map(|l| b.cost(l)).collect::<Vec<_>>(), &lefts, found.iter().map(|l| b.name(l.staff)).collect::<Vec<_>>()));
            let work: Work = Box::new(move |c| {
                leave::keep_decision(c, &found, to, &why)?;
                let lefts: Vec<Value> = lefts.iter().map(|(id, x, y)| json!({ "staff": id, "before": number(*x), "after": number(*y) })).collect();
                let said = if failed.is_empty() { String::new() } else { format!(" {} left as they are.", failed.len()) };
                done(format!("{} {}.{said}", count(found.len(), "leave"), to.name()), json!({ "done": found.iter().map(|l| l.id).collect::<Vec<_>>(), "failed": failed, "days_left_today": lefts }))
            });
            let title = match to {
                Stage::Approved => "card.approve",
                Stage::Rejected => "card.reject",
                _ => "card.cancel",
            };
            Ok(Plan { title: say(title), rows, stamp, work })
        }
        "delete_adjustment" => {
            let id = args["id"].as_i64().unwrap_or(0);
            let a = b.adjustments.iter().find(|a| a.id == id).ok_or_else(|| tell(format!("There is no correction {id}. Find it with attendance_leave_balance.")))?;
            let mut after = b.clone();
            after.adjustments.retain(|x| x.id != id);
            let sign = say(if a.add { "adjust.sign_add" } else { "adjust.sign_used" });
            let note = if a.note.is_empty() { String::new() } else { format!(", {}", a.note) };
            let mut rows = vec![(say("card.staff"), b.name(a.staff).to_string()), (say("card.which"), format!("{} {sign} {}{note}", day::write(a.day), number(a.days)))];
            let moves = moved(&after);
            if !moves.is_empty() {
                rows.push((say("card.balance"), moves));
            }
            let stamp = stamp(&(a, b.name(a.staff), left(&b, a.staff), left(&after, a.staff)));
            let work: Work = Box::new(move |c| done("Correction removed.", setup::delete_adjustment(c, id)?));
            Ok(Plan { title: say("card.delete_adjustment"), rows, stamp, work })
        }
        "delete_staff" => {
            let who = person(&b, &args["staff"])?;
            let holds = staff::holds(c, who.id)?;
            let rows = vec![(say("card.staff"), who.name.clone()), (say("card.records"), holds.0.to_string()), (say("card.leaves"), holds.1.to_string()), (say("card.adjustments"), holds.2.to_string())];
            let (id, stamp) = (who.id, stamp(&(who, holds)));
            let work: Work = Box::new(move |c| {
                staff::delete(c, id)?;
                done("Person removed.", json!({ "removed": id, "records": holds.0, "leaves": holds.1, "adjustments": holds.2 }))
            });
            Ok(Plan { title: say("card.delete_staff"), rows, stamp, work })
        }
        "set_settings" => {
            for (k, of) in [("basis", &["joined", "fiscal", "none"][..]), ("round", &["exact", "half"][..])] {
                if given(args, k).is_some_and(|v| !of.contains(&v.as_str().unwrap_or_default())) {
                    return Err(tell(format!("`{k}` must be one of: {}", of.join(", "))));
                }
            }
            let rules = setup::read_rules(&b.rules, args).map_err(|bad| tell(format!("{}. Nothing was changed.", reasons(&bad))))?;
            if rules == b.rules {
                return Err(tell("The rules are already so. Give at least one that changes: basis, round, grace, auto_rest, week_limit."));
            }
            let (old, new) = (b.rules.json(), rules.json());
            let shown = |k: &str, v: &Value| match v {
                Value::Bool(on) => say(if *on { "card.on" } else { "card.off" }),
                Value::String(x) => say(&format!("rules.{k}_{x}")),
                other => other.to_string(),
            };
            let changed = ["basis", "round", "grace", "auto_rest", "week_limit"].into_iter().filter(|k| old[*k] != new[*k]);
            let mut rows: Vec<(String, String)> = changed.map(|k| (say(&format!("rules.{k}")), format!("{} → {}", shown(k, &old[k]), shown(k, &new[k])))).collect();
            let after = Book { rules: rules.clone(), ..b.clone() };
            let moves = accrual::changes(&b, &after, today);
            if !moves.is_empty() {
                rows.push((say("card.balance"), moved(&after)));
            }
            let stamp = stamp(&(&b.rules, &rules, json!(moves).to_string()));
            let work: Work = Box::new(move |c| {
                setup::put_rules(c, &rules)?;
                done("Rules changed.", json!({ "settings": rules.json(), "days_left_changed": moves }))
            });
            Ok(Plan { title: say("card.set_settings"), rows, stamp, work })
        }
        _ => {
            if !sample::there(c)? {
                return Err(tell("There is no sample to remove."));
            }
            let n = sample::count(c)?;
            let rows = vec![(say("card.staff"), n.0.to_string()), (say("card.records"), n.1.to_string()), (say("card.leaves"), n.2.to_string())];
            let work: Work = Box::new(|c| {
                sample::clear(c)?;
                done("Sample removed.", json!({ "removed": true }))
            });
            Ok(Plan { title: say("card.clear_sample"), rows, stamp: stamp(&n), work })
        }
    }
}

fn edit(app: &App, act: &Act, args: &Value, stamp: Option<&Value>, now: NaiveDateTime) -> Rpc {
    if !act.asks {
        return app.write(|c| change(app, act, c, args, now));
    }
    let e = app.env();
    app.write(|c| {
        let plan = plan(act, c, args, &e.texts, &e.lang, now)?;
        match stamp {
            Some(stamp) if *stamp == json!(plan.stamp) => {
                if act.name == "clear_sample" {
                    review::forget(app);
                }
                (plan.work)(c)
            }
            Some(_) => Err(tell("What this would change is no longer what the user approved, so nothing was done. Call it again to show a new card.")),
            None => Err(tell("This needs the user's approval on a card in the app. Nothing was done.")),
        }
    })
}

pub fn call(app: &Arc<App>, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let now = app.now();
    let args = &contract::meant_for(name, args);
    if let Some(tool) = EDITS.iter().find(|t| t.name == name) {
        return tool.act(args, outside).and_then(|act| edit(app, act, args, stamp, now)).map_err(in_english);
    }
    contract::may_read(name, args, outside)?;
    match name {
        MONTH => month(app, args, now),
        RECORDS => records(app, args, now),
        BALANCE => balance(app, args, now),
        ACCRUAL => accrue(app, args, now),
        REQUESTS => requests(app, args),
        SETUP => setup_of(app, now),
        FROM_HR => from_hr(app, now),
        MONTH_WORK => month_work(app, args, now),
        TIDY => tidy(app, args, now),
        _ => Err(tell(format!("unknown tool: {name}"))),
    }
    .map_err(in_english)
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let args = &contract::meant_for(name, args);
    let act = EDITS.iter().find(|t| t.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?.act(args, false)?;
    if !act.asks {
        return Ok(json!({ "title": "", "rows": [], "stamp": "" }));
    }
    let plan = plan(act, &app.db()?, args, &app.env().texts, lang, app.now()).map_err(in_english)?;
    let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
    Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
}
