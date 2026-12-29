//! Works out the tax of 2026 from what the person wrote. Whole won only: every step multiplies first, divides, and drops what is under a won.
use crate::model::*;
use crate::text::Texts;
use crate::who::{self, Earned};
use crate::y2026 as y;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// What each person is called. `ME` is the person who uses the plugin.
pub type Names = BTreeMap<i64, String>;

pub fn part(n: i64, by: i64, of: i64) -> i64 {
    if of == 0 { 0 } else { (n as i128 * by as i128 / of as i128) as i64 }
}
/// Per thousand.
pub fn rate(n: i64, per_mille: i64) -> i64 {
    part(n, per_mille, 1000)
}

pub fn job_months(j: &Job) -> i64 {
    who::span(j.from, j.to).count_ones() as i64
}

pub fn job_gross(j: &Job) -> i64 {
    let months = job_months(j);
    match j.pay_kind {
        PayKind::Annual => part(j.pay, months, 12) + j.bonus.unwrap_or(0),
        PayKind::Month => j.pay * months + j.bonus.unwrap_or(0),
        PayKind::Total => j.pay,
    }
}

/// What was taken from pay over the whole job, or a guess: (won, guessed).
fn premiums(j: &Job) -> [(i64, bool); 3] {
    let months = job_months(j).max(1);
    let month = job_gross(j) / months;
    let of = |n: i64, rate: i64| part(n, rate, 100_000);
    let health = of(month, y::GUESS_HEALTH);
    let guess = [of(month.min(y::GUESS_PENSION_TOP), y::GUESS_PENSION), health + of(health, y::GUESS_CARE), of(month, y::GUESS_EMPLOYMENT)];
    let times = if j.held_kind == HeldKind::Month { months } else { 1 };
    let mut out = [(0, false); 3];
    for (n, given) in [j.pension, j.health, j.employment].into_iter().enumerate() {
        out[n] = given.map_or((guess[n] * months, true), |won| (won * times, false));
    }
    out
}

/// Income tax and local income tax held from pay. Nothing when income tax was left empty: it is not known, not 0.
fn held(j: &Job) -> Option<(i64, i64)> {
    let income = j.income_tax?;
    let times = if j.held_kind == HeldKind::Month { job_months(j) } else { 1 };
    let bonus = if j.held_kind == HeldKind::Month { j.bonus_tax.unwrap_or(0) } else { 0 };
    let local = j.local_tax.map_or_else(|| rate(income * times, y::LOCAL), |won| won * times);
    Some((income * times + bonus, local + rate(bonus, y::LOCAL)))
}

pub fn job_held(j: &Job) -> Option<i64> {
    held(j).map(|(income, local)| income + local)
}

/// The boxes that were left empty and what stands in for them.
pub fn job_guess(j: &Job) -> Value {
    let mut out = json!({});
    for (key, (won, guessed)) in ["pension", "health", "employment"].into_iter().zip(premiums(j)) {
        if guessed {
            out[key] = json!(won);
        }
    }
    if let (Some((_, local)), None) = (held(j), j.local_tax) {
        out["local_tax"] = json!(local);
    }
    out
}

struct SideSum {
    gross: i64,
    expense: i64,
    /// The real expenses are needed: the simple rate is not allowed.
    lacks: bool,
}
fn sides(d: &Data) -> SideSum {
    let gross: i64 = d.sides.iter().map(|s| s.body.gross).sum();
    let big = d.me.side_big == Tri::Yes || gross >= y::SIDE_BIG;
    let simple = rate(gross.min(y::SIDE_SIMPLE_TO), d.me.side_rate) + rate((gross - y::SIDE_SIMPLE_TO).max(0), y::SIDE_RATE_OVER);
    let expense = d.me.side_expense.unwrap_or(if big { 0 } else { simple });
    SideSum { gross, expense, lacks: big && d.me.side_expense.is_none() && gross > 0 }
}
pub fn side_sum(d: &Data) -> Value {
    let s = sides(d);
    json!({ "gross": s.gross, "expense": s.expense, "asks_expense": s.lacks })
}
pub fn side_held(gross: i64) -> i64 {
    let income = rate(gross, y::SIDE_HELD);
    income + rate(income, y::LOCAL)
}

