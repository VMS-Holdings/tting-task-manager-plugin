//! For whom and when money was paid: how much of one spending counts, and why the rest does not.
use crate::calc::Names;
use crate::model::*;
use crate::y2026 as y;
use serde_json::json;

fn named(names: &Names, id: i64) -> String {
    names.get(&id).cloned().unwrap_or_default()
}

pub fn person(d: &Data, id: i64) -> Option<&Rec<Person>> {
    d.family.iter().find(|p| p.id == id)
}

/// Months with a job, one bit each.
pub fn worked(d: &Data) -> u32 {
    d.jobs.iter().map(|j| span(j.body.from, j.body.to)).fold(0, |a, b| a | b)
}

pub fn span(from: i64, to: i64) -> u32 {
    (from.clamp(1, 12)..=to.clamp(1, 12)).fold(0, |bits, m| bits | 1 << m)
}

fn low_income(p: &Rec<Person>, name: &str) -> Option<Note> {
    match p.body.low_income {
        Tri::Yes => None,
        Tri::No => Some(note("why.income_over", json!({ "name": name }))),
        Tri::Unknown => Some(note("why.income_unknown", json!({ "name": name }))),
    }
}

fn claimed(p: &Rec<Person>, name: &str) -> Option<Note> {
    match p.body.claimed {
        Tri::No => None,
        Tri::Yes => Some(note("why.claimed", json!({ "name": name }))),
        Tri::Unknown => Some(note("why.claimed_unknown", json!({ "name": name }))),
    }
}

fn age(p: &Person, name: &str) -> Option<Note> {
    let year = p.birth_year.unwrap_or(0);
    if p.disabled {
        return None;
    }
    let (young, old) = (year >= y::YOUNG_FROM, year <= y::OLD_TO && year > 0);
    let vars = json!({ "name": name, "year": year.to_string() });
    match p.relation {
        Relation::Child if !young => Some(note("why.age_over", vars)),
        Relation::Parent if !old => Some(note("why.age_under", vars)),
        Relation::Sibling if !young && !old => Some(note("why.age_between", vars)),
        _ => None,
    }
}

/// Why this person brings no basic deduction. What cannot be answered away comes first.
pub fn basic_lacks(p: &Rec<Person>, name: &str) -> Vec<Note> {
    let all: Vec<Note> = [age(&p.body, name), low_income(p, name), claimed(p, name)].into_iter().flatten().collect();
    let hard: Vec<Note> = all.iter().filter(|n| !n.key.ends_with("_unknown")).cloned().collect();
    if hard.is_empty() { all } else { hard }
}

pub fn is_basic(p: &Rec<Person>) -> bool {
    basic_lacks(p, "").is_empty()
}

/// Why what was paid for this person does not count in this category.
fn person_lacks(p: &Rec<Person>, cat: Cat, name: &str) -> Vec<Note> {
    let pick = |notes: [Option<Note>; 2]| notes.into_iter().flatten().collect::<Vec<_>>();
    let rel = p.body.relation;
    match cat.area() {
        "card" if rel == Relation::Sibling => vec![note("why.sibling_card", json!({}))],
        "card" | "donation" => pick([low_income(p, name), claimed(p, name)]),
        "insurance" => basic_lacks(p, name),
        "education" if rel == Relation::Parent => vec![note("why.parent_tuition", json!({}))],
        _ => pick([claimed(p, name), None]),
    }
}

fn home_lacks(d: &Data, cat: Cat, g: i64, income: i64, side: bool) -> Vec<Note> {
    let me = &d.me;
    let tri = |t: Tri, no: &'static str, unknown: &'static str| match t {
        Tri::Yes => None,
        Tri::No => Some(note(no, json!({}))),
        Tri::Unknown => Some(note(unknown, json!({}))),
    };
    let home = || tri(me.no_home, "why.home_no", "why.home_unknown");
    let when = |over: bool, key: &'static str| over.then(|| note(key, json!({})));
    let all: Vec<Note> = match cat {
        Cat::HousingSub => vec![when(g > y::HOUSING_SUB_SALARY, "why.salary_70"), home(), tri(me.householder, "why.householder_no", "why.householder_unknown")],
        Cat::JeonseLoan => vec![home()],
        Cat::Rent => vec![when(g > y::RENT_SALARY, "why.salary_80"), when(side && income > y::RENT_INCOME, "why.income_70"), home(), tri(me.rent_home_ok, "why.rent_home_no", "why.rent_home_unknown")],
        Cat::Mortgage => vec![tri(me.mortgage_home_ok, "why.mortgage_home_no", "why.mortgage_home_unknown")],
        _ => vec![],
    }
    .into_iter()
    .flatten()
    .collect();
    let hard: Vec<Note> = all.iter().filter(|n| !n.key.ends_with("_unknown")).cloned().collect();
    if hard.is_empty() { all } else { hard }
}

/// What the rules of a category look at besides the spending itself.
#[derive(Clone, Copy)]
pub struct Earned {
    pub g: i64,
    pub income: i64,
    pub side: bool,
    pub worked: u32,
}

/// Won of one spending that count before limits, and what there is to say about it.
pub fn counts(d: &Data, s: &Spend, e: Earned, names: &Names) -> (i64, Vec<Note>) {
    let none = |notes: Vec<Note>| (0, notes);
    let salaried = !matches!(s.category, Cat::PensionSaving | Cat::Irp | Cat::PublicPension | Cat::Hometown);
    if e.worked == 0 && !e.side {
        return none(vec![note("why.no_income", json!({}))]);
    }
    if salaried && e.worked == 0 {
        return none(vec![note("why.no_salary", json!({}))]);
    }
    let paid_for = if s.category.only_me() { ME } else { s.person };
    if paid_for != ME {
        let Some(p) = person(d, paid_for) else { return none(vec![note("why.person_gone", json!({}))]) };
        let lacks = person_lacks(p, s.category, &named(names, paid_for));
        if !lacks.is_empty() {
            return none(lacks);
        }
    }
    let born = if paid_for == ME { d.me.birth_year } else { person(d, paid_for).and_then(|p| p.body.birth_year) };
    let disabled = if paid_for == ME { d.me.disabled == Tri::Yes } else { person(d, paid_for).is_some_and(|p| p.body.disabled) };
    if s.category == Cat::Academy && (paid_for == ME || born.is_none_or(|b| b < y::ACADEMY_FROM)) {
        return none(vec![note("why.academy_age", json!({}))]);
    }
    if s.category == Cat::InsuranceDisabled && !disabled {
        return none(vec![note("why.not_disabled", json!({}))]);
    }
    let lacks = home_lacks(d, s.category, e.g, e.income, e.side);
    if !lacks.is_empty() {
        return none(lacks);
    }
    let net = (s.amount - s.refunded).max(0);
    if net == 0 {
        return none(vec![note("why.refunded_all", json!({}))]);
    }
    if !s.category.by_month() {
        return (net, vec![]);
    }
    let months = span(s.from, s.to);
    let (both, all) = ((months & e.worked).count_ones() as i64, (months.count_ones() as i64).max(1));
    match both {
        0 => none(vec![note("why.no_work", json!({}))]),
        n if n < all => (crate::calc::part(net, n, all), vec![note("why.part_months", json!({ "n": n }))]),
        _ => (net, vec![]),
    }
}
