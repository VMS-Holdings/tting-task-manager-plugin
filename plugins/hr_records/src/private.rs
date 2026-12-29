//! Pay, bank accounts, home addresses and id numbers. The plugin has no place for them, so they may not come in with a sentence either.

/// Looked for anywhere: these scripts do not put spaces between all words.
const CJK: &str = "급여 연봉 월급 봉급 기본급 시급 임금 수당 성과급 상여금 계좌 통장 주소 거주지 주민등록번호 주민번호 외국인등록번호 여권번호 \
    給与 給料 年収 年俸 月給 時給 賃金 賞与 口座 住所 マイナンバー 個人番号 旅券番号 \
    工资 薪资 薪酬 薪水 年薪 月薪 时薪 奖金 账户 账号 银行卡 住址 地址 身份证 护照号";
/// Looked for as whole words.
const LATIN: &str = "salary|salaries|payroll|wage|wages|paycheck|base pay|pay raise|pay rise|compensation|bank account|account number|iban|address|social security|ssn|passport number|national id|\
    salario|salarios|sueldo|sueldos|nómina|nomina|cuenta bancaria|domicilio|seguridad social|dni|\
    salaire|salaires|rémunération|remuneration|paie|compte bancaire|adresse|sécurité sociale|\
    salário|salários|remuneração|folha de pagamento|conta bancária|conta bancaria|endereço|endereco|cpf";
/// `급여팀`, `급여 담당`, `payroll manager`: work with it, not the thing itself.
const WORK_AFTER: &str = "팀 파트 셀 그룹 본부 센터 담당 업무 관리 정산 계산 시스템 록 課 部 係 チーム 担当 計算 管理 業務 组 部门 专员 主管 经理 团队 岗 核算 \
    team manager specialist analyst lead department system admin administrator operations officer and & book";
const WORK_BEFORE: &str = "equipo departamento responsable gestor gestora especialista analista jefe jefa área gestión service équipe gestionnaire chargé chargée gestion département setor equipe gestão coordenador coordenadora";
/// Addresses that lead to no home.
const NET_BEFORE: &str = "이메일 메일 웹 ip 도메인 メール 邮件 邮箱 email e-mail mail web electrónico électronique eletrônico courriel";
/// `address` is a verb too.
const HOME_BEFORE: &str = "home new his her their postal street residential";
const HOME_AFTER: &str = "is to changed change has";
/// What may follow 주소. 주소영 is a person.
const PLACE_AFTER: [&str; 14] = ["는", "를", "가", "로", "지", "도", "와", "만", "에", "의", "변경", "이전", "등록", "록"];
const SIGNS: [&str; 8] = ["$", "€", "£", "¥", "₩", "usd", "krw", "eur"];
const COINS: [&str; 11] = ["원", "円", "元", "$", "€", "£", "¥", "₩", "usd", "krw", "eur"];
const EVERY: [&str; 23] = [
    "매월", "매달", "매년", "한 달", "월에", "月額", "年額", "月に", "每月", "每年", "一个月", "per month", "a month", "monthly", "per year", "a year", "annual", "al mes", "al año", "par mois",
    "par an", "por mês", "por ano",
];

/// An amount of money.
fn money(s: &str) -> bool {
    let digits = |c: char| c.is_ascii_digit();
    let plain = |c: char| digits(c) || matches!(c, ',' | '.' | ' ' | '만' | '천' | '백' | '억' | '万');
    s.match_indices(digits).any(|(at, _)| {
        let after = s[at..].trim_start_matches(plain);
        let before = s[..at].trim_end();
        SIGNS.iter().any(|c| before.ends_with(c)) || COINS.iter().any(|c| after.starts_with(c) && !after.starts_with("원칙"))
    })
}

/// `월 500만`, `연 6천`. Not `1월 4일`.
fn every_month(s: &str) -> bool {
    ["월", "연"].iter().flat_map(|w| s.match_indices(w)).any(|(at, w)| {
        let after = s[at + w.len()..].trim_start();
        let n = after.trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, ',' | '.' | ' '));
        !s[..at].ends_with(char::is_alphanumeric) && n.len() < after.len() && n.starts_with(['만', '천', '백', '억', '원'])
    })
}

