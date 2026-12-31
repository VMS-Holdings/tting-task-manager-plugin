//! What a report holds: every field, list and code, with its limits. When a new manual comes out, this is the file to change.
use crate::day;
use plugin_kit::rpc::{Out, user};
use plugin_kit::serde_json::{Map, Value, json};

/// What a value may be.
#[derive(Clone, Copy)]
pub enum K {
    /// One line of at most this many letters.
    Text(usize),
    Long(usize),
    /// Won, 0 or more.
    Money,
    /// Won, also below 0.
    Signed,
    /// A whole number between the two.
    Int(i64, i64),
    Date,
    One(&'static [&'static str]),
    Flag,
}
use K::*;

pub const MONEY_TOP: i64 = 1_000_000_000_000_000;

pub struct F {
    pub key: &'static str,
    pub kind: K,
    /// Goes into the next year's report.
    pub carry: bool,
    /// Must be filled in.
    pub must: bool,
    /// Its name in the official form.
    pub ko: &'static str,
}
const fn f(key: &'static str, kind: K, carry: bool, must: bool, ko: &'static str) -> F {
    F { key, kind, carry, must, ko }
}

pub const CERT_TYPES: &[&str] = &["service", "job", "mixed", "local_a", "local_b", "local_c", "other"];
pub const CERT_STATUS: &[&str] = &["certified", "returning", "returned", "cancelled", "pre"];
pub const ORG_FORMS: &[&str] = &[
    "civil_corp", "civil_union", "company", "limited_union", "public_corp", "npo", "welfare_corp", "consumer_coop", "coop", "coop_union", "social_coop",
    "social_coop_union", "farm_company", "farm_union", "other",
];
/// Divisions A to U of the Korean Standard Industrial Classification.
pub const INDUSTRIES: &[&str] = &["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U"];
const GENDER: &[&str] = &["m", "f"];
const ANSWER: &[&str] = &["yes", "no", "unknown"];
pub const DOC_STATUS: &[&str] = &["todo", "ready", "none"];

