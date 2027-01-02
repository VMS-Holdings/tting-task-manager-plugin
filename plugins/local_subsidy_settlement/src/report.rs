//! The settlement on paper. The words of its tables are those of public forms, so they are Korean in every language of the screen.
use crate::form::{self, Head, Sheet, head_json};
use crate::money::{self, A, percents, rounded, sum};
use crate::review::{self, Reason, Return, Review, tenths};
use crate::store::{Book, Spending, bad, int};
use crate::xlsx;
use plugin_kit::Env;
use plugin_kit::rpc::{Out, Rpc, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

const PAGE: usize = 200;
pub const FUNDS: [&str; 3] = ["시도비", "시군구비", "자부담"];

pub struct Line {
    pub kind: &'static str,
    pub cells: Vec<Value>,
    pub reason: Option<Value>,
}

pub struct Table {
    pub no: Option<usize>,
    pub title: String,
    pub unit: &'static str,
    /// Nothing is kept for it here: a person fills it in.
    pub blank: bool,
    pub head: Vec<Vec<Head>>,
    pub align: Vec<char>,
    pub widths: Vec<f64>,
    pub rows: Vec<Line>,
    /// Of a form of one's own: what stands above its head, and the name of its sheet.
    pub titles: Option<Vec<String>>,
    pub sheet: String,
    /// Read on page by page.
    pub long: bool,
}

pub struct Report {
    pub title: String,
    pub tables: Vec<Table>,
    form: String,
    mismatch: bool,
    empty: bool,
}

impl Report {
    fn json(&self, offset: usize) -> Value {
        let tables: Vec<Value> = self
            .tables
            .iter()
            .map(|t| {
                let (from, most) = if t.long { (offset, PAGE) } else { (0, usize::MAX) };
                let rows: Vec<Value> = t.rows.iter().skip(from).take(most).map(|r| {
                    let mut out = json!({ "kind": r.kind, "cells": r.cells });
                    if let Some(x) = &r.reason {
                        out["reason"] = x.clone();
                    }
                    out
                }).collect();
                let whole = sum_f(&t.widths);
                json!({ "no": t.no, "title": t.title, "unit": t.unit, "blank": t.blank, "head": head_json(&t.head), "align": t.align.iter().map(char::to_string).collect::<Vec<_>>(),
                    "widths": t.widths.iter().map(|w| (w / whole * 1000.0).round() / 10.0).collect::<Vec<_>>(), "more": t.rows.len() > from.saturating_add(rows.len()), "rows": rows })
            })
            .collect();
        json!({ "title": self.title, "form": self.form, "mismatch": self.mismatch, "empty": self.empty, "tables": tables })
    }
}

fn sum_f(w: &[f64]) -> f64 {
    w.iter().sum::<f64>().max(1.0)
}

// ---------- parts ----------

fn row(kind: &'static str, cells: Vec<Value>) -> Line {
    Line { kind, cells, reason: None }
}

/// `columns`: title, align and width.
fn table(no: usize, title: &str, columns: &[(&str, char, i32)]) -> Table {
    let head = vec![columns.iter().map(|c| one(c.0)).collect()];
    Table {
        no: Some(no),
        title: title.into(),
        unit: "원",
        blank: false,
        head,
        align: columns.iter().map(|c| c.1).collect(),
        widths: columns.iter().map(|c| f64::from(c.2)).collect(),
        rows: vec![],
        titles: None,
        sheet: title.into(),
        long: false,
    }
}

fn one(t: &str) -> Head {
    Head { t: t.into(), cols: 1, rows: 1 }
}

/// A table that is handed in empty.
fn blank(no: usize, title: &str, unit: &'static str, columns: &[(&str, char, i32)]) -> Table {
    let mut t = table(no, title, columns);
    let empty = || columns.iter().map(|c| if c.1 == 'r' { Value::Null } else { json!("") }).collect();
    (t.blank, t.unit) = (true, unit);
    t.rows = (0..3).map(|_| row("row", empty())).collect();
    t
}

fn pay(x: &Spending) -> &'static str {
    match x.pay.as_str() {
        "card" => "전용카드",
        "transfer" => "계좌이체",
        _ => "기타",
    }
}

