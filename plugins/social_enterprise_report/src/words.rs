//! What Korean words of minutes, statements and staff lists mean, and the dates and numbers in a text.
//! The rules read with these when there is no model, and what a model says is checked with them.
use crate::catalog::{Codes, FORMS, GENDERS, GROUPS, JOBS, OTHER_SUPPORT, SOCIAL_JOBS};
use crate::{day, mask};
use chrono::NaiveDate;

/// Without space and marks, in small letters: how two words are compared.
pub fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}
pub fn hangul(c: char) -> bool {
    ('가'..='힣').contains(&c)
}

// ---------- numbers ----------
/// A number in a text, with the unit that follows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Num {
    /// Places in the text, in letters.
    pub at: usize,
    pub end: usize,
    /// Tenths, so that 53.8 can be told from 53. Finer places are cut off.
    pub tenths: i64,
    /// Decimal places as written.
    pub places: usize,
    /// It was written with 만, 억 or 원, so it needs no unit of the table.
    pub own_unit: bool,
    /// Commas, or four digits and more: it can stand for an amount without a unit.
    pub long: bool,
}
impl Num {
    pub fn whole(&self) -> i64 {
        self.tenths / 10
    }
}

fn units(c: char) -> Option<i64> {
    match c { '천' => Some(1_000), '백' => Some(100), '만' => Some(10_000), '억' => Some(100_000_000), '조' => Some(1_000_000_000_000), _ => None }
}

/// Every number of the text: 1,234,567 · △500 · (500) · 3.5 · 3백만 · 1억 2천만.
pub fn numbers(text: &[char]) -> Vec<Num> {
    let mut out = vec![];
    let mut i = 0;
    while i < text.len() {
        if !text[i].is_ascii_digit() { i += 1; continue }
        let at = i;
        let (mut sum, mut own) = (0_i64, false);
        let (mut frac, mut places, mut commas) = (0_i64, 0, false);
        let mut len;
        // One round for each part, as in 1억 2천만.
        let mut end;
        let mut small = 0_i64;
        loop {
            let mut n = 0_i64;
            len = 0;
            while let Some(c) = text.get(i) {
                if let Some(d) = c.to_digit(10) {
                    n = n.saturating_mul(10).saturating_add(i64::from(d));
                    len += 1;
                    i += 1;
                } else if *c == ',' && text.get(i + 1..i + 4).is_some_and(|t| t.iter().all(char::is_ascii_digit)) && !text.get(i + 4).is_some_and(char::is_ascii_digit) {
                    commas = true;
                    i += 1;
                } else { break }
            }
            if text.get(i) == Some(&'.') && text.get(i + 1).is_some_and(char::is_ascii_digit) {
                i += 1;
                while let Some(d) = text.get(i).and_then(|c| c.to_digit(10)) {
                    if places == 0 { frac = i64::from(d) }
                    places += 1;
                    i += 1;
                }
            }
            end = i;
            // 천 and 백 come before 만: 3천만 is 3 × 1000 × 10000.
            let mut value = n.saturating_mul(10).saturating_add(if places > 0 { frac } else { 0 });
            let mut any = false;
            // 제3조 is an article and no amount.
            let unit = |i: usize| text.get(i).copied().and_then(units).filter(|u| *u < 1_000_000_000_000 || (at == 0 || text[at - 1] != '제') && !text.get(i + 1).is_some_and(|c| hangul(*c) && *c != '원'));
            while let Some(u) = unit(i) {
                value = value.saturating_mul(u);
                any = true;
                i += 1;
                if u >= 10_000 { break }
            }
            own |= any;
            if any {
                end = i;
                frac = 0;
                places = 0;
            }
            // 2천 3백만: the parts below 만 belong together.
            let big = any && matches!(text[i - 1], '만' | '억' | '조');
            if big {
                let last = units(text[i - 1]).unwrap_or(1);
                sum = sum.saturating_add(small.saturating_mul(last)).saturating_add(value);
                small = 0;
            } else {
                small = small.saturating_add(value);
            }
            let mut next = i;
            while text.get(next) == Some(&' ') && next < i + 1 { next += 1 }
            if any && text.get(next).is_some_and(char::is_ascii_digit) { i = next } else { break }
        }
        sum = sum.saturating_add(small);
        let follows = |from: usize| text[from..].iter().find(|c| **c != ' ').copied();
        let won = follows(end) == Some('원');
        let before = |n: usize| at.checked_sub(n).map(|b| text[b]);
        let minus = match before(1) {
            Some('△' | '▲' | '−' | '▵') => true,
            // A dash between two numbers is no sign.
            Some('-') => !before(2).is_some_and(|c| c.is_alphanumeric()),
            Some('(') => (commas || len >= 4) && follows(end) == Some(')'),
            _ => false,
        };
        out.push(Num { at, end, tenths: if minus { -sum } else { sum }, places, own_unit: own || won, long: commas || len >= 4 });
        i = i.max(end);
    }
    out
}
pub fn numbers_of(text: &str) -> Vec<Num> {
    numbers(&text.chars().collect::<Vec<_>>())
}

