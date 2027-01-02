//! What the reading tools say: the state of the screen in words, with the figures of the sums and none of its own.
use crate::app::{App, Env, with};
use crate::fields::{EDIT_ANSWERS, MOST, amounts, cats, tell};
use crate::model::*;
use crate::rpc::{Rpc, s};
use crate::text::Texts;
use crate::tools::edit_for;
use crate::{day, sample, simulate, store};
use serde_json::{Value, json};

pub const EXPECTED: &str = "An estimate from what the user wrote, for income earned in Korea in 2026 only. The company or the tax office may come to another figure.";

pub fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

/// A sum as people write it in their language.
fn digits(n: i64, lang: &str) -> String {
    let sep = match lang {
        "es" | "pt-BR" => ".",
        "fr" => "\u{202f}",
        _ => ",",
    };
    let plain = n.unsigned_abs().to_string();
    let parts: Vec<&str> = plain.as_bytes().rchunks(3).rev().filter_map(|x| std::str::from_utf8(x).ok()).collect();
    format!("{}{}", if n < 0 { "-" } else { "" }, parts.join(sep))
}

pub fn won(texts: &Texts, lang: &str, n: i64) -> String {
    texts.t(lang, "won", &[("n", digits(n, lang))])
}

/// The part of `{n, plural, =0 {..} one {..} other {..}}` that fits. Only this one form is used in the locales.
fn plural(text: &str, n: i64) -> String {
    let Some(at) = text.find("{n, plural,") else { return text.to_string() };
    let (mut depth, mut end) = (0, text.len());
    for (i, ch) in text[at..].char_indices() {
        depth += i32::from(ch == '{') - i32::from(ch == '}');
        if depth == 0 {
            end = at + i + 1;
            break;
        }
    }
    let inside = text[at..end].trim_start_matches("{n, plural,").trim_end_matches('}');
    let pick = |name: &str| {
        let from = inside.find(&format!("{name} {{"))? + name.len() + 2;
        let mut depth = 1;
        let len = inside[from..].char_indices().find(|(_, ch)| {
            depth += i32::from(*ch == '{') - i32::from(*ch == '}');
            depth == 0
        });
        Some(inside[from..].get(..len.map_or(inside.len() - from, |l| l.0))?.to_string())
    };
    let one = (n == 1).then(|| pick("one")).flatten();
    let part = pick(&format!("={n}")).or(one).or_else(|| pick("other")).unwrap_or_default();
    format!("{}{}{}", &text[..at], part.replace('#', &n.to_string()), &text[end..])
}

/// Texts of the locales, for an assistant that answers in the app's language.
pub struct Say {
    pub env: Env,
}

impl Say {
    fn t(&self, key: &str) -> String {
        self.env.texts.t(&self.env.lang, key, &[])
    }

    fn vars(&self, key: &str, vars: &Value) -> String {
        let text = plural(&self.t(key), vars["n"].as_i64().unwrap_or(0));
        vars.as_object().into_iter().flatten().fold(text, |text, (k, v)| text.replace(&format!("{{{k}}}"), &self.value(v)))
    }

    /// A name or a sum inside a sentence: text, `{"t": key}` or `{"won": n}`.
    fn value(&self, v: &Value) -> String {
        match (v["t"].as_str(), v["won"].as_i64()) {
            (Some(key), _) => self.t(key),
            (_, Some(n)) => won(&self.env.texts, &self.env.lang, n),
            _ => v.as_str().map_or_else(|| if v.is_null() { String::new() } else { v.to_string() }, String::from),
        }
    }

    fn note(&self, n: &Value) -> Value {
        n["key"].as_str().map_or(Value::Null, |key| json!(self.vars(key, &n["vars"])))
    }

    fn notes(&self, list: &Value) -> Value {
        list.as_array().into_iter().flatten().map(|n| self.note(n)).collect()
    }

