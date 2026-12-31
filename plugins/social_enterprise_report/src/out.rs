//! What goes out: the report and the plan as paper, and the files of them. All of it is in Korean, as the office takes it.
use crate::calc::{Calc, people, role_count, thousands};
use crate::catalog::{self, COUNTED, Codes, FORMS, GENDERS, GROUPS, JOBS, ORG_FORM_KO, OTHER_SUPPORT, PARTNER_SUMS, REINVEST, SERVICE_TYPES, SOCIAL_JOBS, SUPPORT};
use crate::checks::{self, one, percent};
use crate::evidence::comma;
use crate::store::{self, Book, Line};
use crate::{docx, upload, xlsx};
use plugin_kit::rpc::{Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, Env};
use std::fs;

// ---------- blocks ----------
#[derive(Default, Clone)]
pub struct Cell {
    pub v: String,
    /// A heading.
    pub th: bool,
    /// A number, to the right.
    pub n: bool,
    pub cols: usize,
    pub rows: usize,
    /// Still to be filled in.
    pub open: bool,
}
pub enum Block {
    Title(String),
    Head(String),
    Text(String),
    Table(Vec<Vec<Cell>>),
}
use Block::*;

fn td(v: impl Into<String>) -> Cell {
    Cell { v: v.into(), cols: 1, rows: 1, ..Cell::default() }
}
fn th(v: impl Into<String>) -> Cell {
    Cell { th: true, ..td(v) }
}
fn num(v: impl Into<String>) -> Cell {
    Cell { n: true, ..td(v) }
}
impl Cell {
    fn cols(self, cols: usize) -> Self {
        Cell { cols, ..self }
    }
    fn rows(self, rows: usize) -> Self {
        Cell { rows, ..self }
    }
    /// Marks what is empty as open.
    fn must(self) -> Self {
        Cell { open: self.v.is_empty(), ..self }
    }
    fn json(&self) -> Value {
        let mut v = json!({ "v": self.v });
        for (k, on) in [("th", self.th), ("n", self.n), ("open", self.open)] {
            if on { v[k] = json!(true) }
        }
        for (k, n) in [("cols", self.cols), ("rows", self.rows)] {
            if n > 1 { v[k] = json!(n) }
        }
        v
    }
}
impl Block {
    fn json(&self) -> Value {
        match self {
            Title(s) => json!({ "t": "title", "text": s }),
            Head(s) => json!({ "t": "h", "text": s }),
            Text(s) => json!({ "t": "p", "text": s }),
            Table(rows) => json!({ "t": "table", "rows": rows.iter().map(|r| r.iter().map(Cell::json).collect::<Vec<_>>()).collect::<Vec<_>>() }),
        }
    }
}
fn heads(names: &[&str]) -> Vec<Cell> {
    names.iter().map(|n| th(*n)).collect()
}
/// Won in thousands. What it is made of has a blank when there is none.
fn money(won: Option<i64>) -> Cell {
    num(won.map_or(String::new(), |n| comma(thousands(n)))).must()
}
/// The same where an empty value only means that there was nothing.
fn sum(won: i64) -> Cell {
    num(if won == 0 { String::new() } else { comma(thousands(won)) })
}
fn boxes(all: &[(String, bool)]) -> String {
    all.iter().map(|(name, on)| format!("{name}[{}]", if *on { "√" } else { "  " })).collect::<Vec<_>>().join("  ")
}
fn date(l: &Line, key: &str) -> String {
    l.date(key).map_or(String::new(), |d| d.format("%Y.%m.%d").to_string())
}

// ---------- the report ----------
type Pages = Vec<Vec<Block>>;

