//! Workbooks: how every number of the report was counted, and the staff list in our own form. Numbers are written as values and
//! texts as texts: nothing a person wrote can become a formula.
use crate::calc::{Calc, people, staff_out, weak};
use crate::catalog::{self, COUNTED, FIELDS, FORMS, GENDERS, GROUPS, JOBS, OTHER_SUPPORT, PARTNER_SUMS, REINVEST, SERVICE_TYPES, SOCIAL_JOBS, SUPPORT};
use crate::checks::{self, Check, one};
use crate::evidence;
use crate::out::attended;
use crate::store::{Book, Line, STAFF_MOST};
use plugin_kit::rpc::{Fault, Out, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::text::Texts;
use rust_xlsxwriter::{Format, FormatAlign, FormatBorder, Workbook, Worksheet, XlsxError};

fn failed(e: XlsxError) -> Fault {
    eprintln!("xlsx: {e}");
    user("error.failed")
}

enum V {
    T(String),
    Won(i64),
    /// A number with one decimal, given in tenths.
    Tenths(i64),
    None,
}
use V::*;
fn t(s: impl Into<String>) -> V {
    T(s.into())
}
fn won(n: Option<i64>) -> V {
    n.map_or(None, Won)
}

/// Headings in the first row, and the lines below.
fn sheet(book: &mut Workbook, name: &str, heads: &[(&str, f64)], lines: Vec<Vec<V>>) -> Result<(), XlsxError> {
    let edge = || Format::new().set_border(FormatBorder::Thin).set_align(FormatAlign::Top);
    let (head, text, whole, tenth) = (edge().set_bold().set_background_color("F0F0F0"), edge().set_text_wrap(), edge().set_num_format("#,##0"), edge().set_num_format("#,##0.0"));
    let s: &mut Worksheet = book.add_worksheet().set_name(name)?;
    s.set_paper_size(9).set_landscape();
    for (col, (h, w)) in heads.iter().enumerate() {
        s.write_string_with_format(0, col as u16, *h, &head)?;
        s.set_column_width(col as u16, *w)?;
    }
    s.set_freeze_panes(1, 0)?;
    for (row, line) in lines.iter().enumerate() {
        for (col, v) in line.iter().enumerate() {
            let (row, col) = (row as u32 + 1, col as u16);
            match v {
                T(x) => s.write_string_with_format(row, col, x.chars().take(30_000).collect::<String>(), &text)?,
                Won(n) => s.write_number_with_format(row, col, *n as f64, &whole)?,
                Tenths(n) => s.write_number_with_format(row, col, *n as f64 / 10.0, &tenth)?,
                None => s.write_blank(row, col, &text)?,
            };
        }
    }
    Ok(())
}

/// The numbers of the first sheet, in the order of the report.
fn keys(b: &Book) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for body in b.of("body") {
        out.extend(COUNTED.iter().chain(&["count", "first", "second"]).map(|r| format!("meet.{}.{r}", body.id)));
    }
    out.extend(["reinvest.profit", "reinvest.base", "reinvest.sum", "reinvest.short", "plan.profit", "dividend.limit", "support.gov", "support.priv", "support.income", "support.diff"].map(String::from));
    out.extend(["private", "gross", "operating", "pretax", "net", "income", "labor_all", "ratio"].map(|k| format!("finance.{k}")));
    for which in ["weak", "rest", "all"] {
        out.extend(["n", "own", "paid", "other", "wage", "hours"].map(|k| format!("staff.{which}.{k}")));
    }
    out.push("staff.ratio".into());
    if b.s("company.cert_type") == "local_a" {
        out.extend(["staff.local_ratio", "services.local_ratio"].map(String::from));
    }
    out.extend(["served_weak", "served_all", "services.ratio"].map(String::from));
    if matches!(b.s("company.cert_type"), "local_b" | "local_c") {
        out.push("local.ratio".into());
    }
    out.extend(PARTNER_SUMS.map(|c| format!("partners.{c}")));
    out.push("owners.sum".into());
    out
}
fn limit(b: &Book, key: &str) -> String {
    let kind = b.s("company.cert_type");
    let jobs = b.s("company.local_basis") != "service";
    let base = match key {
        "staff.ratio" if kind == "job" => "30% 이상",
        "staff.ratio" if kind == "mixed" => "20% 이상",
        "services.ratio" if kind == "service" => "30% 이상",
        "services.ratio" if kind == "mixed" => "20% 이상",
        "staff.local_ratio" if jobs => "20% 이상",
        "services.local_ratio" if !jobs => "20% 이상",
        "local.ratio" => "40% 이상",
        "finance.ratio" => "50% 이상",
        "reinvest.sum" => "재투자 기준액 이상",
        "owners.sum" => "100%",
        "support.diff" => "0원",
        k if k.starts_with("meet.") && (k.ends_with(".first") || k.ends_with(".second")) && Calc::new(b).main_body().is_some_and(|m| k.contains(&format!(".{}.", m.id))) => "1회 이상",
        _ => "",
    };
    base.into()
}

