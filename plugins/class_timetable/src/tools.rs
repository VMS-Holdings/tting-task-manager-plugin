//! What an assistant can do here: the same data and actions as the screen, with the same checks. What cannot be taken back shows a
//! card first. The card and the work are one plan, made again when it runs: when what it would touch is no longer what the card
//! showed, nothing happens.
use crate::app::App;
use crate::contract::{self, COURSE, COURSES, DATES, DRAFT, DRAFTS, FREE, FREE_DAYS, ITEM, ITEMS, READ, SEMESTER, WEEK, tell};
use crate::course::{self, COLORS, Course};
use crate::day::{self, plus};
use crate::form::{self, over};
use crate::item::{self, Item};
use crate::rpc::{Fault, Out, Rpc, s};
use crate::semester::{self, Semester};
use crate::text::Texts;
use crate::{db, draft, free, plan, sample, week};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

/// Things named on a card.
const NAMED: usize = 5;
const USUAL: usize = 30;
const DRAFTS_SHOWN: usize = 5;
const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

// ---------- what is wrong, in English ----------

fn plain_wrong(w: &Value) -> String {
    let (key, vars) = (w["key"].as_str().unwrap_or_default(), &w["vars"]);
    let what = match key {
        "bad.name" => "`name` is needed".into(),
        "bad.same_name" => "this semester has a course of that name already: change it with `update`, its id is in class_timetable_courses".into(),
        "bad.title" => "`title` is needed".into(),
        "bad.date" => format!("`{}` must be a real day as YYYY-MM-DD", s(w, "field")),
        "bad.date_order" => "`end` is before `start`".into(),
        "bad.date_long" => "a semester is at most one year".into(),
        "bad.time" => "a time is missing or not HH:MM from 00:00 to 23:59, or `day` is not 1 to 7".into(),
        "bad.time_order" => "the end must be after the start, on the same day".into(),
        "bad.times_many" => "a course has at most 14 times".into(),
        "bad.overlap" => format!("it overlaps {}", plain_hit(vars)),
        "bad.credits" => "`credits` must be 0 to 30 in steps of 0.5".into(),
        "bad.weight" => "`weight` must be 0 to 100".into(),
        "bad.period" => "`period_minutes` must be 30 to 180".into(),
        "bad.kind" => "`kind` must be task, exam or prep".into(),
        "bad.course" => "`course` is not there, or belongs to another semester: courses are in class_timetable_courses".into(),
        _ => format!("`color` must be one of: {}", COLORS.join(", ")),
    };
    let mut place = String::new();
    if let Some(of) = w["of"].as_str() {
        place += &format!("{of} n={}, ", w["n"]);
    }
    if let Some(n) = w["index"].as_i64() {
        place += &format!("item {}, ", n + 1);
    }
    if let Some(n) = w["row"].as_i64() {
        place += &format!("time {}, ", n + 1);
    }
    if place.is_empty() { what } else { format!("{}: {what}", place.trim_end_matches(", ")) }
}

fn weekday_name(day: &Value) -> &'static str {
    day.as_u64().and_then(|d| WEEKDAYS.get((d as usize).checked_sub(1)?).copied()).unwrap_or("?")
}

fn plain_hit(v: &Value) -> String {
    format!("{} ({} {}-{})", s(v, "name"), weekday_name(&v["day"]), s(v, "start"), s(v, "end"))
}

fn plain_check(c: &Value) -> String {
    let v = &c["vars"];
    match c["key"].as_str().unwrap_or_default() {
        "check.week" => format!("the date was worked out from {} of week {}", weekday_name(&v["day"]), v["week"]),
        "check.week_class" => format!("only week {} is in the text: the first class of that week was taken", v["week"]),
        "check.week_friday" => format!("only week {} is in the text: its Friday was taken", v["week"]),
        "check.year" => "the year is not in the text: the one that fits the semester was taken".into(),
        "check.class_time" => "the class time was taken as the time of the exam".into(),
        "check.period" | "check.period_one" => format!("the time was worked out from periods {} to {}", v["from"], v["to"]),
        "check.no_due" => "no date was found: give one, or check it to go in without a deadline".into(),
        _ => "no date was found: an exam needs one before it can be checked".into(),
    }
}