fn company(b: &Book, out: &mut Vec<Block>) {
    let f = |k: &str| td(b.s(k));
    out.push(Head("① 기업현황".into()));
    let gender = catalog::korean(GENDERS, b.s("company.rep_gender"));
    let mut rep = b.s("company.rep_name").to_string();
    if !rep.is_empty() {
        if !gender.is_empty() { rep = format!("{rep} ({gender})") }
        if let Some(y) = b.n("company.rep_birth") { rep = format!("{rep} ({y}년생)") }
    }
    let cert = b.s("company.cert_type");
    let certs: Vec<(String, bool)> = [("사회서비스제공형", cert == "service"), ("일자리제공형", cert == "job"), ("지역사회공헌형", cert.starts_with("local_")), ("혼합형", cert == "mixed"), ("기타형", cert == "other")].map(|(n, on)| (n.to_string(), on)).into();
    let form = b.s("company.org_form");
    let forms: Vec<(String, bool)> = ORG_FORM_KO.iter().map(|c| (if c.0 == "other" && form == "other" { format!("기타({})", b.s("company.org_form_other")) } else { c.2.to_string() }, c.0 == form)).collect();
    let changed = b.s("company.articles_changed");
    let open = |v: String, open: bool| Cell { open, ..td(v) };
    out.push(Table(vec![
        vec![th("사회적기업명"), f("company.name").must(), th("대표자"), td(rep).must()],
        vec![th("소재지"), f("company.address").must().cols(3)],
        vec![th("전화번호"), f("company.phone").must(), th("팩스번호"), f("company.fax")],
        vec![th("전자우편주소"), f("contact.email").must(), th("인증 번호"), f("company.cert_no").must()],
        vec![th("사업자등록번호"), f("company.biz_no").must(), th("고용보험관리번호"), f("company.insurance_no")],
        vec![th("사회적 목적"), f("company.purpose").must().cols(3)],
        vec![th("정관 변경 여부"), open(boxes(&[("변경 없음".into(), changed == "no"), ("변경".into(), changed == "yes")]), changed.is_empty()).cols(3)],
        vec![th("인증 유형"), open(boxes(&certs), cert.is_empty()).cols(3)],
        vec![th("조직 형태"), open(boxes(&forms), form.is_empty()).cols(3)],
    ]));
    let mut work = vec![heads(&["업종", "업태", "종목", "사업", "업종 코드"])];
    for (name, side) in [("주", "main"), ("부", "sub")] {
        let mut row = vec![th(name)];
        for k in ["class", "item", "work", "industry"] {
            let cell = f(&format!("company.{side}_{k}"));
            row.push(if side == "main" { cell.must() } else { cell });
        }
        work.push(row);
    }
    out.push(Table(work));
    let mut owners = vec![heads(&["지분보유자", "소속", "직위", "지분율(%)"])];
    for l in b.of("owner") {
        owners.push(vec![td(l.s("name")), td(l.s("org")), td(l.s("title")), num(l.n("share").map_or(String::new(), percent)).must()]);
    }
    if owners.len() == 1 {
        owners.push(vec![td("").must(), td(""), td(""), num("").must()]);
    }
    owners.push(vec![th("계").cols(3), num(if b.of("owner").next().is_some() { percent(Calc::new(b).shares()) } else { String::new() })]);
    out.push(Table(owners));
}

fn meetings(b: &Book, out: &mut Vec<Block>) {
    let calc = Calc::new(b);
    out.push(Head("② 의사결정 참여".into()));
    let mut rows = vec![
        vec![th("주요 의사결정기구").rows(2), th("사내 이해관계자").cols(2), th("사외 이해관계자").cols(3), th("연간 개최 횟수").rows(2)],
        heads(&["임원", "근로자", "수혜자", "지역사회", "기타"]),
    ];
    let mut bodies: Vec<&Line> = b.of("body").collect();
    bodies.sort_by_key(|l| l.s("kind") != "board");
    for l in &bodies {
        let mut row = vec![th(body_name(l))];
        row.extend(COUNTED.iter().map(|r| num(calc.attended(l.id, r).to_string())));
        row.push(num(calc.meetings(l.id).len().to_string()));
        rows.push(row);
    }
    if bodies.is_empty() {
        rows.push([th("이사회")].into_iter().chain((0..6).map(|_| num("").must())).collect());
    }
    out.push(Table(rows));
}
fn body_name(l: &Line) -> String {
    if l.s("kind") == "board" { "이사회".into() } else { format!("기타({})", l.s("name")) }
}

