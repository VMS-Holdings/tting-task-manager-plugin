//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back shows a card first. The card
//! and the work are one plan, made again when it runs: when what it would touch is no longer what the card showed, nothing happens.
use crate::app::App;
use crate::book::{Book, Person, Stint, Vessel};
use crate::cx::Cx;
use crate::docs::{self, shown};
use crate::plan;
use crate::reader::{self, Paper};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, list as items, s};
use crate::rules::{self, Day, KINDS, NEEDED, RANKS, day, iso, iso_or, rank_at};
use crate::stints::Seat;
use crate::words::{self, plain};
use crate::{LANGS, certs, files, people, sample, sheet, stints, todo, vessels};
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Rows of one answer.
const MOST: usize = 200;
const CERTS: usize = 50;
const CHANGES: usize = 60;
/// People and ships named on a card.
const NAMED: usize = 12;

const CARRY: &str = "crew_carry_out";
const REMOVE: &str = "crew_remove";
const SAMPLE: &str = "crew_sample";

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let text = |d: &str| json!({ "type": "string", "description": d });
    let whole = |d: &str| json!({ "type": "integer", "description": d });
    let yes = |d: &str| json!({ "type": "boolean", "description": d });
    let one_of = |all: &[&str], d: &str| json!({ "type": "string", "enum": all, "description": d });
    let date = |d: &str| json!({ "type": "string", "description": format!("{d} YYYY-MM-DD.") });
    // An empty text clears a day.
    let clearable = |d: &str| json!({ "type": "string", "description": format!("{d} YYYY-MM-DD, or an empty text to clear it.") });
    let ranks: Vec<&str> = RANKS.iter().map(|r| r.0).collect();
    let rank = one_of(&ranks, "A rank.");
    let ship = json!({ "type": ["string", "integer"], "description": "A ship, by name or id." });
    let person = json!({ "type": ["string", "integer"], "description": "A person, by crew code (P000001), exact name or id." });
    let look = json!({ "readOnlyHint": true });
    let change = json!({ "readOnlyHint": false, "destructiveHint": false });
    let filters = json!({
        "type": text("A paper by name, such as Passport."), "within": one_of(&["past", "1", "2", "3", "6"], "Only papers that run out within this many months, or `past`: have already."), "vessel": ship,
        "class": one_of(&["officer", "rating"], "Officers or ratings."), "aboard": one_of(&["yes", "no"], "Aboard now."), "rank": rank, "nation": text("A nationality, as a country's name or code."), "q": text("Part of a name or crew code."),
        "basis": date("The day to count from. Today when left out."), "state": one_of(&["valid", "soon", "past", "none"], "One state per person and paper: `none` lists people who lack a paper they need.") });
    let mut listed = filters.clone();
    listed["id"] = whole("One paper with its earlier ones.");
    listed["stats"] = yes("Only the counts per paper: valid, soon (within a month), past, none.");
    listed["types"] = yes("Only the kinds of paper: their names, `kind`, who has to have them (`needed`), and whether they are in use.");

    let mut out = vec![
        json!({ "name": "crew_overview", "description": "The crew today: how many are aboard, changes within 30 days, vacant seats, papers that run out within a month, every ship with its complement, the coming changes of crew, and who leaves within 60 days with nobody after them.", "annotations": look, "inputSchema": schema(json!({}), &[]) }),
        json!({ "name": "crew_rotation", "description": "Who is in which seat of which ship, who follows, and the gaps between. Without days: who is aboard and who is planned. With `from` or `to`: every stay that touches those days, the past ones too. `stint_id` is what crew_plan and crew_carry_out work on.", "annotations": look,
            "inputSchema": schema(json!({ "vessel": ship, "rank": rank, "from": date("First day."), "to": date("Last day."), "q": text("Part of a name or crew code.") }), &[]) }),
        json!({ "name": "crew_certificates", "description": "Licences, passports, medicals, contracts and other papers, the first to run out first. `days_left` is negative when it has run out.", "annotations": look, "inputSchema": schema(listed, &[]) }),
        json!({ "name": "crew_people", "description": "Finds people by name, status or rank. With `person`: everything about one, with contacts, papers, stays and plans.", "annotations": look,
            "inputSchema": schema(json!({ "person": person, "q": text("Part of a name or crew code."), "status": one_of(&["aboard", "planned", "idle"], "Aboard, planned to join, or ashore."), "rank": rank }), &[]) }),
        json!({ "name": "crew_candidates", "description": "Who can take a seat from a day on, the best first: papers that last, then the longest rest. People of the rank whose papers are missing or run out before come last. Read this before planning somebody with crew_plan.", "annotations": look,
            "inputSchema": schema(json!({ "vessel": ship, "rank": rank, "seat": whole("The number of the seat when the rank has more than one. 1 when left out."), "on": date("The day of the change."), "due": date("The day the new person is to leave."),
                "any_rank": yes("Also people of other ranks.") }), &["vessel", "rank", "on"]) }),
        json!({ "name": "crew_save_person", "description": "Adds a person, or changes the given fields of the one in `person`. A new one needs `rank` and `name` or `name_en`.", "annotations": change,
            "inputSchema": schema(json!({ "person": person, "name": text("The name as written at home."), "name_en": text("The name in Latin letters."), "rank": rank, "agency": text("The manning agency."), "nationality": text("A country's name or code."),
                "joined": clearable("Joined the company."), "born": clearable("Born."), "email": text("Email."), "phone": text("Phone."), "mobile": text("Mobile phone."), "emergency": text("Whom to call in an emergency."), "address": text("Address."),
                "address_en": text("Address in English."), "note": text("Note.") }), &[]) }),
        json!({ "name": "crew_save_certificates", "description": "Saves up to 50 papers, all or none. Use it for papers read from a photo in the conversation: copy what is written and leave out what cannot be read. A new paper that lasts longer than the person's paper of the same kind becomes its renewal. One that runs out before it, or on the same day with another number, is not saved: `how` says why, and `separate` puts it in all the same. A contract needs `issued` (its start) and `expires` (its end).", "annotations": change,
            "inputSchema": schema(json!({ "certificates": { "type": "array", "minItems": 1, "maxItems": CERTS, "items": schema(json!({
                "id": whole("A paper to change. Only the given fields change."), "person": person, "type": text("The kind of paper by name, such as Passport or Seaman's book."), "issued": clearable("Issued."), "expires": clearable("Runs out. Without it the paper never does."),
                "number": text("Its number."), "separate": yes("Add it next to the one there instead of renewing it. Only when the person holds both: an old one would show up as run out.") }), &[]) },
                "new_type": yes("Kinds of paper that are not known yet may be added.") }), &["certificates"]) }),
        json!({ "name": "crew_save_type", "description": "Adds a kind of paper, or changes the given fields of the one in `type`: its name, what kind it is, and who has to have it. To join two kinds, move the papers of one with crew_save_certificates (`id` and `type`), then remove it.", "annotations": change,
            "inputSchema": schema(json!({ "type": text("The kind of paper to change, by name."), "name": text("Its name, or the new one."), "kind": one_of(&KINDS, "What it is. `paper` for a new one when left out."), "needed": one_of(&NEEDED, "Who has to have it. `none` for a new one when left out.") }), &[]) }),
        json!({ "name": "crew_save_vessel", "description": "Adds a ship, or changes the name or the seats of the one in `vessel`. A new ship starts with the usual seats.", "annotations": change,
            "inputSchema": schema(json!({ "vessel": ship, "name": text("The ship's name."), "seats": { "type": "object", "description": "How many of a rank, 0 to 20. Ranks left out stay as they are.", "additionalProperties": false,
                "properties": ranks.iter().map(|r| (r.to_string(), json!({ "type": "integer", "minimum": 0, "maximum": 20 }))).collect::<Map<_, _>>() } }), &[]) }),
        json!({ "name": "crew_plan", "description": "Plans changes of crew. `plan: true` returns a plan for the seats nobody follows in and saves nothing. `changes` saves the days people leave and who follows, all or none. Nobody boards or leaves by a plan: that is crew_carry_out. Papers that are missing or run out do not stop it, they come back in `warnings`: tell the user.", "annotations": change,
            "inputSchema": schema(json!({ "plan": yes("Only suggest a plan."), "vessels": { "type": "array", "items": ship, "description": "For `plan: true`. All ships when left out." }, "days": { "type": "integer", "minimum": 1, "maximum": 366, "description": "For `plan: true`: how far ahead. 60 when left out." },
                "changes": { "type": "array", "minItems": 1, "maxItems": CHANGES, "items": schema(json!({ "vessel": ship, "rank": rank, "seat": whole("The number of the seat. 1 when left out."), "leaves": clearable("The day the person aboard is to leave."),
                    "person": person, "on": date("The day the next person joins."), "due": clearable("The day the next person is to leave."), "move_next": yes("When `leaves` is after the next person joins, move that day too.") }), &["vessel", "rank"]) } }), &[]) }),
        json!({ "name": "crew_document", "description": "Makes a file: a crew change `plan` of one ship or the `notice` of one change as a page to print, or the list `board`, `certificates` or `people` as an Excel sheet. The app puts it in the downloads folder.", "annotations": change,
            "inputSchema": schema(json!({ "kind": one_of(&["plan", "notice", "board", "certificates", "people"], "What to make."), "vessel": ship, "from": date("For `plan`: first day. Today when left out."), "to": date("For `plan`: last day. Three months on when left out."),
                "on": date("For `notice`: the planned day of the change. The nearest when left out."), "place": text("For `notice`: where."), "company": text("The company named on it."), "lang": one_of(&LANGS, "The language of the page. The app's when left out."),
                "text": text("For `notice`: the message. A set one when left out."), "rank": rank, "filters": schema(filters, &[]) }), &["kind"]) }),
    ];
    let mut try_out = json!({ "name": SAMPLE, "description": "`load` adds two made-up ships and 42 made-up people to look around with.", "annotations": change, "inputSchema": schema(json!({ "action": one_of(&["load"], "What to do.") }), &["action"]) });
    if outside {
        out.push(try_out);
        return out;
    }
    try_out["description"] = json!(
        "`load` adds two made-up ships and 42 made-up people to look around with. `clear` removes them, and the user approves it on a card. What the user added stays."
    );
    try_out["inputSchema"] = schema(json!({ "action": one_of(&["load", "clear"], "What to do.") }), &["action"]);
    try_out["ask"] = json!(["clear"]);
    let last = json!({ "readOnlyHint": false, "destructiveHint": true });
    out.push(json!({ "name": CARRY, "description": "Records what happened: `change` lets the people of a planned change leave and join, `sign_on` lets one planned person board, `sign_off` lets one person leave with nobody after them. The user approves it on a card.", "annotations": last, "ask": true,
        "inputSchema": schema(json!({ "action": one_of(&["change", "sign_on", "sign_off"], "What happened."), "vessel": ship, "on": date("For `change`: the planned day. The nearest when left out."),
            "stint_ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": CHANGES, "description": "For `change`: only these planned stays. For `sign_on` and `sign_off`: the one stay. From crew_rotation." },
            "date": date("The day it really happened, today at the latest. Today when left out.") }), &["action"]) }));
    out.push(json!({ "name": REMOVE, "description": "Removes a person with all their papers, one paper, a ship, a kind of paper, or the plan for somebody to join. People, ships and kinds of paper in use cannot be removed. The user approves it on a card.", "annotations": last, "ask": true,
        "inputSchema": schema(json!({ "kind": one_of(&["person", "certificate", "vessel", "type", "plan"], "What to remove."), "person": person, "vessel": ship, "type": text("The kind of paper, by name."), "id": whole("The id of the paper, or the stint_id of the plan.") }), &["kind"]) }));
    out.push(try_out);
    out
}