/// One line of the list by day: a spending, or what was cancelled of it.
struct Entry<'a> {
    x: &'a Spending,
    on: &'a str,
    amount: A,
    text: String,
    note: &'static str,
}

/// By the day the money left, then the number, then the order they were put in. What was cancelled stands right under its spending.
fn entries(b: &Book) -> Vec<Entry<'_>> {
    let mut order: Vec<(&str, &Spending)> = b.spendings.iter().map(|x| (b.paid_on(x), x)).collect();
    order.sort_by(|(a, x), (b, y)| (a, &x.number, x.id).cmp(&(b, &y.number, y.id)));
    let mut out = vec![];
    for (on, x) in order {
        out.push(Entry { x, on, amount: x.amount, text: x.text.clone(), note: if x.line.is_none() { "미지급" } else { "" } });
        for k in b.cancels_of(x.id).iter().map(|n| &b.cancels[*n]) {
            let on = k.line.and_then(|l| b.line(l)).map_or(k.date.as_str(), |n| &b.lines[n].date);
            out.push(Entry { x, on, amount: k.amount.map(|a| -a), text: format!("취소: {}", x.text), note: "" });
        }
    }
    out
}

/// In a table without a column for notes.
fn with_note(e: &Entry) -> String {
    if e.note.is_empty() { e.text.clone() } else { format!("{} ({})", e.text, e.note).trim().to_string() }
}

/// The two parts some forms ask for: the subsidy and one's own share.
fn halves(a: A) -> [(&'static str, i64); 2] {
    [("보조금", a[0] + a[1]), ("자부담", a[2])]
}

struct Made<'a> {
    b: &'a Book,
    reasons: HashMap<(i64, usize), Reason>,
    returns: Vec<Return>,
    grant: A,
    spent: A,
}

