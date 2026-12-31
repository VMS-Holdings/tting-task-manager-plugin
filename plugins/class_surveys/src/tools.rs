//! What an assistant can do here: the same data and actions as the screen, one pair of tools for each kind of record. What cannot be
//! taken back shows a card first. The card and the work are one plan, made again when it runs: when what it would touch is no longer
//! what the card showed, nothing happens.
use crate::app::{App, TO, clip, fields, numbers, owner};
use crate::contract::{
    Act, BOOKINGS, BUNDLES, CERTS, EDIT_BOOKING, EDIT_FLEET, EDIT_ITEM, EDIT_NOTICES,
    EDIT_SETTINGS, EDIT_VESSEL, EDITS, EXPORT, Edit, FLEETS, ITEMS, OVERVIEW, PLAN, PORTS, READS,
    SETTINGS, VESSELS, act_of, fits, given, schema, tell,
};
use crate::dates::{self, Day};
use crate::rpc::{Fault, Out, Rpc, s, user};
use crate::store::{Booking, Cert, Change, Item, Rec, get, rows};
use crate::view::{Book, Scope};
use crate::work::{self, Reach};
use crate::{notices, plan, rules, sample, writer};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

const LINES: usize = 200;
/// Records named on a card.
const NAMED: usize = 5;
const SHOWN: usize = 600;

// ---------- answers ----------
/// `undo` is for the button the screen shows after a change; no tool takes it.
fn done(said: impl Into<String>, mut result: Value) -> Rpc {
    result.as_object_mut().map(|r| r.remove("undo"));
    Ok(json!({ "summary": said.into(), "result": slim(result) }))
}