/// What one number of a table counts: 1,000 under 「단위: 천원」.
pub fn table_unit(text: &str) -> i64 {
    let t: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let after = t.split("단위").nth(1).map(|s| s.chars().take(6).collect::<String>()).unwrap_or_default();
    if after.contains("백만원") { 1_000_000 } else if after.contains("천원") { 1_000 } else { 1 }
}

// ---------- dates ----------
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub at: usize,
    pub end: usize,
    pub date: NaiveDate,
    /// The text says no year, so it is the year of the report.
    pub no_year: bool,
}

/// 2026년 10월 14일 · 2026. 10. 14. · 2026-10-14 · 25.4.10. · 10월 14일
pub fn dates(text: &[char], year: i32) -> Vec<Day> {
    let digits = |mut i: usize, most: usize| -> Option<(i32, usize, usize)> {
        let (from, mut n) = (i, 0);
        while let Some(d) = text.get(i).and_then(|c| c.to_digit(10)) {
            if i - from >= most { return None }
            n = n * 10 + d as i32;
            i += 1;
        }
        (i > from).then_some((n, i, i - from))
    };
    let skip = |mut i: usize| { while text.get(i) == Some(&' ') { i += 1 } i };
    // The number and the mark after it.
    let part = |i: usize, most: usize, marks: &[char]| -> Option<(i32, usize, usize, char)> {
        let (n, end, len) = digits(skip(i), most)?;
        let at = skip(end);
        let mark = text.get(at).copied().filter(|c| marks.contains(c))?;
        Some((n, at + 1, len, mark))
    };
    let mut out: Vec<Day> = vec![];
    let mut i = 0;
    while i < text.len() {
        let inside = i.checked_sub(1).is_some_and(|b| text[b].is_ascii_digit() || (matches!(text[b], '.' | ',') && b > 0 && text[b - 1].is_ascii_digit()));
        if !text[i].is_ascii_digit() || inside { i += 1; continue }
        let full = part(i, 4, &['년', '.', '-', '/']).filter(|p| p.2 == 4 || (p.2 == 2 && p.3 != '-' && p.3 != '/')).and_then(|(y, at, len, mark)| {
            let y = if len == 2 { 2000 + y } else { y };
            let (m, at, _, _) = part(at, 2, &[if mark == '년' { '월' } else { mark }])?;
            let (d, mut end, _) = digits(skip(at), 2)?;
            if mark == '년' {
                end = skip(end);
                if text.get(end) != Some(&'일') { return None }
                end += 1;
            }
            Some((NaiveDate::from_ymd_opt(y, m as u32, d as u32)?, end, false))
        });
        let short = || {
            let (m, at, _, _) = part(i, 2, &['월'])?;
            let (d, end, _) = digits(skip(at), 2)?;
            let end = skip(end);
            (text.get(end) == Some(&'일')).then_some(())?;
            Some((NaiveDate::from_ymd_opt(year, m as u32, d as u32)?, end + 1, true))
        };
        match full.or_else(short) {
            Some((date, end, no_year)) if (1900..=2200).contains(&chrono::Datelike::year(&date)) => {
                out.push(Day { at: i, end, date, no_year });
                i = end;
            }
            _ => i += 1,
        }
    }
    out
}

/// One date in a cell: also 20250401 and the day number a workbook keeps.
pub fn cell_date(s: &str) -> Option<NaiveDate> {
    let s = s.trim();
    if let Some(d) = day::parse(s) {
        return Some(d);
    }
    if s.chars().all(|c| c.is_ascii_digit()) {
        let n: i64 = s.parse().ok()?;
        return match s.len() {
            8 => NaiveDate::parse_from_str(s, "%Y%m%d").ok().filter(|d| (1900..=2200).contains(&chrono::Datelike::year(d))),
            5 => NaiveDate::from_ymd_opt(1899, 12, 30)?.checked_add_days(chrono::Days::new(n as u64)),
            _ => None,
        };
    }
    let t: Vec<char> = s.chars().collect();
    dates(&t, 0).into_iter().find(|d| d.at == 0 && !d.no_year).map(|d| d.date)
}