/// The part before the dot is the section, except that `profit` belongs to `reinvest` and `contact` to `company`.
pub const FIELDS: &[F] = &[
    f("company.name", Text(100), true, true, "기업명"),
    f("company.rep_name", Text(40), true, true, "대표자"),
    f("company.rep_gender", One(GENDER), true, false, "대표자 성별"),
    f("company.biz_no", Text(12), true, true, "사업자등록번호"),
    f("company.insurance_no", Text(20), true, false, "고용보험관리번호"),
    f("company.rep_birth", Int(1900, 2100), true, false, "대표자 출생연도"),
    f("company.cert_no", Text(30), true, true, "인증번호"),
    f("company.cert_date", Date, true, false, "인증일"),
    f("company.address", Text(200), true, true, "소재지"),
    f("company.labor_office", Text(60), true, false, "관할 고용노동관서"),
    f("company.local_gov", Text(60), true, false, "관할 지방자치단체"),
    f("company.cert_type", One(CERT_TYPES), true, true, "인증 유형"),
    f("company.local_basis", One(&["jobs", "service"]), true, false, "가형 인증 기준"),
    f("company.cert_status", One(CERT_STATUS), true, true, "인증 상태"),
    f("company.cert_end", Date, true, false, "반납·취소일"),
    f("company.org_form", One(ORG_FORMS), true, true, "조직 형태"),
    f("company.org_form_other", Text(40), true, false, "조직 형태(기타)"),
    f("company.is_unit", Flag, true, false, "법인 내 사업단"),
    f("company.has_branches", Flag, true, false, "지점 있음"),
    f("company.phone", Text(20), true, true, "대표 전화"),
    f("company.fax", Text(20), true, false, "팩스"),
    f("company.main_industry", One(INDUSTRIES), true, true, "주업종"),
    f("company.sub_industry", One(INDUSTRIES), true, false, "부업종"),
    f("company.main_class", Text(60), true, true, "주업태"),
    f("company.sub_class", Text(60), true, false, "부업태"),
    f("company.main_item", Text(60), true, true, "주종목"),
    f("company.sub_item", Text(60), true, false, "부종목"),
    f("company.main_work", Text(100), true, true, "주사업"),
    f("company.sub_work", Text(100), true, false, "부사업"),
    f("company.purpose", Long(2000), true, true, "사회적 목적"),
    f("company.articles_changed", One(&["yes", "no"]), false, true, "정관 변경 여부"),
    f("contact.name", Text(40), true, true, "담당자 이름"),
    f("contact.rank", Text(40), true, false, "담당자 직급"),
    f("contact.email", Text(100), true, true, "담당자 이메일"),
    f("contact.work_phone", Text(20), true, false, "담당자 회사번호"),
    f("contact.mobile", Text(20), true, false, "담당자 휴대전화"),
    f("profit.prev_net", Signed, false, true, "전전년도 당기순이익"),
    f("profit.prev_reserve", Money, false, true, "전전년도 법정적립금"),
    f("profit.reserve", Money, false, true, "전년도 법정적립금"),
    f("profit.undistributed", Signed, false, true, "미처분이익잉여금"),
    f("profit.dividend", Money, false, true, "배당액"),
    f("finance.sales", Money, false, true, "매출액"),
    f("finance.public_sales", Money, false, true, "공공시장 매출액"),
    f("finance.cogs", Money, false, true, "매출원가"),
    f("finance.goods_cogs", Money, false, true, "상품매출원가"),
    f("finance.sga", Money, false, true, "판매비와 관리비"),
    f("finance.staff_cost", Money, false, true, "인건비"),
    f("finance.other_income", Money, false, true, "영업외수익"),
    f("finance.other_cost", Money, false, true, "영업외비용"),
    f("finance.tax", Signed, false, true, "법인세 등"),
    f("finance.materials", Money, false, true, "원재료비"),
    f("finance.expenses", Money, false, true, "경비"),
    f("finance.labor", Money, false, true, "노무비"),
    f("finance.no_sheet", Flag, false, false, "원가명세서 없음"),
    f("finance.mixed_support", Money, false, false, "매출에 섞인 지원금"),
    f("local.sido", Text(40), true, false, "시/도"),
    f("local.gugun", Text(40), true, false, "구/군"),
    f("local.text", Long(4000), true, false, "공헌 내용"),
    f("local.basis", One(&["income", "spending"]), false, false, "수입/지출"),
    f("local.total", Money, false, false, "전체 금액"),
    f("local.main", Money, false, false, "주된 목적 금액"),
    f("other.target", Long(1000), true, false, "서비스 대상"),
    f("other.text", Long(4000), true, false, "서비스 내용"),
    f("plan.memo", Long(4000), false, false, "메모"),
    f("plan.mission", Long(4000), false, false, "미션과 비전"),
    f("plan.problem", Long(4000), false, false, "해결하려는 사회문제"),
    f("plan.work", Long(4000), false, false, "사업계획"),
    f("plan.strategy", Long(4000), false, false, "추진 전략"),
    f("plan.reinvest", Long(4000), false, false, "이윤의 사회적 목적 재투자"),
    f("plan.etc", Long(4000), false, false, "기타"),
    f("ask.cert_same", One(ANSWER), false, false, ""),
    f("ask.outside_ok", One(ANSWER), false, false, ""),
    f("ask.registered", One(ANSWER), false, false, ""),
    f("ask.no_bonus", One(ANSWER), false, false, ""),
    f("ask.mixed", One(ANSWER), false, false, ""),
    f("doc.biz_reg", One(DOC_STATUS), false, false, "사업자등록증"),
    f("doc.statements", One(DOC_STATUS), false, false, "전년도 및 전전년도 재무제표"),
    f("doc.plan", One(DOC_STATUS), false, false, "금년 사업계획서"),
    f("doc.payroll", One(DOC_STATUS), false, false, "급여대장(12월)"),
    f("doc.contracts", One(DOC_STATUS), false, false, "근로계약서"),
    f("doc.minutes", One(DOC_STATUS), false, false, "이사회 또는 운영위원회 회의록"),
    f("doc.registry", One(DOC_STATUS), false, false, "법인 등기사항전부증명서"),
    f("doc.articles", One(DOC_STATUS), false, false, "정관 사본"),
    f("doc.branches", One(DOC_STATUS), false, false, "본점 및 지점 현황"),
    f("doc.service", One(DOC_STATUS), false, false, "사회서비스 제공 확인서"),
    f("doc.etc", One(DOC_STATUS), false, false, "기타"),
];

