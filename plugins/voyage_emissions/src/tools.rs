//! What an assistant can do here: the same data and the same functions as the screen. What writes over, settles or removes shows a card
//! first. The card and the work are one plan, made again when it runs: when what it would touch is no longer what the card showed, nothing happens.
use crate::app::App;
use crate::checks::Check;
use crate::contract::{self, ANNUAL, Act, EDIT_REPORT, EDITS, EXPORT, Edit, REPORTS, STATEMENTS, STATUS, VOYAGES, tell};
use crate::parse::{self, Order};
use crate::ports::{Port, plain};
use crate::rpc::{Fault, Out, Rpc, digest, s};
use crate::store::{self, Report, Ship};
use crate::text::Texts;
use crate::{annual, db, edit, export, format, mail, model, paper, sample, time, view};
use rusqlite::Connection;
use serde_json::{Map, Value, json};

const PAGE: usize = 200;
const VOYAGE_PAGE: usize = 100;
/// Things named on a card.
const NAMED: usize = 5;
const UNVERIFIED: &str = "Calculated values, not verified by an accredited verifier. Tell the user so when you pass them on.";

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

// ---------- between the tools and the screen's functions ----------

fn moment(v: &Value) -> Option<i64> {
    let w = parse::when(v.as_str()?, Order::Dmy);
    parse::When { time: w.time.or(Some((0, 0))), ..w }.at(w.date?.0?)
}

fn port(v: &Value) -> Value {
    match v {
        Value::String(t) => Port::read(t).map_or(Value::Null, |p| p.json()),
        other => other.clone(),
    }
}

/// The names and units of the tools turned into those of the screen, laid over `base`.
fn inner(args: &Value, base: Value) -> Value {
    let mut out = base;
    let emptied = args["clear"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|k| (k, &Value::Null));
    for (k, v) in args.as_object().into_iter().flatten().map(|(k, v)| (k.as_str(), v)).chain(emptied) {
        let (name, v) = match k {
            "action" | "clear" => continue,
            "time_utc" => ("at", moment(v).map_or(v.clone(), |at| json!(at))),
            "start_utc" => ("start", moment(v).map_or(v.clone(), |at| json!(at))),
            "stop_utc" => ("stop", moment(v).map_or(v.clone(), |at| json!(at))),
            "from" | "to" => (k, moment(v).map_or(v.clone(), |at| json!(at))),
            "port" | "to_port" => (k, port(v)),
            "distance_nm" => ("dist", v.clone()),
            "cargo_t" => ("cargo", v.clone()),
            "shore_kwh" => ("shore", v.clone()),
            "share_percent" => ("share", v.clone()),
            "carry_t" => ("carry", v.clone()),
            _ => (k, v.clone()),
        };
        out[name] = v;
    }
    out
}

/// The screen's names and minutes turned into names with a unit and readable times.
fn human(v: &Value) -> Value {
    match v {
        Value::Array(l) => Value::Array(l.iter().map(human).collect()),
        Value::Object(m) => {
            let mut out = Map::new();
            for (k, v) in m {
                let time = v.as_i64().filter(|n| edit::known_time(*n));
                let name = match k.as_str() {
                    "track" | "html" | "stamp" | "points" | "sample" | "zone" | "check_list" | "checks" | "ship_info" => continue,
                    "at" | "from" | "to" | "dep" | "arr" | "start" | "end" | "stop" | "last" | "made" if time.is_some() => {
                        out.insert(if k == "at" { "time_utc".into() } else { format!("{k}_utc") }, json!(time::stamp(time.unwrap_or(0))));
                        continue;
                    }
                    "due" => {
                        let day = |(k, t): (&String, &Value)| (k.clone(), json!(t.as_i64().map(time::stamp)));
                        out.insert("due_utc".into(), Value::Object(v.as_object().into_iter().flatten().map(day).collect()));
                        continue;
                    }
                    "end" => "expected_at_year_end",
                    "end_why" => "expected_why",
                    "co2" | "ch4" | "n2o" | "co2e" | "balance" | "carry" | "total" | "by_voyage" | "unscoped" | "cargo" => &format!("{k}_t"),
                    "dist" => "distance_nm",
                    "speed" => "speed_kn",
                    "shore" => "shore_kwh",
                    "scope" | "uk_scope" | "phase" | "share" => &format!("{k}_percent"),
                    "energy" => "energy_mj",
                    "ghg" | "limit" => &format!("{k}_g_per_mj"),
                    "penalty" => "penalty_eur",
                    k => k,
                };
                out.insert(name.into(), human(v));
            }
            Value::Object(out)
        }
        Value::Number(n) if n.as_i64().is_none() => json!((n.as_f64().unwrap_or(0.0) * 1e6).round() / 1e6),
        other => other.clone(),
    }
}

