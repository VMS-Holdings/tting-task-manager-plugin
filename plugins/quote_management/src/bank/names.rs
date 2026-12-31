//! Names as banks and people write them, brought to one form so that they can be compared.

/// Words for the kind of a company that are written without a space around them.
const JOINED: &[&str] = &[
    "주식회사", "유한책임회사", "유한회사", "합자회사", "합명회사", "재단법인", "사단법인", "농업회사법인", "株式会社", "有限会社", "合同会社", "一般社団法人", "股份有限公司",
    "有限责任公司", "有限公司", "(주)", "(유)", "(재)", "(사)", "(株)", "(有)", "(同)",
];
const SIGNS: &[(char, &str)] = &[('㈜', "(주)"), ('㈱', "(株)"), ('㈲', "(有)"), ('㈳', "(사)"), ('㈶', "(재)")];
/// The same as words of their own.
const APART: &[&str] = &[
    "inc", "incorporated", "co", "corp", "corporation", "company", "ltd", "limited", "llc", "llp", "plc", "gmbh", "ag", "sa", "sas", "sasu", "sarl", "eurl", "sl", "slu", "srl", "ltda", "eireli",
    "cia", "bv",
];

/// Full-width letters and digits as the usual ones, small, without accents.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let c = match c {
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
            '\u{3000}' | '\u{a0}' | '\u{202f}' | '\u{2009}' => ' ',
            _ => c,
        };
        for c in c.to_lowercase() {
            out.push(match c {
                'à'..='å' | 'ā' => 'a',
                'ç' => 'c',
                'è'..='ë' => 'e',
                'ì'..='ï' => 'i',
                'ñ' => 'n',
                'ò'..='ö' => 'o',
                'ù'..='ü' => 'u',
                'ý' | 'ÿ' => 'y',
                _ => c,
            });
        }
    }
    out
}

/// Only letters and digits, for finding a name in a text.
pub fn letters(text: &str) -> String {
    plain(text).chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The name of a payer or a customer without spaces, brackets and the words for the kind of company.
pub fn payer_key(name: &str) -> String {
    let mut text = plain(name);
    for (sign, word) in SIGNS {
        text = text.replace(*sign, word);
    }
    text = text.replace("( ", "(").replace(" )", ")");
    for word in JOINED {
        text = text.replace(word, " ");
    }
    // "S.A." and "S/A" are one word.
    let text: String = text.chars().filter(|c| !matches!(c, '.' | '/' | '\'' | '’')).map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    let key: String = text.split_whitespace().filter(|w| !APART.contains(w)).collect();
    if key.is_empty() { letters(name) } else { key }
}

/// Whether one name may be a shorter form of the other.
pub fn alike(a: &str, b: &str) -> bool {
    let long = |s: &str| s.chars().count() >= 2;
    long(a) && long(b) && (a.contains(b) || b.contains(a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_company_is_one_key() {
        for name in ["나래로지스", "(주)나래로지스", "㈜ 나래 로지스", "주식회사 나래로지스", "나래로지스 (주)", "（주）나래로지스", "( 주 )나래로지스"] {
            assert_eq!(payer_key(name), "나래로지스", "{name}");
        }
        for name in ["Acme Trading", "ACME TRADING CO., LTD.", "Acme Trading, Inc.", "Acme-Trading S.A."] {
            assert_eq!(payer_key(name), "acmetrading", "{name}");
        }
        assert_eq!([payer_key("株式会社山田"), payer_key("山田㈱"), payer_key("José Peña Ltda")], ["山田", "山田", "josepena"]);
        assert_eq!([payer_key("Costa"), payer_key("나래(서울)"), payer_key("Inc"), payer_key("  ")], ["costa", "나래서울", "inc", ""]);
    }

    #[test]
    fn a_part_of_a_name_is_alike() {
        assert!(alike("모아건축", "모아건축사무소") && !alike("모", "모아건축사무소") && !alike("해솔", "모아건축"));
    }
}
