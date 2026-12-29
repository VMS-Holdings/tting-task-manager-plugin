//! Every deduction a person may have: what it takes off now, what is still open, and what has to be asked. Each figure is the tax
//! worked out twice, with and without.
use crate::calc::{self, Calc, Names, Path, calc};
use crate::model::*;
use crate::{day, simulate, who, y2026 as y};
use chrono::NaiveDate;
use serde_json::{Value, json};

const BY_SPENDING: [(&str, &[Cat]); 14] = [
    ("rent", &[Cat::Rent]),
    ("pension", &[Cat::PensionSaving, Cat::Irp]),
    ("housing_sub", &[Cat::HousingSub]),
    ("jeonse_loan", &[Cat::JeonseLoan]),
    ("mortgage", &[Cat::Mortgage]),
    ("card", &[Cat::CardCredit, Cat::CardDebit, Cat::CardMarket, Cat::CardTransit, Cat::CardCulture]),
    ("insurance", &[Cat::Insurance, Cat::InsuranceDisabled]),
    ("medical", &[Cat::Medical, Cat::Postpartum]),
    ("glasses", &[Cat::Glasses]),
    ("tuition", &[Cat::Tuition]),
    ("academy", &[Cat::Academy]),
    ("uniform", &[Cat::Uniform]),
    ("donation", &[Cat::Donation]),
    ("religious", &[Cat::Religious]),
];
const HOMETOWN: (&str, &[Cat]) = ("hometown", &[Cat::Hometown]);
const DEVICE: [&str; 14] = ["보청기", "휠체어", "hearing aid", "wheelchair", "補聴器", "車椅子", "车椅子", "助听器", "轮椅", "audífono", "silla de ruedas", "appareil auditif", "fauteuil roulant", "cadeira de rodas"];

pub fn all_keys() -> Vec<&'static str> {
    let spending = BY_SPENDING.iter().chain([&HOMETOWN]).map(|c| c.0);
    spending.chain(["parent", "spouse", "child", "sibling", "birth", "marriage", "sme", "single_parent", "woman", "disabled", "senior"]).collect()
}

pub fn with(d: &Data, change: impl FnOnce(&mut Data)) -> Data {
    let mut out = d.clone();
    change(&mut out);
    out
}

/// How much less tax there is after a change. Never below 0.
pub fn gain(before: &Data, after: &Data) -> i64 {
    (calc(before).tax() - calc(after).tax()).max(0)
}

pub fn basic(d: &Data, id: i64, names: &Names) -> (bool, Option<Note>) {
    let Some(p) = who::person(d, id) else { return (false, None) };
    let lacks = who::basic_lacks(p, names.get(&id).map_or("", String::as_str));
    (lacks.is_empty(), lacks.into_iter().next())
}

fn is_open(n: &Note) -> bool {
    n.key.ends_with("_unknown")
}

/// Why a whole kind of spending brings nothing although each row of it could.
fn group_lacks(d: &Data, c: &Calc, cat: Cat) -> Option<Note> {
    let e = c.earned();
    let none = Names::new();
    let counted = || d.spends.iter().map(|s| (&s.body, who::counts(d, &s.body, e, &none).0)).filter(|(_, n)| *n > 0);
    let of = |cats: &[Cat]| counted().filter(|(s, _)| cats.contains(&s.category)).map(|(_, n)| n).sum::<i64>();
    let short = |key: &'static str, amount: i64, limit: i64| (amount <= limit).then(|| note(key, json!({ "amount": won(amount), "limit": won(limit) })));
    let lost = c.path == Path::Standard && !matches!(cat.area(), "card" | "saving") && cat != Cat::Hometown;
    match cat.area() {
        "card" => short("why.card_floor", of(BY_SPENDING[5].1), calc::rate(c.g, y::CARD_FLOOR)),
        "medical" => short("why.medical_floor", of(&[Cat::Medical, Cat::Glasses, Cat::Postpartum]), calc::rate(c.g, y::MEDICAL_FLOOR)),
        _ => None,
    }
    .or_else(|| lost.then(|| note("why.standard", json!({}))))
}

