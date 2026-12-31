//! What the model reads out of a charter party: conditions, how much of a stoppage counts, and the words of a note.
use crate::doc::{self, BEGINS, Case, TERMS, list, port, port_mut, text};
use crate::num::{self, dec, dec_text, money};
use crate::sof::Source;
use crate::{ask, calc, edit, store};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, Env};
use std::collections::BTreeSet;

const PROMPT: &str = "Read the laytime clause of a voyage charter party and fill in what it says. For each field give `value` and `quote`.\n\
    - quote: the words of the text the value is taken from, copied letter by letter. When the text does not say it, leave both `value` and `quote` empty. Never guess.\n\
    - rate: cargo tons loaded or discharged. dem: demurrage. des: despatch. Only the number, and `per` says whether it is for a day or an hour. When rates for loading and discharging differ, take the one for `port`.\n\
    - half: `yes` when despatch is half of demurrage.\n\
    - term: what the week leaves out. shinc = Sundays and holidays included; sun = Sundays and holidays excluded; sat12 = also from Saturday noon; sat12_mon8 = Saturday noon to Monday 08:00; satsun = Saturdays and Sundays; fri17 = Friday 17:00 to Sunday; satsun_mon8 = Saturday 00:00 to Monday 08:00; fri17_mon8 = Friday 17:00 to Monday 08:00; fri = Fridays and holidays; wed17_sat8 = Wednesday 17:00 to Saturday 08:00; fri15_sat2230 = Friday 15:00 to Saturday 22:30; cqd = customary quick despatch.\n\
    - uu: time worked in the excluded periods: none = does not count (even if used), all = time used counts in full (unless used), half = half of the time used counts.\n\
    - begin: when laytime starts after the notice of readiness. nor = at once; 6h, 12h, 24h = hours later; cal7, cal8 = next calendar day at 07:00 or 08:00; work7, work730, work8 = next working day; shift7, shift8 = next working shift at 07:00 or 08:00; two = the next 14:00 or 08:00 (notice before noon, or in the afternoon); or_ in front = or when work begins, if sooner.\n\
    - way: port = each port by itself, average = time saved in one port set off against the other, reversible = one laytime for all ports.\n\
    - once: `yes` for once on demurrage, always on demurrage. cap: the most demurrage that can be due.";

const UU: &[&str] = &["none", "all", "half"];
const WAYS: &[&str] = &["port", "average", "reversible"];

fn fields(id: &str) -> Vec<(String, &'static str)> {
    let in_port = ["rate", "term", "uu", "begin", "dem", "des", "half"].map(|k| (format!("port/{id}/{k}"), k));
    in_port.into_iter().chain(["way", "once", "cap"].map(|k| (k.to_string(), k))).collect()
}

fn schema() -> Value {
    let field = |of: Option<Vec<&str>>, per: bool| {
        let value = of.map_or(json!({ "type": "string" }), |all| json!({ "type": "string", "enum": all.into_iter().chain([""]).collect::<Vec<_>>() }));
        let mut f = json!({ "value": value, "quote": { "type": "string" } });
        if per {
            f["per"] = json!({ "type": "string", "enum": ["day", "hour", ""] });
        }
        ask::strict(f)
    };
    let yes = || Some(vec!["yes", "no"]);
    ask::strict(json!({
        "rate": field(None, true), "term": field(Some(TERMS.iter().map(|t| t.0).collect()), false), "uu": field(Some(UU.to_vec()), false), "begin": field(Some(BEGINS.to_vec()), false),
        "dem": field(None, true), "des": field(None, true), "half": field(yes(), false), "way": field(Some(WAYS.to_vec()), false), "once": field(yes(), false), "cap": field(None, false),
    }))
}

/// The value as it is saved, when the text bears it out.
fn value(key: &str, f: &Value, src: &Source) -> Value {
    let (v, quote) = (text(f, "value").trim(), text(f, "quote"));
    if v.is_empty() || !src.has(quote) {
        return Value::Null;
    }
    match key {
        "rate" | "dem" | "des" | "cap" => {
            let n = num::typed(&v.replace([',', ' '], "")).filter(|n| ask::numbers(quote).contains(n) && (*n > 0 || key != "rate"));
            n.map(|n| if f["per"] == "hour" { n * 24 } else { n }).map_or(Value::Null, |n| json!(dec_text(n)))
        }
        "term" => TERMS.iter().find(|t| t.0 == v).map_or(Value::Null, |t| json!({ "key": t.0 })),
        "half" | "once" => match v {
            "yes" => json!(true),
            "no" => json!(false),
            _ => Value::Null,
        },
        _ => {
            let of = match key {
                "uu" => UU,
                "begin" => BEGINS,
                _ => WAYS,
            };
            if of.contains(&v) { json!(v) } else { Value::Null }
        }
    }
}