// ---------- minutes ----------
/// Words that say who somebody is, the stronger first: 근로자대표 is no 대표. `(word, role, why)`.
const TITLES: &[(&str, &str, &str)] = &[
    ("감사", "skip", "auditor"), ("간사", "skip", "clerk"), ("서기", "skip", "clerk"), ("기록자", "skip", "clerk"), ("배석자", "skip", "observer"), ("배석", "skip", "observer"),
    ("참관인", "skip", "observer"), ("참관", "skip", "observer"),
    ("근로자대표", "worker", ""), ("노동자대표", "worker", ""), ("직원대표", "worker", ""), ("종사자대표", "worker", ""), ("근로자위원", "worker", ""), ("근로자이사", "worker", ""),
    ("수혜자대표", "user", ""), ("이용자대표", "user", ""), ("수혜자", "user", ""), ("이용자", "user", ""), ("학부모", "user", ""), ("보호자", "user", ""),
    ("지역주민대표", "local", ""), ("지역사회대표", "local", ""), ("지역대표", "local", ""), ("주민대표", "local", ""), ("지역주민", "local", ""), ("지역사회", "local", ""), ("주민", "local", ""), ("통장", "local", ""), ("이장", "local", ""),
    ("사외이사", "other", ""), ("외부이사", "other", ""), ("외부위원", "other", ""), ("외부전문가", "other", ""), ("비상무이사", "other", ""), ("비상임이사", "other", ""), ("자문위원", "other", ""), ("사외", "other", ""), ("외부", "other", ""),
    ("대표이사", "exec", ""), ("사내이사", "exec", ""), ("상임이사", "exec", ""), ("전무이사", "exec", ""), ("상무이사", "exec", ""), ("등기이사", "exec", ""), ("부이사장", "exec", ""), ("이사장", "exec", ""),
    ("공동대표", "exec", ""), ("대표자", "exec", ""), ("대표", "exec", ""), ("이사", "exec", ""), ("임원", "exec", ""),
    // These say nothing about the role, only that the word is no name.
    ("위원장", "ask", ""), ("운영위원", "ask", ""), ("위원", "ask", ""), ("의장", "ask", ""), ("조합원", "ask", ""), ("센터장", "ask", ""), ("관장", "ask", ""), ("원장", "ask", ""), ("팀장", "ask", ""),
    ("과장", "ask", ""), ("부장", "ask", ""), ("실장", "ask", ""), ("대리", "ask", ""), ("주임", "ask", ""), ("사원", "ask", ""), ("직원", "ask", ""), ("교수", "ask", ""), ("회원", "ask", ""), ("담당자", "ask", ""),
];

/// `(role, why)` of a title. `None`: no word of it is known.
pub fn role_of(title: &str) -> Option<(&'static str, &'static str)> {
    let t = plain(&mask::unmarked(title));
    TITLES.iter().find(|(w, _, _)| t.contains(w)).map(|(_, role, why)| (*role, *why))
}
fn name_like(s: &str) -> bool {
    (2..=5).contains(&s.chars().count()) && s.chars().all(|c| hangul(c) || c.is_ascii_alphabetic())
}
/// Splits 「대표이사 가온」, 「가온 이사」 or 「사외이사다솜」 into a name and a title. The name is empty when only the title is there.
pub fn person(piece: &str) -> Option<(String, String)> {
    let (mut name, mut title, mut mixed) = (String::new(), vec![], None);
    for word in mask::unmarked(piece).split_whitespace() {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric());
        let short = word.trim_end_matches("님").trim_end_matches('씨');
        if word.is_empty() || matches!(word, "외" | "및" | "등" | "총" | "인" | "명") || word.chars().any(|c| c.is_ascii_digit()) { continue }
        if TITLES.iter().any(|t| t.0 == word) {
            title.push(word.to_string());
        } else if let Some((t, rest)) = TITLES.iter().find_map(|t| short.strip_prefix(t.0).or_else(|| short.strip_suffix(t.0)).filter(|r| name_like(r)).map(|r| (t.0, r))).filter(|(t, _)| t.chars().count() >= 3) {
            title.push(t.to_string());
            if name.is_empty() { name = rest.to_string() } else { title.push(rest.to_string()) }
        } else if role_of(word).is_some() {
            // 「김이사」 is all there is of a name, unless one follows.
            mixed.get_or_insert_with(|| word.to_string());
            title.push(word.to_string());
        } else if name.is_empty() && name_like(short) {
            name = short.to_string();
        } else {
            title.push(word.to_string());
        }
    }
    if name.is_empty() {
        name = mixed.filter(|m| name_like(m)).unwrap_or_default();
    }
    (!name.is_empty() || !title.is_empty()).then(|| (name, title.join(" ")))
}