/// Won of one spending that count now, and what the person should know about the rest.
pub fn spend_view(d: &Data, id: i64, names: &Names) -> (i64, Vec<Note>) {
    let Some(s) = d.spends.iter().find(|s| s.id == id) else { return (0, vec![]) };
    spend_seen(d, &calc(d), &s.body, names)
}
/// The same for many rows, with the tax worked out once.
pub fn spend_seen(d: &Data, c: &Calc, s: &Spend, names: &Names) -> (i64, Vec<Note>) {
    let (mut counted, mut notes) = who::counts(d, s, c.earned(), names);
    if counted > 0 {
        let cap = match s.category {
            Cat::Glasses => y::GLASSES_TOP,
            Cat::Postpartum => y::POSTPARTUM_TOP,
            Cat::Uniform => y::UNIFORM_TOP,
            _ => i64::MAX,
        };
        if counted > cap {
            counted = cap;
            notes.push(note("why.capped", json!({ "limit": won(cap) })));
        }
        if let Some(n) = group_lacks(d, c, s.category) {
            (counted, notes) = (0, vec![n]);
        }
    }
    (counted, notes)
}

pub fn areas(d: &Data) -> Value {
    let row = |area: &str| {
        let mine: Vec<&Rec<Spend>> = d.spends.iter().filter(|s| s.body.category.area() == area).collect();
        let without = || with(d, |x| x.spends.retain(|s| s.body.category.area() != area));
        (!mine.is_empty()).then(|| json!({ "key": area, "sum": mine.iter().map(|s| (s.body.amount - s.body.refunded).max(0)).sum::<i64>(), "saves": gain(&without(), d), "ids": mine.iter().map(|s| s.id).collect::<Vec<_>>() }))
    };
    AREAS.iter().filter_map(|a| row(a)).collect()
}

fn yes_no(yes: Value, no: Value) -> Value {
    json!([{ "label": "common.yes", "call": yes }, { "label": "common.no", "call": no }])
}
fn me_says(field: &str, value: &str) -> Value {
    json!({ "method": "me.save", "args": { "body": { field: value } } })
}
fn ask_me(field: &'static str) -> Value {
    let (yes, no) = if field == "married" { ("this_year", "no") } else { ("yes", "no") };
    json!({ "key": format!("ask.{field}"), "vars": {}, "options": yes_no(me_says(field, yes), me_says(field, no)) })
}
fn ask_person(p: &Rec<Person>, field: &str, names: &Names) -> Value {
    let save = |v: &str| json!({ "method": "record.save", "args": { "kind": "family", "id": p.id, "v": p.v, "body": { field: v } } });
    json!({ "key": format!("ask.{field}"), "vars": { "name": names.get(&p.id) }, "options": yes_no(save("yes"), save("no")) })
}
fn say_nope(d: &Data, claim: &str) -> Value {
    let mut nope = d.me.nope.clone();
    nope.push(claim.into());
    json!({ "label": "common.no", "call": { "method": "me.save", "args": { "body": { "nope": nope } } } })
}

/// The questions that keep something out, each once.
fn asks(d: &Data, notes: &[Note], people: &[i64], names: &Names) -> Vec<Value> {
    let mut out: Vec<Value> = vec![];
    for n in notes {
        let field = match n.key {
            "why.home_unknown" => "no_home",
            "why.householder_unknown" => "householder",
            "why.rent_home_unknown" => "rent_home_ok",
            "why.mortgage_home_unknown" => "mortgage_home_ok",
            _ => continue,
        };
        out.push(ask_me(field));
    }
    for p in people.iter().filter_map(|id| who::person(d, *id)) {
        if p.body.low_income == Tri::Unknown && notes.iter().any(|n| n.key == "why.income_unknown") {
            out.push(ask_person(p, "low_income", names));
        }
        if p.body.claimed == Tri::Unknown && notes.iter().any(|n| n.key == "why.claimed_unknown") {
            out.push(ask_person(p, "claimed", names));
        }
    }
    let mut seen: Vec<Value> = vec![];
    out.retain(|a| !seen.contains(a) && { seen.push(a.clone()); true });
    out
}

/// As if every open question about these people and the home had the good answer.
fn answered(d: &Data, notes: &[Note], people: &[i64]) -> Data {
    let open = |key: &str| notes.iter().any(|n| n.key == key);
    with(d, |x| {
        for (key, field) in [("why.home_unknown", &mut x.me.no_home), ("why.householder_unknown", &mut x.me.householder), ("why.rent_home_unknown", &mut x.me.rent_home_ok), ("why.mortgage_home_unknown", &mut x.me.mortgage_home_ok)] {
            if open(key) {
                *field = Tri::Yes;
            }
        }
        for p in x.family.iter_mut().filter(|p| people.contains(&p.id)) {
            if p.body.low_income == Tri::Unknown {
                p.body.low_income = Tri::Yes;
            }
            if p.body.claimed == Tri::Unknown {
                p.body.claimed = Tri::No;
            }
        }
    })
}