pub fn field(key: &str) -> Out<&'static F> {
    FIELDS.iter().find(|f| f.key == key).ok_or_else(|| user("error.no_field"))
}

/// The section a field is filled in on.
pub fn section(key: &str) -> &'static str {
    match key.split('.').next().unwrap_or_default() {
        "company" | "contact" => "company",
        "profit" => "reinvest",
        "finance" => "finance",
        "local" => "local",
        "other" => "other",
        "doc" => "documents",
        "plan" => "plan",
        _ => "company",
    }
}

pub const SECTIONS: [&str; 10] = ["company", "meetings", "reinvest", "support", "finance", "staff", "services", "local", "other", "partners"];

/// Each code is `(name, code of the official workbook, Korean name)`.
pub type Codes = &'static [(&'static str, &'static str, &'static str)];
pub const GROUPS: Codes = &[
    ("none", "1031", "비취약계층"), ("low_income", "1001", "저소득자"), ("elder", "1002", "고령자"), ("disabled", "1003", "장애인"),
    ("trafficked", "1004", "성매매피해자"), ("youth_women", "1005", "청년·경력단절여성(고용촉진장려금 대상)"), ("north_korean", "1006", "북한이탈주민"),
    ("home_violence", "1007", "가정폭력피해자"), ("single_parent", "1008", "한부모가족"), ("marriage_migrant", "1009", "결혼이민자"),
    ("rehabilitation", "1010", "갱생보호대상자"), ("long_unemployed", "1011", "장기실업자"), ("crime_victim", "1012", "범죄구조피해자"),
    ("released", "1013", "수형자(출소 6월 이내)"), ("juvenile", "1014", "소년원생(퇴원 6월 이내)"), ("probation_youth", "1015", "보호관찰청소년"),
    ("homeless", "1016", "노숙자"), ("addiction", "1017", "약물 등 중독자"), ("woman_head", "1018", "여성가장"), ("rare_disease", "1019", "희귀난치병 치료자"),
    ("shelter_youth", "1020", "청소년쉼터 입퇴소자"), ("refugee", "1021", "난민"), ("care_leaver", "1022", "보호종료아동"),
];
/// Who is served, besides `GROUPS`.
pub const MORE_TARGETS: Codes = &[
    ("grandparents", "", "조손가정"), ("foreign_worker", "", "외국인 근로자"), ("bad_credit", "", "금융채무불이행자·저신용자"), ("bullied", "", "학교폭력 피해자"),
    ("out_of_school", "", "학교 밖 청소년"), ("out_of_home", "", "가정 밖 청소년"), ("severe_illness", "", "중증질환자"), ("migrant_child", "", "이민자의 자녀"),
    ("else", "", "그 밖의 취약계층"),
];
pub const JOBS: Codes = &[
    ("manager", "1001", "관리자"), ("expert", "1002", "전문가"), ("office", "1003", "사무"), ("service", "1004", "서비스"), ("sales", "1005", "판매"),
    ("simple", "1006", "단순노무"), ("farm", "1007", "농림어업"), ("craft", "1008", "기능원"), ("machine", "1009", "장치·기계 조작 및 조립"),
];
pub const FORMS: Codes = &[("regular", "1001", "정규직"), ("irregular", "1002", "비정규직")];
pub const SOCIAL_JOBS: Codes = &[("jobs", "1001", "일자리창출사업"), ("experts", "1002", "전문인력지원사업"), ("none", "1004", "해당없음")];
pub const OTHER_SUPPORT: Codes = &[("yes", "1001", "해당"), ("no", "1002", "해당없음")];
pub const GENDERS: Codes = &[("m", "M", "남"), ("f", "F", "여")];
pub const SERVICE_TYPES: Codes = &[
    ("education", "", "교육"), ("health", "", "보건"), ("welfare", "", "사회복지"), ("childcare", "", "보육"), ("environment", "", "환경"),
    ("care", "", "간병·가사"), ("forest", "", "산림"), ("employment", "", "고용"), ("cleaning", "", "청소"), ("culture", "", "문화·예술"),
    ("tourism", "", "관광·운동"), ("heritage", "", "문화재"), ("etc", "", "기타"),
];
pub const SUPPORT: Codes = &[
    ("gov_jobs", "", "일자리창출사업"), ("gov_experts", "", "전문인력지원"), ("gov_dev", "", "사업개발비"), ("gov_insurance", "", "사회보험료"),
    ("gov_fund", "", "정책자금"), ("gov_etc", "", "기타"), ("priv_company", "", "기업 후원"), ("priv_parent", "", "모기관 지원"),
    ("priv_donation", "", "일반 기부"), ("priv_finance", "", "민간 금융지원"), ("priv_etc", "", "기타(영업외수익)"),
];
pub const ARTICLES: Codes = &[
    ("purpose", "", "목적·사업내용"), ("name", "", "명칭·소재지"), ("bodies", "", "기관·의사결정"), ("profit", "", "수익배분·재투자"),
    ("funding", "", "출자·융자"), ("workers", "", "종사자 구성·임면"), ("dissolution", "", "해산·청산"), ("branches", "", "지부·재원·회계"),
];
pub const REINVEST: Codes =
    &[("jobs", "", "일자리 창출"), ("service", "", "사회서비스 제공"), ("workers", "", "근로자 처우개선"), ("community", "", "지역사회 재투자"), ("etc", "", "기타")];
