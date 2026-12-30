//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back shows a card first. The card
//! and the work are one plan, made again when it runs: when what it would touch is no longer what the card showed, nothing happens.
use crate::app::{App, clip, fields};
use crate::dates::{self, Day};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, s};
use crate::store::{Booking, Cert, Change, Item, Rec, get, rows};
use crate::view::{Book, REASONS, Scope};
use crate::work::{self, Reach};
use crate::{notices, plan, rules, sample, writer};
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

const LOOK: &str = "class_surveys_look";
const SAVE: &str = "class_surveys_save";
const EDIT: &str = "class_surveys_edit";
const LINES: usize = 200;
const MOST: usize = 100;
/// Records named on a card.
const NAMED: usize = 5;
const SHOWN: usize = 600;

const WHATS: [&str; 10] = [
    "overview",
    "vessels",
    "vessel",
    "items",
    "certificates",
    "bookings",
    "ports",
    "plan",
    "notices",
    "settings",
];
const RECORDS: [&str; 6] = ["vessel", "cert", "item", "port", "fleet", "booking"];

/// One action of `class_surveys_edit`.
struct Act {
    name: &'static str,
    does: &'static str,
    /// A person approves it on a card.
    asks: bool,
}

const ACTS: [Act; 10] = [
    Act {
        name: "complete",
        does: "Records surveys as done. Needs `item` with `date`, or `booking` with `date` (all its items) or `items` (one by one; items left out go back to not booked). A renewal also takes `cert`, the new certificate; without it the item waits for the new certificate.",
        asks: false,
    },
    Act {
        name: "set_status",
        does: "Moves a booking to `status`. A canceled one can go back to requested. Use `complete` when it is finished.",
        asks: false,
    },
    Act {
        name: "write_letter",
        does: "Puts the letter to the class office in `booking`: your `subject` and `body`, or without them one written from the data in `lang` (default English). Refused when the person edited the letter. Nothing is sent.",
        asks: false,
    },
    Act {
        name: "write_prep",
        does: "Adds `lines` to the crew's checklist of `booking`, or without them the usual ones for its surveys. Lines already there stay.",
        asks: false,
    },
    Act {
        name: "export",
        does: "Makes a ZIP of `certs` with their files and a list, or only the list as CSV (`format`).",
        asks: false,
    },
    Act {
        name: "set_settings",
        does: "Changes the fields given in `settings`.",
        asks: false,
    },
    Act {
        name: "delete",
        does: "Deletes the records `ids` of kind `what`. A vessel takes its certificates, items, ports, bookings and files with it.",
        asks: true,
    },
    Act {
        name: "replace_letter",
        does: "Replaces a letter the person edited with your `subject` and `body` in `booking`.",
        asks: true,
    },
    Act {
        name: "load_sample",
        does: "Adds a made-up fleet to look around.",
        asks: false,
    },
    Act {
        name: "clear_sample",
        does: "Deletes the made-up fleet and whatever was added to its vessels.",
        asks: true,
    },
];

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn field(kind: &str, about: &str) -> Value {
    if about.is_empty() {
        json!({ "type": kind })
    } else {
        json!({ "type": kind, "description": about })
    }
}

fn text(about: &str) -> Value {
    field("string", about)
}

fn day(about: &str) -> Value {
    text(format!("YYYY-MM-DD. {about}").trim_end())
}

fn number(about: &str) -> Value {
    field("integer", about)
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    vec![look_tool(), save_tool(), edit_tool(outside)]
}

fn look_tool() -> Value {
    json!({
        "name": LOOK, "annotations": { "readOnlyHint": true },
        "description": "Reads the class surveys, audits and certificates of the user's vessels. All dates and states are computed here: use them, do not compute your own. \
    States: overdue, soon (due within the days set, default 30), due (the window is open), later, none (no date). `windows` are the days it can be done on: with two of them, not between them. `left` in a record is the days until it is due.\n\
    `what`: overview (counts and the most urgent), vessels, vessel (one, by `id`), items (surveys still to do, the most urgent first), certificates, bookings, ports (coming port calls), plan (what one vessel, `id`, can have done in one visit, and its ports compared), notices, settings. \
    With `id`, items, certificates and bookings give that one record in full, with the `rev` needed to change it. Lists hold 200 rows; the result's `left` counts the rest, read them with `offset`.",
        "inputSchema": schema(json!({
            "what": { "type": "string", "enum": WHATS },
            "id": { "type": ["integer", "string"], "description": "Of the record. `company` as a vessel is the company itself." },
            "fleet": number("Only the vessels of this fleet. Fleets are in overview."),
            "state": { "type": "string", "enum": rules::STATES, "description": "For vessels, items and certificates." },
            "status": { "type": "string", "enum": ["requested", "ongoing", "done", "canceled"], "description": "For bookings." },
            "from": day("For items by due day, certificates by expiry, bookings by visit day, ports by stay."),
            "to": day(""),
            "old": { "type": "boolean", "description": "Also replaced certificates." },
            "offset": { "type": "integer", "minimum": 0 }
        }), &["what"])
    })
}