pub fn job_deduction(g: i64) -> i64 {
    let (over, given, by) = y::JOB_DEDUCTION.into_iter().rev().find(|(over, ..)| g > *over).unwrap_or(y::JOB_DEDUCTION[0]);
    (given + rate((g - over).max(0), by)).min(y::JOB_DEDUCTION_TOP)
}

pub fn gross_tax(base: i64) -> i64 {
    let (_, by, off) = y::BRACKETS.into_iter().find(|(to, ..)| base <= *to).unwrap_or(y::BRACKETS[7]);
    rate(base, by) - off
}

pub fn hometown(given: i64) -> i64 {
    let n = given.min(y::HOMETOWN_TOP);
    let full = n.min(y::HOMETOWN_FULL);
    let mid = (n.min(y::HOMETOWN_MID) - y::HOMETOWN_FULL).max(0);
    part(full, 100, 110) + rate(mid, y::HOMETOWN_MID_RATE) + rate((n - y::HOMETOWN_MID).max(0), y::HOMETOWN_RATE)
}

/// The deduction and the least that has to be spent for any.
fn card(sum: impl Fn(Cat) -> i64, g: i64, children: usize) -> i64 {
    if g == 0 {
        return 0;
    }
    let over = (g > y::CARD_SALARY) as usize;
    let culture = sum(Cat::CardCulture);
    let credit = sum(Cat::CardCredit) + if over == 1 { culture } else { 0 };
    let culture = if over == 1 { 0 } else { culture };
    let debit = sum(Cat::CardDebit);
    let local = sum(Cat::CardMarket) + sum(Cat::CardTransit);
    let floor = rate(g, y::CARD_FLOOR);
    if credit + debit + culture + local <= floor {
        return 0;
    }
    let full = rate(credit, y::CARD_CREDIT) + rate(debit + culture, y::CARD_DEBIT) + rate(local, y::CARD_LOCAL);
    let (mut left, mut off) = (floor, 0);
    for (won, by) in [(credit, y::CARD_CREDIT), (debit + culture, y::CARD_DEBIT), (local, y::CARD_LOCAL)] {
        let taken = won.min(left);
        off += rate(taken, by);
        left -= taken;
    }
    let found = full - off;
    let top = y::CARD_TOP[over][children.min(2)];
    let extra = rate(culture, y::CARD_DEBIT) + rate(local, y::CARD_LOCAL);
    found.min(top) + (found - top).max(0).min(extra).min(y::CARD_EXTRA[over])
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Path {
    #[default]
    Itemized,
    Standard,
}

/// Every step on the way to the tax. Names follow the steps of the law.
#[derive(Clone, Debug, Default)]
pub struct Calc {
    pub path: Path,
    pub worked: u32,
    pub g: i64,
    pub job_deduction: i64,
    pub ei: i64,
    pub side_gross: i64,
    pub side_expense: i64,
    pub side_lacks: bool,
    pub fi: i64,
    pub income: i64,
    pub basic_n: i64,
    pub senior: i64,
    pub disabled: i64,
    pub single_parent: i64,
    pub woman: i64,
    pub pension: i64,
    pub health: i64,
    pub housing_sub: i64,
    pub jeonse_loan: i64,
    pub mortgage: i64,
    pub card: i64,
    /// Over a limit of the deductions for workers, so not taken off.
    pub worker_over: i64,
    pub base: i64,
    pub gross_tax: i64,
    pub te: i64,
    pub sme: i64,
    pub job_credit: i64,
    pub child: i64,
    pub birth: i64,
    pub marriage: i64,
    pub pension_saving: i64,
    pub hometown: i64,
    pub insurance: i64,
    pub medical: i64,
    pub tuition: i64,
    pub rent: i64,
    pub donation: i64,
    pub standard: i64,
    pub decided: i64,
    pub local: i64,
    /// Not known while a job lacks its income tax.
    pub paid: Option<i64>,
    /// What is known of it. Nothing when no job tells.
    pub known: Option<i64>,
}

impl Calc {
    pub fn tax(&self) -> i64 {
        self.decided + self.local
    }
    pub fn earned(&self) -> Earned {
        Earned { g: self.g, income: self.income, side: self.side_gross > 0, worked: self.worked }
    }
    pub fn persons(&self) -> i64 {
        self.basic_n * y::BASIC + self.senior + self.disabled + self.single_parent + self.woman
    }
    pub fn worker(&self) -> i64 {
        self.health + self.housing_sub + self.jeonse_loan + self.mortgage + self.card - self.worker_over
    }
}

pub fn has_income(d: &Data) -> bool {
    !d.jobs.is_empty() || !d.sides.is_empty()
}

/// What of the income does not depend on the way chosen.
fn incomes(d: &Data) -> Calc {
    let g: i64 = d.jobs.iter().map(|j| job_gross(&j.body)).sum();
    let side = sides(d);
    let job_deduction = job_deduction(g);
    let (ei, fi) = (g - job_deduction, (side.gross - side.expense).max(0));
    let held: Option<i64> = d.jobs.iter().map(|j| job_held(&j.body)).sum();
    let told: Vec<i64> = d.jobs.iter().filter_map(|j| job_held(&j.body)).chain((side.gross > 0).then(|| side_held(side.gross))).collect();
    let known = (!told.is_empty()).then(|| told.iter().sum());
    Calc { worked: who::worked(d), g, job_deduction, ei, side_gross: side.gross, side_expense: side.expense, side_lacks: side.lacks, fi, income: ei + fi, paid: held.map(|h| h + side_held(side.gross)), known, ..Calc::default() }
}

pub fn earned(d: &Data) -> Earned {
    incomes(d).earned()
}

pub fn calc(d: &Data) -> Calc {
    let start = incomes(d);
    let e = start.earned();
    let none = Names::new();
    let counted: Vec<(&Spend, i64)> = d.spends.iter().map(|s| (&s.body, who::counts(d, &s.body, e, &none).0)).filter(|(_, n)| *n > 0).collect();
    let standard = walk(d, &start, &counted, Path::Standard);
    if start.g == 0 {
        return standard;
    }
    let itemized = walk(d, &start, &counted, Path::Itemized);
    if itemized.decided <= standard.decided { itemized } else { standard }
}

fn walk(d: &Data, start: &Calc, counted: &[(&Spend, i64)], path: Path) -> Calc {
    let mut c = Calc { path, ..start.clone() };
    let itemized = path == Path::Itemized;
    let sum = |cat: Cat| counted.iter().filter(|(s, _)| s.category == cat).map(|(_, n)| n).sum::<i64>();
    let family: Vec<&Person> = d.family.iter().filter(|p| who::is_basic(p)).map(|p| &p.body).collect();
    let children = family.iter().filter(|p| p.relation == Relation::Child).count();

    c.basic_n = 1 + family.len() as i64;
    let births = || family.iter().map(|p| p.birth_year).chain([d.me.birth_year]).flatten();
    c.senior = births().filter(|b| *b <= y::SENIOR_TO).count() as i64 * y::SENIOR;
    c.disabled = (family.iter().filter(|p| p.disabled).count() as i64 + (d.me.disabled == Tri::Yes) as i64) * y::DISABLED;
    c.single_parent = if d.me.single_parent == Tri::Yes { y::SINGLE_PARENT } else { 0 };
    c.woman = if d.me.woman == Tri::Yes && c.single_parent == 0 && c.income <= y::WOMAN_INCOME { y::WOMAN } else { 0 };

    let held: Vec<[(i64, bool); 3]> = d.jobs.iter().map(|j| premiums(&j.body)).collect();
    c.pension = held.iter().map(|h| h[0].0).sum::<i64>() + sum(Cat::PublicPension);
    if itemized {
        c.health = held.iter().map(|h| h[1].0 + h[2].0).sum();
    }
    c.housing_sub = rate(sum(Cat::HousingSub).min(y::HOUSING_SUB_TOP), y::HOUSING_RATE);
    if itemized {
        c.jeonse_loan = rate(sum(Cat::JeonseLoan), y::HOUSING_RATE).min(y::HOUSING_TOP - c.housing_sub);
        let cap = counted.iter().filter(|(s, _)| s.category == Cat::Mortgage).map(|(s, _)| s.cap * y::MAN).max().unwrap_or(0);
        c.mortgage = sum(Cat::Mortgage).min((cap - c.housing_sub - c.jeonse_loan).max(0));
    }
    c.card = card(sum, c.g, children);
    let all = c.worker();
    let capped = (c.health + (all - c.health).min(y::WORKER_TOP)).min(c.ei);
    c.worker_over = all - capped;

    c.base = (c.income - c.persons() - c.pension - capped).max(0);
    c.gross_tax = gross_tax(c.base);
    c.te = part(c.gross_tax, c.ei, c.income);
    let eased: i128 = d.jobs.iter().map(|j| job_gross(&j.body) as i128 * match j.body.sme { Sme::None => 0, Sme::Youth => y::SME_YOUTH, Sme::Other => y::SME_OTHER } as i128).sum();
    c.sme = if c.g == 0 { 0 } else { ((c.te as i128 * eased / (c.g as i128 * 1000)) as i64).min(y::SME_TOP) };
    c.job_credit = part(job_credit(c.te, c.g), c.te - c.sme, c.te);

    let taxed = family.iter().filter(|p| p.relation == Relation::Child && p.birth_year.is_some_and(|b| b <= y::CHILD_TO)).count();
    c.child = y::CHILD[taxed.min(2)] + (taxed.saturating_sub(2)) as i64 * y::CHILD_MORE;
    c.birth = family.iter().filter(|p| p.relation == Relation::Child).map(|p| y::BIRTH[p.born as usize]).sum();
    c.marriage = if d.me.married == Married::ThisYear { y::MARRIAGE } else { 0 };
    let low = if c.side_gross > 0 { c.income <= y::LOW_INCOME } else { c.g <= y::LOW_SALARY };
    let saved = (sum(Cat::PensionSaving).min(y::PENSION_SAVING_TOP) + sum(Cat::Irp)).min(y::PENSION_TOP);
    c.pension_saving = rate(saved, if low { y::PENSION_RATE.0 } else { y::PENSION_RATE.1 });
    c.hometown = hometown(sum(Cat::Hometown));

    if itemized {
        c.insurance = rate(sum(Cat::Insurance).min(y::INSURANCE_TOP), y::INSURANCE_RATE) + rate(sum(Cat::InsuranceDisabled).min(y::INSURANCE_TOP), y::INSURANCE_DISABLED_RATE);
        c.medical = medical(d, counted, c.g);
        c.tuition = tuition(counted);
        let low = c.g <= y::LOW_SALARY && (c.side_gross == 0 || c.income <= y::LOW_INCOME);
        c.rent = rate(sum(Cat::Rent).min(y::RENT_TOP), if low { y::RENT_RATE.0 } else { y::RENT_RATE.1 });
        c.donation = donation(sum(Cat::Religious), sum(Cat::Donation), c.ei);
    } else {
        c.standard = if d.jobs.is_empty() { y::STANDARD_NO_SALARY } else { y::STANDARD };
    }
    c.decided = (c.gross_tax - c.credits()).max(0);
    c.local = rate(c.decided, y::LOCAL);
    c
}

impl Calc {
    /// Everything taken straight off the tax, before it stops at 0.
    pub fn credits(&self) -> i64 {
        let special = (self.insurance + self.medical + self.tuition + self.rent).min(self.te);
        self.sme + self.job_credit + self.child + self.birth + self.marriage + self.pension_saving + self.hometown + special + self.donation + self.standard
    }
}

fn job_credit(te: i64, g: i64) -> i64 {
    let found = if te <= y::JOB_CREDIT_LOW { rate(te, y::JOB_CREDIT_LOW_RATE) } else { y::JOB_CREDIT_BASE + rate(te - y::JOB_CREDIT_LOW, y::JOB_CREDIT_RATE) };
    let (over, top, by, least) = y::JOB_CREDIT_TOP.into_iter().rev().find(|(over, ..)| g > *over).unwrap_or(y::JOB_CREDIT_TOP[0]);
    found.min((top - rate(g - over, by)).max(least))
}

/// What medical spending comes to: (with the yearly limit, without it).
pub fn medical_sums(d: &Data, counted: &[(&Spend, i64)]) -> (i64, i64) {
    let mut by_person: BTreeMap<i64, [i64; 3]> = BTreeMap::new();
    for (s, won) in counted {
        let at = match s.category {
            Cat::Medical => 0,
            Cat::Glasses => 1,
            Cat::Postpartum => 2,
            _ => continue,
        };
        by_person.entry(s.person).or_default()[at] += won;
    }
    let mut sums = (0, 0);
    for (id, [care, glasses, postpartum]) in by_person {
        let won = care + glasses.min(y::GLASSES_TOP) + postpartum.min(y::POSTPARTUM_TOP);
        let free = id == ME || who::person(d, id).is_some_and(|p| p.body.disabled || p.body.birth_year.is_some_and(|b| b <= y::MEDICAL_OLD_TO || (b >= y::MEDICAL_CHILD_FROM && p.body.relation == Relation::Child)));
        if free { sums.1 += won } else { sums.0 += won }
    }
    sums
}

fn medical(d: &Data, counted: &[(&Spend, i64)], g: i64) -> i64 {
    let floor = rate(g, y::MEDICAL_FLOOR);
    let (limited, free) = medical_sums(d, counted);
    let won = if limited >= floor { (limited - floor).min(y::MEDICAL_TOP) + free } else { (free - (floor - limited)).max(0) };
    rate(won, y::MEDICAL_RATE)
}

fn tuition(counted: &[(&Spend, i64)]) -> i64 {
    // Won for school, for university and for uniforms.
    let mut by_person: BTreeMap<i64, [i64; 3]> = BTreeMap::new();
    for (s, won) in counted {
        let at = match s.category {
            Cat::Tuition if s.stage == Stage::Univ => 1,
            Cat::Tuition | Cat::Academy => 0,
            Cat::Uniform => 2,
            _ => continue,
        };
        by_person.entry(s.person).or_default()[at] += won;
    }
    let won = by_person.into_iter().map(|(id, [school, univ, uniform])| {
        let all = school + univ + uniform.min(y::UNIFORM_TOP);
        all.min(if id == ME { i64::MAX } else if univ > 0 { y::TUITION_UNIV } else { y::TUITION_SCHOOL })
    });
    rate(won.sum(), y::TUITION_RATE)
}

fn donation(religious: i64, general: i64, ei: i64) -> i64 {
    let religious = religious.min(rate(ei, y::RELIGIOUS_PART));
    let won = religious + general.min(rate(ei, y::DONATION_PART) - religious);
    rate(won.min(y::DONATION_LOW), y::DONATION_RATE.0) + rate((won - y::DONATION_LOW).max(0), y::DONATION_RATE.1)
}

/// Money back, money to pay, or only the tax while the held tax is not known.
pub fn short(d: &Data) -> Value {
    if !has_income(d) {
        return json!({ "kind": "no_income", "amount": 0 });
    }
    let c = calc(d);
    let (kind, amount) = match c.paid.map(|p| p - c.tax()) {
        None => ("tax_only", c.tax()),
        Some(0) => ("zero", 0),
        Some(n) if n > 0 => ("refund", n),
        Some(n) => ("owe", -n),
    };
    json!({ "kind": kind, "amount": amount })
}

/// How much more comes back after a change. Less is negative.
pub fn change(before: &Data, after: &Data) -> Option<i64> {
    if !has_income(before) || !has_income(after) {
        return None;
    }
    let (b, a) = (calc(before), calc(after));
    let paid = match (b.paid, a.paid) {
        (Some(b), Some(a)) => a - b,
        _ => 0,
    };
    Some(paid + b.tax() - a.tax())
}

pub fn people(d: &Data, texts: &Texts, lang: &str) -> Names {
    let mut out = Names::from([(ME, texts.t(lang, "common.me", &[]))]);
    for p in &d.family {
        let rel = match p.body.relation {
            Relation::Spouse => "rel.spouse",
            Relation::Child => "rel.child",
            Relation::Parent => "rel.parent",
            Relation::Sibling => "rel.sibling",
        };
        let rel = texts.t(lang, rel, &[]);
        let name = match (p.body.name.trim(), p.body.birth_year) {
            ("", Some(year)) => format!("{rel} {}", texts.t(lang, "common.born_in", &[("year", year.to_string())])),
            ("", None) => rel,
            (name, _) => name.to_string(),
        };
        out.insert(p.id, name);
    }
    out
}