/// Allowances the way the screen shows them.
fn three(v: &Value) -> String {
    format::num("en", v.as_f64().unwrap_or(0.0), 3)
}

fn find_ship(c: &Connection, v: &Value) -> Out<Ship> {
    let all = store::ships(c)?;
    let names = || all.iter().map(|s| format!("{} ({})", s.name, s.id)).collect::<Vec<_>>().join(", ");
    let named = v.as_str().map(plain).filter(|n| !n.is_empty());
    let id = v.as_i64().or_else(|| v.as_str().and_then(|t| t.trim().parse().ok()));
    let exact = all.iter().find(|s| Some(s.id) == id || named.as_ref() == Some(&plain(&s.name)));
    let mut part = all.iter().filter(|s| named.as_ref().is_some_and(|n| plain(&s.name).contains(n)));
    let found = exact.or_else(|| part.next().filter(|_| part.next().is_none()));
    found.cloned().ok_or_else(|| tell(if all.is_empty() { "There is no ship yet.".to_string() } else { format!("No single ship is called that. Ships: {}", names()) }))
}

/// By id, else by name. Ids are the shorter names of the built-in fuels, and an older version let the user take one for a name: theirs comes first.
fn find_fuel(c: &Connection, args: &Value) -> Out<model::Fuel> {
    let (all, want) = (store::fuels(c)?, plain(&s(args, "fuel")));
    let own = all.iter().find(|f| f.own && (plain(&f.id) == want || plain(&f.name) == want));
    let found = own.or_else(|| all.iter().find(|f| plain(&f.id) == want)).or_else(|| all.iter().find(|f| plain(&f.name) == want));
    found.cloned().ok_or_else(|| tell(format!("There is no such fuel. Fuels: {}", all.iter().map(|f| format!("{} ({})", f.name, f.id)).collect::<Vec<_>>().join(", "))))
}

fn some_ship(c: &Connection, args: &Value) -> Out<Option<Ship>> {
    if args["ship"].is_null() { Ok(None) } else { find_ship(c, &args["ship"]).map(Some) }
}

/// What a screen function answered, as a result or as an error the assistant can act on.
fn settle(v: Value) -> Rpc {
    if v["ok"] == true {
        return Ok(v);
    }
    if let Some(list) = v["errors"].as_array() {
        let one = |e: &Value| {
            let why = match e["key"].as_str().unwrap_or_default() {
                "need" => "is missing",
                "long" => "is too long",
                "number" => "is not a number",
                "date" => "is not a time that exists",
                "imo" => "is not a valid IMO number",
                "taken" => "is there already",
                "order" => "must be after the start",
                "port" => "needs a port",
                "region" => "is not a known port: give { name, region }",
                "overlap" => "overlaps another off-hire span",
                "over_used" => "is more than the reports over that span leave to keep out",
                "over_share" => "makes the shares of the same time more than 100%",
                "settle" => "needs at least one of eu, uk, fueleu",
                _ => "is not allowed",
            };
            format!("`{}` {why}", e["field"].as_str().unwrap_or_default())
        };
        return Err(tell(format!("Nothing was saved. {}.", list.iter().map(one).collect::<Vec<_>>().join("; "))));
    }
    if !v["clash"].is_null() {
        return Err(tell(format!("Nothing was saved. The ship has a report at {} already, id {}.", time::stamp(v["clash"]["at"].as_i64().unwrap_or(0)), v["clash"]["id"])));
    }
    if v["need_arrival"] == true {
        return Err(tell("Nothing was made. The voyage has no arrival report yet."));
    }
    if let Some(l) = v["blocks"].as_array() {
        return Err(tell(format!("Nothing was made. {} open checks have to be put right or confirmed first: {}", l.len(), l.iter().take(20).map(|k| k["key"].as_str().unwrap_or_default()).collect::<Vec<_>>().join(", "))));
    }
    Err(tell(if v["in_use"] == true { "Nothing was removed. Reports use this fuel." } else { "It is not there any more. Nothing was done." }))
}

fn check_json(c: &Connection, l: &view::Looked, k: &Check, texts: &Texts) -> Value {
    let event = store::report(c, k.report).ok().flatten().map(|r| r.kind);
    json!({ "key": k.key, "what": mail::said(texts, "en", k), "blocks_statements": k.block, "ship": l.book.ship.name, "report": k.report, "event": event, "voyage": k.voyage, "time_utc": time::stamp(k.at), "suggested_distance_nm": k.fix.map(|f| f.1) })
}