    /// A question with what to call for each answer.
    fn ask(&self, ask: &Value) -> Value {
        let option = |o: &Value| {
            let (args, method) = (&o["call"]["args"], o["call"]["method"].as_str());
            let does = match method {
                Some("me.save") => json!({ "call": { "tool": EDIT_ANSWERS, "args": { "action": "set", "answers": args["body"] } } }),
                Some(_) => json!({ "call": { "tool": edit_for(&s(args, "kind")), "args": { "action": "update", "changes": [{ "id": args["id"], "v": args["v"], "set": args["body"] }] } } }),
                None => opened(&o["open"]),
            };
            with(json!({ "answer": self.t(o["label"].as_str().unwrap_or_default()) }), does)
        };
        json!({ "question": self.note(ask), "options": ask["options"].as_array().into_iter().flatten().map(option).collect::<Vec<_>>() })
    }

    fn asks(&self, list: &Value) -> Value {
        list.as_array().into_iter().flatten().map(|a| self.ask(a)).collect()
    }
}

fn opened(open: &Value) -> Value {
    if open.is_null() {
        return Value::Null;
    }
    let (kind, preset) = (s(open, "kind"), with(json!({}), open["preset"].clone()));
    let (args, first) = if open["id"].is_i64() {
        let first = if preset == json!({}) { "Ask which record it is about and what to `set`." } else { "Ask whether the record is the one it is about." };
        (json!({ "action": "update", "changes": [{ "id": open["id"], "set": preset }] }), first)
    } else {
        let record = if kind == "job" { with(json!({ "kind": kind }), preset) } else { preset };
        (json!({ "action": "add", "records": [record] }), "Ask for the fields that are missing.")
    };
    json!({ "call": { "tool": edit_for(&kind), "args": args }, "first": first })
}

pub fn summary(say: &Say, st: &Value) -> Rpc {
    let r = &st["result"];
    let made_up = st["sample"].as_i64().unwrap_or(0);
    let mixed = if made_up > 0 { " Made-up sample data is mixed in: tell the user." } else { "" };
    let days = say.vars(&format!("date.{}", st["phase"].as_str().unwrap_or("year")), &json!({ "n": st["days_left"] }));
    let base = json!({ "year": day::YEAR, "today": st["today"], "about": EXPECTED, "sample": { "mixed_in": made_up > 0, "records": made_up }, "amounts_hidden": st["hide"], "calendar": days });
    if r.is_null() {
        return done(format!("No salary or 3.3% income is written yet, so there is no estimate.{mixed}"), with(base, json!({ "estimate": { "kind": "no_income" } })));
    }
    let named = |x: &Value, prefix: &str, tail: &str| match x["key"].as_str() {
        Some("pay") => x["name"].clone(),
        Some(key) => json!(say.vars(&format!("{prefix}.{key}{tail}"), &x["vars"])),
        None => Value::Null,
    };
    let steps: Vec<Value> = r["steps"].as_array().into_iter().flatten().map(|x| {
        let parts: Vec<Value> = x["sub"].as_array().into_iter().flatten().map(|p| json!({ "key": p["key"], "name": named(p, "sub", ""), "amount": p["amount"] })).collect();
        json!({ "key": x["key"], "name": named(x, "step", ".name"), "amount": x["amount"], "taken_off": x["minus"], "parts": parts })
    }).collect();
    let left: Vec<Value> = r["left"].as_array().into_iter().flatten().map(|x| json!({ "name": say.value(&x["name"]), "why": say.note(&x["note"]) })).collect();
    let amount = digits(r["amount"].as_i64().unwrap_or(0), "en");
    let said = match r["kind"].as_str() {
        Some("refund") => format!("Estimated refund: {amount} won."),
        Some("owe") => format!("Estimated tax still to pay: {amount} won."),
        Some("zero") => "Estimated: nothing to get back and nothing to pay.".into(),
        _ => format!("Estimated tax for the year: {amount} won. A refund cannot be worked out until the income tax withheld by every job in `need_income_tax_of` is written."),
    };
    done(format!("{said} This is an estimate.{mixed}"), with(base, json!({
        "estimate": { "kind": r["kind"], "amount": r["amount"] }, "already_withheld": r["paid"], "tax_of_the_year": r["tax"], "income_deductions": r["income_deduct"], "tax_credits": r["credit"],
        "way": if r["path"] == "standard" { json!({ "used": "standard credit", "amount": r["standard"], "about": "Better than itemizing, so insurance, medical, tuition, donations and rent are not counted." }) } else { json!({ "used": "itemized" }) },
        "february_at_the_company": r["feb"], "may_filed_by_the_user": r["may"], "only_filed_in_may": r["may_only"], "hand_in_slips_of_earlier_companies": r["many_jobs"], "needs_real_side_expense": r["side_expense_missing"],
        "need_income_tax_of": r["need_held"], "steps": steps, "estimated_parts": say.notes(&r["guessed"]), "not_counted": left, "never_worked_out_here": say.t("how.never"),
    })))
}