fn now(doc: &Value, at: &str) -> Value {
    if at == "way" { json!(edit::way_now(doc)) } else { edit::get(&mut doc.clone(), at).unwrap_or_default() }
}

pub fn read(app: &App, args: &Value) -> Rpc {
    let words = text(args, "text").trim();
    if words.is_empty() {
        return Err(user("error.nothing"));
    }
    if words.chars().count() > edit::CLAUSE {
        return Err(user("error.too_long"));
    }
    let kept = store::load(&app.db()?, store::id_of(args)?)?;
    let id = text(args, "port");
    let p = port(&kept.doc, id).ok_or_else(|| user("error.gone"))?;
    let about = json!({ "kind": if p["kind"] == "load" { "loading" } else { "discharging" }, "name": p["name"] });
    let answer = ask::text(app, PROMPT, &json!({ "port": about, "text": words }), &schema()).ok_or_else(|| user("error.no_ai"))?;
    let src = Source::of(words, num::today());
    let rows: Vec<Value> = fields(id)
        .into_iter()
        .map(|(at, key)| {
            let v = value(key, &answer[key], &src);
            let quote = if v.is_null() { "" } else { text(&answer[key], "quote") };
            json!({ "at": at, "now": now(&kept.doc, &at), "value": v, "quote": quote })
        })
        .collect();
    Ok(json!({ "v": kept.v, "by": "ai", "text": words, "fields": rows }))
}

fn fresh(c: &plugin_kit::rusqlite::Connection, args: &Value) -> Out<i64> {
    let id = store::id_of(args)?;
    if args["v"] == store::load(c, id)?.v { Ok(id) } else { Err(user("error.stale")) }
}

pub fn apply(c: &plugin_kit::rusqlite::Connection, args: &Value, named: edit::Named) -> Out<i64> {
    let id = fresh(c, args)?;
    let given = text(args, "port");
    let wanted: Vec<(String, Value)> = list(args, "fields").iter().map(|f| Ok((text(f, "at").to_string(), store::resolve(c, &f["value"])?))).collect::<Out<_>>()?;
    store::change(c, id, |d| {
        port(d, given).ok_or_else(|| user("error.gone"))?;
        if let Some((_, way)) = wanted.iter().find(|w| w.0 == "way") {
            edit::way(d, way.as_str().unwrap_or_default(), named)?;
        }
        let mut sets: Vec<(String, Value)> = wanted.iter().filter(|w| w.0 != "way").cloned().collect();
        // Despatch follows demurrage while `half` is on, so that is decided first.
        sets.sort_by_key(|s| match s.0.rsplit('/').next() {
            Some("dem") => 0,
            Some("half") => 1,
            _ => 2,
        });
        // The money of a pool comes from its own rates.
        let pool = port(d, given).and_then(|p| p["pool"].as_str()).map(String::from);
        let of_pool: Vec<(String, Value)> = sets.iter().filter_map(|(at, v)| Some((format!("pool/{}/{}", pool.as_ref()?, ["dem", "des", "half"].iter().find(|k| at.ends_with(&format!("/{k}")))?), v.clone()))).collect();
        sets.extend(of_pool);
        if args["text"].is_string() {
            sets.push(("clause".into(), args["text"].clone()));
        }
        edit::set(d, &sets)
    })?;
    Ok(id)
}

// ---------- how much of a stoppage counts

const ADVICE: &str = "You help to settle laytime. `clause` is the laytime clause of the charter party, `rows` are stoppages and delays in port with their reasons. For each row say how many percent of its time counts as laytime under the clause (0 = does not count, 100 = counts in full).\n\
    - When only some of the cranes or holds stand still and the clause lets time count in proportion, take the share that goes on: one of four cranes broken = 75.\n\
    - quote: the words of the clause it rests on, copied letter by letter. because: one short sentence.\n\
    - When the clause does not settle it, `pct` is -1 and `quote` is empty. Do not use what is usual elsewhere.";