// ---------- statements ----------
/// An account of an income statement or a cost statement.
pub struct Account {
    /// A field of the report. `None`: known, and nothing the report asks for.
    pub field: Option<&'static str>,
    /// The total of its field, so that the accounts under it are not added once more.
    pub total: bool,
    /// Why it is left out.
    pub why: &'static str,
}
const fn total(field: &'static str) -> Account {
    Account { field: Some(field), total: true, why: "" }
}
const fn part(field: &'static str) -> Account {
    Account { field: Some(field), total: false, why: "" }
}
const NOTHING: Account = Account { field: None, total: true, why: "" };

/// Pay and what is near it. In a cost statement the same accounts belong to `finance.labor`.
const PAY: &[&str] = &["임원급여", "직원급여", "임직원급여", "급여", "급료", "임금", "직원임금", "상여", "상여금", "제수당", "수당", "잡급", "일용임금", "일용급여", "퇴직급여", "퇴직금", "퇴직연금"];
const NOT_PAY: &[(&str, &str)] = &[
    ("복리후생", "welfare"), ("퇴직급여충당", "retire"), ("퇴직충당", "retire"), ("지급수수료", "fee"), ("외주", "outsourced"), ("용역비", "outsourced"),
    ("사회보험료", "insurance"), ("4대보험", "insurance"), ("사대보험", "insurance"), ("국민연금", "insurance"), ("건강보험료", "insurance"), ("고용보험료", "insurance"), ("산재보험료", "insurance"),
];

/// `cost`: the line stands in a cost statement.
pub fn account(name: &str, cost: bool) -> Option<Account> {
    let n = plain(name);
    // 계 stands behind a name for its sum: 노무비계.
    let n = n.strip_suffix("합계").or_else(|| n.strip_suffix("소계")).filter(|s| !s.is_empty()).unwrap_or(&n);
    let pay = if cost { "finance.labor" } else { "finance.staff_cost" };
    if PAY.contains(&n) {
        return Some(part(pay));
    }
    if let Some((_, why)) = NOT_PAY.iter().find(|(w, _)| n.contains(w)) {
        return Some(Account { field: Some(pay), total: false, why });
    }
    Some(match n {
        "매출액" | "매출" | "총매출액" | "영업수익" => total("finance.sales"),
        "제품매출" | "상품매출" | "용역매출" | "서비스매출" | "공사수입금" | "임대료수입" | "제품매출액" | "상품매출액" | "용역매출액" | "교육매출" | "기타매출" => part("finance.sales"),
        "공공시장매출액" | "공공시장" | "공공매출" | "공공시장매출" | "공공기관매출" | "공공기관매출액" => total("finance.public_sales"),
        "매출원가" => total("finance.cogs"),
        "상품매출원가" => total("finance.goods_cogs"),
        "제품매출원가" | "용역매출원가" | "공사매출원가" | "공사원가" => part("finance.cogs"),
        "판매비와관리비" | "판매비및관리비" | "판매관리비" | "판관비" | "일반관리비" => total("finance.sga"),
        "인건비" if !cost => total("finance.staff_cost"),
        "영업외수익" => total("finance.other_income"),
        "이자수익" | "잡이익" | "배당금수익" | "국고보조금" | "정부보조금" | "기부금수익" | "후원금수익" | "유형자산처분이익" | "보조금수익" => part("finance.other_income"),
        "영업외비용" => total("finance.other_cost"),
        "이자비용" | "잡손실" | "기부금" | "유형자산처분손실" => part("finance.other_cost"),
        "법인세등" | "법인세비용" | "법인세" | "소득세등" => total("finance.tax"),
        "원재료비" | "재료비" => total("finance.materials"),
        "노무비" => total("finance.labor"),
        "경비" | "제조경비" => total("finance.expenses"),
        "법정적립금" | "이익준비금" => total("profit.reserve"),
        "미처분이익잉여금" => total("profit.undistributed"),
        "배당금" | "배당액" | "현금배당" => total("profit.dividend"),
        "매출총이익" | "매출총손실" | "영업이익" | "영업손실" | "법인세차감전이익" | "법인세차감전순이익" | "법인세비용차감전순이익" | "당기순이익" | "당기순손실" | "당기순이익손실" | "당기총제조비용"
        | "당기제품제조원가" | "기초제품재고액" | "기말제품재고액" | "기초상품재고액" | "기말상품재고액" | "당기상품매입액" | "기초원재료재고액" | "기말원재료재고액" | "당기원재료매입액" | "합계" | "계" => NOTHING,
        _ => return None,
    })
}

