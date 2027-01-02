//! What an assistant may give: the fields of every kind with what they mean, and why a value was refused.
use crate::app::with;
use crate::day;
use crate::model::*;
use crate::rpc::{Fault, Out, USER_ERROR};
use serde_json::{Map, Value, json};

pub const SUMMARY: &str = "tax_refund_summary";
pub const INCOMES: &str = "tax_refund_incomes";
pub const FAMILY: &str = "tax_refund_family";
pub const SPENDINGS: &str = "tax_refund_spendings";
pub const ANSWERS: &str = "tax_refund_answers";
pub const NOTE: &str = "tax_refund_note";
pub const TODOS: &str = "tax_refund_todos";
pub const CHECK: &str = "tax_refund_check";
pub const SIMULATE: &str = "tax_refund_simulate";
pub const EDIT_INCOME: &str = "tax_refund_edit_income";
pub const EDIT_FAMILY: &str = "tax_refund_edit_family";
pub const EDIT_SPENDING: &str = "tax_refund_edit_spending";
pub const EDIT_ANSWERS: &str = "tax_refund_edit_answers";
pub const EDIT_NOTE: &str = "tax_refund_edit_note";
pub const EDIT_TODO: &str = "tax_refund_edit_todo";
pub const EDIT_FOUND: &str = "tax_refund_edit_found";
pub const SETTINGS: &str = "tax_refund_settings";
pub const SAMPLE: &str = "tax_refund_sample";
pub const MOST: usize = 100;

/// An error for the assistant, in plain English.
pub fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

pub fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}
pub fn one_of(of: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": of, "description": about })
}
fn money(about: &str) -> Value {
    json!({ "type": ["integer", "null"], "minimum": 0, "maximum": TOP, "description": about })
}
pub fn number(about: &str) -> Value {
    json!({ "type": "integer", "description": about })
}
fn tri(about: &str) -> Value {
    one_of(&["yes", "no", "unknown"], about)
}
pub fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}
pub fn list_of(item: Value, most: usize, about: &str) -> Value {
    json!({ "type": "array", "minItems": 1, "maxItems": most, "items": item, "description": about })
}

pub fn cats() -> Vec<&'static str> {
    Cat::ALL.iter().map(|c| c.key()).collect()
}

