//! Amounts: whole numbers in the smallest unit of their currency.
pub const MOST: i64 = 1_000_000_000_000;

/// Places after the point. `None` when it is no currency code.
pub fn digits(currency: &str) -> Option<u32> {
    if currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    Some(match currency {
        "KRW" | "JPY" | "VND" | "CLP" | "PYG" | "ISK" | "UGX" | "XAF" | "XOF" | "XPF" | "RWF"
        | "KMF" | "GNF" | "DJF" | "BIF" | "VUV" => 0,
        "BHD" | "KWD" | "OMR" | "JOD" | "TND" | "IQD" | "LYD" => 3,
        _ => 2,
    })
}

const CODES: &str = "AED AFN ALL AMD ANG AOA ARS AUD AWG AZN BAM BBD BDT BGN BHD BIF BMD BND BOB BRL BSD \
    BTN BWP BYN BZD CAD CDF CHF CLP CNY COP CRC CUP CVE CZK DJF DKK DOP DZD EGP ERN ETB \
    EUR FJD FKP GBP GEL GHS GIP GMD GNF GTQ GYD HKD HNL HTG HUF IDR ILS INR IQD IRR ISK \
    JMD JOD JPY KES KGS KHR KMF KPW KRW KWD KYD KZT LAK LBP LKR LRD LSL LYD MAD MDL MGA \
    MKD MMK MNT MOP MRU MUR MVR MWK MXN MYR MZN NAD NGN NIO NOK NPR NZD OMR PAB PEN PGK \
    PHP PKR PLN PYG QAR RON RSD RUB RWF SAR SBD SCR SDG SEK SGD SHP SLE SOS SRD SSP STN \
    SVC SYP SZL THB TJS TMT TND TOP TRY TTD TWD TZS UAH UGX USD UYU UZS VES VND VUV WST \
    XAF XCD XOF XPF YER ZAR ZMW ZWG";

/// What a cell of a table says about its currency.
#[derive(Debug, PartialEq)]
pub enum Named {
    Nothing,
    Known(String),
    /// It names one, and nobody knows which.
    Unknown,
}

/// Strict, unlike `currency_in`: in `홍콩 달러` the dollar is not the American one.
pub fn named(cell: &str, lang: &str) -> Named {
    let up = cell.to_uppercase();
    let code = up
        .split(|c: char| !c.is_ascii_alphabetic())
        .find(|w| w.len() == 3 && CODES.split(' ').any(|c| c == *w));
    if let Some(code) = code {
        return Named::Known(code.into());
    }
    let name: String = up
        .chars()
        .filter(|c| !c.is_ascii_digit() && !c.is_whitespace() && !",.'’-−–—△▲+()".contains(*c))
        .collect();
    let code = match name.as_str() {
        "" => return Named::Nothing,
        "₩" | "￦" | "원" | "원화" | "WON" => "KRW",
        "$" | "US$" | "달러" | "미국달러" | "ドル" | "米ドル" | "美元" => "USD",
        "€" | "유로" | "ユーロ" | "欧元" | "EURO" | "EUROS" => "EUR",
        "£" | "파운드" => "GBP",
        "円" | "엔" | "엔화" | "日元" => "JPY",
        "元" | "위안" | "위안화" | "人民币" | "RMB" => "CNY",
        "¥" | "￥" if lang == "zh-Hans" => "CNY",
        "¥" | "￥" => "JPY",
        "R$" => "BRL",
        "HK$" => "HKD",
        "NT$" => "TWD",
        "S$" => "SGD",
        "A$" | "AU$" => "AUD",
        "C$" | "CA$" => "CAD",
        "MX$" => "MXN",
        _ => return Named::Unknown,
    };
    Named::Known(code.into())
}

/// The currency the name of a file tells, by code or sign.
pub fn currency_in(text: &str, lang: &str) -> Option<String> {
    let codes = [
        "KRW", "USD", "EUR", "JPY", "CNY", "GBP", "BRL", "HKD", "TWD", "SGD", "AUD", "CAD", "CHF",
        "THB", "VND", "MXN",
    ];
    let up = text.to_uppercase();
    let signs = [
        ("R$", "BRL"),
        ("₩", "KRW"),
        ("원", "KRW"),
        ("€", "EUR"),
        ("£", "GBP"),
        ("円", "JPY"),
        ("元", "CNY"),
        ("$", "USD"),
    ];
    let yen = || {
        (text.contains('¥') || text.contains('￥'))
            .then(|| if lang == "zh-Hans" { "CNY" } else { "JPY" })
    };
    codes
        .into_iter()
        .find(|c| up.contains(c))
        .or_else(|| signs.iter().find(|(s, _)| up.contains(s)).map(|(_, c)| *c))
        .or_else(yen)
        .map(String::from)
}