fn cert_fields() -> Value {
    json!({
        "issued": day(""), "expires": day("Without it the usual term is used."), "number": text(""), "issuer": text("")
    })
}

fn row_fields() -> Value {
    let kinds: Vec<&str> = rules::KINDS.iter().map(|k| k.code).collect();
    let ids = |about: &str| json!({ "type": "array", "items": { "type": "integer" }, "description": about });
    let past = json!({ "key": text("From `past` of the saved certificate, such as annual:2."), "done_on": day("") });
    let fields = [
        ("what", json!({ "type": "string", "enum": RECORDS })),
        (
            "id",
            number("Of the record to change. Without it a new one is added."),
        ),
        ("rev", number("Of the record as you read it.")),
        (
            "vessel",
            json!({ "type": ["integer", "string"], "description": "Id, or `company` for the company itself." }),
        ),
        (
            "vessel_name",
            text("Instead of `vessel`: the exact name, also of a vessel in an earlier row."),
        ),
        ("name", text("")),
        ("imo", text("7 digits.")),
        (
            "kind",
            text(&format!(
                "vessel: {}. cert: {}. item: bottom, other.",
                rules::VESSEL_KINDS.join(", "),
                kinds.join(", ")
            )),
        ),
        ("class", text("The class society.")),
        ("flag", text("")),
        ("built", day("")),
        ("gt", number("Gross tonnage.")),
        ("note", text("")),
        ("custom", text("")),
        (
            "form",
            json!({ "type": "string", "enum": rules::FORMS, "description": "`none` has no expiry. Default by kind." }),
        ),
        ("number", text("")),
        ("issuer", text("")),
        ("issued", day("")),
        ("expires", day("")),
        (
            "cycle",
            day("Start of the five years, only for a certificate shorter than that."),
        ),
        ("extended", day("Only when the flag state extended it.")),
        (
            "past",
            json!({ "type": "array", "items": schema(past, &["key", "done_on"]) }),
        ),
        ("last_on", day("Last done.")),
        ("opens", day("")),
        ("due", day("")),
        ("repeat", number("Months until the next one, 1 to 120.")),
        ("port", text("")),
        ("arrive", day("")),
        ("depart", day("")),
        ("vessels", ids("Vessel ids.")),
        ("items", ids("Item ids.")),
        ("office", text("")),
        ("attend", day("The surveyor's visit.")),
        ("attend_end", day("")),
        ("time", text("HH:MM")),
        ("mail_to", text("")),
    ];
    Value::Object(
        fields
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

fn save_tool() -> Value {
    json!({
        "name": SAVE, "annotations": { "readOnlyHint": false, "destructiveHint": false },
        "description": "Adds or changes vessels, certificates, survey items, port calls, fleets and bookings. 1 to 100 rows, all saved or none. Also for certificates read from a photo in the conversation: copy only what is printed and leave out what you cannot read. \
    To change a record give its `id` and the `rev` you read, and only the fields that change; a stale `rev` is refused with the current record. \
    Certificates bring their own survey items: do not add those yourself. A booking here is only a record, nothing is sent to the class society. \
    Fields by `what`:\n\
    - vessel: name, imo, kind, class, flag, built, gt, note\n\
    - cert: vessel (`company` holds only the kinds doc and other), kind, custom (name, when kind is other), form, number, issuer, issued, expires, cycle, extended, note, past (days of surveys done before)\n\
    - item: vessel, kind (bottom or other), name, last_on, opens, due, repeat\n\
    - port: vessel, port, arrive, depart, note\n\
    - fleet: name, vessels\n\
    - booking: vessel, items, office, port, arrive, depart, attend, attend_end, time, mail_to, note",
        "inputSchema": schema(json!({
            "rows": { "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(row_fields(), &["what"]) },
            "sure": { "type": "boolean", "description": "Only after the user agreed to what an earlier call asked." }
        }), &["rows"])
    })
}

fn edit_tool(outside: bool) -> Value {
    let acts: Vec<&Act> = ACTS.iter().filter(|a| !outside || !a.asks).collect();
    let line = |a: &&Act| {
        let card = if a.asks {
            " The user approves it on a card."
        } else {
            ""
        };
        format!("- `{}`: {}{card}", a.name, a.does)
    };
    let mut cert = cert_fields();
    cert["later"] =
        json!({ "type": "boolean", "description": "The new certificate is not here yet." });
    let mut props = json!({
        "action": { "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() },
        "booking": number("Booking id."),
        "item": number("Item id."),
        "date": day("The day it was done, not after today."),
        "cert": schema(cert.clone(), &[]),
        "items": { "type": "array", "items": schema(json!({ "id": number(""), "date": day(""), "cert": schema(cert, &[]) }), &["id"]) },
        "status": { "type": "string", "enum": ["requested", "ongoing", "canceled"] },
        "lang": { "type": "string", "enum": crate::LANGS },
        "subject": text(""), "body": text(""),
        "lines": { "type": "array", "items": { "type": "string" }, "maxItems": MOST },
        "certs": { "type": "array", "items": { "type": "integer" }, "description": "Certificate ids, in the order to show." },
        "format": { "type": "string", "enum": ["zip", "csv"] },
        "to": { "type": "string", "enum": ["charterer", "port", "flag", "insurer", "other"] },
        "recipient": text(""), "title": text(""),
        "settings": schema(settings_fields(), &[])
    });
    if !outside {
        props["what"] = json!({ "type": "string", "enum": RECORDS });
        props["ids"] = json!({ "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST });
    }
    let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
    let mut edit = json!({
        "name": EDIT, "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() },
        "description": format!("Works on what is already there.\n{}", acts.iter().map(line).collect::<Vec<_>>().join("\n")),
        "inputSchema": schema(props, &["action"])
    });
    if !asking.is_empty() {
        edit["ask"] = json!(asking);
    }
    edit
}

fn settings_fields() -> Value {
    let mut out = json!({
        "soon": number("Days before the due day that count as soon, 1 to 180."),
        "notify": { "type": "boolean", "description": "Any notices at all." },
        "before": { "type": "array", "items": { "type": "integer" }, "maxItems": 8, "description": "Days before the due day to tell, 1 to 365." },
        "at": text("HH:MM, when the notices of the day come."),
        "fleet": { "type": ["integer", "null"], "description": "Only notices of this fleet." },
        "company": text("The company's name.")
    });
    for (why, does) in REASONS.iter().zip([
        "a window opens",
        "due soon",
        "overdue",
        "a visit is tomorrow",
        "a visit day has passed",
        "several can be done in one port",
    ]) {
        out[*why] = json!({ "type": "boolean", "description": format!("Tell when {does}.") });
    }
    out
}

// ---------- answers ----------
fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": slim(result) }))
}

/// Without what is empty, which an assistant would only pay for.
fn slim(v: Value) -> Value {
    match v {
        Value::Object(m) => {
            let kept = m.into_iter().map(|(k, v)| (k, slim(v)));
            Value::Object(
                kept.filter(|(_, v)| !v.is_null() && *v != "" && *v != false)
                    .collect::<Map<_, _>>(),
            )
        }
        Value::Array(a) => Value::Array(a.into_iter().map(slim).collect()),
        v => v,
    }
}

/// The keys the screen shows, in English words where there are any.
fn words(app: &App, key: &str) -> String {
    let said = app.env().texts.t("en", key, &[]);
    if said == key {
        key.to_string()
    } else {
        format!("{said} ({key})")
    }
}

/// A key of the screen's own words becomes a sentence; anything else is one already.
fn plain(app: &App, e: Fault) -> Fault {
    let is_key = ["error.", "bad."].iter().any(|p| e.1.starts_with(p)) && !e.1.contains(' ');
    if is_key {
        Fault(e.0, words(app, &e.1))
    } else {
        e
    }
}

/// Why nothing was saved. None when it was.
fn refusal(app: &App, out: &Value) -> Option<String> {
    let mut lines = vec![];
    for b in out["bad"].as_array().into_iter().flatten() {
        let item = b["item"]
            .as_i64()
            .map(|i| format!("item {i}, "))
            .unwrap_or_default();
        let (field, key) = (
            b["field"].as_str().unwrap_or("row"),
            b["key"].as_str().unwrap_or_default(),
        );
        lines.push(format!("{item}`{field}`: {}", words(app, key)));
    }
    for a in out["ask"].as_array().into_iter().flatten() {
        lines.push(format!(
            "{} Ask the user, and send it again with `sure`: true when they agree.",
            words(app, a["key"].as_str().unwrap_or_default())
        ));
    }
    if out["conflict"]["gone"] == true {
        lines.push("the record, or its vessel, was deleted".into());
    } else if !out["conflict"].is_null() {
        lines.push(format!(
            "`rev` is not the current one. It is now: {}",
            slim(out["conflict"]["now"].clone())
        ));
    }
    if let Some(names) = out["taken"].as_array() {
        let names: Vec<&str> = names.iter().filter_map(Value::as_str).collect();
        lines.push(format!(
            "already in another open booking: {} (items {})",
            names.join(", "),
            out["taken_ids"]
        ));
    }
    (!lines.is_empty()).then(|| lines.join("; "))
}

fn settled(app: &App, out: Value) -> Rpc {
    match refusal(app, &out) {
        Some(why) => Err(tell(format!("Nothing was changed: {why}"))),
        None => Ok(out),
    }
}

// ---------- reading ----------
struct Filter {
    scope: Scope,
    state: Option<String>,
    from: Option<Day>,
    to: Option<Day>,
}

impl Filter {
    fn of(b: &Book, args: &Value) -> Out<Self> {
        let day = |k: &str| match &args[k] {
            Value::Null => Ok(None),
            v => v
                .as_str()
                .and_then(dates::read)
                .map(Some)
                .ok_or_else(|| tell(format!("`{k}` must be a day, YYYY-MM-DD"))),
        };
        let fleet = match &args["fleet"] {
            Value::Null => None,
            v => Some(
                v.as_i64()
                    .filter(|f| b.fleets.iter().any(|x| x.id == *f))
                    .ok_or_else(|| tell("There is no such fleet. The fleets are in `overview`."))?,
            ),
        };
        let state = args["state"].as_str().map(String::from);
        if state
            .as_ref()
            .is_some_and(|s| !rules::STATES.contains(&s.as_str()))
        {
            return Err(tell(format!(
                "`state` must be one of: {}",
                rules::STATES.join(", ")
            )));
        }
        Ok(Filter {
            scope: b.scope(fleet),
            state,
            from: day("from")?,
            to: day("to")?,
        })
    }

    fn state(&self, state: &str) -> bool {
        self.state.as_ref().is_none_or(|s| s == state)
    }

    fn days(&self, from: Option<Day>, to: Option<Day>) -> bool {
        self.from.is_none_or(|f| to.is_some_and(|d| d >= f))
            && self.to.is_none_or(|t| from.is_some_and(|d| d <= t))
    }
}

fn look(app: &App, args: &Value) -> Rpc {
    let what = s(args, "what");
    app.look(|c, b| {
        let f = Filter::of(b, args)?;
        let id = args["id"].as_i64();
        let need = || id.ok_or_else(|| tell("`id` is required"));
        let company = args["id"] == "company";
        let full = match (&*what, id) {
            ("overview", _) => {
                let mut out = b.home(args["fleet"].as_i64());
                let all = b.shell(notices::unread(c, b)?);
                for k in ["today", "company", "fleets", "unread", "sample", "rev"] {
                    out[k] = all[k].clone();
                }
                return done(format!("{} vessels.", out["total"]), out);
            }
            ("vessel", _) => Some(b.vessel(if company { None } else { Some(need()?) })?),
            ("plan", _) => Some(plan::json(b, if company { None } else { Some(need()?) })?),
            ("settings", _) => Some(b.prefs.json()),
            ("items", Some(id)) => Some(b.item(id)?),
            ("certificates", Some(id)) => Some(b.cert(id)?),
            ("bookings", Some(id)) => Some(b.booking_full(b.bookings.get(&id).ok_or_else(|| crate::rpc::user("error.gone"))?)),
            _ => None,
        };
        if let Some(mut out) = full {
            out["today"] = json!(dates::write(b.today));
            return done(format!("Read the {what}."), out);
        }
        let rows: Vec<Value> = match &*what {
            "vessels" => {
                let list = b.vessels_in(&f.scope);
                list.into_iter().filter(|v| f.state(b.owner_state(Some(v.id)))).map(|v| b.vessel_row(v)).collect()
            }
            "items" => {
                let mut list = if args["fleet"].is_null() { b.left(None) } else { vec![] };
                for v in b.vessels_in(&f.scope) {
                    list.extend(b.left(Some(v.id)));
                }
                list.retain(|i| f.state(b.state(i)) && f.days(i.due, i.due));
                list.sort_by_key(|i| (rules::rank(b.state(i)), i.due, i.id));
                b.items_json(&list)
            }
            "certificates" => {
                let list = b.certs_in(&f.scope, args["old"] == true);
                let kept = list.into_iter().filter(|c| f.days(c.extended.or(c.expires), c.extended.or(c.expires)));
                kept.map(|c| b.cert_json(c)).filter(|c| f.state(c["state"].as_str().unwrap_or_default())).collect()
            }
            "bookings" => {
                let list = b.bookings_in(&f.scope);
                let of = |k: &&Booking| args["status"].is_null() || args["status"] == *k.status;
                list.into_iter().filter(of).filter(|k| f.days(k.attend, k.attend_end.or(k.attend))).map(|k| b.booking_json(k)).collect()
            }
            "ports" => {
                let list = b.ports.iter().filter(|p| f.scope.has(Some(p.vessel)) && f.days(Some(p.arrive), Some(p.depart)));
                list.map(|p| {
                    let mut out = b.port_json(p);
                    out["vessel_name"] = json!(b.owner_name(Some(p.vessel)));
                    out
                })
                .collect()
            }
            "notices" => notices::list(c, b)?,
            _ => return Err(tell(format!("`what` must be one of: {}", WHATS.join(", ")))),
        };
        let skip = args["offset"].as_u64().unwrap_or(0) as usize;
        let total = rows.len();
        let page: Vec<Value> = rows.into_iter().skip(skip).take(LINES).collect();
        let left = total.saturating_sub(skip + page.len());
        done(format!("{total} {what}."), json!({ "today": dates::write(b.today), "rev": b.rev, "total": total, "rows": page, "left": left }))
    })
}

// ---------- saving ----------
/// Whose record it is, when it is given by name.
fn by_name(x: &Change, row: &mut Value) -> Out<()> {
    let name = s(row, "vessel_name");
    if name.is_empty() || !row["vessel"].is_null() {
        return Ok(());
    }
    let same = |v: &crate::store::Vessel| v.name.to_lowercase() == name.to_lowercase();
    let mut found = rows::<crate::store::Vessel>(x.c, "", [])?
        .into_iter()
        .filter(same);
    match (found.next(), found.next()) {
        (Some(v), None) => row["vessel"] = json!(v.id),
        (Some(_), Some(_)) => {
            return Err(tell(format!(
                "Several vessels are called {name}: use `vessel` with an id"
            )));
        }
        _ => {
            return Err(tell(format!(
                "There is no vessel called {name}: add it in an earlier row"
            )));
        }
    }
    Ok(())
}

/// The same paper read twice is not added twice.
fn known_cert(x: &Change, row: &Value) -> Out<Option<i64>> {
    let number = s(row, "number");
    if !row["id"].is_null() || number.is_empty() {
        return Ok(None);
    }
    let list: Vec<Cert> = rows(
        x.c,
        "WHERE vessel_id IS ?1 AND kind IS ?2 AND expires IS ?3",
        rusqlite::params![
            row["vessel"].as_i64(),
            row["kind"].as_str(),
            row["expires"].as_str()
        ],
    )?;
    Ok(list.into_iter().find(|c| c.number == number).map(|c| c.id))
}

fn save_row(x: &Change, what: &str, row: &Value) -> Rpc {
    match what {
        "vessel" => work::vessel(x, row),
        "cert" => match known_cert(x, row)? {
            Some(id) => Ok(json!({ "id": id, "same": true })),
            None => work::cert(x, row),
        },
        "item" => work::item(x, row),
        "port" => work::port(x, row),
        "fleet" => work::fleet(x, row),
        "booking" => work::booking(x, row),
        _ => Err(tell(format!(
            "`what` must be one of: {}",
            RECORDS.join(", ")
        ))),
    }
}

fn save(app: &App, args: &Value) -> Rpc {
    let list = args["rows"].as_array().map_or(&[][..], |r| r);
    if list.is_empty() || list.len() > MOST {
        return Err(tell(format!("`rows` must hold 1 to {MOST} records")));
    }
    let out = app.write(|x| {
        let (mut wrong, mut saved) = (vec![], vec![]);
        for (n, row) in list.iter().enumerate() {
            let mut row = fields(row).clone();
            let what = s(&row, "what");
            let at = |why: String| format!("row {}: {why}", n + 1);
            let made = by_name(x, &mut row).and_then(|()| {
                row["sure"] = json!(args["sure"] == true);
                save_row(x, &what, &row)
            });
            let made = match made {
                Ok(made) => made,
                Err(e) if e.1 == "error.storage" => return Err(e),
                Err(e) => {
                    wrong.push(at(plain(app, e).1));
                    continue;
                }
            };
            if let Some(why) = refusal(app, &made) {
                wrong.push(at(why));
                continue;
            }
            saved.push(json!({ "what": what, "id": made["id"], "same": made["same"], "flag_changed": made["flag_changed"] }));
        }
        if !wrong.is_empty() {
            return Err(tell(format!("Nothing was saved.\n{}", wrong.join("\n"))));
        }
        let b = x.book()?;
        for one in saved.iter_mut().filter(|o| o["what"] == "cert") {
            let id = one["id"].as_i64().unwrap_or(0);
            let brief = |i: &Value| json!({ "id": i["id"], "name": i["name"], "windows": i["windows"], "due": i["due"], "state": i["state"] });
            one["items"] = b.cert_left(id).iter().map(brief).collect();
            one["past"] = b.past(id).iter().map(|p| json!({ "key": p["key"], "name": p["name"], "windows": p["windows"] })).collect();
        }
        Ok(json!({ "saved": saved }))
    })?;
    let past = out["saved"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|o| o["past"].as_array().is_some_and(|p| !p.is_empty()));
    let ask = if past {
        " `past` lists surveys whose window had closed already and that have no day: ask the user when they were done."
    } else {
        ""
    };
    done(format!("{} saved.{ask}", list.len()), out)
}

// ---------- the other actions ----------
fn rev_of<T: Rec>(app: &App, id: i64, what: &str) -> Out<i64> {
    let found = get::<T>(&app.db()?, id)?;
    found
        .map(|f| f.rev())
        .ok_or_else(|| tell(format!("There is no {what} {id}")))
}

fn needed(args: &Value, k: &str) -> Out<i64> {
    args[k]
        .as_i64()
        .ok_or_else(|| tell(format!("`{k}` is required")))
}

/// The new certificate of a renewal: its usual end when none is given, and nothing at all when it is not here yet.
fn new_cert(x: &Change, item: i64, date: &Value, cert: &Value) -> Rpc {
    if !cert.is_object() || cert["later"] == true {
        return Ok(json!("later"));
    }
    let mut cert = cert.clone();
    if cert["expires"].is_null() {
        cert["expires"] =
            work::complete_preview(x, &json!({ "item": item, "date": date }))?["expires"].clone();
    }
    Ok(cert)
}

fn complete(app: &App, args: &Value) -> Rpc {
    if let Some(id) = args["item"].as_i64() {
        let rev = rev_of::<Item>(app, id, "item")?;
        let out = app.write(|x| {
            let cert = new_cert(x, id, &args["date"], &args["cert"])?;
            work::complete(
                x,
                &json!({ "id": id, "rev": rev, "date": args["date"], "cert": cert }),
            )
        })?;
        return done("Recorded.", settled(app, out)?);
    }
    let id = args["booking"]
        .as_i64()
        .ok_or_else(|| tell("`item` or `booking` is required"))?;
    let rev = rev_of::<Booking>(app, id, "booking")?;
    let given = args["items"].as_array().filter(|l| !l.is_empty());
    let out = app.write(|x| {
        let b = x.book()?;
        let mut items = vec![];
        for i in b.booking_items(id) {
            let one = given.map(|l| l.iter().find(|g| g["id"].as_i64() == Some(i.id)));
            let (took, date, cert) = match one {
                None => (true, &args["date"], &args["cert"]),
                Some(None) => (false, &Value::Null, &Value::Null),
                Some(Some(g)) => (true, if g["date"].is_null() { &args["date"] } else { &g["date"] }, &g["cert"]),
            };
            items.push(json!({ "id": i.id, "took": took, "date": date, "cert": new_cert(x, i.id, date, cert)? }));
        }
        work::booking_complete(x, &json!({ "id": id, "rev": rev, "items": items }))
    })?;
    done("Recorded. The booking is done.", settled(app, out)?)
}

/// The booking and what its letter is written from, read at one moment.
fn booking_facts(app: &App, id: i64) -> Out<(Booking, Value)> {
    app.look(|_, b| {
        let k = b
            .bookings
            .get(&id)
            .ok_or_else(|| tell(format!("There is no booking {id}")))?;
        let mut draft = b.booking_json(k);
        draft["items"] = b.booking_items(id).iter().map(|i| json!(i.id)).collect();
        Ok((k.clone(), b.facts(&draft)?))
    })
}

fn write_letter(app: &App, args: &Value) -> Rpc {
    let id = needed(args, "booking")?;
    let (booking, facts) = booking_facts(app, id)?;
    if booking.letter_edited && !booking.body.is_empty() {
        return Err(tell(
            "The user edited this letter, so it was left alone. `replace_letter` inside the app asks them on a card.",
        ));
    }
    let lang = args["lang"]
        .as_str()
        .unwrap_or(&booking.letter_lang)
        .to_string();
    let (subject, body) = (s(args, "subject"), s(args, "body"));
    let letter = if subject.is_empty() || body.is_empty() {
        writer::letter(app, &facts, &lang)
    } else {
        json!({ "subject": subject, "body": body })
    };
    let new = json!({ "id": id, "rev": booking.rev, "subject": letter["subject"], "body": letter["body"], "letter_lang": lang, "letter_edited": false });
    let out = settled(app, app.write(|x| work::booking(x, &new))?)?;
    done(
        "The letter is in the booking. It was not sent.",
        json!({ "booking": id, "subject": letter["subject"], "body": letter["body"], "undo": out["undo"] }),
    )
}

fn write_prep(app: &App, args: &Value) -> Rpc {
    let id = needed(args, "booking")?;
    let (booking, facts) = booking_facts(app, id)?;
    let lines: Vec<String> = match args["lines"].as_array().filter(|l| !l.is_empty()) {
        Some(l) => l
            .iter()
            .filter_map(Value::as_str)
            .map(String::from)
            .collect(),
        None => {
            let made = writer::prep(app, &facts);
            made["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|l| l["text"].as_str())
                .map(String::from)
                .collect()
        }
    };
    let mut prep = booking.prep.as_array().cloned().unwrap_or_default();
    for l in lines.iter().map(|l| l.trim()).filter(|l| !l.is_empty()) {
        if !prep.iter().any(|p| p["text"] == l) {
            prep.push(json!({ "text": l, "done": false }));
        }
    }
    let out = settled(
        app,
        app.write(|x| work::booking(x, &json!({ "id": id, "rev": booking.rev, "prep": prep })))?,
    )?;
    done(
        "The checklist is in the booking.",
        json!({ "booking": id, "prep": prep, "undo": out["undo"] }),
    )
}

fn export(app: &App, args: &Value, outside: bool) -> Rpc {
    let mut given = args.clone();
    given["ids"] = args["certs"].clone();
    let made = if args["format"] == "csv" {
        app.csv(&given)?
    } else {
        app.bundle(&given)?
    };
    let file = s(&made, "file");
    if outside {
        let path = crate::files::inside(app, &file)?;
        return done(
            "The file was made.",
            json!({ "path": path.to_string_lossy(), "missing": made["missing"] }),
        );
    }
    let mut out = done(
        "The file is in Downloads.",
        json!({ "missing": made["missing"] }),
    )?;
    out["files"] = json!([file]);
    Ok(out)
}

// ---------- what a person approves ----------
struct Plan {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

fn cut(text: &str) -> String {
    let short = clip(text, SHOWN);
    if short.len() < text.len() {
        short + "…"
    } else {
        short
    }
}

/// What an action would do now. The card is in `lang`, the language the person reads.
fn plan_of(app: &App, b: &Book, act: &str, args: &Value, lang: &str) -> Out<Plan> {
    let texts = app.env().texts;
    let say = |key: &str, vars: &[(&str, String)]| texts.t(lang, key, vars);
    let with = |r: &Reach, skip: &str| {
        let all = [
            ("vessels", r.vessels.len()),
            ("certs", r.certs.len()),
            ("items", r.items.len()),
            ("bookings", r.bookings.len()),
            ("ports", r.ports.len()),
            ("files", r.files.len()),
        ];
        let some = all.into_iter().filter(|(k, n)| *n > 0 && *k != skip);
        some.map(|(k, n)| say(&format!("card.{k}"), &[("n", n.to_string())]))
            .collect::<Vec<_>>()
            .join("\n")
    };
    match act {
        "delete" => {
            let what = s(args, "what");
            if !RECORDS.contains(&&*what) {
                return Err(tell(format!(
                    "`what` must be one of: {}",
                    RECORDS.join(", ")
                )));
            }
            let ids: Vec<i64> = args["ids"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_i64)
                .collect();
            if ids.is_empty() || ids.len() > MOST {
                return Err(tell(format!("`ids` must hold 1 to {MOST} ids")));
            }
            let mut found = vec![];
            for id in &ids {
                let one = named(b, &what, *id).ok_or_else(|| {
                    tell(format!("There is no {what} {id}. Nothing was deleted."))
                })?;
                if !found.contains(&one) {
                    found.push(one);
                }
            }
            let r = Reach::of(b, &what, &ids)?;
            let mut lines: Vec<String> = found.iter().take(NAMED).map(|f| f.0.clone()).collect();
            if found.len() > NAMED {
                lines.push(say(
                    "card.more",
                    &[("n", (found.len() - NAMED).to_string())],
                ));
            }
            let mut rows = vec![
                (say("card.which", &[]), lines.join("\n")),
                (say("card.count", &[]), found.len().to_string()),
            ];
            let also = with(&r, &format!("{what}s"));
            if !also.is_empty() {
                rows.push((say("card.with", &[]), also));
            }
            let open = r.open(b);
            if !open.is_empty() {
                rows.push((say("card.open", &[]), open.join("\n")));
            }
            Ok(Plan {
                title: say(&format!("card.delete_{what}s"), &[]),
                rows,
                stamp: stamp(&(format!("{r:?}"), found, open)),
            })
        }
        "clear_sample" => {
            let r = Reach::sample(b);
            if r.vessels.len() + r.certs.len() + r.bookings.len() == 0 {
                return Err(tell("There is no sample to delete."));
            }
            let mine = b.mine_on_sample();
            let mut rows = vec![(say("card.which", &[]), with(&r, ""))];
            if mine > 0 {
                rows.push((say("card.mine", &[]), mine.to_string()));
            }
            Ok(Plan {
                title: say("card.clear_sample", &[]),
                rows,
                stamp: stamp(&(format!("{r:?}"), mine)),
            })
        }
        _ => {
            let id = needed(args, "booking")?;
            let k = b
                .bookings
                .get(&id)
                .ok_or_else(|| tell(format!("There is no booking {id}")))?;
            let (subject, body) = (s(args, "subject"), s(args, "body"));
            if subject.is_empty() || body.is_empty() {
                return Err(tell("`subject` and `body` are required"));
            }
            let rows = vec![
                (say("card.booking", &[]), b.booking_name(k)),
                (
                    say("card.old", &[]),
                    cut(format!("{}\n{}", k.subject, k.body).trim()),
                ),
                (say("card.new", &[]), cut(&format!("{subject}\n{body}"))),
            ];
            Ok(Plan {
                title: say("card.replace_letter", &[]),
                rows,
                stamp: stamp(&(id, &k.subject, &k.body, subject, body)),
            })
        }
    }
}

/// How a record is called on a card, and its version.
fn named(b: &Book, what: &str, id: i64) -> Option<(String, i64)> {
    let of = |vessel: Option<i64>, name: String| format!("{} {name}", b.owner_name(vessel));
    match what {
        "vessel" => b.vessels.get(&id).map(|v| (v.name.clone(), v.rev)),
        "cert" => b.certs.get(&id).map(|c| {
            (
                of(c.vessel, format!("{} {}", b.cert_name(c), c.number))
                    .trim_end()
                    .into(),
                c.rev,
            )
        }),
        "item" => b.items.get(&id).map(|i| (of(i.vessel, b.title(i)), i.rev)),
        "booking" => b.bookings.get(&id).map(|k| (b.booking_name(k), k.rev)),
        "port" => b.ports.iter().find(|p| p.id == id).map(|p| {
            (
                of(
                    Some(p.vessel),
                    format!("{} {}", p.port, dates::write(p.arrive)),
                ),
                p.rev,
            )
        }),
        _ => b
            .fleets
            .iter()
            .find(|f| f.id == id)
            .map(|f| (f.name.clone(), f.rev)),
    }
}

fn approved(app: &App, act: &Act, args: &Value, given: Option<&Value>) -> Rpc {
    let lang = app.env().lang;
    let out = app.write(|x| {
        let b = x.book()?;
        let plan = plan_of(app, &b, act.name, args, &lang)?;
        if given != Some(&json!(plan.stamp)) {
            return Err(tell(if given.is_some_and(|g| !g.is_null()) {
                "What this would change is not what the user approved any more, so nothing was done. Call it again to show a new card."
            } else {
                "This needs the user's approval on a card in the app. Nothing was done."
            }));
        }
        match act.name {
            "delete" => work::delete(x, args),
            "clear_sample" => sample::clear(x),
            _ => {
                let k = &b.bookings[&needed(args, "booking")?];
                work::booking(x, &json!({ "id": k.id, "rev": k.rev, "subject": args["subject"], "body": args["body"], "letter_edited": false }))
            }
        }
    })?;
    done(
        if act.name == "replace_letter" {
            "The letter was replaced."
        } else {
            "Deleted."
        },
        settled(app, out)?,
    )
}

fn edit(app: &Arc<App>, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let name = s(args, "action");
    let act = ACTS.iter().find(|a| a.name == name).ok_or_else(|| {
        tell(format!(
            "`action` must be one of: {}",
            ACTS.map(|a| a.name).join(", ")
        ))
    })?;
    if act.asks && outside {
        return Err(tell(format!(
            "`{name}` works only in a conversation inside the app, where the user can approve it"
        )));
    }
    if act.asks {
        return approved(app, act, args, given);
    }
    match act.name {
        "complete" => complete(app, args),
        "set_status" => {
            let id = needed(args, "booking")?;
            let rev = rev_of::<Booking>(app, id, "booking")?;
            let out = app.write(|x| {
                work::booking_status(
                    x,
                    &json!({ "id": id, "rev": rev, "status": args["status"] }),
                )
            })?;
            done("Changed.", settled(app, out)?)
        }
        "write_letter" => write_letter(app, args),
        "write_prep" => write_prep(app, args),
        "export" => export(app, args, outside),
        "set_settings" => {
            settled(app, app.save_settings(&args["settings"])?)?;
            done("Settings saved.", app.look(|_, b| Ok(b.prefs.json()))?)
        }
        _ => {
            let out = app.write(sample::load)?;
            done(
                if out["added"] == true {
                    "A made-up fleet was added."
                } else {
                    "The sample is there already."
                },
                out,
            )
        }
    }
}

pub fn call(app: &Arc<App>, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let args = fields(args);
    let out = match name {
        LOOK => look(app, args),
        SAVE => save(app, args),
        EDIT => edit(app, args, stamp, outside),
        _ => return Err(tell(format!("unknown tool: {name}"))),
    };
    out.map_err(|e| plain(app, e))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let args = fields(args);
    let act = s(args, "action");
    if name != EDIT || !ACTS.iter().any(|a| a.asks && a.name == act) {
        return Err(tell(format!("unknown tool: {name}")));
    }
    let plan = app
        .look(|_, b| plan_of(app, b, &act, args, lang))
        .map_err(|e| plain(app, e))?;
    let rows: Vec<Value> = plan
        .rows
        .iter()
        .map(|(label, value)| json!({ "label": label, "value": value }))
        .collect();
    Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
}