// ---------- staff lists ----------
/// `rrn` is no column of ours: the birthday and the gender are taken from it.
const COLUMNS: &[(&str, &[&str])] = &[
    ("rrn", &["주민등록번호", "주민번호", "주민등록번호외국인등록번호"]),
    ("name", &["성명", "이름", "근로자명", "직원명", "사원명", "근로자성명", "근로자이름", "name"]),
    ("birth", &["생년월일", "생일", "출생일", "birthday"]),
    ("gender", &["성별", "gender"]),
    ("group", &["취약계층유형", "취약계층", "취약계층구분", "취약유형", "취약계층여부"]),
    ("group_since", &["취약계층이된날", "취약계층해당일", "취약계층인정일"]),
    ("job", &["직종", "직무", "직무명", "담당업무", "업무", "직종명", "하는일", "직종코드", "job"]),
    ("joined", &["입사일", "입사일자", "취득일", "고용보험취득일", "고용보험가입일", "채용일", "입사년월일", "자격취득일"]),
    ("left", &["상실일", "고용보험상실일", "자격상실일", "퇴사일", "퇴사일자", "퇴직일", "퇴직일자", "마지막근무일", "퇴사년월일"]),
    ("hours", &["주근로시간", "근로시간", "주근무시간", "근무시간", "주당근로시간", "주소정근로시간", "소정근로시간", "근로시간주단위", "평균주근로시간"]),
    ("wage", &["월입금액", "월임금", "임금", "월급여", "급여", "월급", "월평균임금", "입금액", "지급총액", "세전급여", "임금천원"]),
    ("form", &["고용형태", "근로형태", "계약형태", "고용구분", "고용형태정규직비정규직"]),
    ("social_job", &["사회적일자리", "사회적일자리사업참여여부", "사회적일자리참여", "사회적일자리사업", "인건비지원", "인건비지원사업"]),
    ("other_support", &["기타정부지원", "기타정부지원여부", "정부지원", "기타지원"]),
    ("local", &["지역거주", "지역거주여부", "거주여부", "지역주민여부", "지역에사는사람"]),
];
pub fn column(head: &str) -> Option<&'static str> {
    let h = plain(head);
    COLUMNS.iter().find(|(_, names)| names.contains(&h.as_str())).map(|(k, _)| *k)
        // 「월임금(원)」, 「입사일(고용보험)」: what is in brackets explains the name.
        .or_else(|| { let short = plain(head.split(['(', '（', '\n']).next().unwrap_or_default()); (short != h && !short.is_empty()).then(|| COLUMNS.iter().find(|(_, n)| n.contains(&short.as_str()))).flatten().map(|(k, _)| *k) })
}
/// The last day of work is written there, and the insurance ends the day after it.
pub fn is_last_day(head: &str) -> bool {
    let h = plain(head);
    ["퇴사", "퇴직", "마지막"].iter().any(|w| h.contains(w))
}

const JOB_WORDS: &[(&str, &[&str])] = &[
    ("manager", &["대표", "임원", "이사", "본부장", "관리자", "센터장", "원장", "공장장", "지점장"]),
    ("expert", &["전문가", "강사", "교사", "연구", "개발자", "디자이너", "간호사", "사회복지사", "상담사", "엔지니어", "설계", "회계사", "치료사", "번역"]),
    ("office", &["사무", "경리", "총무", "회계", "인사", "행정", "기획", "비서", "마케팅", "홍보"]),
    ("sales", &["판매", "영업", "매장", "계산원", "캐셔", "텔레마케"]),
    ("simple", &["단순노무", "단순", "청소", "미화", "경비", "포장", "배달", "택배", "세척", "주방보조", "가사도우미", "환경미화", "분류"]),
    ("farm", &["농림", "농업", "임업", "어업", "축산", "재배", "조경", "산림", "영농"]),
    ("machine", &["장치", "기계조작", "운전", "조립", "기사", "생산직", "기계", "지게차"]),
    ("craft", &["기능원", "기능직", "목수", "목공", "용접", "재단", "봉제", "제빵", "제과", "도장", "수리", "정비", "인테리어", "집수리", "공예", "도배"]),
    ("service", &["서비스", "요양보호사", "간병", "돌봄", "조리", "요리", "바리스타", "미용", "안내", "상담원", "보육", "활동지원", "경호"]),
];
pub fn job(text: &str) -> Option<&'static str> {
    code(JOBS, text).or_else(|| {
        let t = plain(text);
        JOB_WORDS.iter().find(|(_, words)| words.iter().any(|w| t.contains(w))).map(|(k, _)| *k)
    })
}