// ---------- reading ----------

fn status(c: &Connection, args: &Value, texts: &Texts) -> Rpc {
    let year = args["year"].as_i64().map_or_else(|| view::years(c).map(|y| y.1), Ok)?;
    let Some(ship) = some_ship(c, args)? else {
        let v = view::overview(c, year)?;
        let mut out = human(&v);
        // `checks` is dropped with the long lists elsewhere; here it is the two counts.
        for (n, s) in v["ships"].as_array().into_iter().flatten().enumerate() {
            out["ships"][n]["open_checks"] = s["checks"].clone();
        }
        return done(format!("{year}: {} EU allowances, {} UK allowances.", three(&v["eua"]), three(&v["uka"])), out);
    };
    let v = view::ship(c, ship.id, year)?;
    let l = view::look(c, ship.id)?;
    let mut out = human(&v);
    out["open_checks"] = l.checks.iter().map(|k| check_json(c, &l, k, texts)).collect();
    done(format!("{} in {year}: {} EU allowances.", ship.name, three(&v["eu"]["eua"])), out)
}

fn voyages(c: &Connection, args: &Value, texts: &Texts) -> Rpc {
    let id = s(args, "id");
    if !id.is_empty() {
        let v = view::voyage(c, &id)?;
        let l = view::look(c, view::ship_of(&id)?)?;
        let mut out = human(&v);
        let own = v["check_list"].as_array().cloned().unwrap_or_default();
        out["open_checks"] = l.checks.iter().filter(|k| own.iter().any(|o| o["key"] == json!(k.key))).map(|k| check_json(c, &l, k, texts)).collect();
        for k in ["why", "berth_why"] {
            out[k] = json!(texts.t("en", &format!("why.{}", s(&v, k)), &[]));
        }
        return done(format!("{} EU allowances.", three(&v["eua"])), out);
    }
    let mut a = args.clone();
    a["ship"] = json!(some_ship(c, args)?.map(|s| s.id));
    let v = view::voyages(c, &a)?;
    let rows = v["rows"].as_array().cloned().unwrap_or_default();
    let skip = args["offset"].as_u64().unwrap_or(0) as usize;
    let page: Vec<Value> = rows.iter().skip(skip).take(VOYAGE_PAGE).map(|r| {
        let mut out = human(r);
        out["open_checks"] = r["checks"].clone();
        out
    }).collect();
    done(format!("{} voyages.", rows.len()), json!({ "found": rows.len(), "voyages": page }))
}

fn reports(c: &Connection, args: &Value, texts: &Texts) -> Rpc {
    let ship = some_ship(c, args)?;
    let what = s(args, "what");
    if what == "fuels" {
        let list: Vec<Value> = store::fuels(c)?.iter().map(model::Fuel::json).collect();
        return done(format!("{} fuels.", list.len()), json!({ "units": "co2, ch4, n2o: t per t. lcv: MJ/g. wtt, e, ghg: g/MJ. slip: 0 to 1. The slip of LNG follows the ship's engines.", "fuels": list }));
    }
    let ships: Vec<Ship> = store::ships(c)?.into_iter().filter(|x| ship.as_ref().is_none_or(|s| s.id == x.id)).collect();
    if what == "checks" {
        let mut out = vec![];
        for x in &ships {
            let l = view::look(c, x.id)?;
            out.extend(l.checks.iter().map(|k| check_json(c, &l, k, texts)));
        }
        return done(format!("{} open checks.", out.len()), json!({ "checks": out }));
    }
    let edge = |k: &str, none: i64| if args[k].is_null() { Ok(none) } else { moment(&args[k]).ok_or_else(|| tell(format!("`{k}` must be a day or a time like 2026-09-30 or 2026-09-30 12:00"))) };
    let (from, to) = (edge("from", i64::MIN)?, edge("to", i64::MAX)?);
    let mut rows: Vec<Report> = vec![];
    for x in &ships {
        rows.extend(store::reports(c, x.id)?.into_iter().filter(|r| from <= r.at && r.at < to));
    }
    rows.sort_by_key(|r| (-r.at, r.ship));
    let skip = args["offset"].as_u64().unwrap_or(0) as usize;
    let page: Vec<Value> = rows.iter().skip(skip).take(PAGE).map(|r| {
        let mut v = human(&r.json());
        v["ship_name"] = json!(ships.iter().find(|s| s.id == r.ship).map(|s| &s.name));
        v
    }).collect();
    done(format!("{} reports.", rows.len()), json!({ "found": rows.len(), "reports": page }))
}