/// Values that were refused become one sentence.
fn settled(v: Value) -> Rpc {
    match v["wrong"].as_array() {
        Some(wrong) => Err(tell(format!("Nothing was saved: {}.", wrong.iter().map(plain_wrong).collect::<Vec<_>>().join("; ")))),
        None => Ok(v),
    }
}

fn english(f: Fault, tool: &str) -> Fault {
    let gone = match tool {
        DRAFT | DRAFTS | READ => "There is no such draft, or its state does not allow this. class_timetable_drafts lists the drafts with their state.",
        ITEM | ITEMS => "An id is not there, or belongs to another semester. Items are in class_timetable_items, courses in class_timetable_courses.",
        _ => "There is nothing with this id. Courses and semesters are in class_timetable_courses.",
    };
    tell(match f.1.as_str() {
        "error.gone" => gone,
        "error.nothing" => "`text` is empty.",
        "error.too_long" => "The text is longer than 20,000 characters. Read it in parts.",
        "error.reading" => "Another text is being read. Wait until class_timetable_drafts shows it as ready, or stop it with `draft` and `stop`.",
        "error.ended" => "This is done or over, so it cannot be prepared for.",
        "error.undated" => "This assignment has no deadline. Give it a date with edit_class_timetable_item `update`, then its preparation can be split.",
        "error.storage" => "The data could not be read or saved on this computer. Try again.",
        _ => return f,
    })
}

// ---------- looking ----------

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn semester_of(c: &Connection, args: &Value) -> Out<Semester> {
    if args["semester"].is_null() {
        return semester::chosen(c)?.ok_or_else(|| tell("There is no semester yet. Make one with edit_class_timetable_semester `create`, or look around with class_timetable_samples `add`."));
    }
    let found = form::id(&args["semester"]).map(|id| semester::get(c, id)).transpose()?.flatten();
    found.ok_or_else(|| tell(format!("There is no semester {}. class_timetable_courses lists them.", args["semester"])))
}

fn day_arg(args: &Value, k: &str) -> Out<Option<NaiveDate>> {
    form::date(&args[k]).map_err(|()| tell(format!("`{k}` must be a real day as YYYY-MM-DD.")))
}

fn name_of(courses: &[Course], id: &Value) -> Value {
    json!(courses.iter().find(|x| Some(x.id) == id.as_i64()).map(|x| &x.name))
}

/// Without what is empty, and with the name of the course.
fn shown(i: &Item, courses: &[Course], now: &day::Now, preps: usize) -> Value {
    let mut v = i.json(now, preps);
    v["course_name"] = name_of(courses, &v["course"]);
    if let Some(v) = v.as_object_mut() {
        v.retain(|k, x| k == "date" || !(form::empty(x) || (k == "preps" && *x == 0)));
    }
    v
}

fn shown_class(v: &Value, courses: &[Course]) -> Value {
    if v.is_null() { Value::Null } else { over(v.clone(), &json!({ "name": name_of(courses, &v["course"]) })) }
}

