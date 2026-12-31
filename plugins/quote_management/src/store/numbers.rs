//! The numbers of documents and payments. A number that was used once is not given again, even when what had it is gone.
use super::{exists, settings::NUMBERS};
use plugin_kit::db;
use plugin_kit::rpc::{Out, user};
use plugin_kit::rusqlite::Connection;

fn counter(c: &Connection, kind: &str) -> Out<(String, i64)> {
    let kept = db::one(c, "SELECT prefix, next FROM numbers WHERE kind = ?1", [kind], |r| Ok((r.get(0)?, r.get(1)?)))?;
    kept.or_else(|| NUMBERS.iter().find(|(k, _)| *k == kind).map(|(_, prefix)| (prefix.to_string(), 1))).ok_or_else(|| user("bad.kind"))
}

fn used(c: &Connection, kind: &str, number: &str) -> Out<bool> {
    exists(c, "used_numbers WHERE kind = ?1 AND number = ?2", &[kind.to_string().into(), number.to_string().into()])
}

fn alive(c: &Connection, kind: &str, number: &str) -> Out<bool> {
    let args = [number.to_string().into(), kind.to_string().into()];
    if kind == "payment" { exists(c, "payments WHERE number = ?1 AND ?2 = 'payment'", &args) } else { exists(c, "docs WHERE number = ?1 AND kind = ?2", &args) }
}

pub fn next_number(c: &Connection, kind: &str) -> Out<String> {
    let (prefix, mut next) = counter(c, kind)?;
    loop {
        let number = format!("{prefix}{next:04}");
        if !used(c, kind, &number)? {
            return Ok(number);
        }
        next += 1;
    }
}

/// Takes `wanted` for a document or payment. `auto`: the person left the number the form showed, so another one will do.
/// `had`: the number it has now. `again`: what had the number is gone and is being saved anew.
/// Gives the number and whether it is another than the one wanted, or the key of what is wrong with it.
pub fn claim(c: &Connection, kind: &str, wanted: &str, auto: bool, had: Option<&str>, again: bool) -> Out<Result<(String, bool), &'static str>> {
    if had == Some(wanted) {
        return Ok(Ok((wanted.to_string(), false)));
    }
    if wanted.chars().count() > 40 {
        return Ok(Err("bad.long"));
    }
    if wanted.is_empty() && had.is_some() {
        return Ok(Err("bad.need"));
    }
    let taken = !wanted.is_empty() && if again { alive(c, kind, wanted)? } else { used(c, kind, wanted)? };
    if taken && !auto {
        return Ok(Err("bad.number_used"));
    }
    let number = if taken || wanted.is_empty() { next_number(c, kind)? } else { wanted.to_string() };
    if let Some(had) = had {
        c.execute("DELETE FROM used_numbers WHERE kind = ?1 AND number = ?2", (kind, had))?;
    }
    c.execute("INSERT OR IGNORE INTO used_numbers (kind, number) VALUES (?1, ?2)", (kind, &number))?;
    let (prefix, next) = counter(c, kind)?;
    let count = number.strip_prefix(&prefix).filter(|n| n.len() <= 12 && n.bytes().all(|b| b.is_ascii_digit())).and_then(|n| n.parse::<i64>().ok());
    if let Some(n) = count.filter(|n| *n >= next) {
        c.execute("UPDATE numbers SET next = ?2 WHERE kind = ?1", (kind, n + 1))?;
    }
    let renumbered = taken;
    Ok(Ok((number, renumbered)))
}