// ---------- in words ----------
fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

/// A message of the screen in English.
fn english(app: &App, m: &Value) -> String {
    let texts = app.env().texts;
    let value = |k: &str, v: &Value| match v {
        Value::Null => texts.t("en", "bad.open_end", &[]),
        Value::String(t) if k == "rank" && rank_at(t).is_some() => rules::short(t).to_string(),
        Value::String(t) => t.clone(),
        other => other.to_string(),
    };
    let vars: Vec<(&str, String)> = m["vars"].as_object().into_iter().flatten().map(|(k, v)| (k.as_str(), value(k, v))).collect();
    texts.t("en", m["key"].as_str().unwrap_or("error.failed"), &vars)
}

/// Why a change was refused.
fn refused(app: &App, out: &Value) -> String {
    let named = |m: &Value| m.as_object().into_iter().flatten().map(|(k, m)| format!("{k}: {}", english(app, m))).collect::<Vec<_>>().join(" ");
    let mut why = vec![];
    if out["at"].is_number() {
        why.push(format!("Entry {}:", out["at"].as_i64().unwrap_or(0) + 1));
    }
    if let Some(t) = out["said"].as_str() {
        why.push(t.to_string());
    }
    why.push(named(&out["errors"]));
    if out["conflict"].is_object() {
        why.push("It is no longer what this change is for. Read it again.".into());
    }
    if out["ask"]["kind"] == "move_next" {
        why.push(format!(
            "The next person joins on {}. Repeat with `move_next: true` to move that day too.",
            out["ask"]["next_on"].as_str().unwrap_or_default()
        ));
    }
    if out["changed"].is_array() {
        why.push("Something in it changed meanwhile. Read it again.".into());
    }
    format!("{} Nothing was saved.", why.iter().filter(|w| !w.is_empty()).cloned().collect::<Vec<_>>().join(" "))
}