/// `900101-1234567`
fn id_number(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    c.windows(14).enumerate().any(|(at, w)| {
        w[6] == '-' && w.iter().enumerate().all(|(n, c)| n == 6 || c.is_ascii_digit())
            && !(at > 0 && c[at - 1].is_ascii_digit()) && !c.get(at + 14).is_some_and(char::is_ascii_digit)
    })
}

/// An id number or an amount of money: 급여 alone may be the name of a job.
pub fn figure(text: &str) -> bool {
    let s = text.to_lowercase();
    id_number(&s) || every_month(&s) || money(&s)
}

/// Does it tell somebody's pay, account, home address or id number? `text` is one part of a sentence.
pub fn told(text: &str) -> bool {
    let s = text.to_lowercase();
    if id_number(&s) || every_month(&s) || (money(&s) && EVERY.iter().any(|w| s.contains(w))) {
        return true;
    }
    let paid = money(&s);
    let hit = |at: usize, word: &str| {
        let (before, tail) = (s[..at].trim_end(), &s[at + word.len()..]);
        let after = tail.trim_start();
        // 지급 여부, 시급한 일, 주소영 님
        let other = match word {
            "급여" => tail.starts_with('부') && !tail.starts_with("부터"),
            "시급" => tail.starts_with(['한', '히', '하', '함']),
            "주소" => tail.starts_with(char::is_alphabetic) && !PLACE_AFTER.iter().any(|w| tail.starts_with(w)),
            _ => false,
        };
        let cjk = |list: &str, f: &dyn Fn(&str) -> bool| list.split_whitespace().filter(|w| !w.is_ascii()).any(f);
        let next = after.split(|c: char| !(c.is_alphanumeric() || c == '&')).next().unwrap_or_default();
        let last: Vec<&str> = before.split_whitespace().rev().take(3).collect();
        let of = |list: &str, w: &str| list.split_whitespace().any(|x| x == w);
        let work = cjk(WORK_AFTER, &|w| after.starts_with(w)) || of(WORK_AFTER, next) || last.iter().any(|w| of(WORK_BEFORE, w));
        let place = matches!(word, "주소" | "住所" | "地址" | "address" | "adresse" | "endereço" | "endereco");
        let net = place && (cjk(NET_BEFORE, &|w| before.ends_with(w)) || last.first().is_some_and(|w| of(NET_BEFORE, w)) || cjk(NET_BEFORE, &|w| after.starts_with(w)) || of(NET_BEFORE, next));
        let verb = match word {
            "address" => !(of(HOME_AFTER, next) || last.first().is_some_and(|w| of(HOME_BEFORE, w)) || tail.starts_with(':')),
            "adresse" => before.ends_with(['\'', '’']) && !before.ends_with("l'") && !before.ends_with("l’"),
            _ => false,
        };
        !(other || net || verb || (work && !paid))
    };
    CJK.split_whitespace().any(|w| s.match_indices(w).any(|(at, _)| hit(at, w)))
        || LATIN.split('|').any(|w| {
            let edge = |c: Option<char>| !c.is_some_and(char::is_alphanumeric);
            s.match_indices(w).any(|(at, _)| edge(s[..at].chars().next_back()) && edge(s[at + w.len()..].chars().next()) && hit(at, w))
        })
}

/// Where a part of a sentence ends, and where a sentence does. Not inside `6,000` or `1.5`.
fn parts(text: &str) -> Vec<(&str, bool)> {
    const AFTER: [&str; 6] = ["하고 ", "되고 ", "이고 ", "으며 ", "하며 ", "되며 "];
    const BEFORE: [&str; 3] = [" and ", " et ", " with "];
    let mut out = vec![];
    let (mut from, mut at) = (0, 0);
    while let Some(c) = text[at..].chars().next() {
        let next = at + c.len_utf8();
        let number = text[..at].ends_with(|c: char| c.is_ascii_digit()) && text[next..].starts_with(|c: char| c.is_ascii_digit());
        // Not in `2027. 1. 4.`
        let day = text[..at].ends_with(|c: char| c.is_ascii_digit()) && text[next..].trim_start().starts_with(|c: char| c.is_ascii_digit());
        let whole = matches!(c, '\n' | '。' | '!' | '?' | ';' | '！' | '？' | '；') || (c == '.' && !day && text[next..].starts_with(char::is_whitespace));
        let join = AFTER.iter().find(|j| text[at..].starts_with(**j)).map(|j| at + j.len()).or_else(|| (at > from && BEFORE.iter().any(|j| text[at..].starts_with(j))).then_some(at));
        match join {
            Some(end) => {
                out.push((&text[from..end], false));
                (from, at) = (end, end);
                continue;
            }
            None if whole || (matches!(c, ',' | '、' | '，' | '/' | '(' | '（') && !number) => {
                out.push((&text[from..next], whole));
                from = next;
            }
            None => {}
        }
        at = next;
    }
    out.push((&text[from..], true));
    out
}