#[derive(Default)]
struct Row {
    key: &'static str,
    status: &'static str,
    amount: Option<i64>,
    counted: Option<i64>,
    saves: Option<i64>,
    full: bool,
    room: Option<i64>,
    need: Option<i64>,
    gain: Option<i64>,
    notes: Vec<Note>,
    asks: Vec<Value>,
    ids: Vec<i64>,
    person: Option<String>,
    tries: Option<&'static str>,
}
impl Row {
    fn new(key: &'static str, status: &'static str) -> Self {
        Row { key, status, ..Row::default() }
    }
    fn json(&self) -> Value {
        json!({ "key": self.key, "status": self.status, "amount": self.amount, "counted": self.counted, "saves": self.saves, "full": self.full, "room": self.room, "need": self.need, "gain": self.gain,
            "notes": self.notes, "asks": self.asks, "ids": self.ids, "person": self.person, "try": self.tries })
    }
}

/// What a deduction comes to in the calculation: off the income or off the tax.
fn figure(c: &Calc, key: &str) -> i64 {
    match key {
        "rent" => c.rent,
        "pension" => c.pension_saving,
        "housing_sub" => c.housing_sub,
        "jeonse_loan" => c.jeonse_loan,
        "mortgage" => c.mortgage,
        "card" => c.card,
        "insurance" => c.insurance,
        "medical" | "glasses" => c.medical,
        "tuition" | "academy" | "uniform" => c.tuition,
        "donation" | "religious" => c.donation,
        _ => c.hometown,
    }
}

fn top(key: &str) -> Option<i64> {
    Some(match key {
        "rent" => y::RENT_TOP,
        "pension" => y::PENSION_TOP,
        "housing_sub" => y::HOUSING_SUB_TOP,
        "insurance" => y::INSURANCE_TOP,
        "hometown" => y::HOMETOWN_TOP,
        _ => return None,
    })
}

struct Now<'a> {
    d: &'a Data,
    c: Calc,
    names: &'a Names,
    /// Money can still be spent for this year, and there is tax to take it off.
    open: bool,
}

fn by_spending(now: &Now, key: &'static str, cats: &[Cat]) -> Option<Row> {
    let (d, c) = (now.d, &now.c);
    let mine: Vec<&Rec<Spend>> = d.spends.iter().filter(|s| cats.contains(&s.body.category)).collect();
    let each: Vec<(i64, Vec<Note>)> = mine.iter().map(|s| who::counts(d, &s.body, c.earned(), now.names)).collect();
    let sum: i64 = each.iter().map(|e| e.0).sum();
    let mut notes: Vec<Note> = vec![];
    for n in each.into_iter().flat_map(|e| e.1) {
        if !notes.contains(&n) {
            notes.push(n);
        }
    }
    let open: Vec<Note> = notes.iter().filter(|n| is_open(n)).cloned().collect();
    let people: Vec<i64> = mine.iter().map(|s| s.body.person).filter(|p| *p != ME).collect();
    let mut row = Row { ids: mine.iter().map(|s| s.id).collect(), amount: (!mine.is_empty()).then(|| mine.iter().map(|s| (s.body.amount - s.body.refunded).max(0)).sum()), ..Row::new(key, "no") };
    row.asks = asks(d, &open, &people, now.names);
    if !row.asks.is_empty() {
        row.gain = Some(gain(d, &answered(d, &open, &people))).filter(|n| *n > 0);
    }

    let tries = match key {
        "pension" => Some((Cat::Irp, "irp")),
        "housing_sub" => Some((Cat::HousingSub, "housing_sub")),
        "hometown" => Some((Cat::Hometown, "hometown")),
        "card" => Some((Cat::CardDebit, "card_debit")),
        _ => None,
    };
    let more = tries.filter(|(cat, _)| now.open && row.asks.is_empty() && simulate::off(d, c, *cat).is_none());
    let (room, need, won_more) = more.map_or((None, None, 0), |(cat, _)| {
        let room = simulate::room(d, cat);
        let need = if cat == Cat::CardDebit { None } else { simulate::need(d, cat) };
        let put = if cat == Cat::CardDebit { 100 * y::MAN } else { need.unwrap_or(0) };
        (room, need, simulate::saves(d, cat, put))
    });
    row.full = top(key).is_some_and(|t| sum >= t);
    if won_more > 0 {
        (row.status, row.room, row.need, row.gain, row.tries) = ("more", room, need, Some(won_more), tries.map(|t| t.1));
    }
    if mine.is_empty() {
        return (won_more > 0).then_some(row);
    }
    if sum > 0 {
        let without = with(d, |x| x.spends.retain(|s| !cats.contains(&s.body.category)));
        row.counted = Some((figure(c, key) - figure(&calc(&without), key)).max(0));
        row.saves = Some(gain(&without, d));
        let lacks = group_lacks(d, c, cats[0]);
        if row.status != "more" && lacks.is_none() {
            row.status = "on";
        }
        if let Some(n) = lacks {
            (row.counted, row.saves) = (None, None);
            notes = vec![n];
        }
    } else if !row.asks.is_empty() {
        row.status = "ask";
    }
    if key == "medical" && mine.iter().any(|s| s.body.refunded == 0) {
        notes.push(note("why.medical_refund", json!({})));
    }
    // What is asked is said by the question itself.
    row.notes = if row.asks.is_empty() { notes } else { notes.into_iter().filter(|n| !is_open(n)).collect() };
    Some(row)
}

