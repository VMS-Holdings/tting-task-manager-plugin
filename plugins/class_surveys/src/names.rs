//! How certificates and items are called, in any of the seven languages.
use crate::text::Texts;

pub fn cert(texts: &Texts, lang: &str, kind: &str, custom: Option<&str>) -> String {
    match custom.filter(|c| kind == "other" && !c.is_empty()) {
        Some(c) => c.to_string(),
        None => texts.t(lang, &format!("cert.{kind}"), &[]),
    }
}

/// `name` is only used by items the person wrote.
pub fn item(texts: &Texts, lang: &str, kind: &str, nth: Option<i64>, name: Option<&str>) -> String {
    let key = match (kind, nth) {
        ("other", _) => return name.unwrap_or_default().to_string(),
        ("periodical", None) => "periodical_mid",
        (k, _) => k,
    };
    texts.t(
        lang,
        &format!("item.{key}"),
        &[("n", nth.unwrap_or(1).to_string())],
    )
}

/// `Load line, annual survey 3`: the certificate's name before the item's.
pub fn full(texts: &Texts, lang: &str, cert: Option<&str>, item: &str) -> String {
    match cert {
        Some(cert) => texts.t(
            lang,
            "item.full",
            &[("cert", cert.to_string()), ("item", item.to_string())],
        ),
        None => item.to_string(),
    }
}