fn week(app: &App, c: &Connection, args: &Value) -> Rpc {
    let now = app.now();
    let semester = semester_of(c, args)?;
    let date = day_arg(args, "date")?.unwrap_or(now.day);
    let courses = course::list(c, semester.id)?;
    let mut items = item::list(c, semester.id)?;
    item::sort(&mut items, &now);
    let preps = item::preps(&items);
    let one = |i: &Item| shown(i, &courses, &now, preps.get(&i.id).copied().unwrap_or(0));
    let v = week::week(&semester, &courses, &items, date, &now);
    let of = |ids: &Value| -> Vec<Value> { ids.as_array().into_iter().flatten().filter_map(|id| items.iter().find(|i| Some(i.id) == id.as_i64())).map(one).collect() };
    let days = v["days"].as_array().into_iter().flatten().filter(|d| ["classes", "due", "preps"].iter().any(|k| d[*k].as_array().is_some_and(|a| !a.is_empty())));
    let days: Vec<Value> = days
        .map(|d| {
            let classes: Vec<Value> = d["classes"].as_array().into_iter().flatten().map(|x| shown_class(x, &courses)).collect();
            json!({ "date": d["date"], "weekday": weekday_name(&d["day"]), "today": d["today"], "classes": classes, "due": of(&d["due"]), "preps": of(&d["preps"]) })
        })
        .collect();
    let mut result = json!({ "semester": { "id": semester.id, "name": semester.name }, "today": day::write(now.day), "time": day::write_time(now.secs / 60),
        "monday": v["monday"], "sunday": v["sunday"], "phase": v["phase"], "week": v["number"], "days": days });
    if v["today_in"] == true {
        result["overdue"] = items.iter().filter(|i| i.group(&now) == "overdue").map(one).collect();
        result["now_class"] = shown_class(&week::now_class(&semester, &courses, &now), &courses);
        result["next_class"] = shown_class(&week::next_class(&semester, &courses, &now), &courses);
    }
    let place = match v["phase"].as_str() {
        Some("before") => "before the semester".into(),
        Some("after") => "after the semester".into(),
        _ => format!("week {}", v["number"]),
    };
    done(format!("{} to {}, {place} of {}.", s(&v, "monday"), s(&v, "sunday"), semester.name), result)
}

fn items(app: &App, c: &Connection, args: &Value) -> Rpc {
    let now = app.now();
    let semester = semester_of(c, args)?;
    let courses = course::list(c, semester.id)?;
    let (from, to, kind, status) = (day_arg(args, "from")?, day_arg(args, "to")?, s(args, "kind"), s(args, "status"));
    let of = form::id(&args["course"]);
    if !args["course"].is_null() && !courses.iter().any(|x| Some(x.id) == of) {
        return Err(tell(format!("There is no course {} in this semester. class_timetable_courses lists them.", args["course"])));
    }
    let mut all = item::list(c, semester.id)?;
    let preps = item::preps(&all);
    item::sort(&mut all, &now);
    let fits = |i: &&Item| {
        (of.is_none() || i.course == of)
            && (kind.is_empty() || i.kind == kind)
            && from.is_none_or(|d| i.date.is_some_and(|x| x >= d))
            && to.is_none_or(|d| i.date.is_some_and(|x| x <= d))
            && match status.as_str() {
                "open" => i.group(&now) != "ended",
                "ended" => i.group(&now) == "ended",
                _ => true,
            }
    };
    let found: Vec<&Item> = all.iter().filter(fits).collect();
    let limit = args["limit"].as_u64().map_or(USUAL, |n| n as usize);
    let rows: Vec<Value> = found.iter().take(limit).map(|i| shown(i, &courses, &now, preps.get(&i.id).copied().unwrap_or(0))).collect();
    done(format!("{} of {} items.", rows.len(), found.len()), json!({ "semester": { "id": semester.id, "name": semester.name }, "today": day::write(now.day), "total": found.len(), "items": rows }))
}

fn open_dates(c: &Connection) -> Rpc {
    let Some(semester) = semester::chosen(c)?.filter(|s| !s.sample) else { return done("0 dates.", json!({ "dates": [] })) };
    let courses = course::list(c, semester.id)?;
    let mut open = item::list(c, semester.id)?;
    open.retain(|i| i.date.is_some() && i.done_at.is_none());
    open.sort_by_key(|i| (i.date, i.time.is_none(), i.time, i.id));
    let row = |i: &Item| {
        let v = i.fields();
        json!({ "id": i.id, "kind": v["kind"], "course": name_of(&courses, &v["course"]), "title": v["title"], "date": v["date"], "time": v["time"], "end_time": v["end_time"], "place": v["place"] })
    };
    done(format!("{} dates.", open.len()), json!({ "dates": open.iter().map(row).collect::<Vec<_>>() }))
}