/// The ships of an ask by id or name, its times as minutes.
fn asked(c: &Connection, args: &Value) -> Rpc {
    let mut a = inner(args, json!({}));
    if let Some(l) = args["ships"].as_array() {
        a["ships"] = l.iter().map(|v| find_ship(c, v).map(|s| json!(s.id))).collect::<Out<Vec<_>>>()?.into();
    }
    Ok(a)
}

fn statements(app: &App, c: &Connection, args: &Value, texts: &Texts) -> Rpc {
    let known = |k: &Value| s(k, "key");
    if !args["preview"].is_null() {
        let a = asked(c, &args["preview"])?;
        let m = match paper::work_out(app, c, &a)? {
            paper::Got::Wrong(e) => return settle(e),
            paper::Got::Made(m) => m,
        };
        let shown = paper::shown(app, &m);
        let content = paper::doc(texts, &app.env().lang, &m.figures, "", 0, "", false).csv();
        let result = json!({ "title": shown["title"], "net": shown["net"], "prices": shown["prices"], "blocked_by": m.blocks.iter().map(known).collect::<Vec<_>>(), "needs_arrival": shown["need_arrival"], "parties": human(&shown["parties"]), "content": content.trim_start_matches('\u{feff}'), "note": UNVERIFIED });
        return done(format!("Preview: {} EU allowances. Not verified. Nothing was kept.", three(&m.figures["net"]["eua"])), result);
    }
    if let Some(id) = args["id"].as_i64() {
        let v = paper::one(app, c, id)?;
        let kept = paper::get(c, id)?.ok_or_else(|| tell("No such statement."))?;
        let mut out = human(&v);
        out["content"] = json!(kept.doc(texts).csv().trim_start_matches('\u{feff}'));
        out["unverified"] = json!(UNVERIFIED);
        return done(format!("Statement {} version {}. Not verified.", kept.no, kept.version), out);
    }
    let v = paper::rows(app, c, &json!({ "ship": some_ship(c, args)?.map(|s| s.id), "year": args["year"] }))?;
    done(format!("{} statements.", v["rows"].as_array().map_or(0, Vec::len)), json!({ "statements": human(&v["rows"]), "note": UNVERIFIED }))
}

fn year(app: &App, c: &Connection, args: &Value) -> Rpc {
    let ship = find_ship(c, &args["ship"])?;
    let x = annual::make(app, c, &json!({ "ship": ship.id, "year": args["year"], "scheme": args["scheme"] }))?;
    let result = json!({ "ship": ship.name, "content": x.doc.csv().trim_start_matches('\u{feff}'), "open_checks": x.checks, "covered": x.covered, "note": UNVERIFIED });
    done(format!("{} of {}. Not verified.", x.doc.title, ship.name), result)
}

// ---------- changing ----------

type Work<'a> = Box<dyn FnOnce(&Connection) -> Rpc + 'a>;

struct Plan<'a> {
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
    work: Work<'a>,
}

/// The rows a tool gives, as the screen's function takes them.
fn given_rows(args: &Value) -> Vec<Value> {
    args["reports"].as_array().into_iter().flatten().map(|r| inner(r, json!({}))).collect()
}

fn add(c: &Connection, act: &Act, args: &Value) -> Rpc {
    match act.name {
        "add_ship" => {
            let v = settle(edit::ship_save(c, &json!({ "ship": inner(args, json!({ "id": null })) }))?)?;
            done("Ship registered.", json!({ "id": v["id"] }))
        }
        "add_reports" => {
            let (ship, rows) = (find_ship(c, &args["ship"])?, given_rows(args));
            let mut taken = vec![];
            for r in &rows {
                if let Some(there) = store::report_at(c, ship.id, r["at"].as_i64().unwrap_or(0))? {
                    taken.push(format!("{} (id {})", time::stamp(there.at), there.id));
                }
            }
            if !taken.is_empty() {
                return Err(tell(format!("Nothing was added. {} has reports at these times already: {}. `overwrite_reports` of {EDIT_REPORT} writes over them after the user approves.", ship.name, taken.join(", "))));
            }
            let v = settle(edit::rows_save(c, &json!({ "ship": ship.id, "rows": rows }), "tool")?)?;
            let left = view::look(c, ship.id)?.checks.iter().filter(|k| v["ids"].as_array().into_iter().flatten().any(|id| *id == json!(k.report))).map(|k| k.key.clone()).collect::<Vec<_>>();
            done(format!("{} reports added to {}.", v["n"], ship.name), json!({ "ship": ship.name, "n": v["n"], "ids": v["ids"], "open_checks": left }))
        }
        "add_offhire" => {
            let ship = find_ship(c, &args["ship"])?;
            let mut v = inner(args, json!({}));
            v["ship"] = json!(ship.id);
            done("Off-hire span added.", json!({ "id": settle(edit::offhire_save(c, &json!({ "offhire": v }))?)?["id"] }))
        }
        "add_party" => {
            let ship = find_ship(c, &args["ship"])?;
            let mut v = inner(args, json!({ "eu": true }));
            v["ship"] = json!(ship.id);
            done("Party added.", json!({ "id": settle(edit::party_save(c, &json!({ "party": v }))?)?["id"] }))
        }
        _ => done("Fuel added.", json!({ "id": settle(edit::fuel_save(c, &json!({ "fuel": inner(args, json!({})) }))?)?["id"] })),
    }
}