/// `1,234`, `1.234,56`, `(1,234)`, `−20,000원`. `None` when it is no amount of that currency.
pub fn parse(text: &str, digits: u32) -> Option<i64> {
    let text = text.trim();
    let minus = text.starts_with('(') && text.ends_with(')')
        || text
            .chars()
            .any(|c| matches!(c, '-' | '−' | '–' | '△' | '▲'));
    let mut clean = String::new();
    for c in text.chars() {
        match c {
            '0'..='9' | '.' | ',' => clean.push(c),
            '\'' | '’' | '-' | '−' | '–' | '△' | '▲' | '+' | '(' | ')' => {}
            c if c.is_whitespace() || c.is_alphabetic() || "₩￦$€£¥￥원円元".contains(c) =>
                {}
            _ => return None,
        }
    }
    let clean = clean.trim_matches([',', '.']);
    if clean.is_empty() {
        return None;
    }
    let last = clean.rfind([',', '.']);
    let (whole, part) = match last {
        Some(at) => {
            let (sign, after) = (clean.as_bytes()[at] as char, clean.len() - at - 1);
            // Three digits after the only kind of sign there is are a group of thousands.
            let both = clean.contains(',') && clean.contains('.');
            let again = clean.matches(sign).count() > 1;
            if again || (after == 3 && !both && digits != 3) {
                (clean, "")
            } else {
                (&clean[..at], &clean[at + 1..])
            }
        }
        None => (clean, ""),
    };
    let whole: String = whole.chars().filter(char::is_ascii_digit).collect();
    let part = part.trim_end_matches('0');
    if part.len() > digits as usize || whole.len() > 13 {
        return None;
    }
    let n = format!("{whole}{part:0<width$}", width = digits as usize)
        .parse::<i64>()
        .ok()?;
    (n < MOST).then_some(if minus { -n } else { n })
}

fn number(n: i64, currency: &str, lang: &str) -> String {
    let places = digits(currency).unwrap_or(2) as usize;
    let (between, point) = match lang {
        "es" | "pt-BR" => ('.', ','),
        "fr" => ('\u{202f}', ','),
        _ => (',', '.'),
    };
    let all = format!("{:0>width$}", n.unsigned_abs(), width = places + 1);
    let (whole, part) = all.split_at(all.len() - places);
    let mut out = String::new();
    for (at, c) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at).is_multiple_of(3) {
            out.push(between);
        }
        out.push(c);
    }
    if places > 0 {
        out.push(point);
        out.push_str(part);
    }
    out
}

/// As a person of that language reads it, with a real minus sign.
pub fn show(n: i64, currency: &str, lang: &str) -> String {
    let text = number(n, currency, lang);
    let minus = if n < 0 { "−" } else { "" };
    let sign = match currency {
        "KRW" => "₩",
        "USD" => "$",
        "EUR" => "€",
        "JPY" | "CNY" => "¥",
        "GBP" => "£",
        "BRL" => "R$",
        code => return format!("{minus}{text} {code}"),
    };
    match (currency, lang) {
        ("KRW", "ko") => format!("{minus}{text}원"),
        (_, "es" | "fr") => format!("{minus}{text} {sign}"),
        ("BRL", _) | (_, "pt-BR") => format!("{minus}{sign} {text}"),
        _ => format!("{minus}{sign}{text}"),
    }
}

/// For a sheet, which keeps numbers and not texts.
pub fn plain(n: i64, currency: &str) -> f64 {
    n as f64 / 10f64.powi(digits(currency).unwrap_or(2) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_amounts() {
        for (text, places, want) in [
            ("1,234", 0, 1234),
            ("₩45,000", 0, 45_000),
            ("−20,000원", 0, -20_000),
            ("(1,500)", 0, -1500),
            ("△300", 0, -300),
            ("45000.0", 0, 45_000),
            ("12.50", 2, 1250),
            ("1.234,56", 2, 123_456),
            ("1,234.5", 2, 123_450),
            ("1.234", 2, 123_400),
            ("R$ 7,5", 2, 750),
            ("1.234.567", 0, 1_234_567),
            ("1 234,50 €", 2, 123_450),
            ("0", 0, 0),
        ] {
            assert_eq!(parse(text, places), Some(want), "{text}");
        }
        for (text, places) in [
            ("", 0),
            ("없음", 0),
            ("12.5", 0),
            ("1.2555", 2),
            ("9999999999999", 0),
            ("12:30", 0),
        ] {
            assert_eq!(parse(text, places), None, "{text}");
        }
    }

    #[test]
    fn writes_amounts() {
        assert_eq!(show(-20_000, "KRW", "ko"), "−20,000원");
        assert_eq!(show(123_456, "USD", "en"), "$1,234.56");
        assert_eq!(show(5, "EUR", "fr"), "0,05 €");
        assert_eq!(show(1250, "BRL", "pt-BR"), "R$ 12,50");
        assert_eq!(digits("krw"), None);
    }
}