/// The text without what is private, and `None` when all of it was untouched. What follows in the same sentence goes too:
/// it is most often the amount or the rest of an address.
pub fn without(text: &str) -> Option<String> {
    let parts = parts(text);
    let mut out = String::new();
    let (mut skip, mut cut) = (false, false);
    let hot = parts.iter().any(|(p, _)| told(p)) || told(text);
    for (part, ends) in parts {
        skip |= hot && (told(part) || money(&part.to_lowercase()));
        cut |= skip;
        if !skip {
            out.push_str(if out.is_empty() || out.ends_with('\n') { part.trim_start() } else { part });
        } else if ends && !out.is_empty() && !out.ends_with('\n') {
            out = out.trim_end_matches([' ', ',', '、', '，', '/', '(', '（']).to_string() + "\n";
        }
        skip &= !ends;
    }
    let left = out.trim_matches(|c: char| c.is_whitespace() || ",、，/(（".contains(c)).to_string();
    // It is private only when read as a whole.
    if hot && !cut { Some(String::new()) } else { cut.then_some(left) }
}

#[cfg(test)]
mod tests {
    use super::{figure, told, without};

    #[test]
    fn private_things_are_known_in_every_language() {
        for s in [
            "강도현 급여는 다음 달부터 인상", "연봉 6천", "다음 달부터 월 500만원", "월급날 변경", "새 주소: 서울", "주소지 이전", "국민은행 계좌 변경", "900101-1234567", "급여부터 올림", "급여 정산 200만원",
            "Her salary goes up", "raise to $5,000 per month", "new address is 1 Main St", "Bank account changed", "SSN 000", "給与を上げる", "住所変更", "月額30万円", "月薪上调", "家庭地址变更",
            "sube su salario", "nueva cuenta bancaria", "son salaire augmente", "Nouvelle adresse : Lyon", "aumento de salário", "novo endereço",
        ] {
            assert!(told(s), "{s}");
        }
    }

    #[test]
    fn work_with_pay_and_other_words_stay() {
        for s in [
            "급여팀으로 이동", "급여 담당", "직무는 급여 관리로 변경", "승급여부 확인", "시급한 인사", "주소영 님 입사", "이메일 주소 변경", "주소록 관리", "1월 4일 입사", "정원 5명", "우수상, 상금 100만원", "3만 명 돌파",
            "payroll manager", "moves to the Compensation & Benefits team", "will address customer issues", "email address changed", "給与課へ異動", "メールアドレス", "薪酬专员", "邮箱地址变更",
            "gestora de nómina", "gestionnaire de paie", "il s'adresse à", "analista de folha de pagamento",
        ] {
            assert!(!told(s), "{s}");
        }
    }

    #[test]
    fn only_the_private_part_of_a_sentence_goes() {
        let left = |s: &str| without(s);
        assert_eq!(left("1월 4일 선임 승진, 연봉 6,000만원, 매년 인상"), Some("1월 4일 선임 승진".into()));
        assert_eq!(left("팀장으로 승진하고 급여는 월 500만원"), Some("팀장으로 승진하고".into()));
        assert_eq!(left("주소는 서울시 강남구, 1번지 2\n1월 4일 입사"), Some("1월 4일 입사".into()));
        assert_eq!(left("Promoted to Senior with a salary of $5,000. Starts Jan 4"), Some("Promoted to Senior\nStarts Jan 4".into()));
        assert_eq!(left("급여 월 500만원"), Some(String::new()));
        assert_eq!(["급여", "급여 관리", "연 6천만", "900101-1234567"].map(figure), [false, false, true, true]);
        assert_eq!(left("1월 4일, 선임 승진"), None);
    }
}
