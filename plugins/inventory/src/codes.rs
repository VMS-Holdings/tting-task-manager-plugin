//! New SKUs and barcodes that nothing uses yet.
use crate::app::Cx;
use crate::db;
use crate::rpc::{Out, Rpc, s};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::hash::{BuildHasher, Hasher, RandomState};

const LETTERS: &[u8; 36] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

fn random() -> u64 {
    RandomState::new().build_hasher().finish()
}

/// The last digit of an EAN-13 for its first 12.
pub fn check_digit(first: &str) -> u32 {
    let sum: u32 = first.bytes().enumerate().map(|(n, b)| u32::from(b - b'0') * if n % 2 == 0 { 1 } else { 3 }).sum();
    (10 - sum % 10) % 10
}

/// `20`, ten digits and the check digit: the numbers a shop may give out itself.
pub fn barcode(ten: u64) -> String {
    let first = format!("20{:010}", ten % 10_000_000_000);
    let last = check_digit(&first);
    format!("{first}{last}")
}

fn sku() -> String {
    let mut n = random();
    let mut out = String::from("SKU-");
    for _ in 0..8 {
        out.push(LETTERS[(n % 36) as usize] as char);
        n /= 36;
    }
    out
}

/// `n` codes, none used by an item, deleted or not, and none twice.
pub fn fresh(cx: &Cx, kind: &str, n: usize) -> Out<Vec<String>> {
    let sql = if kind == "sku" { "SELECT COUNT(*) FROM items WHERE lower(sku) = lower(?1)" } else { "SELECT COUNT(*) FROM items WHERE barcode = ?1" };
    let (mut out, mut seen) = (vec![], HashSet::new());
    while out.len() < n {
        let code = if kind == "sku" { sku() } else { barcode(random()) };
        if seen.insert(code.clone()) && db::count(cx.c, sql, [&code])? == 0 {
            out.push(code);
        }
    }
    Ok(out)
}

pub fn give(cx: &Cx, args: &Value) -> Rpc {
    let n = args["n"].as_u64().unwrap_or(1).clamp(1, 500) as usize;
    Ok(json!({ "codes": fresh(cx, &s(args, "kind"), n)? }))
}