fn courses(c: &Connection, args: &Value) -> Rpc {
    let semesters = semester::list(c)?.iter().map(|s| s.json(c)).collect::<Out<Vec<_>>>()?;
    let chosen = semester::chosen(c)?.map(|s| s.id);
    if semesters.is_empty() && args["semester"].is_null() {
        return done("There is no semester yet.", json!({ "semesters": [], "chosen": null, "courses": [], "credits": 0 }));
    }
    let semester = semester_of(c, args)?;
    let all = course::list(c, semester.id)?;
    let rows = all.iter().map(|x| x.json(c)).collect::<Out<Vec<_>>>()?;
    done(format!("{} courses in {}.", rows.len(), semester.name), json!({ "semesters": semesters, "chosen": chosen, "semester": semester.id, "courses": rows, "credits": course::credits(&all) }))
}

fn free_time(app: &App, c: &Connection, args: &Value) -> Rpc {
    let now = app.now();
    let semester = semester_of(c, args)?;
    let from = day_arg(args, "from")?.unwrap_or(now.day);
    let to = day_arg(args, "to")?.unwrap_or(plus(from, 6));
    if to < from || (to - from).num_days() >= FREE_DAYS {
        return Err(tell("`to` must not be before `from`, and the two are at most 21 days together."));
    }
    let all = free::between(&semester, &course::list(c, semester.id)?, &item::list(c, semester.id)?, from, to, None, &now);
    let (total, minutes) = (all.len(), all.iter().map(free::Slot::minutes).sum::<i64>());
    let slots = free::longest(all);
    let cut = if slots.len() < total { format!(" The {} longest are given.", slots.len()) } else { String::new() };
    done(format!("{total} free times, {minutes} minutes.{cut}"), json!({ "from": day::write(from), "to": day::write(to), "minutes": minutes, "total": total, "free": free::json(&slots) }))
}

fn shown_draft(c: &Connection, d: &draft::Draft) -> Out<Value> {
    if !d.open() {
        return d.past(c);
    }
    let mut v = d.json(c)?;
    v["error"] = match v["error"].as_str() {
        None => Value::Null,
        Some("error.empty") => json!("No class or dated work was found in the text."),
        Some("error.stopped") => json!("Reading was stopped."),
        Some("error.closed") => json!("The app was closed while reading. Read it again."),
        Some("error.storage") => json!("The draft could not be saved on this computer. Read it again."),
        Some(_) => json!("The model did not answer. Read it again."),
    };
    let plain = |v: &mut Value| v["checks"] = v["checks"].as_array().into_iter().flatten().map(plain_check).collect();
    for one in v["courses"].as_array_mut().into_iter().flatten() {
        one["times"].as_array_mut().into_iter().flatten().for_each(plain);
    }
    v["items"].as_array_mut().into_iter().flatten().for_each(plain);
    Ok(v)
}

fn drafts(c: &Connection, args: &Value) -> Rpc {
    if !args["id"].is_null() {
        let d = form::there(form::id(&args["id"]).map(|id| draft::get(c, id)).transpose()?.flatten())?;
        return done(format!("Draft {} is {}.", d.id, d.state), json!({ "drafts": [shown_draft(c, &d)?] }));
    }
    let (open, past): (Vec<_>, Vec<_>) = draft::list(c)?.into_iter().partition(draft::Draft::open);
    let rows = open.iter().take(DRAFTS_SHOWN).map(|d| shown_draft(c, d)).collect::<Out<Vec<_>>>()?;
    let shown = past.iter().take(DRAFTS_SHOWN).map(|d| d.past(c)).collect::<Out<Vec<_>>>()?;
    done(format!("{} drafts.", open.len()), json!({ "drafts": rows, "total": open.len(), "past": shown, "past_total": past.len() }))
}