pub fn evidence(c: &Connection, b: &Book, found: &[Check], texts: &Texts) -> Out<Vec<u8>> {
    let mut book = Workbook::new();
    let text = |key: &str| texts.t("ko", key, &[]);
    let of = |name: &str, l: &Line, k: &str| if l.s(k).is_empty() { None } else { t(text(&format!("code.{name}.{}", l.s(k)))) };
    let calc = Calc::new(b);
    let body_of = |id: Option<i64>| b.of("body").find(|x| Some(x.id) == id).map_or(String::new(), |x| if x.s("kind") == "board" { "이사회".into() } else { x.s("name").to_string() });

    let mut lines = vec![];
    for key in keys(b) {
        let e = evidence::of(c, b, &key)?;
        let parts: Vec<&str> = key.split('.').collect();
        let name = if let ["meet", id, role] = parts.as_slice() { format!("{} {}", body_of(id.parse().ok()), text(&format!("calc.meet.{role}"))) } else { text(&format!("calc.{key}")) };
        let n = e["value"].as_i64();
        let (value, unit) = match e["unit"].as_str().unwrap_or_default() {
            "percent" => (n.map_or(None, Tenths), "%"),
            "hours" => (n.map_or(None, Tenths), "시간"),
            "share" => (n.map_or(None, |n| Tenths(n / 10)), "%"),
            "people" => (won(n), "명"),
            "times" => (won(n), "회"),
            _ => (won(n), "원"),
        };
        lines.push(vec![t(name), value, t(unit), t(e["formula"].as_str().unwrap_or_default()), t(limit(b, &key))]);
    }
    sheet(&mut book, "요약", &[("항목", 34.0), ("값", 16.0), ("단위", 7.0), ("식", 80.0), ("기준", 20.0)], lines).map_err(failed)?;

    let lines = b.of("staff").map(|l| {
        let out = staff_out(l, b.year());
        vec![
            t(l.s("name")), of("gender", l, "gender"), of("group", l, "group"), t(l.s("joined")), t(l.s("left")), won(l.n("wage")), l.n("hours").map_or(None, Tenths), of("form", l, "form"), of("job", l, "job"), of("social_job", l, "social_job"),
            of("other_support", l, "other_support"), t(if out.is_some() { "세지 않음" } else if weak(l, b.year()) { "취약계층으로 셈" } else { "비취약계층으로 셈" }), t(out.map_or(String::new(), |w| text(&format!("evidence.why.staff_{w}")))),
        ]
    });
    let heads = [("성명", 12.0), ("성별", 7.0), ("취약계층 유형", 20.0), ("입사일", 12.0), ("상실일", 12.0), ("월 임금(원)", 14.0), ("주 근로시간", 12.0), ("고용 형태", 12.0), ("직종", 14.0), ("사회적일자리", 16.0), ("기타 정부지원", 14.0), ("셈", 18.0), ("까닭", 32.0)];
    sheet(&mut book, "고용", &heads, lines.collect()).map_err(failed)?;

    let mut lines = vec![];
    for body in b.of("body") {
        for m in calc.meetings(body.id) {
            let people = m.data["people"].as_array().cloned().unwrap_or_default();
            if people.is_empty() {
                lines.push(vec![t(body_of(Some(body.id))), t(m.s("date")), None, None, None, Won(0)]);
            }
            for (i, p) in people.iter().enumerate() {
                let role = p["role"].as_str().unwrap_or_default();
                lines.push(vec![t(body_of(Some(body.id))), t(m.s("date")), t(p["name"].as_str().unwrap_or_default()), t(text(&format!("code.role.{role}"))), t(if COUNTED.contains(&role) { "셈" } else { "세지 않음" }), if i == 0 { Won(attended(m)) } else { None }]);
            }
        }
    }
    sheet(&mut book, "회의", &[("기구", 18.0), ("날짜", 12.0), ("참석자", 14.0), ("구분", 16.0), ("셈", 12.0), ("회의에서 센 수", 14.0)], lines).map_err(failed)?;

    let mut lines = vec![];
    for l in b.of("service") {
        let types: Vec<&str> = l.data["types"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).map(|x| catalog::korean(SERVICE_TYPES, x)).collect();
        for x in l.data["targets"].as_array().into_iter().flatten() {
            let who = x["who"].as_str().unwrap_or_default();
            let counted = l.s("excluded").is_empty();
            lines.push(vec![
                t(l.s("name")), t(types.join(", ")), t(l.s("from")), t(l.s("to")), t(catalog::target_ko(who)), t(if who == "none" { "비취약계층" } else { "취약계층" }), won(x["n"].as_i64()), of("by", l, "by"), won(l.n("times")),
                Won(if counted { people(l, x, "n") } else { 0 }), t(format!("{} × {}", x["n"].as_i64().map_or("?".into(), evidence::comma), l.n("times").map_or("?".into(), evidence::comma))), t(if l.data["confirmed"] == true { "받음" } else { "" }),
                if counted { None } else { t(text(&format!("evidence.why.service_{}", l.s("excluded")))) },
            ]);
        }
    }
    let heads = [("서비스", 24.0), ("유형", 16.0), ("시작일", 12.0), ("끝일", 12.0), ("대상", 20.0), ("구분", 12.0), ("인원", 9.0), ("세는 방법", 12.0), ("곱할 수", 9.0), ("제공 인원", 11.0), ("식", 14.0), ("확인서", 9.0), ("뺀 까닭", 28.0)];
    sheet(&mut book, "서비스", &heads, lines).map_err(failed)?;

    let mut lines: Vec<Vec<V>> = b.of("reinvest").map(|l| vec![t(catalog::korean(REINVEST, l.s("kind"))), t(l.s("what")), won(l.n("people")), won(l.n("amount"))]).collect();
    lines.push(vec![t("재투자 합"), None, None, Won(calc.reinvested())]);
    lines.push(vec![t("재투자 기준액"), t(format!("{}년 이윤의 3분의 2", b.year() - 1)), None, won(calc.reinvest_base())]);
    for f in FIELDS.iter().filter(|f| f.key.starts_with("profit.")) {
        lines.push(vec![t(f.ko), None, None, won(b.n(f.key))]);
    }
    sheet(&mut book, "재투자", &[("구분", 24.0), ("내용", 50.0), ("수혜 인원", 11.0), ("금액(원)", 16.0)], lines).map_err(failed)?;

    let mut lines: Vec<Vec<V>> = b.of("support").map(|l| vec![t("④ 지원"), t(catalog::korean(SUPPORT, l.s("kind"))), t(l.s("what")), won(l.n("amount"))]).collect();
    for l in b.of("partner") {
        for col in PARTNER_SUMS {
            if let Some(n) = l.n(col) {
                let more = l.s(&format!("{col}_what"));
                let what = text(&format!("calc.partners.{col}"));
                lines.push(vec![t("⑩ 연계"), t(what.trim_end_matches(" 합")), t(if more.is_empty() { l.s("name").to_string() } else { format!("{} ({more})", l.s("name")) }), Won(n)]);
            }
        }
    }
    sheet(&mut book, "지원과 연계", &[("항목", 12.0), ("구분", 22.0), ("내용", 50.0), ("금액(원)", 16.0)], lines).map_err(failed)?;

    let lines = FIELDS.iter().filter(|f| f.key.starts_with("finance.") && f.key != "finance.no_sheet").map(|f| {
        let note = b.fields.get(f.key).map_or("", |x| x.note.as_str());
        vec![t(f.ko), won(b.n(f.key)), t(note)]
    });
    sheet(&mut book, "재정", &[("칸", 24.0), ("금액(원)", 18.0), ("넣고 뺀 계정", 80.0)], lines.collect()).map_err(failed)?;

    let lines = found.iter().map(|k| {
        let (title, why) = checks::said(texts, "ko", k);
        let level = match k.level { checks::Level::Blank => "빈칸", checks::Level::Fix => "보완 필요", checks::Level::Look => "확인" };
        vec![t(level), t(text(&format!("sections.{}", k.section))), t(title), t(why), t(if k.passed { "괜찮음" } else { "" })]
    });
    sheet(&mut book, "확인할 것", &[("구분", 11.0), ("항목", 18.0), ("내용", 50.0), ("까닭", 60.0), ("넘김", 9.0)], lines.collect()).map_err(failed)?;
    book.save_to_buffer().map_err(failed)
}