impl Made<'_> {
    /// The reasons of some funds, each behind the name of its category.
    fn why(&self, funds: &[usize]) -> String {
        let of = |k: &crate::store::Category| {
            let mut said: Vec<&str> = funds.iter().filter_map(|f| self.reasons.get(&(k.id, *f))).map(|r| r.text.as_str()).filter(|t| !t.is_empty()).collect();
            said.dedup();
            (!said.is_empty()).then(|| format!("{}: {}", k.name, said.join(" / ")))
        };
        self.b.categories.iter().filter_map(of).collect::<Vec<_>>().join(", ")
    }

    fn reason(&self, category: i64, fund: usize, left: i64) -> (String, Option<Value>) {
        let kept = self.reasons.get(&(category, fund));
        let text = kept.map_or("", |r| &r.text).to_string();
        let open = (left != 0 || !text.is_empty())
            .then(|| json!({ "category": category, "fund": fund, "rev": kept.map_or(0, |r| r.rev), "text": text, "left": left, "asks": kept.is_some_and(Reason::asks) }));
        (text, open)
    }

    fn interest(&self) -> (i64, Option<i64>) {
        let of: Vec<&Return> = self.returns.iter().filter(|r| r.kind.starts_with("interest")).collect();
        (of.iter().map(|r| r.amount()).sum(), of.iter().map(|r| r.split.map(|x| x[0] + x[1])).sum())
    }

    // ---------- the form of the law ----------

    fn legal(&self) -> Vec<Table> {
        let (b, grant, spent) = (self.b, self.grant, self.spent);
        let mut whole = table(1, "정산총괄표", &[("구분", 'c', 10), ("예산액", 'r', 15), ("%", 'c', 6), ("집행액", 'r', 15), ("%", 'c', 6), ("집행잔액", 'r', 14), ("이자발생액", 'r', 12), ("비고", 'l', 22)]);
        let (interest, of_subsidy) = self.interest();
        let line = |kind, name: &str, g: i64, e: i64, i: Option<i64>, why: String| {
            row(kind, vec![json!(name), json!(g), json!(rounded(g, sum(&grant), 100)), json!(e), json!(rounded(e, sum(&spent), 100)), json!(g - e), json!(i), json!(why)])
        };
        whole.rows = vec![
            line("total", "계", sum(&grant), sum(&spent), Some(interest), String::new()),
            line("row", "보조금", grant[0] + grant[1], spent[0] + spent[1], of_subsidy, self.why(&[1, 2])),
            line("row", "자부담", grant[2], spent[2], None, self.why(&[3])),
        ];

        let mut days = table(2, "내역별·일자별 집행내역", &[("구분", 'c', 10), ("비목", 'c', 12), ("지출일", 'c', 14), ("지출금액", 'r', 16), ("지출내역", 'l', 26), ("지출번호", 'c', 10), ("지급방법", 'c', 12)]);
        days.long = true;
        let all = entries(b);
        let head = |kind, a: &str, c: &str, n: i64| row(kind, vec![json!(a), json!(c), json!(""), json!(n), json!(""), json!(""), json!("")]);
        days.rows.push(head("total", "총계", "", sum(&spent)));
        for (half, (name, n)) in halves(spent).into_iter().enumerate() {
            days.rows.push(head("sub", name, "소계", n));
            for e in &all {
                let amount = halves(e.amount)[half].1;
                if amount != 0 {
                    days.rows.push(row("row", vec![json!(name), json!(b.category_name(e.x.category)), json!(e.on), json!(amount), json!(with_note(e)), json!(e.x.number), json!(pay(e.x))]));
                }
            }
        }

        let mut left = table(3, "보조금 및 자부담 집행내역", &[("구분", 'c', 9), ("사업명", 'l', 14), ("예산비목", 'c', 10), ("교부액", 'r', 12), ("지출액", 'r', 12), ("집행잔액", 'r', 11), ("발생 사유", 'l', 32)]);
        for f in 0..3 {
            for (k, x) in b.categories.iter().enumerate().filter(|(k, x)| x.budget[f] != 0 || b.spent[*k][f] != 0) {
                let rest = x.budget[f] - b.spent[k][f];
                let (text, reason) = self.reason(x.id, f + 1, rest);
                left.rows.push(Line { kind: "row", cells: vec![json!(FUNDS[f]), json!(b.p.name), json!(x.name), json!(x.budget[f]), json!(b.spent[k][f]), json!(rest), json!(text)], reason });
            }
        }
        vec![
            whole,
            days,
            left,
            blank(4, "보조금 전용카드 사용내역", "원", &[("사용일", 'c', 20), ("사용처", 'l', 30), ("금액", 'r', 20), ("내용", 'l', 30)]),
            blank(5, "사업계획 변경 내역", "", &[("변경일", 'c', 16), ("변경 전", 'l', 28), ("변경 후", 'l', 28), ("사유", 'l', 28)]),
        ]
    }

    // ---------- each fund by itself ----------

    fn by_fund(&self) -> Vec<Table> {
        const FIVE: [&str; 5] = ["계", "국비", "도비", "시비", "자부담"];
        let b = self.b;
        // National money is not kept here, so its column is always 0.
        let five = |a: A| [sum(&a), 0, a[0], a[1], a[2]];
        let (grant, spent) = (five(self.grant), five(self.spent));
        let columns = |first: &'static str, last: &[(&'static str, char, i32)]| {
            let mut out = vec![(first, 'c', 16)];
            out.extend(FIVE.map(|t| (t, 'r', 14)));
            out.extend_from_slice(last);
            out
        };
        let mut whole = table(1, "총괄", &columns("구분", &[("비고", 'l', 18)]));
        let mut line = |name: &str, cells: Vec<Value>, why: String| whole.rows.push(row("row", [vec![json!(name)], cells, vec![json!(why)]].concat()));
        line("교부액(A)", grant.map(|x| json!(x)).to_vec(), String::new());
        line("집행액(B)", spent.map(|x| json!(x)).to_vec(), String::new());
        line("집행률(B/A)", (0..5).map(|n| tenths(spent[n], grant[n])).collect(), String::new());
        line("잔액(A-B)", (0..5).map(|n| json!(grant[n] - spent[n])).collect(), self.why(&[1, 2, 3]));

        let mut items = table(2, "항목별 집행내역", &columns("항목", &[]));
        let cells = |name: &str, a: A| [vec![json!(name)], five(a).map(|x| json!(x)).to_vec()].concat();
        items.rows.push(row("total", cells("계", self.spent)));
        items.rows.extend(b.categories.iter().zip(&b.spent).map(|(k, a)| row("row", cells(&k.name, *a))));

        let mut days = table(3, "일자별 집행내역", &[("지출일자", 'c', 14), ("적요", 'l', 32), ("지출금액", 'r', 16), ("지출방법", 'c', 12), ("재원종류", 'c', 12), ("비고", 'l', 14)]);
        days.long = true;
        days.rows.push(row("total", vec![json!("계"), json!(""), json!(sum(&self.spent)), json!(""), json!(""), json!("")]));
        for e in entries(b) {
            for (name, amount) in halves(e.amount).into_iter().filter(|x| x.1 != 0) {
                days.rows.push(row("row", vec![json!(e.on), json!(e.text), json!(amount), json!(pay(e.x)), json!(name), json!(e.note)]));
            }
        }
        vec![whole, items, days]
    }

    // ---------- each category as a whole ----------

    fn by_category(&self) -> Vec<Table> {
        let (b, name) = (self.b, &self.b.p.name);
        let three = |a: A| [json!(sum(&a)), json!(a[0] + a[1]), json!(a[2])];
        let deep = |t: &str| Head { t: t.into(), cols: 1, rows: 2 };
        let over = |t: &str| Head { t: t.into(), cols: 3, rows: 1 };
        let under = |n: usize| (0..n).flat_map(|_| ["계", "보조금", "자부담"]).map(one).collect::<Vec<_>>();
        let measures = |no, title: &str, first: &str| {
            let mut t = table(no, title, &[&[("", 'c', 16)][..], &[("", 'r', 10); 9][..]].concat());
            t.head = vec![vec![deep(first), over("예산액"), over("집행액"), over("집행잔액")], under(3)];
            t
        };
        let cells = |name: &str, budget: A, spent: A| [vec![json!(name)], three(budget).to_vec(), three(spent).to_vec(), three(money::sub(budget, spent)).to_vec()].concat();
        let mut whole = measures(1, "정산 총괄표", "사업명");
        whole.rows.push(row("row", cells(name, self.grant, self.spent)));
        let mut items = measures(2, "비목별 총괄표", "비목");
        items.rows.push(row("total", cells("계", self.grant, self.spent)));
        items.rows.extend(b.categories.iter().zip(&b.spent).map(|(k, a)| row("row", cells(&k.name, k.budget, *a))));

        let columns = [&[("", 'c', 11), ("", 'c', 10), ("", 'l', 18)][..], &[("", 'r', 10); 6][..], &[("", 'c', 9), ("", 'l', 9)][..]].concat();
        let mut days = table(3, "일자별 지출현황", &columns);
        days.head = vec![vec![deep("지출일자"), deep("비목"), deep("지출내역"), over("예산액"), over("집행액"), deep("지출방법"), deep("비고")], under(2)];
        days.long = true;
        days.rows.push(row("total", [vec![json!("총계"), json!(""), json!("")], three(self.grant).to_vec(), three(self.spent).to_vec(), vec![json!(""), json!("")]].concat()));
        for e in entries(b) {
            let first = vec![json!(e.on), json!(b.category_name(e.x.category)), json!(e.text)];
            days.rows.push(row("row", [first, vec![Value::Null; 3], three(e.amount).to_vec(), vec![json!(pay(e.x)), json!(e.note)]].concat()));
        }

        let mut left = table(4, "잔액 발생사유", &[("사업명", 'l', 18), ("비목", 'c', 12), ("예산액", 'r', 13), ("지출액", 'r', 13), ("집행잔액", 'r', 12), ("발생사유", 'l', 32)]);
        let given_back = b.lines.iter().rfind(|l| l.kind == "giveback").map(|l| format!("반납일자 {}", l.date));
        for (k, a) in b.categories.iter().zip(&b.spent) {
            let rest = sum(&k.budget) - sum(a);
            if rest == 0 && *a == k.budget {
                continue;
            }
            let mut why: Vec<String> = (1..4).filter_map(|f| self.reasons.get(&(k.id, f)).filter(|r| !r.text.is_empty()).map(|r| format!("{}: {}", FUNDS[f - 1], r.text))).collect();
            why.extend(given_back.clone().filter(|_| rest > 0));
            left.rows.push(row("row", vec![json!(name), json!(k.name), json!(sum(&k.budget)), json!(sum(a)), json!(rest), json!(why.join(", "))]));
        }
        vec![whole, items, days, left, blank(5, "사업계획 변경 내역", "", &[("변경일", 'c', 16), ("변경 전", 'l', 28), ("변경 후", 'l', 28), ("사유", 'l', 28)])]
    }

    // ---------- the form of one's own city ----------

    fn own(&self, sheet: &Sheet, back: &Value) -> Table {
        let maps: Vec<&str> = sheet.columns.iter().map(|c| c.1.as_str()).collect();
        let mut rows = match sheet.unit.as_str() {
            "spending" => self.own_spendings(&maps),
            "category" => self.own_categories(&maps),
            _ => self.own_funds(&maps, back),
        };
        // The first cell with nothing in it says that this is the sum.
        if let Some(total) = rows.last_mut()
            && let Some(first) = total.cells.iter_mut().zip(&maps).find(|(c, _)| **c == "").map(|x| x.0)
        {
            *first = json!("합계");
        }
        let align = |m: &&str| match *m {
            "text" | "party" | "note" | "reason" => 'l',
            "" | "no" | "date" | "category" | "number" | "pay" | "fund" | "name" | "ratio" | "spent_ratio" | "rate" => 'c',
            _ => 'r',
        };
        Table {
            no: None,
            title: if sheet.titles.is_empty() { sheet.name.clone() } else { sheet.titles.join(" · ") },
            unit: "",
            blank: false,
            head: sheet.head.clone(),
            align: maps.iter().map(align).collect(),
            widths: sheet.widths.clone(),
            rows,
            titles: Some(sheet.titles.clone()),
            sheet: sheet.name.clone(),
            long: sheet.unit == "spending",
        }
    }

    fn own_spendings(&self, maps: &[&str]) -> Vec<Line> {
        let money = |m: &str, a: A| match m {
            "total" => json!(sum(&a)),
            "subsidy" => json!(a[0] + a[1]),
            "f1" => json!(a[0]),
            "f2" => json!(a[1]),
            "f3" => json!(a[2]),
            _ => json!(""),
        };
        let (mut rows, mut no, by_fund, noted) = (vec![], 0, maps.contains(&"fund"), maps.contains(&"note"));
        for e in entries(self.b) {
            let parts: Vec<(&str, A)> = if by_fund {
                (0..3).filter(|f| e.amount[*f] != 0).map(|f| (FUNDS[f], std::array::from_fn(|n| if n == f { e.amount[n] } else { 0 }))).collect()
            } else {
                vec![("", e.amount)]
            };
            for (fund, amount) in parts {
                no += 1;
                let cell = |m: &&str| match *m {
                    "no" => json!(no),
                    "date" => json!(e.on),
                    "category" => json!(self.b.category_name(e.x.category)),
                    "text" => json!(if noted { e.text.clone() } else { with_note(&e) }),
                    "party" => json!(e.x.party),
                    "number" => json!(e.x.number),
                    "pay" => json!(pay(e.x)),
                    "fund" => json!(fund),
                    "note" => json!(e.note),
                    m => money(m, amount),
                };
                rows.push(row("row", maps.iter().map(cell).collect()));
            }
        }
        rows.push(row("total", maps.iter().map(|m| money(m, self.spent)).collect()));
        rows
    }

    fn own_categories(&self, maps: &[&str]) -> Vec<Line> {
        let cells = |name: &str, budget: A, spent: A, why: String| -> Vec<Value> {
            maps.iter()
                .map(|m| {
                    let (of, part) = m.split_once('.').unwrap_or((m, ""));
                    let a = match of {
                        "category" => return json!(name),
                        "rate" => return tenths(sum(&spent), sum(&budget)),
                        "reason" => return json!(why),
                        "budget" => budget,
                        "spent" => spent,
                        "left" => money::sub(budget, spent),
                        _ => return json!(""),
                    };
                    json!(match part {
                        "subsidy" => a[0] + a[1],
                        "f1" => a[0],
                        "f2" => a[1],
                        "f3" => a[2],
                        _ => sum(&a),
                    })
                })
                .collect()
        };
        let why = |id: i64| {
            let mut said: Vec<&str> = (1..4).filter_map(|f| self.reasons.get(&(id, f))).map(|r| r.text.as_str()).filter(|t| !t.is_empty()).collect();
            said.dedup();
            said.join(" / ")
        };
        let mut rows: Vec<Line> = self.b.categories.iter().zip(&self.b.spent).map(|(k, a)| row("row", cells(&k.name, k.budget, *a, why(k.id)))).collect();
        rows.push(row("total", cells("", self.grant, self.spent, String::new())));
        rows
    }

    fn own_funds(&self, maps: &[&str], back: &Value) -> Vec<Line> {
        let (grant, spent) = (self.grant, self.spent);
        let (gp, sp) = (percents(grant), percents(spent));
        let interest: Option<A> = self.returns.iter().filter(|r| r.kind.starts_with("interest")).map(|r| r.split).try_fold([0; 3], |a, x| Some(money::add(a, x?)));
        // Row 3 is the sum of the three.
        let cell = |m: &&str, f: usize| {
            let pick = |a: A| if f < 3 { a[f] } else { sum(&a) };
            let part = |p: Option<A>| p.map_or(Value::Null, |p| json!(format!("{}%", if f < 3 { p[f] } else { 100 })));
            match *m {
                "name" => json!(FUNDS.get(f).unwrap_or(&"")),
                "grant" => json!(pick(grant)),
                "ratio" => part(gp),
                "spent" => json!(pick(spent)),
                "spent_ratio" => part(sp),
                "left" => json!(pick(money::sub(grant, spent))),
                "interest" => json!(interest.map(pick)),
                "back" if f < 2 => back["total"][f].clone(),
                "back" if f == 2 => json!(0),
                "back" => back["sum"].clone(),
                _ => json!(""),
            }
        };
        (0..4).map(|f| row(if f < 3 { "row" } else { "total" }, maps.iter().map(|m| cell(m, f)).collect())).collect()
    }
}