/// Turns the faults of the screen, which are keys, into words.
fn plainly(app: &App, out: Rpc) -> Rpc {
    match out {
        Err(Fault(USER_ERROR, key)) if key.starts_with("error.") || key.starts_with("bad.") => {
            Err(tell(english(app, &json!({ "key": key, "vars": {} }))))
        }
        Ok(v) if v["ok"] == false => Err(tell(refused(app, &v))),
        other => other,
    }
}

/// Reads with the names of papers in English.
fn look<T>(app: &App, f: impl FnOnce(&Cx) -> Out<T>) -> Out<T> {
    let mut env = app.env();
    env.lang = "en".into();
    app.read_in(&env, f)
}

// ---------- what is meant ----------
fn vessel_of<'b>(book: &'b Book, v: &Value) -> Out<&'b Vessel> {
    let found = match v {
        Value::Number(n) => n.as_i64().and_then(|id| book.vessel(id)),
        Value::String(t) => book.vessels.iter().find(|b| plain(&b.name) == plain(t)).or_else(|| t.trim().parse().ok().and_then(|id| book.vessel(id))),
        _ => return Err(tell("`vessel` is missing.")),
    };
    found.ok_or_else(|| {
        let names: Vec<&str> = book.vessels.iter().map(|b| b.name.as_str()).take(30).collect();
        tell(format!("No such ship. Ships: {}.", if names.is_empty() { "none yet".into() } else { names.join(", ") }))
    })
}

fn person_of<'b>(book: &'b Book, v: &Value) -> Out<&'b Person> {
    let found: Vec<&Person> = match v {
        Value::Number(n) => n.as_i64().and_then(|id| book.person(id)).into_iter().collect(),
        Value::String(t) => {
            let q = plain(t);
            let code = book.people.iter().find(|p| plain(&p.code) == q);
            code.map_or_else(
                || book.people.iter().filter(|p| !q.is_empty() && (plain(&p.name) == q || plain(&p.name_en) == q)).collect(),
                |p| vec![p],
            )
        }
        _ => return Err(tell("`person` is missing.")),
    };
    match found.as_slice() {
        [p] => Ok(p),
        [] => Err(tell("No such person. Find the crew code with crew_people.")),
        many => Err(tell(format!(
            "More than one person has this name. Use the crew code: {}.",
            many.iter().take(20).map(|p| format!("{} ({})", p.code, rules::short(&p.rank))).collect::<Vec<_>>().join(", ")
        ))),
    }
}

fn rank_of(v: &Value) -> Out<Option<&'static str>> {
    match v.as_str().filter(|r| !r.is_empty()) {
        None => Ok(None),
        Some(r) => RANKS
            .iter()
            .find(|x| x.0 == r)
            .map(|x| Some(x.0))
            .ok_or_else(|| tell(format!("`rank` must be one of: {}", RANKS.map(|r| r.0).join(", ")))),
    }
}

fn day_of(args: &Value, k: &str) -> Out<Option<Day>> {
    match args[k].as_str().map(str::trim).filter(|t| !t.is_empty()) {
        None => Ok(None),
        Some(t) => day(t).map(Some).ok_or_else(|| tell(format!("`{k}` must be a day as YYYY-MM-DD."))),
    }
}

/// The kind of paper by any name it is known by.
fn type_of(x: &Cx, book: &Book, name: &str) -> Option<i64> {
    let key = words::type_key(&x.env.texts, name);
    book.types.iter().find(|t| plain(&t.name) == plain(name)).or_else(|| book.types.iter().find(|t| key.is_some_and(|k| t.key == k))).map(|t| t.id)
}

fn must_type(x: &Cx, book: &Book, name: &Value) -> Out<i64> {
    let name = name.as_str().ok_or_else(|| tell("`type` is missing."))?;
    type_of(x, book, name).ok_or_else(|| tell(format!("No such paper. Known: {}.", known_types(book))))
}

fn known_types(book: &Book) -> String {
    book.types.iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(", ")
}

/// The filters of a list, with ids in the place of names.
fn filters(x: &Cx, book: &Book, args: &Value) -> Out<Value> {
    let mut out = args.as_object().cloned().unwrap_or_default();
    rank_of(&args["rank"])?;
    day_of(args, "basis")?;
    if !args["vessel"].is_null() {
        out.insert("vessel".into(), json!(vessel_of(book, &args["vessel"])?.id));
    }
    if args["type"].as_str().is_some_and(|t| !t.is_empty()) {
        out.insert("type".into(), json!(must_type(x, book, &args["type"])?));
    }
    if let Some(n) = args["nation"].as_str() {
        out.insert("nation".into(), json!(words::country(&x.env.texts, n)));
    }
    Ok(Value::Object(out))
}

// ---------- reading ----------
fn paper(r: &Value) -> Value {
    json!({ "id": r["id"], "person": r["name"], "code": r["code"], "rank": r["rank"], "type": r["type"], "issued": r["issued"], "expires": r["expires"], "days_left": r["left"], "vessel": r["vessel"], "aboard": r["aboard"], "number": r["number"],
        "copies": items(r, "copies").iter().map(|c| &c["name"]).collect::<Vec<_>>() })
}