fn read_text(app: &Arc<App>, args: &Value) -> Rpc {
    let draft = args["draft"].as_i64();
    if args["text"].is_string() && (draft.is_some() || args["stop"] == true) {
        return Err(tell("Give either `text` or `draft`: a new text to read, or a draft to read again or to stop. Nothing was done."));
    }
    if args["stop"] == true {
        let id = draft.ok_or_else(|| tell("`stop` needs `draft`, the id of the draft that is being read."))?;
        form::there(draft::get(&app.db()?, id)?.filter(|d| d.state == "reading"))?;
        app.write(|c| draft::stop(c, id))?;
        return done("Reading stopped. The text is kept.", json!({ "draft": id }));
    }
    let id = match draft {
        // Its corrections would be lost, and that needs a card.
        Some(id) if draft::get(&app.db()?, id)?.is_some_and(|d| d.state == "ready") => {
            return Err(tell(format!("Draft {id} is ready, and reading it again would lose its corrections. {DRAFT} `read_again` does it once the user approves. Nothing was done.")));
        }
        Some(id) => draft::again(app, id)?,
        None => draft::start(app, semester_of(&app.db()?, args)?.id, args["text"].as_str().unwrap_or_default(), false)?,
    };
    done("Reading started. Look at the draft with class_timetable_drafts in half a minute.", json!({ "draft": id, "state": "reading" }))
}

// ---------- doing ----------

type Work<'a> = Box<dyn FnOnce(&Connection) -> Rpc + 'a>;

struct Plan<'a> {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
    work: Work<'a>,
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

struct Say<'a> {
    texts: &'a Texts,
    lang: &'a str,
}

impl Say<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(self.lang, key, &[])
    }

    fn n(&self, key: &str, n: impl ToString) -> String {
        self.texts.t(self.lang, key, &[("n", n.to_string())])
    }

    /// How many, and the first few by name.
    fn named(&self, names: &[String]) -> String {
        let mut lines = vec![self.n("card.count", names.len())];
        lines.extend(names.iter().take(NAMED).cloned());
        if names.len() > NAMED {
            lines.push(self.n("card.more", names.len() - NAMED));
        }
        lines.join("\n")
    }

    fn item(&self, i: &Item) -> String {
        i.date.map_or(i.title.clone(), |d| format!("{} · {}", i.title, day::write(d)))
    }
}

/// Every one of `ids`, or which one is not there.
fn items_of(c: &Connection, ids: &[i64]) -> Out<Vec<Item>> {
    ids.iter().map(|id| item::get(c, *id)?.ok_or_else(|| tell(format!("There is no item {id}, so nothing was done. {ITEMS} lists them.")))).collect()
}

fn semester_plan<'a>(c: &Connection, say: &Say, x: &Semester, title: &str, name: bool) -> Out<Plan<'a>> {
    let courses: Vec<(i64, String)> = course::list(c, x.id)?.into_iter().map(|x| (x.id, x.name)).collect();
    let items: Vec<(i64, String)> = item::list(c, x.id)?.into_iter().map(|x| (x.id, x.title)).collect();
    let mut rows = vec![(say.t("card.courses"), say.n("card.count", courses.len())), (say.t("card.items"), say.n("card.count", items.len()))];
    if name {
        rows.insert(0, (say.t("card.name"), x.name.clone()));
    }
    let (id, n) = (x.id, (courses.len(), items.len()));
    let work: Work = Box::new(move |c| {
        semester::delete(c, id)?;
        done("Semester deleted.", json!({ "id": id, "courses": n.0, "items": n.1 }))
    });
    Ok(Plan { title: say.t(title), rows, stamp: stamp(&(x.id, &x.name, courses, items)), work })
}