const COLUMNS: [&str; 11] = ["주민등록번호", "성명", "성별", "취약계층 유형", "입사일", "월입금액", "주근로시간", "고용형태", "직종", "사회적일자리", "기타정부지원"];
/// Without people it is the empty form. The registration number is left for the person to fill in at the office's own site.
pub fn staff(people: &[&Line]) -> Out<Vec<u8>> {
    write_staff(people).map_err(failed)
}
fn write_staff(people: &[&Line]) -> Result<Vec<u8>, XlsxError> {
    let mut book = Workbook::new();
    let cell = Format::new().set_num_format("@");
    let head = Format::new().set_num_format("@").set_bold().set_background_color("F0F0F0");
    let code = |codes: catalog::Codes, l: &Line, k: &str| codes.iter().find(|c| c.0 == l.s(k)).map_or("", |c| c.1).to_string();
    let s = book.add_worksheet().set_name("명부")?;
    for (col, name) in COLUMNS.iter().enumerate() {
        // Also the empty cells are texts, so that 01 stays 01.
        s.set_column_format(col as u16, &cell)?;
        s.set_column_width(col as u16, 16.0)?;
        s.write_string_with_format(0, col as u16, *name, &head)?;
    }
    s.set_freeze_panes(1, 0)?;
    for (row, l) in people.iter().take(STAFF_MOST).enumerate() {
        let hours = l.n("hours").map_or(String::new(), |h| if h % 10 == 0 { (h / 10).to_string() } else { one(Some(h)) });
        let values = [
            String::new(), l.s("name").into(), code(GENDERS, l, "gender"), code(GROUPS, l, "group"), l.s("joined").replace('-', ""), l.n("wage").map_or(String::new(), |w| w.to_string()), hours, code(FORMS, l, "form"), code(JOBS, l, "job"),
            code(SOCIAL_JOBS, l, "social_job"), code(OTHER_SUPPORT, l, "other_support"),
        ];
        for (col, v) in values.iter().enumerate() {
            if v.is_empty() {
                s.write_blank(row as u32 + 1, col as u16, &cell)?;
            } else {
                s.write_string_with_format(row as u32 + 1, col as u16, v, &cell)?;
            }
        }
    }
    let s = book.add_worksheet().set_name("코드")?;
    for (col, (name, w)) in [("열", 16.0), ("코드", 10.0), ("뜻", 40.0)].into_iter().enumerate() {
        s.set_column_format(col as u16, &cell)?;
        s.set_column_width(col as u16, w)?;
        s.write_string_with_format(0, col as u16, name, &head)?;
    }
    let codes = [("성별", GENDERS), ("취약계층 유형", GROUPS), ("고용형태", FORMS), ("직종", JOBS), ("사회적일자리", SOCIAL_JOBS), ("기타정부지원", OTHER_SUPPORT)];
    let mut lines: Vec<[&str; 3]> = codes.iter().flat_map(|(name, codes)| codes.iter().map(move |c| [*name, c.1, c.2])).collect();
    lines.extend([["입사일", "", "하이픈 없는 8자리. 예: 20250401"], ["월입금액", "", "원 단위 숫자"], ["주근로시간", "", "한 주의 근로시간. 예: 40"], ["주민등록번호", "", "비워 둡니다. 제출하는 곳에서 직접 넣습니다"]]);
    for (row, line) in lines.iter().enumerate() {
        for (col, v) in line.iter().enumerate() {
            s.write_string_with_format(row as u32 + 1, col as u16, *v, &cell)?;
        }
    }
    book.save_to_buffer()
}