fn overview(app: &App) -> Rpc {
    let (today, soon) = look(app, |x| {
        let book = Book::load(x)?;
        Ok((todo::today(x)?, certs::urgent(&book).iter().map(|c| paper(&certs::row(&book, c, x.today))).collect::<Vec<_>>()))
    })?;
    let n = &today["numbers"];
    let ships: Vec<Value> = items(&today, "vessels").iter().map(|v| json!({ "id": v["id"], "name": v["name"], "seats": v["total"], "aboard": v["aboard"], "vacant": v["vacant"], "next_change": v["next"] })).collect();
    let said = format!(
        "{} aboard, {} changes within 30 days ({} with nobody to follow), {} vacant seats, {} papers run out within a month or have already.",
        n["aboard"], n["rotate"], n["alone"], n["vacant"], n["expiring"]
    );
    let result = json!({ "today": iso(app.today()), "aboard": n["aboard"], "changes_within_30_days": n["rotate"], "of_them_nobody_follows": n["alone"], "leaving_with_nobody_after_them": today["alone"], "vacant_seats": n["vacant"], "vessels": ships, "upcoming_changes": today["upcoming"], "expiring": soon.iter().take(MOST).collect::<Vec<_>>(), "expiring_total": soon.len() });
    done(said, result)
}

fn rotation(app: &App, args: &Value) -> Rpc {
    look(app, |x| {
        let book = Book::load(x)?;
        let ship = if args["vessel"].is_null() { None } else { Some(vessel_of(&book, &args["vessel"])?.id) };
        let rank = rank_of(&args["rank"])?;
        let (from, to) = (day_of(args, "from")?, day_of(args, "to")?);
        let q = plain(&s(args, "q"));
        let touches = |st: &Stint| {
            if from.is_none() && to.is_none() {
                return !st.is("done");
            }
            to.is_none_or(|t| st.on <= t) && from.is_none_or(|f| book.end(st).is_none_or(|e| e >= f))
        };
        let (mut total, mut stays, mut seats) = (0, 0, vec![]);
        for v in book.vessels.iter().filter(|v| ship.is_none_or(|id| id == v.id)) {
            for (r, seat, n) in book.seat_list(v.id).into_iter().filter(|p| rank.is_none_or(|r| r == p.0)) {
                let all = book.in_seat(v.id, r, seat);
                let mine: Vec<&Stint> = all
                    .iter()
                    .filter(|st| touches(st) && (q.is_empty() || plain(&st.name).contains(&q) || plain(&st.code).contains(&q)))
                    .copied()
                    .collect();
                if mine.is_empty() && !q.is_empty() {
                    continue;
                }
                total += 1;
                if stays >= MOST || seats.len() >= MOST {
                    continue;
                }
                stays += mine.len();
                let rows: Vec<Value> = mine
                    .iter()
                    .map(|st| {
                        let end = book.end(st);
                        let gap = end.zip(book.next(st)).map(|(e, n)| rules::between(e, n.on)).filter(|g| *g > 0);
                        json!({ "stint_id": st.id, "person": st.name, "code": st.code, "agency": st.agency, "status": st.status, "on": iso(st.on), "due": iso_or(st.due), "left_on": iso_or(st.off), "end": iso_or(end), "days_late": book.late(st), "gap_after_days": gap,
                            "followed_by": book.next(st).map(|n| &n.name) })
                    })
                    .collect();
                let vacant = book.holder(v.id, r, seat).is_none();
                let since = all.iter().rev().find(|st| st.is("done")).and_then(|st| st.off).filter(|_| vacant);
                seats.push(json!({ "vessel_id": v.id, "vessel": v.name, "rank": r, "seat": seat, "seats_of_rank": n, "vacant_now": vacant, "vacant_since": iso_or(since), "stays": rows }));
            }
        }
        done(format!("{} of {total} seats.", seats.len()), json!({ "today": iso(x.today), "seats": seats, "total_seats": total }))
    })
}

fn certificates(app: &App, args: &Value) -> Rpc {
    look(app, |x| {
        let book = Book::load(x)?;
        if args["stats"] == true {
            let all = certs::stats(x)?;
            return done(format!("Papers of {} people.", all["people"]), all);
        }
        if args["types"] == true {
            let all = certs::types(x, &book)?;
            let row = |t: &Value| json!({ "id": t["id"], "name": t["name"], "kind": t["kind"], "needed": t["needed"], "used": t["used"] });
            let rows: Vec<Value> = all.as_array().into_iter().flatten().map(row).collect();
            return done(format!("{} kinds of paper.", rows.len()), json!({ "types": rows }));
        }
        if args["id"].is_i64() {
            let c = certs::one(x, args)?;
            let mut out = paper(&c);
            out["earlier"] = items(&c, "history")
                .iter()
                .map(|h| json!({ "id": h["id"], "issued": h["issued"], "expires": h["expires"], "number": h["number"] }))
                .collect();
            return done("One paper.", out);
        }
        let (rows, basis) = certs::rows(&book, &filters(x, &book, args)?);
        let result =
            json!({ "certificates": rows.iter().take(MOST).map(paper).collect::<Vec<_>>(), "total": rows.len(), "counted_from": iso(basis) });
        done(format!("{} of {} papers.", rows.len().min(MOST), rows.len()), result)
    })
}

fn find_people(app: &App, args: &Value) -> Rpc {
    look(app, |x| {
        let book = Book::load(x)?;
        if !args["person"].is_null() {
            let p = person_of(&book, &args["person"])?;
            let mut one = people::one(x, &json!({ "id": p.id }))?;
            // The picture is no use to an assistant and is large.
            one["photo"] = json!(!one["photo"].is_null());
            return done(format!("{} ({}).", p.shown(), p.code), one);
        }
        rank_of(&args["rank"])?;
        let rows = people::rows(&book, args);
        done(
            format!("{} of {} people.", rows.len().min(MOST), rows.len()),
            json!({ "people": rows.iter().take(MOST).collect::<Vec<_>>(), "total": rows.len() }),
        )
    })
}