/// A code of the official workbook, its Korean name, or both, such as 「1002 고령자」.
pub fn code(codes: Codes, text: &str) -> Option<&'static str> {
    let t = plain(text);
    let bare = t.trim_start_matches(|c: char| c.is_ascii_digit());
    codes.iter().find(|(_, c, ko)| !t.is_empty() && (t == c.to_lowercase() || t == plain(ko) || (!bare.is_empty() && t.starts_with(c) && !c.is_empty() && bare == plain(ko)))).map(|c| c.0)
}
fn any(t: &str, words: &[&str]) -> bool {
    words.contains(&t)
}
const YES: &[&str] = &["예", "y", "yes", "o", "해당", "여", "있음", "참여", "지원", "true", "1"];
const NO: &[&str] = &["아니오", "아니요", "n", "no", "x", "해당없음", "비해당", "부", "없음", "미참여", "미해당", "false", "0", "무"];
pub fn yes_no(text: &str) -> Option<bool> {
    let t = plain(text);
    if any(&t, YES) { Some(true) } else if any(&t, NO) { Some(false) } else { None }
}

/// Words people write besides the names of the form.
const GROUP_WORDS: &[(&str, &[&str])] = &[
    ("none", &["비취약", "비취약계층", "해당없음", "일반", "비해당", "없음", "취약계층아님"]), ("low_income", &["저소득", "저소득층", "기초생활수급자", "차상위", "차상위계층"]), ("elder", &["고령", "노인", "고령층"]),
    ("disabled", &["장애", "장애인근로자"]), ("youth_women", &["경력단절여성", "청년", "경력단절", "경단녀", "청년경력단절여성"]), ("north_korean", &["탈북민", "새터민", "탈북자"]), ("home_violence", &["가정폭력"]),
    ("single_parent", &["한부모", "한부모가정"]), ("marriage_migrant", &["결혼이주여성", "결혼이주민", "결혼이민여성", "다문화"]), ("long_unemployed", &["장기실직자", "장기실업"]), ("homeless", &["노숙인"]),
    ("released", &["출소자", "수형자"]), ("juvenile", &["소년원생"]), ("rare_disease", &["희귀난치병", "희귀난치병치료자"]), ("care_leaver", &["자립준비청년", "보호종료"]), ("addiction", &["중독자"]), ("shelter_youth", &["청소년쉼터"]),
];
pub fn group(text: &str) -> Option<&'static str> {
    let t = plain(text);
    code(GROUPS, text).or_else(|| GROUP_WORDS.iter().find(|(_, w)| any(&t, w)).map(|(k, _)| *k))
}
pub fn gender(text: &str) -> Option<&'static str> {
    let t = plain(text);
    code(GENDERS, text).or(match t.as_str() { "남자" | "남성" | "male" => Some("m"), "여자" | "여성" | "female" => Some("f"), _ => None })
}
pub fn form(text: &str) -> Option<&'static str> {
    let t = plain(text);
    code(FORMS, text).or_else(|| {
        if ["비정규", "계약", "기간제", "단시간", "시간제", "일용", "파트", "비전형", "임시"].iter().any(|w| t.contains(w)) && !t.contains("무기계약") { Some("irregular") }
        else if ["정규", "무기계약", "상용"].iter().any(|w| t.contains(w)) { Some("regular") }
        else { None }
    })
}
/// 「해당」 alone does not say which of the two it is, so it is not read.
pub fn social_job(text: &str) -> Option<&'static str> {
    let t = plain(text);
    code(SOCIAL_JOBS, text).or_else(|| if t.contains("일자리창출") { Some("jobs") } else if t.contains("전문인력") { Some("experts") } else if yes_no(text) == Some(false) { Some("none") } else { None })
}
pub fn other_support(text: &str) -> Option<&'static str> {
    code(OTHER_SUPPORT, text).or_else(|| yes_no(text).map(|y| if y { "yes" } else { "no" }))
}