fn reinvest(b: &Book, out: &mut Vec<Block>) {
    out.push(Head("③ 사회적 목적 재투자".into()));
    let mut rows = vec![heads(&["구분", "내용", "수혜자 인원(명)", "금액(천원)"])];
    for (kind, _, ko) in REINVEST {
        let of: Vec<&Line> = b.of("reinvest").filter(|l| l.s("kind") == *kind).collect();
        let what: Vec<&str> = of.iter().map(|l| l.s("what")).filter(|w| !w.is_empty()).collect();
        let n: i64 = of.iter().filter_map(|l| l.n("people")).sum();
        rows.push(vec![th(*ko), td(what.join(", ")), num(if n > 0 { comma(n) } else { String::new() }), sum(of.iter().filter_map(|l| l.n("amount")).sum())]);
    }
    rows.push(vec![th("계").cols(3), num(comma(thousands(Calc::new(b).reinvested())))]);
    out.push(Table(rows));
    out.push(Table(vec![vec![th("미처분이익잉여금(천원)"), money(b.n("profit.undistributed")), th("배당액(천원)"), money(b.n("profit.dividend"))]]));
}

fn support(b: &Book, out: &mut Vec<Block>) {
    out.push(Head("④ 지원 내역".into()));
    let mut rows = vec![vec![th("구분").cols(2), th("내용"), th("금액(천원)")]];
    for (side, name) in [("gov", "정부지원"), ("priv", "민간지원")] {
        let kinds: Vec<_> = SUPPORT.iter().filter(|c| c.0.starts_with(side)).collect();
        for (i, (kind, _, ko)) in kinds.iter().enumerate() {
            let of: Vec<&Line> = b.of("support").filter(|l| l.s("kind") == *kind).collect();
            let mut row = if i == 0 { vec![th(name).rows(kinds.len() + 1)] } else { vec![] };
            row.extend([th(*ko), td(of.iter().map(|l| l.s("what")).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(", ")), sum(of.iter().filter_map(|l| l.n("amount")).sum())]);
            rows.push(row);
        }
        rows.push(vec![th("소계").cols(2), num(comma(thousands(Calc::new(b).support_of(side))))]);
    }
    out.push(Table(rows));
}

fn finance(b: &Book, out: &mut Vec<Block>) {
    let calc = Calc::new(b);
    let f = |k: &str| money(b.n(k));
    out.push(Head("⑤ 재정 성과 (천원)".into()));
    out.push(Table(vec![
        vec![th("매출액").rows(2), f("finance.sales").rows(2), th("공공시장"), f("finance.public_sales")],
        vec![th("민간시장"), money(calc.private())],
        vec![th("매출총이익"), money(calc.gross()), th("매출원가"), f("finance.cogs")],
        vec![th("영업이익"), money(calc.operating()), th("판매비와 관리비"), f("finance.sga")],
        vec![th("영업외수익"), f("finance.other_income"), th("노무비"), money(if b.yes("finance.no_sheet") { b.n("finance.staff_cost") } else { calc.labor() })],
        vec![th("법인세차감전이익"), money(calc.pretax()), th("영업외비용"), f("finance.other_cost")],
        vec![th("당기순이익"), money(calc.net()), th("법인세 등"), f("finance.tax")],
    ]));
    out.push(Text("노무비는 판매비와 관리비의 인건비와 원가명세서의 노무비를 더한 금액입니다.".into()));
}

fn staff(b: &Book, out: &mut Vec<Block>) {
    let calc = Calc::new(b);
    out.push(Head(format!("⑥ 고용 ({}년 12월 31일)", b.year())));
    let mut rows = vec![heads(&["구분", "총 인원", "자체 고용 근로자", "사회적기업 인건비 지원사업 참여 근로자", "기타 정부지원사업 참여 근로자", "평균 임금(천원)", "평균 근로시간(주)"])];
    for (which, name) in [("weak", "취약계층 근로자"), ("rest", "비취약계층 근로자"), ("all", "총 유급근로자")] {
        let c = calc.crew(which);
        let mut row = vec![th(name)];
        row.extend([c.n, c.own, c.paid, c.other].map(|n| num(n.to_string())));
        // Nobody of the kind is no blank.
        let mean = |v: String| if c.n == 0 { num("") } else { num(v).must() };
        row.push(mean(c.wage.map_or(String::new(), |w| comma(thousands(w)))));
        row.push(mean(c.hours.map_or(String::new(), |h| one(Some(h)))));
        rows.push(row);
    }
    out.push(Table(rows));
}