/// What an action would do now.
fn planned<'a>(app: &'a App, c: &Connection, tool: &str, act: &contract::Act, args: &'a Value, say: &Say) -> Out<Plan<'a>> {
    let now = app.now();
    let id = form::id(&args["id"]).unwrap_or(0);
    let at_once = |work: Work<'a>| Ok(Plan { title: String::new(), rows: vec![], stamp: String::new(), work });
    match (tool, act.name) {
        (DRAFT, "update") if args["courses"].is_null() && args["items"].is_null() => Err(tell("`update` needs `courses` or `items`.")),
        (DRAFT, "update") => at_once(Box::new(move |c| {
            if let Some(what) = draft::missing(c, id, args)? {
                return Err(tell(format!("The draft has no {what}, so nothing was changed. {DRAFTS} lists its rows.")));
            }
            settled(draft::update(c, id, args)?)?;
            done("Draft changed.", json!({ "draft": shown_draft(c, &form::there(draft::get(c, id)?)?)? }))
        })),
        (DRAFT, "apply") => at_once(Box::new(move |c| {
            let made = settled(draft::apply(c, id, &now)?)?;
            let changed = match made["changed"].as_u64() {
                None | Some(0) => String::new(),
                Some(1) => " Changed 1 course that was there.".into(),
                Some(n) => format!(" Changed {n} courses that were there."),
            };
            done(format!("Put in: {} courses, {} assignments, {} exams.{changed}", made["courses"], made["tasks"], made["exams"]), made)
        })),
        (DRAFT, "discard") => at_once(Box::new(move |c| {
            draft::discard(c, id)?;
            done("Draft discarded. `restore` brings it back.", json!({ "id": id }))
        })),
        (DRAFT, "restore") => at_once(Box::new(move |c| {
            draft::restore(c, id)?;
            done("Draft restored.", json!({ "id": id }))
        })),
        (DRAFT, "read_again") => {
            let d = form::there(draft::get(c, id)?.filter(|d| d.state == "ready"))?;
            let (rows, stamp) = (vec![(say.t("card.text"), d.head()), (say.t("card.lost"), say.t("card.corrections"))], stamp(&(id, d.kept())));
            // `run` starts the reading once this is saved, and takes `run` out of the answer.
            let work: Work = Box::new(move |c| done("Reading started. Look at the draft with class_timetable_drafts in half a minute.", json!({ "draft": id, "state": "reading", "run": draft::empty(c, id)? })));
            Ok(Plan { title: say.t("read.again"), rows, stamp, work })
        }
        (DRAFT, "undo") => {
            let head = form::there(draft::get(c, id)?)?.head();
            let out = db::peek(c, |c| draft::undo(c, id))?;
            let courses: Vec<String> = out.courses.iter().map(|x| x.name.clone()).collect();
            let items: Vec<String> = out.items.iter().map(|i| say.item(i)).collect();
            let rows = vec![(say.t("card.text"), head), (say.t("card.courses"), say.named(&courses)), (say.t("card.items"), say.named(&items))];
            let work: Work = Box::new(move |c| {
                let out = draft::undo(c, id)?;
                let kept = if out.times_kept.is_empty() { String::new() } else { format!(" The times of {} stayed because they would overlap.", out.times_kept.join(", ")) };
                done(format!("Taken out: {} courses, {} items. The draft is ready again.{kept}", out.courses.len(), out.items.len()), out.json())
            });
            Ok(Plan { title: say.t("card.undo"), rows, stamp: stamp(&format!("{out:?}")), work })
        }
        (DRAFT, _) => {
            let d = form::there(draft::get(c, id)?)?;
            let work: Work = Box::new(move |c| {
                draft::delete(c, id)?;
                done("Text deleted. What it put into the timetable stays.", json!({ "id": id }))
            });
            Ok(Plan { title: say.t("card.delete_draft"), rows: vec![(say.t("card.text"), d.head())], stamp: stamp(&(id, &d.text, &d.state)), work })
        }
        (COURSE, "create") => {
            let semester = semester_of(c, args)?;
            at_once(Box::new(move |c| done("Course added.", settled(course::create(c, &semester, &args["set"])?)?)))
        }
        (COURSE, "update") => at_once(Box::new(move |c| done("Course changed.", settled(course::update(c, id, &args["set"])?)?))),
        (COURSE, _) => {
            let x = form::there(course::get(c, id)?)?;
            let items = course::of_course(c, id)?;
            let rows = vec![(say.t("card.name"), x.name.clone()), (say.t("card.items"), say.n("card.count", items.len()))];
            let work: Work = Box::new(move |c| {
                let n = course::delete(c, id)?;
                done(format!("Course deleted with {n} items."), json!({ "id": id, "items": n }))
            });
            Ok(Plan { title: say.t("card.delete_course"), rows, stamp: stamp(&(id, &x.name, items)), work })
        }
        (ITEM, "create") => {
            let semester = semester_of(c, args)?;
            let rows = args["items"].as_array().map(Vec::as_slice).unwrap_or_default();
            at_once(Box::new(move |c| {
                let v = settled(item::create(c, &semester, rows)?)?;
                done(format!("{} items added.{}", rows.len(), plain_overlaps(&v)), v)
            }))
        }
        (ITEM, "update") => at_once(Box::new(move |c| {
            let v = settled(item::update(c, id, &args["set"])?)?;
            done(format!("Item changed.{}", plain_overlaps(&v)), v)
        })),
        (ITEM, "done" | "reopen") => {
            let ids = form::ids(&args["ids"]);
            let exams = items_of(c, &ids)?.iter().filter(|i| i.kind == "exam").count();
            let mark = act.name == "done";
            at_once(Box::new(move |c| {
                let n = item::mark(c, &ids, mark, &now)?;
                let left = if exams > 0 { format!(" {exams} exams were left as they are: an exam is over by itself.") } else { String::new() };
                done(format!("{n} items {}.{left}", if mark { "marked as done" } else { "opened again" }), json!({ "n": n }))
            }))
        }
        (ITEM, _) => {
            let ids = form::ids(&args["ids"]);
            let found = items_of(c, &ids)?;
            let all = item::with_preps(c, &ids)?;
            let preps = all.len() - ids.len();
            let mut rows = match &found[..] {
                [one] => {
                    let mut rows = vec![(say.t("card.name"), one.title.clone())];
                    rows.extend(one.date.map(|d| (say.t("card.date"), day::write(d))));
                    rows
                }
                _ => vec![(say.t("card.items"), say.named(&found.iter().map(|i| say.item(i)).collect::<Vec<_>>()))],
            };
            rows.push((say.t("card.preps"), say.n("card.count", preps)));
            let seen: Vec<_> = found.iter().map(|i| (i.id, i.title.clone(), i.date)).collect();
            let work: Work = Box::new(move |c| {
                let n = item::delete(c, &ids)?;
                done(format!("{n} items deleted."), json!({ "ids": ids, "items": n }))
            });
            Ok(Plan { title: say.t("card.delete_item"), rows, stamp: stamp(&(seen, all)), work })
        }
        (SEMESTER, "create") => at_once(Box::new(move |c| {
            if let Some(k) = ["name", "start", "end"].iter().find(|k| form::empty(&args["set"][**k])) {
                return Err(tell(format!("`set` needs `{k}`.")));
            }
            done("Semester added and chosen.", settled(semester::create(c, &args["set"], now.day)?)?)
        })),
        (SEMESTER, "update") => at_once(Box::new(move |c| done("Semester changed.", settled(semester::update(c, id, &args["set"])?)?))),
        (SEMESTER, "select") => at_once(Box::new(move |c| {
            semester::choose(c, id)?;
            done("Semester chosen.", json!({ "id": id }))
        })),
        (SEMESTER, _) => semester_plan(c, say, &form::there(semester::get(c, id)?)?, "card.delete_semester", true),
        (_, "add") => at_once(Box::new(move |c| {
            let e = app.env();
            let (id, new) = sample::load(c, &e.texts, &e.lang, &now)?;
            let said = if new { "Sample semester added and chosen. Everything in it is made up." } else { "The sample semester is there already. It was chosen." };
            done(said, json!({ "semester": id, "added": new, "text": e.texts.t(&e.lang, "sample.text", &[]) }))
        })),
        _ => semester_plan(c, say, &sample::find(c)?.ok_or_else(|| tell("There is no sample semester to remove."))?, "card.clear_sample", false),
    }
}