/// The numbers of a reason, also those in words, and what is left of one after another: one of four cranes leaves 3.
fn counts(why: &str) -> BTreeSet<i128> {
    const WORDS: &[&str] = &["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
    let mut all = ask::numbers(why);
    all.extend(crate::sof::fold(why).split(|c: char| !c.is_alphabetic()).filter_map(|w| WORDS.iter().position(|x| *x == w)).map(|n| (n as i128 + 1) * 1_000_000));
    let left: Vec<i128> = all.iter().flat_map(|a| all.iter().map(move |b| (a - b).abs())).collect();
    all.extend(left);
    all
}

/// Demurrage above zero, despatch below, before what was agreed.
fn net(doc: &Value) -> Option<i64> {
    let t = calc::run(&Case::of(doc)).total.sum;
    let n = t.amount?;
    Some(if t.kind == Some(calc::Kind::Despatch) { -n } else { n })
}

pub fn advice(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    let kept = store::load(&app.db()?, store::id_of(args)?)?;
    let id = text(args, "port");
    let p = port(&kept.doc, id).ok_or_else(|| user("error.gone"))?;
    let rows: Vec<&Value> = list(p, "records").iter().filter(|r| r["kind"] != "work").collect();
    let clause = text(&kept.doc, "clause");
    let mut said: Vec<Value> = vec![Value::Null; rows.len()];
    if !clause.trim().is_empty() && !rows.is_empty() {
        let input = json!({ "clause": clause, "rows": rows.iter().enumerate().map(|(n, r)| json!({ "n": n, "kind": r["kind"], "why": r["why"], "from": r["from"], "to": r["to"] })).collect::<Vec<_>>() });
        let row = json!({ "n": { "type": "integer" }, "pct": { "type": "integer" }, "because": { "type": "string" }, "quote": { "type": "string" } });
        let system = format!("{ADVICE}\nWrite `because` in {}.", ask::language(&env.lang));
        let answer = ask::text(app, &system, &input, &ask::strict(json!({ "rows": ask::list_of(row) }))).ok_or_else(|| user("error.no_ai"))?;
        for r in list(&answer, "rows") {
            if let Some(slot) = r["n"].as_u64().and_then(|n| said.get_mut(n as usize)) {
                *slot = r.clone();
            }
        }
    }
    let src = Source::of(clause, num::today());
    let before = net(&kept.doc);
    let known = ask::numbers(clause);
    let rows: Vec<Value> = rows
        .iter()
        .zip(&said)
        .map(|(r, a)| {
            let pct = a["pct"].as_i64().filter(|p| (0..=100).contains(p) && src.has(text(a, "quote")));
            let mut fine: BTreeSet<i128> = known.union(&counts(text(r, "why"))).copied().collect();
            fine.extend(pct.iter().flat_map(|p| [*p, 100 - p, 100]).map(|n| i128::from(n) * 1_000_000));
            let because = Some(text(a, "because")).filter(|b| pct.is_some() && ask::numbers(b).is_subset(&fine)).unwrap_or_default();
            let gap = pct.and_then(|pct| {
                let mut d = kept.doc.clone();
                set_rate(&mut d, id, text(r, "id"), pct).ok()?;
                Some(net(&d)? - before?)
            });
            json!({ "record": r["id"], "from": r["from"], "to": r["to"], "why": r["why"], "now": r["pct"], "pct": pct, "because": because, "quote": if pct.is_some() { text(a, "quote") } else { "" }, "gap": gap })
        })
        .collect();
    Ok(json!({ "v": kept.v, "rows": rows }))
}

/// A rate set by hand over the same time would hide the record's, so it goes.
fn set_rate(d: &mut Value, id: &str, record: &str, pct: i64) -> Out<()> {
    let p = port_mut(d, id).ok_or_else(|| user("error.gone"))?;
    let r = p["records"].as_array_mut().into_iter().flatten().find(|r| r["kind"] != "work" && r["id"] == record).ok_or_else(|| user("error.changed"))?;
    r["pct"] = json!(pct);
    let (from, to) = (text(r, "from").to_string(), text(r, "to").to_string());
    for r in p["rows"].as_array_mut().into_iter().flatten().filter(|r| text(r, "from") >= from.as_str() && text(r, "to") <= to.as_str()) {
        r["pct"] = Value::Null;
    }
    Ok(())
}

pub fn advice_apply(c: &plugin_kit::rusqlite::Connection, args: &Value) -> Out<i64> {
    let id = fresh(c, args)?;
    store::change(c, id, |d| {
        for r in list(args, "rows") {
            let pct = r["pct"].as_i64().filter(|p| (0..=100).contains(p)).ok_or_else(|| user("error.pct"))?;
            set_rate(d, text(args, "port"), text(r, "record"), pct)?;
        }
        Ok(())
    })?;
    Ok(id)
}

// ---------- the note for the other side

/// 7 days 19:12 in the person's language.
pub fn span(env: &Env, lang: &str, cm: i64) -> String {
    let (d, h, m) = num::dhm(cm.abs());
    format!("{} {h:02}:{m:02}", env.texts.t(lang, "paper.days", &[("n", d.to_string())]))
}

/// What is certain, in fixed sentences.
fn by_rules(env: &Env, s: &calc::Sum, sums: (&str, u32)) -> String {
    let t = |key: &str, vars: &[(&str, String)]| env.texts.t(&env.lang, key, vars);
    let span = |cm: i64| span(env, &env.lang, cm);
    let mut out = vec![];
    if let (Some(a), Some(u)) = (s.allowed, s.used) {
        out.push(t("note.allowed", &[("allowed", span(a)), ("used", span(u))]));
    }
    if let Some(at) = s.dem_at {
        out.push(t("note.begins", &[("at", num::at_text(at))]));
    }
    if let (Some(kind), Some(amount), Some(left)) = (s.kind, s.amount, s.left) {
        let vars = [("time", span(left)), ("amount", format!("{} {}", sums.0, money(amount, sums.1)))];
        out.push(match kind {
            calc::Kind::Demurrage => t("note.dem", &vars),
            calc::Kind::Despatch => t("note.des", &vars),
            calc::Kind::Even => t("note.even", &[]),
        });
    }
    out.join(" ")
}

pub fn note(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    let kept = store::load(&app.db()?, store::id_of(args)?)?;
    let case = Case::of(&kept.doc);
    let s = calc::run(&case);
    let rules = by_rules(&env, &s.total.sum, (text(&kept.doc, "currency"), case.digits));
    if s.total.sum.used.is_none() {
        return Ok(json!({ "text": rules, "by": "rules" }));
    }
    let port = |(p, o): (&Value, &calc::PortOut)| {
        // From the timetable and not from the records: on demurrage a stoppage counts whatever its record says.
        let rows = |only: fn(&calc::Row) -> bool| -> Vec<Value> {
            let reason = |r: &calc::Row| match r.cause {
                _ if !r.why.is_empty() => r.why.clone(),
                Some(calc::Cause::Holiday) => format!("holiday {}", r.holiday),
                Some(calc::Cause::Worked) => "work in a period the terms leave out".into(),
                Some(calc::Cause::Term) => "left out by the terms".into(),
                None => String::new(),
            };
            o.rows.iter().filter(|r| only(r)).take(60).map(|r| json!({ "from": num::at_text(r.from), "to": num::at_text(r.to), "counts_percent": r.pct, "reason": reason(r) })).collect()
        };
        json!({ "name": p["name"], "kind": p["kind"], "start": o.sum.start.map(num::at_text), "end": p["end"], "allowed": o.sum.allowed.map(|n| span(&env, &env.lang, n)), "used": o.sum.used.map(|n| span(&env, &env.lang, n)), "not_counted_in_full": rows(|r| r.pct < 100 && !r.over), "counted_because_on_demurrage": rows(|r| r.over) })
    };
    let facts = json!({ "result": rules, "vessel": kept.doc["vessel"], "voyage": kept.doc["voyage"], "ports": list(&kept.doc, "ports").iter().zip(&s.ports).map(port).collect::<Vec<_>>() });
    let system = format!(
        "Write the note that goes with a laytime statement to the other party: what was allowed and used, what did not count and why, when demurrage began, and the amount. Three to six plain sentences in {}, without a salutation, a heading or a list.\n\
         Use only facts of the input and copy its numbers, dates and times as they are written. Never work out a number, not even a sum, a difference or a count.",
        ask::language(&env.lang)
    );
    let answer = ask::text(app, &system, &facts, &ask::strict(json!({ "text": { "type": "string" } })));
    let known = ask::numbers(&facts.to_string());
    let fine = answer.map(|a| text(&a, "text").trim().to_string()).filter(|t| !t.is_empty() && t.chars().count() <= 4000 && ask::numbers(t).is_subset(&known));
    Ok(match fine {
        Some(t) => json!({ "text": t, "by": "ai" }),
        None => json!({ "text": rules, "by": "rules" }),
    })
}

/// Rates as they are read by a person.
pub fn shown_rate(v: &Value) -> String {
    v.as_str().and_then(dec).map(|n| num::commas(&dec_text(n))).unwrap_or_default()
}

/// The name of a term in a language.
pub fn term_name(env: &Env, lang: &str, term: &Value) -> String {
    let key = text(term, "key");
    let own = text(term, "name");
    if key == "own" && !own.is_empty() { own.to_string() } else { env.texts.t(lang, &format!("term.{key}"), &[]) }
}

/// Whether a term leaves anything out.
pub fn uu_name(env: &Env, lang: &str, p: &Value) -> Option<String> {
    if doc::counts_all(text(&p["term"], "key")) {
        return None;
    }
    let uu = text(p, "uu");
    Some(if uu == "own" { format!("{}%", doc::uu(p)) } else { env.texts.t(lang, &format!("uu.{uu}"), &[]) })
}