fn services(b: &Book, out: &mut Vec<Block>) {
    let calc = Calc::new(b);
    let lines = calc.services();
    out.push(Head("⑦ 사회서비스 제공".into()));
    let on = |t: &str| lines.iter().any(|l| l.data["types"].as_array().is_some_and(|a| a.iter().any(|x| x == t)));
    out.push(Table(vec![vec![th("제공 유형"), Cell { open: !SERVICE_TYPES.iter().any(|c| on(c.0)), ..td(boxes(&SERVICE_TYPES.iter().map(|c| (c.2.to_string(), on(c.0))).collect::<Vec<_>>())) }]]));
    let mut rows = vec![heads(&["구분", "대상", "서비스 내용", "제공 인원(명)"])];
    // One row for each kind of people, in the order of the list of kinds.
    let order = GROUPS.iter().chain(catalog::MORE_TARGETS).map(|c| c.0).filter(|w| *w != "none").chain(["none"]);
    let mut found = vec![];
    for who in order {
        let (mut what, mut n, mut names) = (vec![], 0, vec![]);
        for l in &lines {
            for t in l.data["targets"].as_array().into_iter().flatten().filter(|t| t["who"] == who) {
                let times = match l.s("by") { "people" => String::new(), by => format!("×{}{}", l.n("times").map_or("?".into(), comma), if by == "months" { "개월" } else { "회" }) };
                what.push(format!("{} ({}명{times})", l.s("name"), t["n"].as_i64().map_or("?".into(), comma)));
                n += people(l, t, "n");
                if let Some(x) = t["text"].as_str() && !names.contains(&x) { names.push(x) }
            }
        }
        if !what.is_empty() {
            let name = if names.is_empty() { catalog::target_ko(who).to_string() } else { format!("{}({})", catalog::target_ko(who), names.join(", ")) };
            found.push((who == "none", name, what.join(", "), n));
        }
    }
    for (rest, title) in [(false, "취약계층"), (true, "비취약계층")] {
        let of: Vec<_> = found.iter().filter(|f| f.0 == rest).collect();
        for (i, (_, name, what, n)) in of.iter().enumerate() {
            let mut row = if i == 0 { vec![th(title).rows(of.len())] } else { vec![] };
            row.extend([td(name), td(what), num(comma(*n))]);
            rows.push(row);
        }
    }
    if found.is_empty() {
        rows.push(vec![th("취약계층"), td("").must(), td("").must(), num("").must()]);
    }
    rows.push(vec![th("계").cols(3), num(comma(calc.served_sums().2))]);
    out.push(Table(rows));
}

fn local(b: &Book, out: &mut Vec<Block>) {
    let f = |k: &str| td(b.s(k)).must();
    out.push(Head("⑧ 지역사회 공헌".into()));
    let mut rows = vec![vec![th("사업지역"), f("local.sido"), f("local.gugun")]];
    if matches!(b.s("company.cert_type"), "local_b" | "local_c") {
        let basis = if b.s("local.basis") == "spending" { "지출" } else { "수입" };
        rows.push(vec![th(format!("전체 {basis}(천원)")), money(b.n("local.total")).cols(2)]);
        rows.push(vec![th(format!("주된 목적 {basis}(천원)")), money(b.n("local.main")).cols(2)]);
    }
    rows.push(vec![th("공헌 내용"), f("local.text").cols(2)]);
    out.push(Table(rows));
}