/// The rows of one list of the state that fit, their notes in words. At most `MOST` from `offset` on.
fn rows(say: &Say, of: Vec<Value>, args: &Value, name: &str) -> Value {
    let words = s(args, "text").to_lowercase();
    let named = |r: &Value| words.is_empty() || ["name", "title", "label"].iter().any(|k| r[*k].as_str().is_some_and(|t| t.to_lowercase().contains(&words)));
    let all: Vec<Value> = of.into_iter().filter(named).map(|mut row| {
        if !row["note"].is_null() {
            row["note"] = say.note(&row["note"]);
        }
        if row["notes"].is_array() {
            row["notes"] = say.notes(&row["notes"]);
        }
        row
    }).collect();
    let (total, from) = (all.len(), args["offset"].as_u64().unwrap_or(0) as usize);
    let page: Vec<Value> = all.into_iter().skip(from).take(MOST).collect();
    json!({ "total": total, "more": total.saturating_sub(from + page.len()), name: page })
}

fn list_of(st: &Value, key: &str) -> Vec<Value> {
    st[key].as_array().cloned().unwrap_or_default()
}

fn listed(st: &Value, what: &str, out: Value) -> Rpc {
    let more = out["more"].as_u64().unwrap_or(0);
    let on = if more > 0 { format!(" {more} more: ask again with `offset`.") } else { String::new() };
    done(format!("{} {what}.{on}", out["total"]), with(out, json!({ "sample_records": st["sample"] })))
}

pub fn incomes(say: &Say, st: &Value, args: &Value) -> Rpc {
    let of = [("job", "jobs"), ("side", "sides")].iter().flat_map(|(kind, key)| list_of(st, key).into_iter().map(|r| with(json!({ "kind": kind }), r)).collect::<Vec<_>>()).collect();
    listed(st, "incomes", rows(say, of, args, "incomes"))
}

pub fn family(say: &Say, st: &Value) -> Rpc {
    listed(st, "family members", with(rows(say, list_of(st, "family"), &Value::Null, "family"), json!({ "same_person_twice": st["same_people"] })))
}

pub fn spendings(say: &Say, st: &Value, args: &Value) -> Rpc {
    if let Some(cat) = args["category"].as_str().filter(|c| Cat::read(c).is_none()) {
        return Err(tell(format!("`category` cannot be `{cat}`. It is one of: {}", cats().join(", "))));
    }
    let fits = |r: &Value| ["category", "person"].iter().all(|k| args[*k].is_null() || r[*k] == args[*k]);
    listed(st, "spendings", rows(say, list_of(st, "spends").into_iter().filter(fits).collect(), args, "spendings"))
}

pub fn todos(say: &Say, st: &Value) -> Rpc {
    listed(st, "things to do", rows(say, list_of(st, "todos"), &Value::Null, "todos"))
}

pub fn about_me(st: &Value) -> Rpc {
    let mut answers = st["me"].clone();
    let left = answers["unknown"].take();
    answers.as_object_mut().map(|m| m.remove("unknown"));
    done(format!("{left} answers that matter now are missing."), json!({ "answers": answers, "missing": left }))
}

pub fn note(st: &Value) -> Rpc {
    let empty = st["note"]["text"] == "";
    done(if empty { "The note is empty: ask what happened this year." } else { "What the user wrote about this year." }, st["note"].clone())
}