fn candidates(app: &App, args: &Value) -> Rpc {
    look(app, |x| {
        let book = Book::load(x)?;
        let seat = seat_of(&book, args)?;
        let on = day_of(args, "on")?.ok_or_else(|| tell("`on` is missing."))?;
        let due = day_of(args, "due")?;
        let ask = json!({ "vessel_id": seat.vessel_id, "rank": seat.rank, "seat": seat.seat, "on": iso(on), "due": due.map(iso), "any_rank": args["any_rank"] });
        let found = plan::candidates(x, &ask)?;
        let rows = items(&found, "rows");
        done(
            format!("{} people can take this seat.", rows.len()),
            json!({ "candidates": rows.iter().take(MOST).collect::<Vec<_>>(), "total": rows.len(), "assumed_end": found["end"],
                "how_to_read": "check.level: ok, warn (a paper runs out while aboard), bad (missing, or runs out before). rest_days null: has not sailed here." }),
        )
    })
}

fn seat_of(book: &Book, args: &Value) -> Out<Seat> {
    let v = vessel_of(book, &args["vessel"])?;
    let rank = rank_of(&args["rank"])?.ok_or_else(|| tell("`rank` is missing."))?;
    let seat = Seat { vessel_id: v.id, rank: rank.into(), seat: args["seat"].as_i64().unwrap_or(1) };
    if seat.there(book) { Ok(seat) } else { Err(tell(format!("{} has {} seats for {rank}.", v.name, book.seats(v.id, rank)))) }
}

// ---------- saving ----------
/// Stops a change of many at its first problem and says which one it was.
fn at(i: usize, mut out: Value) -> Value {
    out["at"] = json!(i);
    out
}

fn save_person(app: &App, args: &Value) -> Rpc {
    rank_of(&args["rank"])?;
    let out = app.write(|x| {
        let mut fields = args.clone();
        if !args["person"].is_null() {
            fields["id"] = json!(person_of(&Book::load(x)?, &args["person"])?.id);
        }
        people::save(x, &fields)
    });
    let out = plainly(app, out)?;
    done(format!("Saved {}.", out["code"].as_str().unwrap_or_default()), json!({ "id": out["id"], "code": out["code"] }))
}

fn save_certs(app: &App, args: &Value) -> Rpc {
    let all = items(args, "certificates");
    if all.is_empty() || all.len() > CERTS {
        return Err(tell(format!("`certificates` must hold 1 to {CERTS} papers.")));
    }
    let out = app.write(|x| {
        let mut saved = vec![];
        for (i, c) in all.iter().enumerate() {
            // Two lines can be about the same person, so each sees what the one before did.
            let book = Book::load(x)?;
            let mut f = Map::new();
            for k in ["id", "issued", "expires", "number"] {
                if let Some(v) = c.get(k) {
                    f.insert(k.into(), v.clone());
                }
            }
            if !c["person"].is_null() {
                f.insert("person_id".into(), json!(person_of(&book, &c["person"])?.id));
            }
            if let Some(name) = c["type"].as_str().map(str::trim).filter(|t| !t.is_empty()) {
                let kind = match type_of(x, &book, name) {
                    Some(t) => t,
                    None if args["new_type"] == true => {
                        let made = certs::save_type(x, &json!({ "name": name }))?;
                        if made["ok"] == false {
                            return Ok(at(i, made));
                        }
                        made["id"].as_i64().unwrap_or(0)
                    }
                    None => return Ok(json!({ "ok": false, "at": i, "said": format!("No kind of paper is called \"{name}\". Known: {}. With `new_type: true` it is added.", known_types(&book)) })),
                };
                f.insert("type_id".into(), json!(kind));
            }
            let mut f = Value::Object(f);
            let mut how = if c["id"].is_i64() { "changed" } else { "added" };
            let mut save = certs::save as fn(&Cx, &Value) -> Rpc;
            if let (true, Some(p), Some(t)) = (how == "added" && c["separate"] != true, f["person_id"].as_i64(), f["type_id"].as_i64()) {
                match reader::paper_of(&book, p, t, day_of(c, "expires")?, &s(c, "number")) {
                    Paper::Same => {
                        saved.push(json!({ "id": null, "how": "there already" }));
                        continue;
                    }
                    found @ (Paper::Older(id) | Paper::Twin(id)) => {
                        let why = if matches!(found, Paper::Twin(_)) {
                            "Not saved: the paper in `there` runs out on the same day and has another number. If both are held, send it again with `separate: true`."
                        } else {
                            "Not saved: the paper in `there` runs out later. To keep this one next to it all the same, send it again with `separate: true`."
                        };
                        let there = book.certs.iter().find(|c| c.id == id).map(|c| json!({ "id": c.id, "expires": iso_or(c.expires), "number": c.number }));
                        saved.push(json!({ "id": null, "how": why, "there": there }));
                        continue;
                    }
                    Paper::Renew(old) => {
                        f["id"] = json!(old);
                        (how, save) = ("renewed", certs::renew);
                    }
                    _ => {}
                }
            }
            let out = save(x, &f)?;
            if out["ok"] == false {
                return Ok(at(i, out));
            }
            saved.push(json!({ "id": out["id"], "how": how }));
        }
        Ok(json!({ "ok": true, "saved": saved }))
    });
    let out = plainly(app, out)?;
    done(format!("{} papers saved.", items(&out, "saved").iter().filter(|r| !r["id"].is_null()).count()), json!({ "saved": out["saved"] }))
}

fn save_type(app: &App, args: &Value) -> Rpc {
    let out = app.write(|x| {
        let mut f = args.clone();
        if args["type"].is_string() {
            f["id"] = json!(must_type(x, &Book::load(x)?, &args["type"])?);
        }
        certs::save_type(x, &f)
    });
    let id = plainly(app, out)?["id"].clone();
    let row = look(app, |x| {
        let all = certs::types(x, &Book::load(x)?)?;
        Ok(all.as_array().into_iter().flatten().find(|t| t["id"] == id).cloned().unwrap_or_default())
    })?;
    done(format!("Saved {}.", s(&row, "name")), json!({ "id": id, "name": row["name"], "kind": row["kind"], "needed": row["needed"] }))
}