fn partners(b: &Book, out: &mut Vec<Block>) {
    out.push(Head("⑩ 연계 현황 (천원)".into()));
    let mut rows = vec![heads(&["구분", "이름", "재정 지원", "상품 구매", "사업 위탁", "경영 지원", "그 밖의 지원"])];
    for (kind, name) in [("company", "연계기업"), ("gov", "연계 지방자치단체")] {
        let of: Vec<&Line> = b.of("partner").filter(|l| l.s("kind") == kind).collect();
        for (i, l) in of.iter().enumerate() {
            let more: Vec<&str> = ["other1_what", "other2_what"].iter().map(|k| l.s(k)).filter(|w| !w.is_empty()).collect();
            let mut row = vec![th(format!("{name} {}", i + 1)), td(l.s("name"))];
            row.extend(PARTNER_SUMS[..4].iter().map(|c| sum(l.n(c).unwrap_or(0))));
            let other = sum(l.n("other1").unwrap_or(0) + l.n("other2").unwrap_or(0));
            row.push(Cell { v: [other.v.clone(), more.join(", ")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "), ..other });
            rows.push(row);
        }
        if of.is_empty() {
            rows.push([th(name)].into_iter().chain((0..6).map(|_| td(""))).collect());
        }
    }
    out.push(Table(rows));
}

/// The list of who is counted. Registration numbers are not kept, so there is no column to forget them in.
fn roster(b: &Book) -> Vec<Block> {
    let mut rows = vec![heads(&["연번", "근로자명", "생년월일", "성별", "취약계층 유형", "입사일", "임금(천원)", "근로시간(주)", "고용형태", "직종", "사회적일자리 참여", "기타 정부지원"])];
    let code = |codes: Codes, l: &Line, k: &str| td(catalog::korean(codes, l.s(k))).must();
    for (i, l) in Calc::new(b).staff().into_iter().enumerate() {
        rows.push(vec![
            num((i + 1).to_string()), td(l.s("name")), td(date(l, "birth")).must(), code(GENDERS, l, "gender"), code(GROUPS, l, "group"), td(date(l, "joined")), money(l.n("wage")), num(l.n("hours").map_or(String::new(), |h| one(Some(h)))).must(),
            code(FORMS, l, "form"), code(JOBS, l, "job"), code(SOCIAL_JOBS, l, "social_job"), code(OTHER_SUPPORT, l, "other_support"),
        ]);
    }
    if rows.len() == 1 {
        rows.push((0..12).map(|_| td("").must()).collect());
    }
    vec![Title(format!("유급근로자 명부 ({}년 12월)", b.year())), Text(format!("기관명: {}", b.s("company.name"))), Table(rows)]
}

fn report_pages(b: &Book) -> Pages {
    let (mut one, mut two) = (vec![Title(format!("{}년 사회적기업 사업보고서", b.year()))], vec![]);
    company(b, &mut one);
    meetings(b, &mut one);
    reinvest(b, &mut one);
    support(b, &mut two);
    finance(b, &mut two);
    staff(b, &mut two);
    if checks::use_of(b, "services") == "must" || !Calc::new(b).services().is_empty() {
        services(b, &mut two);
    }
    if checks::use_of(b, "local") != "off" {
        local(b, &mut two);
    }
    if checks::use_of(b, "other") != "off" {
        two.push(Head("⑨ 기타(창의·혁신)형".into()));
        two.push(Table(vec![vec![th("서비스 대상"), td(b.s("other.target")).must()], vec![th("서비스 내용"), td(b.s("other.text")).must()]]));
    }
    partners(b, &mut two);
    two.push(Text("금액은 천원 단위로 버림해 적어, 줄을 더한 값이 계와 1천원씩 다를 수 있습니다.".into()));
    two.push(Text("「사회적기업 육성법」 제17조 및 같은 법 시행규칙 제16조에 따라 사업보고서를 위와 같이 제출합니다.".into()));
    two.push(Text("년        월        일".into()));
    two.push(Text("사회적기업 대표자                         (서명 또는 인)".into()));
    let office = b.s("company.labor_office");
    two.push(Text(if office.is_empty() { "관할 지방고용노동관서의 장 귀하".into() } else if office.ends_with('청') { format!("{office}장 귀하") } else { format!("{office} 귀하") }));
    vec![one, two, roster(b)]
}

// ---------- the plan ----------
const PLAN: [(&str, &str); 6] = [
    ("plan.mission", "1. 미션과 비전"), ("plan.problem", "2. 해결하고자 하는 사회문제"), ("plan.work", "3. 사업계획(경제적·사회적·환경적 성과)"), ("plan.strategy", "4. 추진 전략(목표와 전략)"),
    ("plan.reinvest", "5. 사회적 목적을 위한 재투자(내역과 이행계획)"), ("plan.etc", "6. 기타"),
];
fn plan_pages(b: &Book) -> Pages {
    // The report of a year goes with the plan of the next.
    let mut out = vec![Title(format!("{}년도 사업계획", b.year() + 1)), Text(format!("사회적기업명: {}", b.s("company.name")))];
    for (key, head) in PLAN {
        out.push(Head(head.into()));
        if key == "plan.reinvest" && let Some(p) = Calc::new(b).profit() {
            out.push(Text(format!("{}년 배분할 수 있는 이윤 {}천원, 그 3분의 2 {}천원", b.year(), comma(thousands(p)), comma(thousands((p * 2 + 2) / 3)))));
        }
        if b.s(key).is_empty() {
            out.push(Table(vec![vec![td("").must()]]));
        }
        out.extend(b.s(key).lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| Text(l.into())));
    }
    vec![out]
}

fn pages(b: &Book, what: &str) -> plugin_kit::rpc::Out<Pages> {
    match what {
        "report" => Ok(report_pages(b)),
        "plan" => Ok(plan_pages(b)),
        _ => Err(user("bad.choice")),
    }
}
pub fn paper(app: &App, id: i64, what: &str) -> Rpc {
    let b = store::book(&app.db()?, id)?;
    let pages = pages(&b, what)?;
    Ok(json!({ "pages": pages.iter().map(|p| p.iter().map(Block::json).collect::<Vec<_>>()).collect::<Vec<_>>() }))
}

// ---------- files ----------
/// `{ file, name }`: a file below the folder of the plugin, for the app to save.
pub fn export(app: &App, id: i64, what: &str) -> Rpc {
    export_in(&app.db()?, &app.env(), id, what)
}
/// The same with what the work of an approval card is given.
pub fn export_in(c: &Connection, env: &Env, id: i64, what: &str) -> Rpc {
    let b = store::book(c, id)?;
    let found = checks::run(c, &b)?;
    let texts = &env.texts;
    let (title, year, end, bytes) = match what {
        "report" => ("사업보고서", b.year(), "docx", docx::write(&pages(&b, what)?)?),
        "plan" => ("사업계획서", b.year() + 1, "docx", docx::write(&pages(&b, what)?)?),
        "evidence" => ("집계근거", b.year(), "xlsx", xlsx::evidence(c, &b, &found, texts)?),
        "staff" => ("유급근로자명부", b.year(), "xlsx", xlsx::staff(&Calc::new(&b).staff())?),
        "blank" => ("유급근로자명부_빈양식", 0, "xlsx", xlsx::staff(&[])?),
        _ => return Err(user("bad.choice")),
    };
    let blank = if what == "plan" { PLAN.iter().any(|(k, _)| b.s(k).is_empty()) } else { checks::counts(&found).0 > 0 };
    let name = if what == "blank" {
        format!("{title}.{end}")
    } else {
        let company = b.s("company.name").replace(['/', '\\', '.'], " ");
        let parts = [title.to_string(), year.to_string(), if blank { "초안".into() } else { String::new() }, company.split_whitespace().collect::<Vec<_>>().join(" ")];
        upload::file_name(&format!("{}.{end}", parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("_")))
    };
    let dir = env.data.join("exports");
    let kept = fs::create_dir_all(&dir).and_then(|()| fs::write(dir.join(&name), bytes));
    kept.map_err(|e| { eprintln!("exports: {e}"); user("error.storage") })?;
    Ok(json!({ "file": format!("exports/{name}"), "name": name }))
}

/// How the parts of a meeting are shown in the workbook.
pub fn attended(l: &Line) -> i64 {
    COUNTED.iter().map(|r| role_count(l, r)).sum()
}