fn by_person(now: &Now, p: &Rec<Person>) -> Row {
    let key = match p.body.relation {
        Relation::Spouse => "spouse",
        Relation::Child => "child",
        Relation::Parent => "parent",
        Relation::Sibling => "sibling",
    };
    let lacks = who::basic_lacks(p, now.names.get(&p.id).map_or("", String::as_str));
    let mut row = Row { ids: vec![p.id], person: now.names.get(&p.id).cloned(), ..Row::new(key, "no") };
    if lacks.is_empty() {
        let without = with(now.d, |x| x.family.iter_mut().filter(|f| f.id == p.id).for_each(|f| f.body.low_income = Tri::No));
        (row.status, row.saves, row.counted) = ("on", Some(gain(&without, now.d)), Some(y::BASIC));
    } else if lacks.iter().all(is_open) {
        row.status = "ask";
        row.asks = asks(now.d, &lacks, &[p.id], now.names);
        row.gain = Some(gain(now.d, &answered(now.d, &lacks, &[p.id])));
    } else {
        row.notes = lacks;
    }
    row
}

fn taking_off(now: &Now, key: &'static str, on: bool, counted: i64, without: impl FnOnce(&mut Data)) -> Option<Row> {
    on.then(|| Row { counted: Some(counted), saves: Some(gain(&with(now.d, without), now.d)), ..Row::new(key, "on") })
}

fn young(d: &Data) -> bool {
    d.me.birth_year.is_some_and(|b| (y::SME_AGES.0..=y::SME_AGES.1).contains(&b))
}

fn sme_row(now: &Now) -> Option<Row> {
    let d = now.d;
    if d.jobs.iter().any(|j| j.body.sme != Sme::None) {
        let mut row = taking_off(now, "sme", true, now.c.sme, |x| x.jobs.iter_mut().for_each(|j| j.body.sme = Sme::None))?;
        row.ids = d.jobs.iter().filter(|j| j.body.sme != Sme::None).map(|j| j.id).collect();
        return Some(row);
    }
    (young(d) && !d.jobs.is_empty() && !d.me.nope.iter().any(|n| n == "sme")).then(|| {
        let all = with(d, |x| x.jobs.iter_mut().for_each(|j| j.body.sme = Sme::Youth));
        Row { asks: asks_for(d, "sme"), gain: Some(gain(d, &all)), ..Row::new("sme", "ask") }
    })
}

fn write_or_not(d: &Data, claim: &'static str, open: Value) -> Vec<Value> {
    vec![json!({ "key": format!("ask.{claim}"), "vars": {}, "options": [{ "label": "claims.write", "open": open }, say_nope(d, claim)] })]
}