fn save_vessel(app: &App, args: &Value) -> Rpc {
    let out = app.write(|x| {
        let mut f = args.clone();
        if !args["vessel"].is_null() {
            f["id"] = json!(vessel_of(&Book::load(x)?, &args["vessel"])?.id);
        }
        vessels::save(x, &f)
    });
    let out = plainly(app, out)?;
    let row = app.read(|x| Ok(vessels::row(&Book::load(x)?, out["id"].as_i64().unwrap_or(0))))?;
    done(format!("Saved {}.", row["name"].as_str().unwrap_or_default()), row)
}

/// Why a seat of a plan stays open.
fn nobody(item: &Value) -> String {
    let short: Vec<String> = items(item, "options")
        .iter()
        .filter(|o| o["level"] == "bad")
        .map(|o| format!("{} lacks {}", s(o, "code"), items(o, "lacks").iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")))
        .collect();
    if short.is_empty() { "Nobody fits: leave it open or look with crew_candidates.".into() } else { format!("Nobody fits: {}.", short.join("; ")) }
}

fn make_plan(app: &App, args: &Value) -> Rpc {
    if args["plan"] == true {
        let found = look(app, |x| {
            let book = Book::load(x)?;
            let ships = args["vessels"].as_array().map(|a| a.iter().map(|v| Ok(vessel_of(&book, v)?.id)).collect::<Out<Vec<i64>>>()).transpose()?;
            plan::by_rules(x, &json!({ "vessels": ships, "days": args["days"] }))
        })?;
        let groups: Vec<Value> = items(&found, "groups")
            .iter()
            .map(|g| {
                let seat = |i: &Value| {
                    json!({ "rank": i["rank"], "seat": i["seat"], "leaves": i["off_name"], "leaves_due": i["off_due"], "person": i["code"], "name": i["name"], "on": i["on"], "due": i["due"], "check": i["check"],
                        "why": if i["why"].is_null() { nobody(i) } else { english(app, &i["why"]) } })
                };
                json!({ "vessel": g["vessel"], "on": g["on"], "changes": items(g, "items").iter().map(seat).collect::<Vec<_>>() })
            })
            .collect();
        let n: usize = groups.iter().map(|g| items(g, "changes").len()).sum();
        return done(format!("{n} seats to fill. Nothing is saved yet."), json!({ "saved": false, "groups": groups }));
    }
    let all = items(args, "changes");
    if all.is_empty() || all.len() > CHANGES {
        return Err(tell(format!("Give `plan: true`, or 1 to {CHANGES} `changes`.")));
    }
    let out = app.write(|x| {
        let mut warnings = vec![];
        for (i, c) in all.iter().enumerate() {
            let book = Book::load(x)?;
            let seat = seat_of(&book, c)?;
            let holder = book.holder(seat.vessel_id, &seat.rank, seat.seat);
            let next = holder.map_or_else(|| book.in_seat(seat.vessel_id, &seat.rank, seat.seat).into_iter().find(|n| n.is("planned")), |h| book.next(h));
            let (joins, leaves) = (!c["person"].is_null() || c["on"].is_string() || c["due"].is_string(), c["leaves"].is_string());
            if !joins && !leaves {
                return Ok(json!({ "ok": false, "at": i, "said": "Give `leaves`, or `person` and `on`." }));
            }
            if leaves {
                let Some(h) = holder else { return Ok(json!({ "ok": false, "at": i, "said": "Nobody is aboard in this seat." })) };
                let out = stints::set_due(x, &json!({ "id": h.id, "due": c["leaves"], "move_next": c["move_next"] == true || c["on"].is_string() }))?;
                if out["ok"] == false {
                    return Ok(at(i, out));
                }
            }
            // The day may have moved who follows too.
            let book = Book::load(x)?;
            let (holder, next) = (holder.and_then(|h| book.stint(h.id)), next.and_then(|n| book.stint(n.id)));
            if joins {
                // What is left out stays as it was planned.
                let p = if c["person"].is_null() { next.and_then(|n| n.person_id).and_then(|p| book.person(p)) } else { Some(person_of(&book, &c["person"])?) };
                let on = day_of(c, "on")?.or(next.map(|n| n.on));
                let due = if c["due"].is_string() { day_of(c, "due")? } else { next.and_then(|n| n.due) };
                let (Some(p), Some(on)) = (p, on) else { return Ok(json!({ "ok": false, "at": i, "said": "Nobody is planned for this seat yet: give `person` and `on`." })) };
                let ask = json!({ "stint_id": holder.map(|h| h.id), "vessel_id": seat.vessel_id, "rank": seat.rank, "seat": seat.seat, "person_id": p.id, "on": iso(on), "due": due.map(iso), "next_id": next.map(|n| n.id), "force": true });
                let out = stints::set_next(x, &ask)?;
                if out["ok"] == false {
                    return Ok(at(i, out));
                }
                warnings.extend(stints::warnings(&book, p, &seat.rank, on, due));
            }
        }
        Ok(json!({ "ok": true, "warnings": warnings }))
    });
    let out = plainly(app, out)?;
    let warnings: Vec<String> = items(&out, "warnings").iter().map(|w| english(app, w)).collect();
    done(
        format!("{} changes planned.{}", all.len(), if warnings.is_empty() { "" } else { " There are warnings to tell the user." }),
        json!({ "saved": true, "warnings": warnings }),
    )
}

fn document(app: &App, args: &Value, outside: bool) -> Rpc {
    let kind = s(args, "kind");
    let mut f = args.clone();
    let made = match kind.as_str() {
        "plan" | "notice" => {
            for k in ["from", "to", "on"] {
                day_of(args, k)?;
            }
            app.read(|x| {
                let book = Book::load(x)?;
                let v = vessel_of(&book, &args["vessel"])?;
                f["vessel"] = json!(v.id);
                if kind == "notice" && !args["on"].is_string() {
                    let next = stints::groups(&book, Some(v.id))
                        .into_iter()
                        .next()
                        .ok_or_else(|| tell(format!("No change of crew is planned on {}.", v.name)))?;
                    f["on"] = next["on"].clone();
                }
                if !args["company"].is_string() {
                    f["company"] = crate::db::setting(x.c, "company")?;
                }
                Ok(())
            })?;
            if docs::preview(app, &f)?["empty"] == true {
                return Err(tell("There is no change of crew on those days, so there is nothing to print."));
            }
            docs::save(app, &f)
        }
        "board" | "certificates" | "people" => app.read(|x| {
            let book = Book::load(x)?;
            let mut given = args["filters"].as_object().cloned().unwrap_or_default();
            for k in ["vessel", "rank"] {
                if !args[k].is_null() {
                    given.insert(k.into(), args[k].clone());
                }
            }
            let what = if kind == "certificates" { "certs" } else { &kind };
            sheet::export(x, &json!({ "what": what, "filters": filters(x, &book, &Value::Object(given))? }))
        }),
        _ => return Err(tell("`kind` must be plan, notice, board, certificates or people.")),
    };
    let made = plainly(app, made)?;
    let (file, name) = (s(&made, "file"), s(&made, "name"));
    if outside {
        let path = files::inside(&app.env(), &file)?;
        return done(format!("Made {name}. Print a page from a browser."), json!({ "name": name, "paths": [path] }));
    }
    let mut out = done(format!("Made {name}."), json!({ "name": name }))?;
    out["files"] = json!([file]);
    Ok(out)
}

// ---------- what a person approves ----------
type Work = Box<dyn FnOnce(&Cx) -> Rpc>;

struct Plan {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
    work: Work,
    said: String,
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

/// What an action would do now. The card is in `lang`, the language the person reads.
fn planned(x: &Cx, name: &str, args: &Value, lang: &str) -> Out<Plan> {
    let say = |key: &str, vars: &[(&str, String)]| x.env.texts.t(lang, key, vars);
    let few = |mut all: Vec<String>| {
        let more = all.len().saturating_sub(NAMED);
        all.truncate(NAMED);
        if more > 0 {
            all.push(say("card.more", &[("n", more.to_string())]));
        }
        if all.is_empty() { say("card.nobody", &[]) } else { all.join("\n") }
    };
    let book = Book::load(x)?;
    match name {
        CARRY => carry(x, &book, args, lang, &say, &few),
        REMOVE => remove(x, &book, args, lang, &say),
        _ => {
            let (men, ships) = sample::removable(x)?;
            if men.is_empty() && ships.is_empty() {
                return Err(tell("There is no sample to remove."));
            }
            Ok(Plan {
                title: say("card.clear_sample", &[]),
                rows: vec![(say("card.which", &[]), say("card.count", &[("people", men.len().to_string()), ("vessels", ships.len().to_string())]))],
                stamp: stamp(&(men, ships)),
                work: Box::new(sample::clear),
                said: "Sample removed.".into(),
            })
        }
    }
}

type Say<'a> = &'a dyn Fn(&str, &[(&str, String)]) -> String;

fn carry(x: &Cx, book: &Book, args: &Value, lang: &str, say: Say, few: &dyn Fn(Vec<String>) -> String) -> Out<Plan> {
    let date = day_of(args, "date")?.unwrap_or(x.today);
    let ids: Vec<i64> = items(args, "stint_ids").iter().filter_map(Value::as_i64).collect();
    let who = |st: &Stint| format!("{} {}", rules::seat_name(&st.rank, st.seat, st.vessel_id.map_or(1, |v| book.seats(v, &st.rank))), st.name);
    let action = s(args, "action");
    let (title, vessel, off, on, work): (&str, String, Vec<&Stint>, Vec<&Stint>, Work) = match action.as_str() {
        "change" => {
            let come: Vec<&Stint> = if ids.is_empty() {
                let v = vessel_of(book, &args["vessel"])?;
                let plans = stints::groups(book, Some(v.id));
                let day = day_of(args, "on")?.map(iso);
                let group = plans
                    .iter()
                    .find(|g| day.as_ref().is_none_or(|d| g["on"] == json!(d)))
                    .ok_or_else(|| tell(format!("No change of crew is planned on {} for that day.", v.name)))?;
                items(group, "items").iter().filter_map(|i| book.stint(i["stint_id"].as_i64()?)).collect()
            } else {
                ids.iter()
                    .map(|id| {
                        book.stint(*id).filter(|st| st.is("planned")).ok_or_else(|| tell(format!("{id} is not a planned stay. Nothing was done.")))
                    })
                    .collect::<Out<_>>()?
            };
            if come.iter().any(|st| st.vessel_id != come[0].vessel_id) {
                return Err(tell("`stint_ids` must be of one ship."));
            }
            let leave: Vec<&Stint> = come.iter().filter_map(|n| book.prev(n)).filter(|p| p.is("aboard")).collect();
            let rows: Vec<Value> = come
                .iter()
                .map(|n| json!({ "stint_id": n.id, "rev": n.rev, "prev_rev": book.prev(n).filter(|p| p.is("aboard")).map(|p| p.rev) }))
                .collect();
            let ask = json!({ "date": iso(date), "items": rows });
            ("card.carry", come[0].vessel.clone(), leave, come, Box::new(move |x| stints::carry_out(x, &ask)))
        }
        "sign_on" | "sign_off" => {
            let on = action == "sign_on";
            let [id] = ids.as_slice() else { return Err(tell("`stint_ids` must hold the one stay.")) };
            let st = book
                .stint(*id)
                .filter(|st| st.is(if on { "planned" } else { "aboard" }))
                .ok_or_else(|| tell(if on { "This is not a planned stay." } else { "This person is not aboard." }))?;
            let ask = json!({ "id": st.id, "rev": st.rev, "date": iso(date) });
            let work: Work = Box::new(move |x| if on { stints::sign_on(x, &ask) } else { stints::sign_off(x, &ask) });
            if on {
                ("card.turn_on", st.vessel.clone(), vec![], vec![st], work)
            } else {
                ("card.turn_off", st.vessel.clone(), vec![st], vec![], work)
            }
        }
        _ => return Err(tell("`action` must be change, sign_on or sign_off.")),
    };
    let touched: Vec<(i64, i64)> = off.iter().chain(&on).map(|st| (st.id, st.rev)).collect();
    let mut rows = vec![(say("card.vessel", &[]), vessel), (say("card.date", &[]), shown(date, lang))];
    let names = |all: &[&Stint]| few(all.iter().map(|st| who(st)).collect());
    if action != "sign_on" {
        rows.push((say("card.off", &[]), names(&off)));
    }
    if action != "sign_off" {
        rows.push((say("card.on", &[]), names(&on)));
    }
    Ok(Plan {
        title: say(title, &[]),
        rows,
        stamp: stamp(&(action, iso(date), touched)),
        work,
        said: format!("{} left, {} joined on {}.", off.len(), on.len(), iso(date)),
    })
}

fn remove(x: &Cx, book: &Book, args: &Value, lang: &str, say: Say) -> Out<Plan> {
    let id = || args["id"].as_i64().ok_or_else(|| tell("`id` is missing."));
    let with =
        |certs: usize, copies: usize| (say("card.with", &[]), say("card.with_text", &[("certs", certs.to_string()), ("copies", copies.to_string())]));
    let kind = s(args, "kind");
    let (title, rows, stamp_of, work): (&str, Vec<(String, String)>, Vec<i64>, Work) = match kind.as_str() {
        "person" => {
            let p = person_of(book, &args["person"])?;
            let (n, copies) = people::with(book, p.id);
            let ask = json!({ "id": p.id, "rev": p.rev });
            let rows = vec![(say("card.which", &[]), format!("{} ({}, {})", p.shown(), p.code, rules::short(&p.rank))), with(n, copies)];
            ("card.remove_person", rows, vec![p.id, p.rev, n as i64, copies as i64], Box::new(move |x| people::delete(x, &ask)))
        }
        "certificate" => {
            let c =
                book.certs.iter().find(|c| Some(c.id) == args["id"].as_i64()).ok_or_else(|| id().err().unwrap_or_else(|| tell("No such paper.")))?;
            let name = crate::book::type_name(x, lang, book.cert_type(c.type_id).map_or("", |t| &t.key), book.type_name(c.type_id));
            let until = c.expires.map_or_else(String::new, |e| format!(" ~ {}", shown(e, lang)));
            let who = book.person(c.person_id).map_or("", |p| p.shown());
            let copies = book.copy_count(c.id);
            let ask = json!({ "id": c.id, "rev": c.rev });
            let mut rows = vec![(say("card.which", &[]), format!("{who}, {name} {}{until}", c.number))];
            if copies > 0 {
                rows.push(with(0, copies));
            }
            ("card.remove_cert", rows, vec![c.id, c.rev, copies as i64], Box::new(move |x| certs::delete(x, &ask)))
        }
        "vessel" => {
            let v = vessel_of(book, &args["vessel"])?;
            let ask = json!({ "id": v.id, "rev": v.rev });
            ("card.remove_vessel", vec![(say("card.which", &[]), v.name.clone())], vec![v.id, v.rev], Box::new(move |x| vessels::delete(x, &ask)))
        }
        "type" => {
            let t = book.cert_type(must_type(x, book, &args["type"])?).ok_or_else(|| tell("No such paper."))?;
            let ask = json!({ "id": t.id, "rev": t.rev });
            ("card.remove_type", vec![(say("card.which", &[]), t.name.clone())], vec![t.id, t.rev], Box::new(move |x| certs::delete_type(x, &ask)))
        }
        "plan" => {
            let st = book.stint(id()?).filter(|st| st.is("planned")).ok_or_else(|| tell("This is not a planned stay."))?;
            let ask = json!({ "id": st.id, "rev": st.rev });
            let which = format!("{}, {} {}, {}", st.vessel, rules::short(&st.rank), st.name, shown(st.on, lang));
            ("card.remove_plan", vec![(say("card.which", &[]), which)], vec![st.id, st.rev], Box::new(move |x| stints::clear_next(x, &ask)))
        }
        _ => return Err(tell("`kind` must be person, certificate, vessel, type or plan.")),
    };
    Ok(Plan { title: say(title, &[]), rows, stamp: stamp(&(kind, stamp_of)), work, said: "Removed.".into() })
}

fn asks(name: &str, args: &Value) -> bool {
    [CARRY, REMOVE].contains(&name) || (name == SAMPLE && args["action"] == "clear")
}

fn approved(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    if outside {
        return Err(tell(format!("`{name}` works only in a conversation inside the app, where the user can approve it")));
    }
    let given = given.filter(|g| !g.is_null());
    let mut said = String::new();
    let out = app.write(|x| {
        let plan = planned(x, name, args, "en")?;
        if given != Some(&json!(plan.stamp)) {
            return Err(tell(if given.is_some() {
                "What this would do changed after the user approved it, so nothing was done. Call it again to show a new card."
            } else {
                "This needs the user's approval on a card in the app. Nothing was done."
            }));
        }
        said = plan.said;
        (plan.work)(x)
    });
    plainly(app, out)?;
    done(said, json!({ "done": true }))
}

/// What the person reads before allowing a call. What could not be done gets no card.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    if !asks(name, args) {
        return Err(tell(format!("`{name}` shows no card")));
    }
    let tried = app.read(|x| {
        let plan = planned(x, name, args, lang)?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        // Nothing read from here is kept, so the work can be tried.
        let out = (plan.work)(x)?;
        Ok(if out["ok"] == false { out } else { json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }) })
    });
    plainly(app, tried)
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let empty = json!({});
    let args = if args.is_object() { args } else { &empty };
    if asks(name, args) {
        return approved(app, name, args, stamp, outside);
    }
    let out = match name {
        "crew_overview" => overview(app),
        "crew_rotation" => rotation(app, args),
        "crew_certificates" => certificates(app, args),
        "crew_people" => find_people(app, args),
        "crew_candidates" => candidates(app, args),
        "crew_save_person" => save_person(app, args),
        "crew_save_certificates" => save_certs(app, args),
        "crew_save_type" => save_type(app, args),
        "crew_save_vessel" => save_vessel(app, args),
        "crew_plan" => make_plan(app, args),
        "crew_document" => document(app, args, outside),
        SAMPLE if args["action"] == "load" => {
            let out = app.write(sample::load)?;
            let n = out["people"].as_i64().unwrap_or(0);
            done(
                if n > 0 { "Sample added. The ships and people are made up." } else { "The sample is there already." },
                json!({ "people": n, "vessels": out["vessels"] }),
            )
        }
        SAMPLE => Err(tell("`action` must be load or clear.")),
        _ => Err(tell(format!("unknown tool: {name}"))),
    };
    plainly(app, out)
}