pub const ROLES: [&str; 7] = ["exec", "worker", "user", "local", "other", "skip", "ask"];
/// The five of `ROLES` that are counted.
pub const COUNTED: [&str; 5] = ["exec", "worker", "user", "local", "other"];
pub const PARTNER_SUMS: [&str; 6] = ["finance", "buying", "outsourcing", "management", "other1", "other2"];
pub const CERT_TYPE_KO: Codes = &[
    ("service", "", "사회서비스제공형"), ("job", "", "일자리제공형"), ("mixed", "", "혼합형"), ("local_a", "", "지역사회공헌형(가)"),
    ("local_b", "", "지역사회공헌형(나)"), ("local_c", "", "지역사회공헌형(다)"), ("other", "", "기타(창의·혁신)형"),
];
pub const ORG_FORM_KO: Codes = &[
    ("civil_corp", "", "민법 법인"), ("civil_union", "", "민법 조합"), ("company", "", "상법 회사"), ("limited_union", "", "상법 합자조합"),
    ("public_corp", "", "공익법인"), ("npo", "", "비영리민간단체"), ("welfare_corp", "", "사회복지법인"), ("consumer_coop", "", "소비자생활협동조합"),
    ("coop", "", "협동조합"), ("coop_union", "", "협동조합연합회"), ("social_coop", "", "사회적협동조합"), ("social_coop_union", "", "사회적협동조합연합회"),
    ("farm_company", "", "농(어)업회사법인"), ("farm_union", "", "영농(어)조합법인"), ("other", "", "기타"),
];

pub fn korean(codes: Codes, name: &str) -> &'static str {
    codes.iter().find(|c| c.0 == name).map_or("", |c| c.2)
}
fn known(codes: Codes, name: &str) -> bool {
    codes.iter().any(|c| c.0 == name)
}
pub fn target_ko(name: &str) -> &'static str {
    if name == "none" { "비취약계층" } else if known(GROUPS, name) { korean(GROUPS, name) } else { korean(MORE_TARGETS, name) }
}