fn brief(r: &Report) -> String {
    let mut out: Vec<String> = r.port.iter().map(|p| p.shown().to_string()).collect();
    out.extend(r.dist.map(|d| format!("{} nm", d as f64 / 10.0)));
    out.extend(r.used.iter().map(|u| format!("{} {} t", u.fuel, u.kg / 1000.0)));
    if out.is_empty() { "–".into() } else { out.join(", ") }
}

fn named(mut lines: Vec<String>, more: impl Fn(usize) -> String) -> String {
    let left = lines.len().saturating_sub(NAMED);
    lines.truncate(NAMED);
    if left > 0 {
        lines.push(more(left));
    }
    lines.join("\n")
}

/// What an action would do now. The card is in `lang`, the language the person reads.
fn plan<'a>(app: &'a App, c: &Connection, act: &Act, args: &'a Value, texts: &Texts, lang: &str) -> Out<Plan<'a>> {
    let say = |key: &str| texts.t(lang, key, &[]);
    let more = |n: usize| texts.t(lang, "card.more", &[("n", n.to_string())]);
    let id = args["id"].as_i64().unwrap_or(0);
    let gone = || tell("There is nothing with that id. Nothing was done.");
    let just = |work: Work<'a>| Ok(Plan { rows: vec![], stamp: String::new(), work });
    let card = |rows: Vec<(&str, String)>, of: Value, work: Work<'a>| Ok(Plan { rows: rows.into_iter().map(|(k, v)| (say(k), v)).collect(), stamp: digest(&of.to_string()), work });
    let removed = |what: &'static str, work: fn(&Connection, i64) -> Rpc| -> Work<'a> { Box::new(move |c| { settle(work(c, id)?)?; done(format!("{what} removed."), json!({ "removed": id })) }) };
    let line = |r: &Report| format!("{} UTC, {}: {}", time::stamp(r.at), say(&format!("event.{}", r.kind)), brief(r));
    match act.name {
        "update_ship" => {
            let ship = find_ship(c, &args["ship"])?;
            just(Box::new(move |c| {
                let mut v = inner(args, ship.json());
                v["id"] = json!(ship.id);
                settle(edit::ship_save(c, &json!({ "ship": v }))?)?;
                done("Ship changed.", json!({ "id": ship.id }))
            }))
        }
        "update_report" => {
            let r = store::report(c, id)?.ok_or_else(gone)?;
            just(Box::new(move |c| {
                settle(edit::report_save(c, &json!({ "report": inner(args, r.json()) }), "tool")?)?;
                done("Report changed.", json!({ "id": id }))
            }))
        }
        "update_offhire" => {
            let o = everyone(c, store::offhires)?.into_iter().find(|o| o.id == id).ok_or_else(gone)?;
            just(Box::new(move |c| {
                settle(edit::offhire_save(c, &json!({ "offhire": inner(args, o.json()) }))?)?;
                done("Off-hire span changed.", json!({ "id": id }))
            }))
        }
        "update_party" => {
            let p = everyone(c, store::parties)?.into_iter().find(|p| p.id == id).ok_or_else(gone)?;
            just(Box::new(move |c| {
                settle(edit::party_save(c, &json!({ "party": inner(args, p.json()) }))?)?;
                done("Party changed.", json!({ "id": id }))
            }))
        }
        "update_year" => {
            let ship = find_ship(c, &args["ship"])?;
            let (carry, deficits, _) = store::ship_year(c, ship.id, args["year"].as_i64().unwrap_or(0))?;
            just(Box::new(move |c| {
                let mut v = inner(args, json!({ "carry": carry, "deficits": deficits, "force": true }));
                v["ship"] = json!(ship.id);
                settle(edit::year_save(c, &v)?)?;
                done("Saved.", json!({ "ship": ship.name, "year": args["year"] }))
            }))
        }
        "update_note" => just(Box::new(move |c| {
            settle(paper::set(app, c, &json!({ "id": id, "note": args["note"], "force": true }))?)?;
            done("Note written.", json!({ "id": id }))
        })),
        "create_statement" => {
            let a = asked(c, args)?;
            just(Box::new(move |c| {
                let mut a = a;
                a["stamp"] = paper::preview(app, c, &a)?["stamp"].clone();
                let v = settle(paper::create(app, c, &a)?)?;
                done(format!("Statement {} made. Not verified.", v["no"].as_str().unwrap_or_default()), json!({ "id": v["id"], "no": v["no"], "note": UNVERIFIED }))
            }))
        }
        "new_version" => just(Box::new(move |c| {
            let v = settle(paper::renew(app, c, id)?)?;
            done(format!("Version {} of {} made. Not verified.", v["version"], v["no"].as_str().unwrap_or_default()), json!({ "id": v["id"], "no": v["no"], "version": v["version"], "note": UNVERIFIED }))
        })),
        "load_sample" => just(Box::new(|c| {
            let added = sample::load(c, time::now())?;
            done(if added { "Sample ships added. They are made up." } else { "The sample is there already." }, json!({ "added": added }))
        })),
        "fix_distance" => just(Box::new(move |c| {
            let v = settle(edit::check_fix(c, &s(args, "key"))?)?;
            done("Distance put right.", json!({ "report": v["id"] }))
        })),
        "confirm_check" => {
            let (k, r) = edit::check(c, &s(args, "key"))?.ok_or_else(|| tell("That check is not open any more. Nothing was done."))?;
            if k.block {
                return Err(tell("This check cannot be confirmed. The report has to be put right."));
            }
            let ship = find_ship(c, &json!(r.ship))?;
            let rows = vec![("card.ship", ship.name), ("card.which", format!("{}\n{}", line(&r), mail::said(texts, lang, &k))), ("card.reason", Some(s(args, "note")).filter(|n| !n.is_empty()).unwrap_or_else(|| "–".into()))];
            card(rows, json!([k.key, k.vars]), Box::new(move |c| {
                settle(edit::check_confirm(c, &json!({ "key": k.key, "reason": args["note"] }))?)?;
                done("Marked as right.", json!({ "key": k.key }))
            }))
        }
        "overwrite_reports" => {
            let (ship, mut rows) = (find_ship(c, &args["ship"])?, given_rows(args));
            let mut there = vec![];
            for r in &mut rows {
                let old = store::report_at(c, ship.id, r["at"].as_i64().unwrap_or(0))?;
                r["rev"] = json!(old.as_ref().map_or(0, |o| o.rev));
                there.push(old);
            }
            let new = |r: &Value| {
                let list = |k: &str| r[k].as_array().into_iter().flatten().map(|u| format!("{} {} t", s(u, "fuel"), u["t"])).collect::<Vec<_>>();
                let mut out: Vec<String> = r["port"]["name"].as_str().map(String::from).into_iter().collect();
                out.extend(r["dist"].as_f64().map(|d| format!("{d} nm")));
                out.extend(list("used"));
                if out.is_empty() { "–".into() } else { out.join(", ") }
            };
            let lines = rows.iter().zip(&there).filter_map(|(r, o)| o.as_ref().map(|o| format!("{} → {}", line(o), new(r)))).collect();
            let shown = vec![("card.ship", ship.name.clone()), ("card.count", format!("{} / {}", there.iter().flatten().count(), rows.len())), ("card.change", named(lines, more))];
            card(shown, json!([ship.id, rows, there.iter().flatten().map(Report::json).collect::<Vec<_>>()]), Box::new(move |c| {
                let v = settle(edit::rows_save(c, &json!({ "ship": ship.id, "rows": rows }), "tool")?)?;
                done(format!("{} reports saved to {}.", v["n"], ship.name), json!({ "ship": ship.name, "n": v["n"], "ids": v["ids"] }))
            }))
        }
        "set_status" | "delete_statement" => {
            let k = paper::get(c, id)?.ok_or_else(gone)?;
            let which = format!("{}, {}: {}", k.no, texts.t(lang, "paper.version", &[("n", k.version.to_string())]), s(&k.figures, "title"));
            let of = json!([k.id, k.rev, k.status]);
            if act.name == "delete_statement" {
                return card(vec![("card.which", which)], of, removed("Statement", paper::delete));
            }
            let to = s(args, "status");
            if !["draft", "sent", "settled"].contains(&to.as_str()) {
                return Err(tell("`status` must be draft, sent or settled"));
            }
            let change = format!("{} → {}", say(&format!("statements.{}", k.status)), say(&format!("statements.{to}")));
            card(vec![("card.which", which), ("card.change", change)], json!([of, to]), Box::new(move |c| {
                settle(paper::set(app, c, &json!({ "id": id, "status": to, "force": true }))?)?;
                done("Status changed.", json!({ "id": id, "status": to }))
            }))
        }
        "delete_reports" => {
            let mut list = vec![];
            if let Some(ids) = args["ids"].as_array() {
                let mut ids: Vec<i64> = ids.iter().filter_map(Value::as_i64).collect();
                ids.sort_unstable();
                ids.dedup();
                for id in ids {
                    list.push(store::report(c, id)?.ok_or_else(|| tell(format!("No report {id}. Nothing was removed.")))?);
                }
            } else {
                let ship = find_ship(c, &args["ship"])?;
                let (Some(from), Some(to)) = (moment(&args["from"]), moment(&args["to"])) else { return Err(tell("Give `ids`, or `ship`, `from` and `to`.")) };
                list = edit::range(c, &json!({ "ship": ship.id, "from": from, "to": to }))?;
            }
            if list.is_empty() {
                return Err(tell("There is no such report. Nothing was removed."));
            }
            let mut names: Vec<String> = store::ships(c)?.into_iter().filter(|s| list.iter().any(|r| r.ship == s.id)).map(|s| s.name).collect();
            names.dedup();
            let ids: Vec<i64> = list.iter().map(|r| r.id).collect();
            let rows = vec![("card.ship", names.join(", ")), ("card.count", list.len().to_string()), ("card.which", named(list.iter().map(line).collect(), more))];
            card(rows, list.iter().map(|r| json!([r.id, r.rev])).collect(), Box::new(move |c| {
                settle(edit::reports_delete(c, &ids)?)?;
                done(format!("{} reports removed.", ids.len()), json!({ "removed": ids }))
            }))
        }
        "delete_ship" => {
            let ship = find_ship(c, &args["ship"])?;
            let list = store::reports(c, ship.id)?;
            let of = json!([ship.json(), list.iter().map(|r| [r.id, r.rev]).collect::<Vec<_>>(), store::offhires(c, ship.id)?.iter().map(store::Offhire::json).collect::<Vec<_>>(), store::parties(c, ship.id)?.iter().map(store::Party::json).collect::<Vec<_>>()]);
            card(vec![("card.ship", ship.name.clone()), ("card.with", list.len().to_string())], of, Box::new(move |c| {
                settle(edit::ship_delete(c, ship.id)?)?;
                done(format!("{} removed with {} reports.", ship.name, list.len()), json!({ "removed": ship.id }))
            }))
        }
        "delete_offhire" => {
            let o = everyone(c, store::offhires)?.into_iter().find(|o| o.id == id).ok_or_else(gone)?;
            let which = format!("{}, {} – {} UTC", say(&format!("reason.{}", o.reason)), time::stamp(o.start), time::stamp(o.stop));
            card(vec![("card.ship", find_ship(c, &json!(o.ship))?.name), ("card.which", which)], o.json(), removed("Off-hire span", edit::offhire_delete))
        }
        "delete_party" => {
            let p = everyone(c, store::parties)?.into_iter().find(|p| p.id == id).ok_or_else(gone)?;
            let which = format!("{}, {}%", p.name, p.json()["share"]);
            card(vec![("card.ship", find_ship(c, &json!(p.ship))?.name), ("card.which", which)], p.json(), removed("Party", edit::party_delete))
        }
        "update_fuel" => {
            let f = find_fuel(c, args)?;
            if !f.own && (!f.id.starts_with("LPG") || act.may.iter().any(|k| *k != "slip" && !args[*k].is_null() && (*k != "clear" || args["clear"] != json!(["slip"])))) {
                return Err(tell("Of the built-in fuels only the `slip` of LPG can be changed. Nothing was done."));
            }
            just(Box::new(move |c| {
                let mut v = inner(args, f.json());
                v["id"] = json!(f.id);
                settle(edit::fuel_save(c, &json!({ "fuel": v }))?)?;
                done("Fuel changed.", json!({ "id": f.id }))
            }))
        }
        "delete_fuel" => {
            let f = Some(find_fuel(c, args)?).filter(|f| f.own).ok_or_else(|| tell("There is no such fuel of the user's own."))?;
            card(vec![("card.which", f.name.clone())], f.json(), Box::new(move |c| {
                settle(edit::fuel_delete(c, &f.id)?)?;
                done("Fuel removed.", json!({ "removed": f.id }))
            }))
        }
        "clear_sample" => {
            let ships: Vec<Ship> = store::ships(c)?.into_iter().filter(|s| s.sample).collect();
            let of = json!([ships.iter().map(Ship::json).collect::<Vec<_>>(), db::all(c, "SELECT id * 1000000 + rev FROM reports WHERE sample = 1 ORDER BY id", [], |r| r.get::<_, i64>(0))?, db::all(c, "SELECT id * 1000000 + rev FROM statements WHERE sample = 1 ORDER BY id", [], |r| r.get::<_, i64>(0))?]);
            if ships.is_empty() {
                return Err(tell("There is no sample to remove."));
            }
            let n = db::count(c, "SELECT count(*) FROM reports WHERE sample = 1", [])?;
            let rows = vec![("card.ship", ships.iter().map(|s| s.name.clone()).collect::<Vec<_>>().join(", ")), ("card.with", n.to_string())];
            card(rows, of, Box::new(move |c| {
                sample::clear(c)?;
                done("Sample removed.", json!({ "reports": n }))
            }))
        }
        _ => Err(tell("unknown action")),
    }
}