/// The fields of one kind, as the assistant may give them.
pub fn fields(kind: &str) -> Value {
    match kind {
        "job" => json!({
            "name": text("The company, at most 40 characters."),
            "from": number("First month of work in 2026, 1 to 12. Default 1."), "to": number("Last month of work in 2026. Default 12."),
            "pay_kind": one_of(&["annual", "month", "total"], "What `pay` is: a yearly salary (default), one month's pay, or all that was paid in 2026."),
            "pay": money("Before tax, without what is tax-free such as a meal allowance."), "bonus": money("For the whole year. Not with pay_kind `total`."),
            "held_kind": one_of(&["month", "total"], "Whether the withheld sums below are for one month (default) or for all of 2026."),
            "pension": money("National pension withheld. Null when not known: it is estimated."), "health": money("Health insurance with long-term care. Null: estimated."), "employment": money("Employment insurance. Null: estimated."),
            "income_tax": money("Income tax withheld. Null when not known: then no refund can be worked out, only the tax. Never put 0 for unknown."), "local_tax": money("Local income tax withheld. Null: 10% of income_tax."),
            "bonus_tax": money("Income tax withheld from the bonus, only with held_kind `month`."),
            "sme": one_of(&["none", "youth", "other"], "Tax cut for people at small companies: `youth` 90%, `other` 70% (60 and over, disabled, back after a career break). One kind for all jobs."),
        }),
        "side" => json!({ "name": text("What the work was, at most 40 characters."), "month": number("The month it was paid, 1 to 12."), "gross": money("Before the 3.3% was taken off, 1 or more. When only the received sum is known: received / 0.967.") }),
        "family" => json!({
            "relation": one_of(&["spouse", "child", "parent", "sibling"], "`child` also grandchildren, `parent` also grandparents and the spouse's parents. One spouse at most."),
            "name": text("At most 20 characters. May be left out."), "birth_year": json!({ "type": ["integer", "null"], "minimum": 1900, "maximum": day::YEAR, "description": "Needed for everyone but a spouse." }),
            "disabled": json!({ "type": "boolean" }), "low_income": tri("Whether their yearly income is 1,000,000 won or less (salary only: 5,000,000 or less). Ask the user; `unknown` keeps them out of the sums."),
            "claimed": tri("Whether someone else already takes the deduction for them. Ask the user; `unknown` keeps them out."),
            "born": one_of(&["no", "first", "second", "third"], "Only for a child born or adopted in 2026: which child it is. `third` also for later ones."),
        }),
        "spend" => json!({
            "category": one_of(&cats(), "`card_*` only for totals by means of payment (card_market: traditional markets, card_transit: public transport, card_culture: books, shows, gyms). `glasses`, `postpartum` and `medical` for health, `tuition`, `academy` (arts and sports of small children) and `uniform` for education, `rent` for monthly rent, `housing_sub` for the housing subscription savings, `jeonse_loan` for what was paid back of a jeonse loan, `mortgage` for its interest, `public_pension` for national pension paid by oneself, `religious` for gifts to a religious body, `hometown` for the hometown love donation."),
            "title": text("At most 60 characters."), "amount": json!({ "type": "integer", "minimum": 1, "maximum": TOP, "description": "Won for the whole period together, not for a month." }),
            "refunded": money("What came back: insurance, company support, cancellations."), "from": number("First month it was paid, 1 to 12. Default 1."), "to": number("Last month. Default 12."),
            "person": number(&format!("Whom it was for: 0 the user (default), or the id of a family member from {FAMILY}. Add a new one with {EDIT_FAMILY} first.")),
            "stage": one_of(&["me", "school", "univ"], "Only for tuition: `me` the user's own, `school` up to high school, `univ` university."),
            "cap": json!({ "type": "integer", "enum": [2000, 1800, 800, 600], "description": "Only for mortgage, the yearly limit in 10,000 won: 2000 (15 years or more, fixed rate and repaid in parts), 1800 (15 years or more, one of the two), 800 (15 years or more, neither), 600 (10 years or more, one of the two; default)." }),
        }),
        "todo" => json!({
            "text": text("At most 80 characters."), "due": json!({ "type": ["string", "null"], "description": "YYYY-MM-DD." }), "amount": json!({ "type": ["integer", "null"], "minimum": 1, "maximum": TOP, "description": "Won." }),
            "category": json!({ "type": ["string", "null"], "enum": cats().into_iter().map(Value::from).chain([Value::Null]).collect::<Vec<_>>(), "description": "The spending it is about. With an amount, finishing it can write that spending down." }),
        }),
        _ => json!({
            "birth_year": json!({ "type": ["integer", "null"], "minimum": 1900, "maximum": day::YEAR }), "disabled": tri("The user themselves."),
            "no_home": tri("Whether nobody in the household owns a home."), "householder": tri("Head of a household without a home, or their spouse."),
            "rent_home_ok": tri("Whether the rented home is 85 square metres or less, or officially valued at 400 million won or less."),
            "mortgage_home_ok": tri("Whether the home was officially valued at 600 million won or less when bought, and is the only one."),
            "married": one_of(&["no", "this_year", "before", "unknown"], "Marriage registered: `this_year` in 2026, `before` when the credit was already taken for 2024 or 2025."),
            "single_parent": tri("Raises a child without a spouse."), "woman": tri("Falls under the deduction for women who are married or support a family."),
            "side_big": tri("Whether the 3.3% income of 2025 was 36,000,000 won or more."), "side_expense": money("Real expenses of the 3.3% income in 2026. Null: worked out by the standard rate."),
            "side_rate": json!({ "type": "integer", "minimum": 0, "maximum": 1000, "description": "The standard expense rate in tenths of a percent: 641 is 64.1%." }),
            "nope": json!({ "type": "array", "items": { "type": "string", "enum": ["rent", "parent", "sme"] }, "description": "Deductions the user said do not apply to them." }),
        }),
    }
}

/// The fields of these kinds in one. Where two share a name, each says what it means there.
pub fn fields_of(kinds: &[&str]) -> Map<String, Value> {
    let mut out: Map<String, Value> = Map::new();
    for kind in kinds {
        for (k, v) in fields(kind).as_object().into_iter().flatten() {
            let of = if kinds.len() > 1 { format!("{kind}: ") } else { String::new() };
            let about = format!("{of}{}", v["description"].as_str().unwrap_or("true or false."));
            match out.get_mut(k) {
                Some(there) => there["description"] = json!(format!("{} {about}", there["description"].as_str().unwrap_or_default())),
                None => drop(out.insert(k.clone(), with(v.clone(), json!({ "description": about })))),
            }
        }
    }
    out
}

