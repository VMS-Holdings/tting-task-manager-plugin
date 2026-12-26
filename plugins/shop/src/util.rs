use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, SecondsFormat, TimeZone, Utc};

pub fn new_id() -> String {
    uuid::Uuid::now_v7().simple().to_string()
}

/// Stored times are UTC in this one form, so they sort as text.
pub fn stamp(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub fn now() -> String {
    stamp(Utc::now())
}

pub fn ago(d: Duration) -> String {
    stamp(Utc::now() - d)
}

pub fn read_time(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s.trim())
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

/// A stored time as this computer's clock shows it: `2026-12-26 10:41`.
pub fn local(s: &str) -> String {
    read_time(s)
        .map(|t| {
            t.with_timezone(&Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| s.to_string())
}

pub fn today() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

/// The first moment of a local day, stored form.
pub fn day_start(day: &str) -> Option<String> {
    let d = NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
    Local
        .from_local_datetime(&d.and_hms_opt(0, 0, 0)?)
        .earliest()
        .map(|t| stamp(t.with_timezone(&Utc)))
}

/// Times in files have no zone: they are this computer's.
pub fn from_local(t: NaiveDateTime) -> Option<String> {
    if !(2000..2100).contains(&t.year()) {
        return None;
    }
    Local
        .from_local_datetime(&t)
        .earliest()
        .map(|t| stamp(t.with_timezone(&Utc)))
}

/// The number in `14,200원`, `US $9.80`, `1.234,56` or `1.299.000`. No digits: `None`. `parse` of the screen reads the same way.
pub fn number(s: &str) -> Option<f64> {
    let kept: String = s
        .chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-'))
        .collect();
    let kept = kept.trim_end_matches(['.', ',', '-']);
    let decimal_comma = kept
        .rsplit_once(',')
        .is_some_and(|(head, tail)| !tail.contains('.') && (head.contains('.') || (tail.len() != 3 && !head.contains(','))));
    let dots = !kept.contains(',') && kept.matches('.').count() > 1;
    let plain = if decimal_comma {
        kept.replace('.', "").replace(',', ".")
    } else if dots {
        kept.replace('.', "")
    } else {
        kept.replace(',', "")
    };
    plain
        .parse::<f64>()
        .ok()
        .filter(|_| s.chars().any(|c| c.is_ascii_digit()))
}

pub fn clip(s: &str, max: usize) -> String {
    let t = s.trim();
    if t.chars().count() <= max {
        t.to_string()
    } else {
        t.chars().take(max).collect()
    }
}

pub fn digits(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

/// Whether two phone numbers are one: `+82 10-1234-5678` is `010-1234-5678` at home.
pub fn same_tel(a: &str, b: &str) -> bool {
    let bare = |s: &str| digits(s).trim_start_matches('0').to_string();
    let (a, b) = (bare(a), bare(b));
    let (long, short) = if a.len() >= b.len() { (a, b) } else { (b, a) };
    short.len() >= 8 && long.len() - short.len() <= 3 && long.ends_with(&short)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_phone_number_from_abroad() {
        for (a, b, same) in [
            ("+82 10-0000-1204", "010-0000-1204", true),
            ("0082 2 0000 1204", "02-0000-1204", true),
            ("+81 90 0000 1204", "090-0000-1204", true),
            ("010-0000-1204", "01000001204", true),
            ("010-0000-1204", "010-0000-1205", false),
            ("010-0000-1204", "0000-1204", false),
            ("", "", false),
            ("1204", "1204", false),
        ] {
            assert_eq!(same_tel(a, b), same, "{a} {b}");
        }
    }

    #[test]
    fn reads_numbers_people_write() {
        for (s, v) in [
            ("14,200원", 14200.0),
            ("US $9.80", 9.8),
            ("¥ 28.50", 28.5),
            ("1.234,56 €", 1234.56),
            ("12,5", 12.5),
            ("1,299.50", 1299.5),
            ("1,234,567.8", 1234567.8),
            ("-3,000", -3000.0),
            ("1.299.000", 1299000.0),
            ("R$ 1.299,00", 1299.0),
            ("9,80", 9.8),
        ] {
            assert_eq!(number(s), Some(v), "{s}");
        }
        assert_eq!(number("원"), None);
    }
}