/// `sheets`: a form that is not kept yet.
pub fn make(c: &Connection, b: &Book, form: &str, sheets: Option<Vec<Sheet>>) -> Out<Report> {
    let r = Review::of(c, b)?;
    let budget = b.categories.iter().fold([0; 3], |a, k| money::add(a, k.budget));
    let made = Made { b, reasons: review::reasons(c, b.p.id)?, returns: r.returns, grant: b.p.grant, spent: b.total_spent() };
    let (title, tables) = match (form, sheets) {
        (_, Some(sheets)) => (String::new(), sheets.iter().map(|x| made.own(x, &r.back)).collect()),
        ("legal", _) => ("지방보조사업 정산보고서".to_string(), made.legal()),
        ("funds", _) => ("지방보조금 재원별 집행내역서".to_string(), made.by_fund()),
        ("category", _) => ("지방보조금 비목별 정산서".to_string(), made.by_category()),
        (own, _) => {
            let id = own.strip_prefix("own:").and_then(|x| x.parse().ok()).ok_or_else(|| bad("form"))?;
            let kept = form::load(c, id)?;
            (kept.name, kept.sheets.iter().map(|x| made.own(x, &r.back)).collect())
        }
    };
    Ok(Report { title, tables, form: form.into(), mismatch: budget != b.p.grant, empty: b.spendings.is_empty() })
}

pub fn read(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let b = Book::load(c, int(a, "project")?)?;
    Ok(make(c, &b, a["form"].as_str().unwrap_or("legal"), None)?.json(a["offset"].as_u64().unwrap_or(0) as usize))
}

pub fn preview(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let b = Book::load(c, int(a, "project")?)?;
    Ok(make(c, &b, "own", Some(form::sheets(a)?))?.json(a["offset"].as_u64().unwrap_or(0) as usize))
}

/// Writes the workbook and says where it is.
pub fn export(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let b = Book::load(c, int(a, "project")?)?;
    let (what, bytes) = match s(a, "what").as_str() {
        "report" => ("집행내역서", xlsx::report(&b, &make(c, &b, a["form"].as_str().unwrap_or("legal"), None)?)),
        "review" => ("검토표", xlsx::review(env, &b, &Review::of(c, &b)?)),
        _ => return Err(bad("what")),
    };
    let (file, name) = xlsx::keep(env, &b.p.name, what, &bytes?)?;
    Ok(json!({ "ok": true, "file": file, "name": name }))
}