pub fn amounts() -> Value {
    let more = |about: &str| json!({ "type": "integer", "minimum": 0, "maximum": TOP, "description": about });
    with(schema(json!({
        "pension_saving": more("Pension savings account."), "irp": more("Individual retirement pension."), "housing_sub": more("Housing subscription savings."), "hometown": more("Hometown love donation."),
        "card_debit": more("Debit card and cash receipts."), "card_credit": more("Credit card."), "rent": more("Monthly rent already paid but not written down."),
        "person": json!({ "type": "integer", "enum": [0, 1], "description": "1: one more family member with the basic deduction." }),
    }), &[]), json!({ "description": "Won to put in or spend on top of what is written." }))
}

/// Why a value was refused and which one would do.
fn why(kind: &str, field: &str, code: &str) -> String {
    let of = fields(if kind == "me" { "me" } else { kind });
    let choices = of[field]["enum"].as_array().map(|l| l.iter().map(|v| v.as_str().map_or_else(|| v.to_string(), String::from)).collect::<Vec<_>>().join(", "));
    match code {
        "bad.required" => "is needed".into(),
        "bad.choose" if field == "person" => format!("must be 0 for the user or the id of a family member from {FAMILY}"),
        "bad.choose" => choices.map_or_else(|| "must be true or false".into(), |c| format!("must be one of: {c}")),
        "bad.amount" => "must be a whole number of won, 0 or more".into(),
        "bad.amount_min" => "must be a whole number of won, 1 or more".into(),
        "bad.too_big" => "can be 10,000,000,000 won at most".into(),
        "bad.months" => "must be a month from 1 to 12, and `to` not before `from`".into(),
        "bad.birth" => "must be a year from 1900 to 2026".into(),
        "bad.spouse_one" => "there is a spouse already and only one is possible: use `update` on that record".into(),
        "bad.sme_mixed" => "another job has the other kind of tax cut, and one person has one kind: use the same for all jobs".into(),
        "bad.rate" => "must be a whole number from 0 to 1000, in tenths of a percent (641 is 64.1%)".into(),
        "bad.stage" => "must be `me` for the user's own tuition and `school` or `univ` for a family member's".into(),
        "bad.date" => "must be a real day as YYYY-MM-DD".into(),
        "bad.jobs_full" => "20 jobs are the most".into(),
        "bad.sides_full" => "200 incomes with 3.3% are the most".into(),
        "bad.family_full" => "30 family members are the most".into(),
        "bad.spends_full" => "1,000 spendings are the most".into(),
        "bad.todos_full" => "50 things to do are the most: finish or delete some first".into(),
        other => other.into(),
    }
}

pub fn refuse(at: &str, kind: &str, wrong: &Value) -> Fault {
    let said: Vec<String> = wrong.as_object().into_iter().flatten().map(|(k, code)| format!("{at}`{k}` {}", why(kind, k, code.as_str().unwrap_or_default()))).collect();
    tell(format!("{}. Nothing was changed.", said.join("; ")))
}

/// The screen cuts a long name off; an assistant is told. A field of another kind would be lost without a word.
pub fn fits(at: &str, kind: &str, given: &Value, also: &[&str]) -> Out<()> {
    let of = fields(kind);
    let takes: Vec<&str> = of.as_object().into_iter().flatten().map(|(k, _)| k.as_str()).chain(also.iter().copied()).collect();
    for (k, v) in given.as_object().ok_or_else(|| tell(format!("{at}must be an object")))? {
        if !takes.contains(&k.as_str()) {
            return Err(tell(format!("{at}`{k}` is not a field of `{kind}`. It has: {}. Nothing was changed.", takes.join(", "))));
        }
        let most = match (kind, k.as_str()) {
            ("family", "name") => 20,
            (_, "name") => 40,
            (_, "title") => 60,
            (_, "text") => 80,
            _ => usize::MAX,
        };
        if (most < usize::MAX && !v.is_null() && !v.is_string()) || v.as_str().is_some_and(|t| t.chars().count() > most) {
            return Err(tell(format!("{at}`{k}` must be a text of at most {most} characters. Nothing was changed.")));
        }
    }
    Ok(())
}