pub fn list(d: &Data, today: NaiveDate, names: &Names) -> Vec<Value> {
    let c = calc(d);
    let earning = calc::has_income(d);
    let open = day::phase(today) == "year" && earning && c.decided > 0;
    let now = Now { d, names, open, c };
    let nope = |claim: &str| d.me.nope.iter().any(|n| n == claim);
    let mut rows: Vec<Row> = BY_SPENDING.iter().chain([&HOMETOWN]).filter_map(|(key, cats)| by_spending(&now, key, cats)).collect();
    rows.extend(d.family.iter().map(|p| by_person(&now, p)));

    let has = |cat: Cat| d.spends.iter().any(|s| s.body.category == cat);
    if d.me.no_home == Tri::Yes && !has(Cat::Rent) && !nope("rent") && d.me.rent_home_ok != Tri::No && !d.jobs.is_empty() && now.c.g <= y::RENT_SALARY {
        rows.push(Row { asks: write_or_not(d, "rent", json!({ "kind": "spend", "preset": { "category": "rent" } })), ..Row::new("rent", "ask") });
    }
    if earning && !nope("parent") && !d.family.iter().any(|p| p.body.relation == Relation::Parent) {
        let more = with(d, |x| x.family.push(someone()));
        rows.push(Row { asks: write_or_not(d, "parent", json!({ "kind": "family", "preset": { "relation": "parent" } })), gain: Some(gain(d, &more)), ..Row::new("parent", "ask") });
    }
    match d.me.married {
        Married::ThisYear => rows.extend(taking_off(&now, "marriage", true, y::MARRIAGE, |x| x.me.married = Married::No)),
        Married::Unknown if earning => rows.push(Row { asks: asks_for(d, "marriage"), gain: Some(gain(d, &with(d, |x| x.me.married = Married::ThisYear))), ..Row::new("marriage", "ask") }),
        _ => {}
    }
    rows.extend(sme_row(&now));
    rows.extend(taking_off(&now, "birth", now.c.birth > 0, now.c.birth, |x| x.family.iter_mut().for_each(|p| p.body.born = Born::No)));
    rows.extend(taking_off(&now, "single_parent", d.me.single_parent == Tri::Yes, y::SINGLE_PARENT, |x| x.me.single_parent = Tri::No));
    if d.me.woman == Tri::Yes {
        rows.extend(if now.c.woman > 0 {
            taking_off(&now, "woman", true, y::WOMAN, |x| x.me.woman = Tri::No)
        } else {
            let why = if d.me.single_parent == Tri::Yes { "why.single_over_woman" } else { "why.woman_income" };
            Some(Row { notes: vec![note(why, json!({}))], ..Row::new("woman", "no") })
        });
    }
    rows.extend(taking_off(&now, "disabled", now.c.disabled > 0, now.c.disabled, |x| {
        x.me.disabled = Tri::No;
        // Only the extra goes: the basic deduction of a disabled person does not look at the age.
        x.family.iter_mut().filter(|p| p.body.disabled).for_each(|p| {
            p.body.disabled = false;
            p.body.birth_year = p.body.birth_year.map(|b| if p.body.relation == Relation::Parent { b.min(y::OLD_TO) } else { b.max(y::YOUNG_FROM) });
        });
    }));
    rows.extend(taking_off(&now, "senior", now.c.senior > 0, now.c.senior, |x| {
        let later = |b: &mut Option<i64>| *b = b.map(|b| b.max(y::SENIOR_TO + 1));
        later(&mut x.me.birth_year);
        x.family.iter_mut().for_each(|p| later(&mut p.body.birth_year));
    }));
    for key in all_keys() {
        if key != "sibling" && !rows.iter().any(|r| r.key == key) {
            rows.push(Row::new(key, "none"));
        }
    }
    let place = |r: &Row| ["ask", "more", "on", "no", "none"].iter().position(|s| *s == r.status);
    rows.sort_by_key(|r| (place(r), -(if r.status == "on" { r.saves } else { r.gain }).unwrap_or(0)));
    rows.iter().map(Row::json).collect()
}

/// One more person with the basic deduction and nothing else.
pub fn someone() -> Rec<Person> {
    Rec { id: i64::MAX, v: 1, sample: false, body: Person { relation: Relation::Parent, birth_year: Some(y::OLD_TO), low_income: Tri::Yes, claimed: Tri::No, ..Person::default() } }
}