// ---------- values ----------
/// `null` for what is empty. An error says what a person has to correct.
pub fn clean(kind: K, v: &Value) -> Out<Value> {
    if v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty()) {
        return Ok(Value::Null);
    }
    let whole = |low: i64, high: i64, bad: &str| v.as_i64().filter(|n| (low..=high).contains(n)).map(|n| json!(n)).ok_or_else(|| user(bad));
    match kind {
        Text(max) | Long(max) => {
            let s = v.as_str().ok_or_else(|| user("bad.text"))?.trim();
            let s = if matches!(kind, Text(_)) { s.split_whitespace().collect::<Vec<_>>().join(" ") } else { s.replace("\r\n", "\n") };
            if s.chars().count() > max { Err(user("bad.too_long")) } else { Ok(json!(s)) }
        }
        Money if v.as_i64().is_some_and(|n| n < 0) => Err(user("bad.negative")),
        Money => whole(0, MONEY_TOP, "bad.amount"),
        Signed => whole(-MONEY_TOP, MONEY_TOP, "bad.amount"),
        Int(low, high) => whole(low, high, "bad.number"),
        Date => v.as_str().and_then(day::parse).map(|d| json!(day::write(d))).ok_or_else(|| user("bad.date")),
        One(names) => v.as_str().filter(|s| names.contains(s)).map(|s| json!(s)).ok_or_else(|| user("bad.choice")),
        Flag => v.as_bool().map(|b| json!(b)).ok_or_else(|| user("bad.choice")),
    }
}

pub fn clean_field(key: &str, v: &Value) -> Out<Value> {
    let v = clean(field(key)?.kind, v)?;
    if key == "company.biz_no" && let Some(s) = v.as_str() {
        let digits: String = s.chars().filter(char::is_ascii_digit).collect();
        if digits.len() != 10 || s.chars().any(|c| !c.is_ascii_digit() && c != '-') {
            return Err(user("bad.biz_no"));
        }
        return Ok(json!(format!("{}-{}-{}", &digits[..3], &digits[3..5], &digits[5..])));
    }
    if key.starts_with("doc.") && MUST_DOCS.contains(&key) && v == "none" {
        return Err(user("bad.must_doc"));
    }
    Ok(v)
}
pub const MUST_DOCS: [&str; 7] = ["doc.biz_reg", "doc.statements", "doc.plan", "doc.payroll", "doc.contracts", "doc.minutes", "doc.registry"];

// ---------- lines ----------
pub const KINDS: [&str; 9] = ["owner", "article", "support", "partner", "body", "meeting", "reinvest", "service", "staff"];
pub fn section_of_line(kind: &str) -> &'static str {
    match kind {
        "support" => "support",
        "partner" => "partners",
        "body" | "meeting" => "meetings",
        "reinvest" => "reinvest",
        "service" => "services",
        "staff" => "staff",
        _ => "company",
    }
}