pub fn check(say: &Say, st: &Value, args: &Value) -> Rpc {
    let asked: Vec<&str> = args["status"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let claims: Vec<Value> = st["claims"].as_array().into_iter().flatten().filter(|c| if asked.is_empty() { c["status"] != "none" } else { asked.iter().any(|a| c["status"] == *a) }).map(|c| {
        let key = c["key"].as_str().unwrap_or_default();
        json!({ "key": key, "name": say.t(&format!("claim.{key}.name")), "what": say.t(&format!("claim.{key}.mean")), "status": c["status"], "person": c["person"], "written": c["amount"], "deducted": c["counted"],
            "saves_now": c["saves"], "limit_reached": c["full"], "room": c["room"], "enough": c["need"], "could_save": c["gain"], "why": say.notes(&c["notes"]), "questions": say.asks(&c["asks"]), "records": c["ids"], "simulate": c["try"] })
    }).collect();
    let papers: Vec<Value> = st["docs"].as_array().into_iter().flatten().map(|x| json!({ "record": x["rec"], "paper": x["doc"], "what": say.t(&format!("doc.{}", x["doc"].as_str().unwrap_or_default())), "for": say.value(&x["name"]), "ready": x["on"] })).collect();
    let cards: Vec<Value> = st["finds"]["cards"].as_array().into_iter().flatten().map(|x| {
        let key = x["claim"].as_str().unwrap_or_default();
        json!({ "card": x["key"], "claim": key, "name": say.t(&format!("claim.{key}.name")), "person": x["person"], "why": x["why"], "ask": x["ask"], "evidence": x["evidence"], "could_save": x["gain"], "needs_amount": x["need_amount"],
            "done": x["done"], "questions": say.asks(&x["asks"]), "if_yes": opened(&x["open"]) })
    }).collect();
    let found = if st["finds"].is_null() {
        json!({ "cards": [], "about": "Not searched yet. The user can press the button on the screen, or read tax_refund_note and compare it with `deductions` yourself." })
    } else {
        json!({ "cards": cards, "out_of_date": st["finds"]["stale"] })
    };
    let zero = if st["tax_zero"] == true { " The tax of the year is already 0, so more deductions bring nothing." } else { "" };
    done(format!("{} deductions.{zero} All figures are estimates; they overlap, so they do not add up.", claims.len()), json!({
        "deductions": claims, "tax_is_zero": st["tax_zero"], "papers": papers, "found": found, "dismissed": st["dismissed"], "sample_records": st["sample"], "year_over": st["phase"] != "year",
        "about": "`saves_now` is the tax this deduction takes off now. `could_save` is what it would take off if the answer is yes (`ask`) or with `enough` won more (`more`; for `card` with 1,000,000 won more on a debit card).",
    }))
}

pub fn simulated(app: &App, say: &Say, args: &Value) -> Rpc {
    let (given, takes) = (&args["amounts"], amounts());
    for (k, v) in given.as_object().into_iter().flatten() {
        let ok = v.as_i64().is_some_and(|n| (0..=if k == "person" { 1 } else { TOP }).contains(&n));
        if takes["properties"].get(k).is_none() || !ok {
            let keys: Vec<&String> = takes["properties"].as_object().into_iter().flatten().map(|p| p.0).collect();
            return Err(tell(format!("`amounts.{k}`: the fields are {}. Each is a whole number of won from 0 to {TOP}, and `person` is 0 or 1.", keys.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(", "))));
        }
    }
    let c = app.db()?;
    let out = simulate::run(&store::load(&c)?, given, day::today());
    let rows: Vec<Value> = out["fields"].as_array().into_iter().flatten().map(|f| {
        let key = f["key"].as_str().unwrap_or_default();
        let name = if f["category"] == true { format!("cat.{key}") } else { "try.person".into() };
        json!({ "key": key, "name": say.t(&name), "not_possible": say.note(&f["off"]), "room": f["room"], "enough": f["need"], "saves_alone": f["gain"] })
    }).collect();
    let over = day::phase(day::today()) != "year";
    let said = format!("{} won less tax, as an estimate. Nothing was saved.{}", digits(out["more"].as_i64().unwrap_or(0), "en"), if over { " The year 2026 is over: only money already paid in 2026 counts." } else { "" });
    done(said, json!({ "before": out["before"], "after": out["after"], "less_tax": out["more"], "amounts": rows, "year_over": over, "sample_records": sample::count(&c)?, "about": EXPECTED }))
}