/// With the switches that are off: left out, they would look as if they were not known.
fn settings(said: &str, b: &Book) -> Value {
    json!({ "summary": said, "result": b.prefs.json() })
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
        let fleet = args["fleet"].as_i64();
        if fleet.is_some_and(|f| !b.fleets.iter().any(|x| x.id == f)) {
            return Err(tell(format!(
                "There is no such fleet. {FLEETS} lists them."
            )));
        }
        Ok(Filter {
            scope: b.scope(fleet),
            state: args["state"].as_str().map(String::from),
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

fn read(app: &App, name: &str, args: &Value) -> Rpc {
    app.look(|c, b| {
        let f = Filter::of(b, args)?;
        let id = args["id"].as_i64();
        let whose = |k: &str| owner(&args[k]).map_err(|_| tell(format!("`{k}` must be an id or `company`")));
        let full = |what: &str, mut out: Value| {
            out["today"] = json!(dates::write(b.today));
            done(format!("Read the {what}."), out)
        };
        let (what, rows): (&str, Vec<Value>) = match name {
            OVERVIEW => {
                let mut out = b.home(args["fleet"].as_i64());
                let all = b.shell(notices::unread(c, b)?);
                for k in ["today", "company", "fleets", "unread", "sample", "rev"] {
                    out[k] = all[k].clone();
                }
                return done(format!("{} vessels.", out["total"]), out);
            }
            FLEETS => {
                let all = b.shell(0);
                let rows = &all["fleets"];
                return done(
                    format!("{} fleets.", rows.as_array().map_or(0, Vec::len)),
                    json!({ "today": all["today"], "rev": b.rev, "picked": all["fleet"], "rows": rows }),
                );
            }
            VESSELS if !args["id"].is_null() => return full("vessel", b.vessel(whose("id")?)?),
            VESSELS => {
                let list = b.vessels_in(&f.scope).into_iter().filter(|v| f.state(b.owner_state(Some(v.id))));
                ("vessels", list.map(|v| b.vessel_row(v)).collect())
            }
            PLAN => return full("plan", plan::json(b, whose("vessel")?)?),
            SETTINGS => return Ok(settings("Read the settings.", b)),
            BUNDLES => {
                let mut rows = vec![];
                for to in TO {
                    let mut kept = App::packed(c, b, to)?;
                    if kept["certs"].as_array().is_some_and(|l| !l.is_empty()) {
                        kept["to"] = json!(to);
                        rows.push(kept);
                    }
                }
                ("bundles", rows)
            }
            ITEMS => {
                if let Some(id) = id {
                    return full("item", b.item(id)?);
                }
                let mut list = if args["fleet"].is_null() { b.left(None) } else { vec![] };
                for v in b.vessels_in(&f.scope) {
                    list.extend(b.left(Some(v.id)));
                }
                list.retain(|i| f.state(b.state(i)) && f.days(i.due, i.due));
                list.sort_by_key(|i| (rules::rank(b.state(i)), i.due, i.id));
                ("items", b.items_json(&list))
            }
            CERTS => {
                if let Some(id) = id {
                    return full("certificate", b.cert(id)?);
                }
                let list = b.certs_in(&f.scope, args["old"] == true);
                let kept = list.into_iter().filter(|c| f.days(c.extended.or(c.expires), c.extended.or(c.expires)));
                ("certificates", kept.map(|c| b.cert_json(c)).filter(|c| f.state(c["state"].as_str().unwrap_or_default())).collect())
            }
            BOOKINGS => {
                if let Some(id) = id {
                    return full("booking", b.booking_full(b.bookings.get(&id).ok_or_else(|| user("error.gone"))?));
                }
                let list = b.bookings_in(&f.scope);
                let of = |k: &&Booking| args["status"].is_null() || args["status"] == *k.status;
                ("bookings", list.into_iter().filter(of).filter(|k| f.days(k.attend, k.attend_end.or(k.attend))).map(|k| b.booking_json(k)).collect())
            }
            PORTS => {
                let list = b.ports.iter().filter(|p| f.scope.has(Some(p.vessel)) && f.days(Some(p.arrive), Some(p.depart)));
                let named = |p| {
                    let mut out = b.port_json(p);
                    out["vessel_name"] = json!(b.owner_name(Some(p.vessel)));
                    out
                };
                ("port calls", list.map(named).collect())
            }
            _ => ("notices", notices::list(c, b)?),
        };
        let skip = args["offset"].as_u64().unwrap_or(0) as usize;
        let total = rows.len();
        let page: Vec<Value> = rows.into_iter().skip(skip).take(LINES).collect();
        let left = total.saturating_sub(skip + page.len());
        done(format!("{total} {what}."), json!({ "today": dates::write(b.today), "rev": b.rev, "total": total, "rows": page, "left": left }))
    })
}

// ---------- adding and changing records ----------
/// Whose record it is, when it is given by name.
fn by_name(x: &Change, row: &mut Value) -> Out<()> {
    if row["vessel"].is_null() {
        // `null` would be the company, and here it is only an argument left empty.
        row.as_object_mut().map(|r| r.remove("vessel"));
    }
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
                "There is no vessel called {name}: add it first with {EDIT_VESSEL}"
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
        _ => work::booking(x, row),
    }
}

/// `from` is the argument the records are in: `rows` for new ones, `changes` for those that have an id.
fn save(app: &App, what: &str, args: &Value, from: &str) -> Rpc {
    let list = args[from].as_array().map_or(&[][..], |r| r);
    let out = app.write(|x| {
        let (mut wrong, mut saved) = (vec![], vec![]);
        for (n, row) in list.iter().enumerate() {
            let mut row = row.clone();
            let at = |why: String| format!("{from}[{n}]: {why}");
            let made = by_name(x, &mut row).and_then(|()| {
                row["sure"] = json!(args["sure"] == true);
                save_row(x, what, &row)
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
            saved.push(json!({ "id": made["id"], "same": made["same"], "flag_changed": made["flag_changed"] }));
        }
        if !wrong.is_empty() {
            return Err(tell(format!("Nothing was saved.\n{}", wrong.join("\n"))));
        }
        let b = x.book()?;
        for one in saved.iter_mut().filter(|_| what == "cert") {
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
        " `past` lists surveys whose window had closed already and that have no day: ask the user when they were done, and put the days in `past` with `update`."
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
        .ok_or_else(|| tell(format!("There is no {what} {id}. Nothing was done.")))
}

/// An id the schema has made sure of.
fn id(args: &Value, k: &str) -> i64 {
    args[k].as_i64().unwrap_or(0)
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

fn complete_item(app: &App, args: &Value) -> Rpc {
    let id = id(args, "item");
    let rev = rev_of::<Item>(app, id, "item")?;
    let out = app.write(|x| {
        let cert = new_cert(x, id, &args["date"], &args["cert"])?;
        work::complete(
            x,
            &json!({ "id": id, "rev": rev, "date": args["date"], "cert": cert }),
        )
    })?;
    done("Recorded.", settled(app, out)?)
}

fn complete_booking(app: &App, args: &Value) -> Rpc {
    let id = id(args, "booking");
    let rev = rev_of::<Booking>(app, id, "booking")?;
    let given = args["items"].as_array().filter(|l| !l.is_empty());
    let out = app.write(|x| {
        let b = x.book()?;
        let mine = b.booking_items(id);
        if let Some(other) = given.into_iter().flatten().find(|g| !mine.iter().any(|i| g["id"].as_i64() == Some(i.id))) {
            return Err(tell(format!("Item {} is not in this booking. Nothing was done.", other["id"])));
        }
        let mut items = vec![];
        for i in mine {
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
    let id = id(args, "booking");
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
    settled(app, app.write(|x| work::booking(x, &new))?)?;
    done(
        "The letter is in the booking. It was not sent.",
        json!({ "booking": id, "subject": letter["subject"], "body": letter["body"] }),
    )
}

fn write_prep(app: &App, args: &Value) -> Rpc {
    let id = id(args, "booking");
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
    settled(
        app,
        app.write(|x| work::booking(x, &json!({ "id": id, "rev": booking.rev, "prep": prep })))?,
    )?;
    done(
        "The checklist is in the booking.",
        json!({ "booking": id, "prep": prep }),
    )
}

fn export(app: &Arc<App>, act: &str, args: &Value, outside: bool) -> Rpc {
    let made = if act == "file" {
        app.call("files.save", &json!({ "id": args["file"] }))?
    } else {
        app.look(|_, b| {
            match numbers(&args["certs"])
                .into_iter()
                .find(|c| !b.certs.contains_key(c))
            {
                Some(c) => Err(tell(format!(
                    "There is no certificate {c}. Nothing was made."
                ))),
                None => Ok(()),
            }
        })?;
        let mut given = args.clone();
        given["ids"] = args["certs"].clone();
        if act == "csv" {
            app.csv(&given)?
        } else {
            app.bundle(&given)?
        }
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
fn plan_of(app: &App, b: &Book, tool: &Edit, act: &str, args: &Value, lang: &str) -> Out<Plan> {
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
    // The first few by name, and how many there are.
    let which = |found: &[(String, i64)]| {
        let mut lines: Vec<String> = found.iter().take(NAMED).map(|f| f.0.clone()).collect();
        if found.len() > NAMED {
            lines.push(say(
                "card.more",
                &[("n", (found.len() - NAMED).to_string())],
            ));
        }
        vec![
            (say("card.which", &[]), lines.join("\n")),
            (say("card.count", &[]), found.len().to_string()),
        ]
    };
    let all_of = |ids: &[i64], what: &str, name: &dyn Fn(i64) -> Option<(String, i64)>| {
        let mut found = vec![];
        for id in ids {
            let one = name(*id)
                .ok_or_else(|| tell(format!("There is no {what} {id}. Nothing was deleted.")))?;
            if !found.contains(&one) {
                found.push(one);
            }
        }
        Ok::<_, Fault>(found)
    };
    match act {
        "delete" => {
            let ids = numbers(&args["ids"]);
            let found = all_of(&ids, tool.what, &|id| named(b, tool.what, id))?;
            let r = Reach::of(b, tool.what, &ids)?;
            let mut rows = which(&found);
            let also = with(&r, &format!("{}s", tool.what));
            if !also.is_empty() {
                rows.push((say("card.with", &[]), also));
            }
            let open = r.open(b);
            if !open.is_empty() {
                rows.push((say("card.open", &[]), open.join("\n")));
            }
            Ok(Plan {
                title: say(&format!("card.delete_{}s", tool.what), &[]),
                rows,
                stamp: stamp(&(format!("{r:?}"), found, open)),
            })
        }
        "delete_files" => {
            let name = |id: i64| {
                let f = b.files.values().flatten().find(|f| f.id == id)?;
                let of = b.certs.get(&f.cert)?;
                Some((
                    format!(
                        "{} ({} {})",
                        f.name,
                        b.owner_name(of.vessel),
                        b.cert_name(of)
                    ),
                    id,
                ))
            };
            let found = all_of(&numbers(&args["files"]), "file", &name)?;
            Ok(Plan {
                title: say("card.delete_files", &[]),
                rows: which(&found),
                stamp: stamp(&found),
            })
        }
        "clear" => {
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
            let id = id(args, "booking");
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

fn approved(app: &App, tool: &Edit, act: &Act, args: &Value, given: Option<&Value>) -> Rpc {
    let lang = app.env().lang;
    let out = app.write(|x| {
        let b = x.book()?;
        let plan = plan_of(app, &b, tool, act.name, args, &lang)?;
        if given != Some(&json!(plan.stamp)) {
            return Err(tell(if given.is_some_and(|g| !g.is_null()) {
                "What this would change is not what the user approved any more, so nothing was done. Call it again to show a new card."
            } else {
                "This needs the user's approval on a card in the app. Nothing was done."
            }));
        }
        match act.name {
            "delete" => work::delete(x, &json!({ "what": tool.what, "ids": args["ids"] })),
            "delete_files" => {
                let files: BTreeSet<i64> = numbers(&args["files"]).into_iter().collect();
                for id in &files {
                    x.delete("cert_files", *id)?;
                }
                Ok(json!({ "files": files.len() }))
            }
            "clear" => sample::clear(x),
            _ => {
                let k = &b.bookings[&id(args, "booking")];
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

fn edit(app: &Arc<App>, tool: &Edit, act: &Act, args: &Value, outside: bool) -> Rpc {
    match (tool.name, act.name) {
        (EDIT_FLEET, "pick") => {
            app.call("fleet.pick", &json!({ "id": args["fleet"] }))?;
            done("The screens follow it.", json!({ "picked": args["fleet"] }))
        }
        (_, "add") => save(app, tool.what, args, "rows"),
        (EDIT_SETTINGS, _) => {
            settled(app, app.save_settings(&args["set"])?)?;
            app.look(|_, b| Ok(settings("Settings saved.", b)))
        }
        (_, "update") => save(app, tool.what, args, "changes"),
        (EDIT_ITEM, "reset") => {
            let id = id(args, "item");
            let rev = rev_of::<Item>(app, id, "item")?;
            settled(
                app,
                app.write(|x| work::item_reset(x, &json!({ "id": id, "rev": rev })))?,
            )?;
            done(
                "The dates follow the rules again.",
                app.look(|_, b| b.item(id))?,
            )
        }
        (EDIT_ITEM, _) => complete_item(app, args),
        (EDIT_BOOKING, "set_status") => {
            let id = id(args, "booking");
            let rev = rev_of::<Booking>(app, id, "booking")?;
            let out = app.write(|x| {
                work::booking_status(
                    x,
                    &json!({ "id": id, "rev": rev, "status": args["status"] }),
                )
            })?;
            done("Changed.", settled(app, out)?)
        }
        (EDIT_BOOKING, "complete") => complete_booking(app, args),
        (EDIT_BOOKING, "write_letter") => write_letter(app, args),
        (EDIT_BOOKING, _) => write_prep(app, args),
        (EDIT_NOTICES, _) => done(
            "All notices are marked as seen.",
            app.call("notices.read", args)?,
        ),
        (EXPORT, act) => export(app, act, args, outside),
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
    let args = &if args.is_object() {
        given(name, args)
    } else {
        json!({})
    };
    let out = if let Some(r) = READS.iter().find(|r| r.name == name) {
        fits(&schema((r.props)(), r.need), args, "", name).and_then(|()| read(app, name, args))
    } else if let Some(e) = EDITS.iter().find(|e| e.name == name) {
        act_of(e, args).and_then(|act| match act.asks {
            true if outside => Err(tell(format!(
                "`{}` works only in a conversation inside the app, where the user can approve it",
                act.name
            ))),
            true => approved(app, e, act, args, stamp),
            false => edit(app, e, act, args, outside),
        })
    } else {
        Err(tell(format!("unknown tool: {name}")))
    };
    out.map_err(|e| plain(app, e))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let args = &given(name, fields(args));
    let act = s(args, "action");
    let asks = |e: &&Edit| e.name == name && e.acts.iter().any(|a| a.asks && a.name == act);
    let Some(tool) = EDITS.iter().find(asks) else {
        return Err(tell(format!("unknown tool: {name}")));
    };
    let plan = act_of(tool, args)
        .and_then(|act| app.look(|_, b| plan_of(app, b, tool, act.name, args, lang)))
        .map_err(|e| plain(app, e))?;
    let rows: Vec<Value> = plan
        .rows
        .iter()
        .map(|(label, value)| json!({ "label": label, "value": value }))
        .collect();
    Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
}