enum C {
    V(K),
    Code(Codes),
}
use C::*;
fn columns(kind: &str) -> &'static [(&'static str, C)] {
    match kind {
        // `share` in hundredths of a percent.
        "owner" => &[("name", V(Text(60))), ("org", V(Text(100))), ("title", V(Text(60))), ("share", V(Int(0, 10_000)))],
        "article" => &[("kind", Code(ARTICLES)), ("changed", V(Date)), ("reported", V(Flag)), ("reported_on", V(Date))],
        "support" => &[("kind", Code(SUPPORT)), ("what", V(Text(200))), ("amount", V(Money))],
        "partner" => &[
            ("kind", V(One(&["company", "gov"]))), ("name", V(Text(100))), ("finance", V(Money)), ("buying", V(Money)), ("outsourcing", V(Money)),
            ("management", V(Money)), ("other1", V(Money)), ("other1_what", V(Text(100))), ("other2", V(Money)), ("other2_what", V(Text(100))),
        ],
        "body" => &[("kind", V(One(&["board", "other"]))), ("name", V(Text(60))), ("main", V(Flag))],
        "meeting" => &[("body", V(Int(1, i64::MAX))), ("date", V(Date))],
        "reinvest" => &[("kind", Code(REINVEST)), ("what", V(Text(300))), ("people", V(Int(0, 10_000_000))), ("amount", V(Money))],
        "service" => &[
            ("name", V(Text(100))), ("from", V(Date)), ("to", V(Date)), ("by", V(One(&["times", "months", "people"]))), ("times", V(Int(1, 100_000))),
            ("value", V(Money)), ("excluded", V(One(&["care_grade", "gov_trainee", "donation"]))), ("confirmed", V(Flag)),
        ],
        // `hours` a week in tenths. `excluded`: why the person is not on the list at all.
        "staff" => &[
            ("name", V(Text(60))), ("birth", V(Date)), ("gender", Code(GENDERS)), ("group", Code(GROUPS)), ("group_since", V(Date)), ("job", Code(JOBS)),
            ("joined", V(Date)), ("left", V(Date)), ("hours", V(Int(1, 1680))), ("wage", V(Money)), ("wage_from", V(One(&["payroll", "contract"]))),
            ("form", Code(FORMS)), ("social_job", Code(SOCIAL_JOBS)), ("other_support", Code(OTHER_SUPPORT)), ("local", V(Flag)),
            ("excluded", V(One(&["rep", "parent"]))),
        ],
        _ => &[],
    }
}

/// Gives the line back as it is kept. `year` is the year the report is about, `today` the last day that can have happened.
pub fn clean_line(kind: &str, given: &Value, year: i32, today: chrono::NaiveDate) -> Out<Value> {
    if !KINDS.contains(&kind) {
        return Err(user("error.no_field"));
    }
    let mut out = Map::new();
    for (key, c) in columns(kind) {
        let v = match c {
            V(k) => clean(*k, &given[*key])?,
            Code(codes) => match &given[*key] {
                Value::Null => Value::Null,
                v if v == "" => Value::Null,
                v => v.as_str().filter(|s| known(codes, s)).map(|s| json!(s)).ok_or_else(|| user("bad.choice"))?,
            },
        };
        out.insert(key.to_string(), v);
    }
    let date = |k: &str| out[k].as_str().and_then(day::parse);
    match kind {
        "owner" | "support" | "partner" | "reinvest" if out.values().all(Value::is_null) => return Err(user("error.empty_line")),
        "article" => {
            let (changed, reported_on) = (date("changed"), date("reported_on"));
            if changed.or(reported_on).is_some_and(|d| d > today) || reported_on.is_some_and(|d| d > today) {
                return Err(user("bad.future"));
            }
            if out["reported"] != true {
                out.insert("reported_on".into(), Value::Null);
            } else if let (Some(c), Some(r)) = (changed, reported_on) && r < c {
                return Err(user("bad.reported_before"));
            }
        }
        "body" => {
            if out["kind"].is_null() {
                return Err(user("bad.choice"));
            }
            if out["kind"] == "other" && out["name"].is_null() {
                return Err(user("bad.body_name"));
            }
            out.insert("main".into(), json!(given["main"] == true));
        }
        "meeting" => {
            let d = date("date").ok_or_else(|| user("bad.date"))?;
            if !day::in_year(d, year) {
                return Err(user("bad.other_year"));
            }
            let mut people = vec![];
            for p in given["people"].as_array().into_iter().flatten() {
                let role = p["role"].as_str().filter(|r| ROLES.contains(r)).ok_or_else(|| user("bad.choice"))?;
                people.push(json!({ "name": clean(Text(60), &p["name"])?.as_str().unwrap_or_default(), "role": role }));
            }
            if people.len() > 300 {
                return Err(user("bad.too_many"));
            }
            out.insert("people".into(), json!(people));
        }
        "service" => {
            if out["name"].is_null() {
                return Err(user("bad.service_name"));
            }
            let from = date("from");
            let to = date("to").or(from);
            if let (Some(a), Some(b)) = (from, to) {
                if b < a {
                    return Err(user("bad.order"));
                }
                if day::overlap(a, b, year).is_none() {
                    return Err(user("bad.other_year"));
                }
            }
            out.insert("to".into(), json!(to.map(day::write)));
            let by = out["by"].as_str().unwrap_or("times").to_string();
            if by == "people" {
                out.insert("times".into(), json!(1));
            }
            out.insert("by".into(), json!(by));
            out.insert("confirmed".into(), json!(given["confirmed"] == true));
            let types: Vec<&str> = SERVICE_TYPES.iter().map(|c| c.0).filter(|c| given["types"].as_array().is_some_and(|a| a.iter().any(|t| t == c))).collect();
            out.insert("types".into(), json!(types));
            let mut targets = vec![];
            for t in given["targets"].as_array().into_iter().flatten().take(60) {
                let who = t["who"].as_str().filter(|w| !target_ko(w).is_empty()).ok_or_else(|| user("bad.choice"))?;
                let n = clean(Int(0, 10_000_000), &t["n"])?;
                let local = clean(Int(0, 10_000_000), &t["local"])?;
                if local.as_i64().zip(n.as_i64()).is_some_and(|(l, n)| l > n) {
                    return Err(user("bad.local_more"));
                }
                targets.push(json!({ "who": who, "text": clean(Text(60), &t["text"])?, "n": n, "local": local }));
            }
            out.insert("targets".into(), json!(targets));
        }
        "staff" => {
            if out["name"].is_null() {
                return Err(user("bad.staff_name"));
            }
            if let (Some(a), Some(b)) = (date("joined"), date("left")) && b < a {
                return Err(user("bad.left_before"));
            }
            if out["wage_from"].is_null() {
                out.insert("wage_from".into(), json!("payroll"));
            }
        }
        _ => {}
    }
    Ok(Value::Object(out))
}