/// What has to be asked for a deduction before it counts.
pub fn asks_for(d: &Data, claim: &str) -> Vec<Value> {
    let open = |t: Tri, field: &'static str| (t == Tri::Unknown).then(|| ask_me(field));
    let me = &d.me;
    match claim {
        "marriage" => vec![ask_me("married")],
        "sme" => {
            let yes = match &d.jobs[..] {
                // Which of the two rates it is shows only from a young age.
                [j] if young(d) => json!({ "label": "common.yes", "call": { "method": "record.save", "args": { "kind": "job", "id": j.id, "v": j.v, "body": { "sme": "youth" } } } }),
                [j, ..] => json!({ "label": "common.yes", "open": { "kind": "job", "id": j.id } }),
                [] => json!({ "label": "common.yes", "open": { "kind": "job", "preset": { "sme": "youth" } } }),
            };
            vec![json!({ "key": "ask.sme", "vars": {}, "options": [yes, say_nope(d, "sme")] })]
        }
        "single_parent" => open(me.single_parent, "single_parent").into_iter().collect(),
        "disabled" => open(me.disabled, "disabled").into_iter().collect(),
        "rent" => [open(me.no_home, "no_home"), open(me.rent_home_ok, "rent_home_ok")].into_iter().flatten().collect(),
        "housing_sub" => [open(me.no_home, "no_home"), open(me.householder, "householder")].into_iter().flatten().collect(),
        "jeonse_loan" => open(me.no_home, "no_home").into_iter().collect(),
        "mortgage" => open(me.mortgage_home_ok, "mortgage_home_ok").into_iter().collect(),
        _ => vec![],
    }
}

/// Questions about oneself that touch what is written, and have no answer yet.
pub fn unknown(d: &Data) -> i64 {
    let has = |cat: Cat| d.spends.iter().any(|s| s.body.category == cat);
    let home = has(Cat::Rent) || has(Cat::HousingSub) || has(Cat::JeonseLoan);
    let open = [
        d.me.birth_year.is_none(),
        d.me.married == Married::Unknown,
        home && d.me.no_home == Tri::Unknown,
        has(Cat::HousingSub) && d.me.householder == Tri::Unknown,
        has(Cat::Rent) && d.me.rent_home_ok == Tri::Unknown,
        has(Cat::Mortgage) && d.me.mortgage_home_ok == Tri::Unknown,
    ];
    open.into_iter().filter(|x| *x).count() as i64
}

pub fn same_people(d: &Data, names: &Names) -> Vec<String> {
    let twice = |n: usize| d.family[..n].iter().any(|p| p.body.relation == d.family[n].body.relation && p.body.birth_year.is_some() && p.body.birth_year == d.family[n].body.birth_year);
    (0..d.family.len()).filter(|n| twice(*n)).filter_map(|n| names.get(&d.family[n].id).cloned()).collect()
}

/// The papers to get ready, from what is written.
pub fn docs(d: &Data, names: &Names) -> Vec<Value> {
    let row = |rec: Value, doc: &str, name: Value, have: &[String]| json!({ "rec": rec, "doc": doc, "name": name, "on": have.iter().any(|x| x == doc) });
    let mut out = vec![];
    if d.me.disabled == Tri::Yes {
        out.push(row(json!("me"), "disabled", json!(names.get(&ME)), &d.me.docs));
    }
    for j in d.jobs.iter().filter(|j| j.body.sme != Sme::None) {
        out.push(row(json!(j.id), "sme", json!(j.body.name), &j.body.docs));
    }
    for p in &d.family {
        let need = [(p.body.relation == Relation::Parent, "parent"), (p.body.disabled, "disabled")];
        out.extend(need.into_iter().filter(|n| n.0).map(|(_, doc)| row(json!(p.id), doc, json!(names.get(&p.id)), &p.body.docs)));
    }
    for s in &d.spends {
        let low = s.body.title.to_lowercase();
        let doc = match s.body.category {
            Cat::Glasses => "glasses",
            Cat::Academy => "academy",
            Cat::Uniform => "uniform",
            Cat::Rent => "rent",
            Cat::Religious => "religious",
            Cat::Medical if DEVICE.iter().any(|w| low.contains(w)) => "device",
            _ => continue,
        };
        let name = if s.body.title.is_empty() { json!({ "t": format!("cat.{}", s.body.category.key()) }) } else { json!(s.body.title) };
        out.push(row(json!(s.id), doc, name, &s.body.docs));
    }
    out
}