fn everyone<T>(c: &Connection, of: impl Fn(&Connection, i64) -> Out<Vec<T>>) -> Out<Vec<T>> {
    let mut out = vec![];
    for s in store::ships(c)? {
        out.extend(of(c, s.id)?);
    }
    Ok(out)
}

/// The tool that changes things, with the action asked for.
fn pick(name: &str, args: &Value, outside: bool) -> Out<&'static Act> {
    let edit: &Edit = EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    edit.act(args, outside)
}

fn write_file(app: &App, c: &Connection, args: &Value) -> Rpc {
    let mut a = args.clone();
    a["ship"] = json!(some_ship(c, args)?.map(|s| s.id));
    let v = export::export(app, &a)?;
    done(format!("Written to {}", v["file"].as_str().unwrap_or_default()), v)
}

fn run(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let (mut c, e) = (app.db()?, app.env());
    if !EDITS.iter().any(|e| e.name == name) {
        contract::may_read(name, args)?;
        return match name {
            STATUS => status(&c, args, &e.texts),
            VOYAGES => voyages(&c, args, &e.texts),
            REPORTS => reports(&c, args, &e.texts),
            STATEMENTS => statements(app, &c, args, &e.texts),
            ANNUAL => year(app, &c, args),
            EXPORT => write_file(app, &c, args),
            _ => Err(tell(format!("unknown tool: {name}"))),
        };
    }
    let act = pick(name, args, outside)?;
    let tx = c.transaction()?;
    let out = if act.name.starts_with("add_") {
        add(&tx, act, args)?
    } else {
        let plan = plan(app, &tx, act, args, &e.texts, &e.lang)?;
        if act.asks && given != Some(&json!(plan.stamp)) {
            return Err(tell(if given.is_some_and(|g| !g.is_null()) {
                "What this would change is no longer what the user approved, so nothing was done. Call it again to show a new card."
            } else {
                "This needs the user's approval on a card in the app. Nothing was done."
            }));
        }
        (plan.work)(&tx)?
    };
    tx.commit()?;
    if ["add_reports", "overwrite_reports"].contains(&act.name) {
        app.host.notify("notice.added", json!({ "ship": out["result"]["ship"], "n": out["result"]["n"] }));
    }
    Ok(out)
}

/// The screen's functions name a text by its key. An assistant gets the text.
fn plainly(app: &App, out: Rpc) -> Rpc {
    out.map_err(|Fault(code, text)| Fault(code, if text.starts_with("error.") { app.env().texts.t("en", &text, &[]) } else { text }))
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    plainly(app, run(app, name, &contract::meant_for(name, args), stamp, outside))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let args = &contract::meant_for(name, args);
    let make = || {
        let (c, act) = (app.db()?, pick(name, args, false)?);
        if !act.asks {
            return Err(tell(format!("`{}` needs no card", act.name)));
        }
        let texts = app.env().texts;
        let plan = plan(app, &c, act, args, &texts, lang)?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": texts.t(lang, &format!("card.{}", act.name), &[]), "rows": rows, "stamp": plan.stamp }))
    };
    plainly(app, make())
}