// ---------- for the tools ----------
fn shape(kind: K, about: &str) -> Value {
    let (mut v, unit) = match kind {
        Text(max) | Long(max) => (json!({ "type": ["string", "null"], "maxLength": max }), ""),
        Money => (json!({ "type": ["integer", "null"], "minimum": 0 }), "Won."),
        Signed => (json!({ "type": ["integer", "null"] }), "Won, may be below 0."),
        Int(low, high) => (json!({ "type": ["integer", "null"], "minimum": low, "maximum": high }), ""),
        Date => (json!({ "type": ["string", "null"] }), "YYYY-MM-DD."),
        One(names) => (choice(names.iter().copied()), ""),
        Flag => (json!({ "type": ["boolean", "null"] }), ""),
    };
    let about = [about, unit].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
    if !about.is_empty() {
        v["description"] = json!(about);
    }
    v
}
fn choice(names: impl Iterator<Item = &'static str>) -> Value {
    json!({ "type": ["string", "null"], "enum": names.map(Value::from).chain([Value::Null]).collect::<Vec<_>>() })
}
fn about(kind: &str, key: &str) -> &'static str {
    match (kind, key) {
        ("owner", "share") => "Hundredths of a percent: 6000 is 60 %.",
        ("article", "changed") => "The day the change counts from.",
        ("article", "reported_on") => "Only with reported: true.",
        ("body", "name") => "Needed for the kind other.",
        ("body", "main") => "The report is judged by the meetings of the main body. There is one.",
        ("meeting", "body") => "Id of a body. Without it, the main one.",
        ("partner", "other1_what") => "What other1 is for.",
        ("partner", "other2_what") => "What other2 is for.",
        ("reinvest", "people") => "How many people it helped.",
        ("service", "by") => "How people are counted: times or months multiply them, people takes them as they are.",
        ("service", "times") => "How many times or months. Every target is multiplied by it.",
        ("service", "excluded") => "Why it does not count. null: it counts.",
        ("service", "confirmed") => "Whoever got the service has confirmed it on paper.",
        ("staff", "birth") => "Only when the user said it.",
        ("staff", "group") => "The vulnerable group, none for nobody of one. Only when the user said it, never a guess.",
        ("staff", "group_since") => "Only when the person came to belong to the group after being hired.",
        ("staff", "joined") => "The day the employment insurance began.",
        ("staff", "left") => "The day the insurance ended: the day after the last day of work.",
        ("staff", "hours") => "Tenths of an hour a week: 400 is 40.0 hours.",
        ("staff", "wage") => "A month.",
        ("staff", "local") => "Lives in the area. Only the certificate type local_a asks for it.",
        ("staff", "excluded") => "Why the person is not on the list: rep (represents the company) or parent (belongs to the parent corporation).",
        _ => "",
    }
}
/// The JSON Schema `properties` of a line. What is missing or null is empty.
pub fn line_schema(kind: &str) -> Value {
    let mut out: Map<String, Value> = columns(kind)
        .iter()
        .map(|(key, c)| {
            let v = match c {
                V(k) => shape(*k, about(kind, key)),
                Code(codes) => {
                    let mut v = choice(codes.iter().map(|c| c.0));
                    if !about(kind, key).is_empty() {
                        v["description"] = json!(about(kind, key));
                    }
                    v
                }
            };
            (key.to_string(), v)
        })
        .collect();
    if kind == "meeting" {
        out.insert("people".into(), json!({ "type": "array", "maxItems": 300, "description": "Everybody who attended. Roles that count: exec, worker (speaks for the workers), user (gets the services), local (of the community), other (from outside). skip: does not count, such as an auditor or a clerk. ask: not known yet.",
            "items": { "type": "object", "properties": { "name": { "type": "string" }, "role": { "type": "string", "enum": ROLES } }, "required": ["role"] } }));
    }
    if kind == "service" {
        out.insert("types".into(), json!({ "type": "array", "items": { "type": "string", "enum": SERVICE_TYPES.iter().map(|c| c.0).collect::<Vec<_>>() } }));
        let who: Vec<&str> = GROUPS.iter().chain(MORE_TARGETS).map(|c| c.0).collect();
        out.insert("targets".into(), json!({ "type": "array", "maxItems": 60, "items": { "type": "object", "required": ["who", "n"], "properties": {
            "who": { "type": "string", "enum": who, "description": "none: of no vulnerable group." }, "text": { "type": ["string", "null"], "description": "Who they are, for else." },
            "n": { "type": ["integer", "null"], "minimum": 0, "description": "People, before they are multiplied." }, "local": { "type": ["integer", "null"], "minimum": 0, "description": "How many of n live in the area. Only for the certificate type local_a." } } } }));
    }
    Value::Object(out)
}
/// The same for the fields whose keys begin with one of `groups`.
pub fn field_schema(groups: &[&str]) -> Value {
    Value::Object(FIELDS.iter().filter(|f| in_groups(f.key, groups)).map(|f| (f.key.to_string(), shape(f.kind, &format!("{}.", f.ko)))).collect())
}
pub fn in_groups(key: &str, groups: &[&str]) -> bool {
    key.split_once('.').is_some_and(|(g, _)| groups.contains(&g))
}

/// Whether two lines are about the same thing, so that one is not added twice.
pub fn same_line(kind: &str, a: &Value, b: &Value) -> bool {
    let keys: &[&str] = match kind {
        "owner" => &["name", "org"],
        "staff" => &["name", "joined"],
        "meeting" => &["body", "date"],
        "service" => &["name", "from", "to"],
        "support" => &["kind", "what", "amount"],
        "article" => &["kind", "changed"],
        "partner" => &["kind", "name"],
        "reinvest" => &["kind", "what", "amount"],
        _ => &["kind", "name"],
    };
    keys.iter().all(|k| a[*k] == b[*k])
}