fn plain_overlaps(v: &Value) -> String {
    let all: Vec<String> = v["overlaps"].as_array().into_iter().flatten().map(plain_hit).collect();
    if all.is_empty() { String::new() } else { format!(" Saved although it overlaps {}: tell the user.", all.join(", ")) }
}

fn preview(app: &App, args: &Value) -> Rpc {
    let id = form::id(&args["id"]).unwrap_or(0);
    let i = form::there(item::get(&app.db()?, id)?)?;
    let minutes = match &args["minutes"] {
        Value::Null if i.kind == "exam" => 360,
        Value::Null => 180,
        v => v.as_i64().unwrap_or(plan::LEAST),
    };
    let v = plan::plan(app, id, minutes)?;
    let n = v["rows"].as_array().map_or(0, Vec::len);
    let said = match () {
        _ if v["failed"] == true => "The model did not answer. `slots` is the free time: suggest preparations in it yourself, or try again.".into(),
        _ if v["slots"].as_array().is_some_and(Vec::is_empty) => "There is no free time before the deadline.".into(),
        _ => format!("{n} preparations. Nothing is saved yet."),
    };
    done(said, over(v, &json!({ "prep_of": id, "course": i.course })))
}

fn run(app: &Arc<App>, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    if outside && name == READ {
        return Err(tell("Reading a text works only in a conversation inside the app, where its model answers."));
    }
    let Some(tool) = contract::EDITS.iter().find(|t| t.name == name) else {
        contract::may_take(name, args)?;
        return match name {
            WEEK => week(app, &app.db()?, args),
            ITEMS => items(app, &app.db()?, args),
            COURSES => courses(&app.db()?, args),
            FREE => free_time(app, &app.db()?, args),
            DRAFTS => drafts(&app.db()?, args),
            DATES => open_dates(&app.db()?),
            _ => read_text(app, args),
        };
    };
    let act = tool.act(args)?;
    if outside && (act.asks || act.model) {
        return Err(tell(format!("`{}` works only in a conversation inside the app.", act.name)));
    }
    // The model is asked without holding the file.
    if act.model && !act.asks {
        return preview(app, args);
    }
    let e = app.env();
    let mut answer = app.write(|c| {
        let plan = planned(app, c, name, act, args, &Say { texts: &e.texts, lang: &e.lang })?;
        if act.asks && given != Some(&json!(plan.stamp)) {
            return Err(tell(if given.is_some_and(|g| !g.is_null()) {
                "What this would remove changed after the user approved it, so nothing was done. Call it again to show a new card."
            } else {
                "This needs the user's approval on a card in the app. Nothing was done."
            }));
        }
        (plan.work)(c)
    })?;
    if let Some(Value::String(run)) = answer["result"].as_object_mut().and_then(|r| r.remove("run")) {
        draft::go(app, args["id"].as_i64().unwrap_or(0), run);
    }
    Ok(answer)
}

pub fn call(app: &Arc<App>, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, &contract::meant_for(name, args), stamp, outside).map_err(|f| english(f, name))
}

/// What the person reads before allowing a call, in `lang`.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let args = contract::meant_for(name, args);
    let look = || {
        let tool = contract::EDITS.iter().find(|t| t.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
        let act = tool.act(&args)?;
        let c = app.db()?;
        let plan = planned(app, &c, name, act, &args, &Say { texts: &app.env().texts, lang })?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
    };
    look().map_err(|f| english(f, name))
}
