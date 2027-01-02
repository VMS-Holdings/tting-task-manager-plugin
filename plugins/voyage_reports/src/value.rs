//! Between the text of a field, as the screen, the tools and the files write it, and what is stored (see `model`).
use crate::model::Type;
use plugin_kit::serde_json::{Value, json};

pub const DAY: i64 = 1440;

/// What reading a text needs to know. Times are minutes: `utc = local - offset`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Ctx {
    pub offset: i64,
    /// Local time just before this one in its group: a time without a date is the first one after it.
    pub after: Option<i64>,
    /// Local day (days since 1970) of a time without a date when nothing came before it.
    pub day: i64,
    /// The hemisphere of a position without a letter.
    pub south: bool,
    pub west: bool,
}

/// Days since 1970 to year, month, day, and back.
pub fn civil(day: i64) -> (i64, i64, i64) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}

pub fn days(y: i64, m: i64, d: i64) -> Option<i64> {
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || !(1900..=2200).contains(&y) {
        return None;
    }
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let day = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    (civil(day) == (y, m, d)).then_some(day)
}

pub fn day_text(day: i64) -> String {
    let (y, m, d) = civil(day);
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn day_of(text: &str) -> Option<i64> {
    let mut p = text.trim().splitn(3, '-').map(|x| x.parse::<i64>().ok());
    days(p.next()??, p.next()??, p.next()??)
}

/// `2026-12-31 12:00` of a UTC time where the clock is `offset` ahead.
pub fn time_text(utc: i64, offset: i64) -> String {
    let local = utc + offset;
    let m = local.rem_euclid(DAY);
    format!("{} {:02}:{:02}", day_text(local.div_euclid(DAY)), m / 60, m % 60)
}

/// `{ local, offset, day }` of the contract.
pub fn when(utc: i64, offset: i64) -> Value {
    let t = time_text(utc, offset);
    json!({ "local": t.replace(' ', "T"), "offset": offset, "day": &t[..10] })
}

/// `12:00`, `1200`, `930`, `2400` (the end of the day).
pub fn clock(text: &str) -> Option<i64> {
    let t = text.trim();
    let (h, m) = match t.split_once(':') {
        Some((h, m)) if m.len() == 2 && (1..=2).contains(&h.len()) => (h, m),
        None if t.is_ascii() && (3..=4).contains(&t.len()) => t.split_at(t.len() - 2),
        _ => return None,
    };
    if ![h, m].iter().all(|x| x.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let (h, m) = (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?);
    (m < 60 && (h < 24 || (h == 24 && m == 0))).then_some(h * 60 + m)
}

pub fn offset_text(m: i64) -> String {
    let (sign, a) = (if m < 0 { '-' } else { '+' }, m.abs());
    if a % 60 == 0 { format!("UTC{sign}{}", a / 60) } else { format!("UTC{sign}{}:{:02}", a / 60, a % 60) }
}

pub fn offset_of(text: &str) -> Option<i64> {
    let t = text.trim().to_uppercase().replace('−', "-");
    let t = t.strip_prefix("UTC").or_else(|| t.strip_prefix("GMT")).unwrap_or(&t).trim();
    if t.is_empty() || t == "Z" {
        return Some(0);
    }
    let (sign, rest) = match t.as_bytes()[0] {
        b'+' => (1, &t[1..]),
        b'-' => (-1, &t[1..]),
        _ => (1, t),
    };
    let (h, m) = match rest.split_once(':') {
        Some((h, m)) => (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?),
        None if rest.len() == 4 => (rest.get(..2)?.parse().ok()?, rest.get(2..)?.parse().ok()?),
        None => (rest.parse().ok()?, 0),
    };
    let v = sign * (h * 60 + m);
    (h >= 0 && (0..60).contains(&m) && v % 15 == 0 && (-720..=840).contains(&v)).then_some(v)
}

/// A number written with a point as its value times 10^`dec`. A comma only counts between thousands: `26,4` is not 264.
pub fn number(text: &str, dec: u32) -> Result<i64, &'static str> {
    let t: String = text.trim().replace('−', "-").chars().filter(|c| !matches!(c, ' ' | '\u{a0}' | '\u{202f}')).collect();
    let (neg, t) = t.strip_prefix('-').map_or((false, t.as_str()), |r| (true, r));
    let (whole, part) = t.split_once('.').unwrap_or((t, ""));
    if let Some((first, rest)) = whole.split_once(',')
        && (!(1..=3).contains(&first.len()) || rest.split(',').any(|g| g.len() != 3))
    {
        return Err("bad.number");
    }
    let whole = &whole.replace(',', "");
    if (whole.is_empty() && part.is_empty()) || !whole.bytes().chain(part.bytes()).all(|b| b.is_ascii_digit()) {
        return Err("bad.number");
    }
    let part = part.trim_end_matches('0');
    if part.len() > dec as usize {
        return Err("bad.decimals");
    }
    if whole.len() > 12 {
        return Err("bad.range");
    }
    let v = format!("{whole}{part:0<width$}", width = dec as usize).parse::<i64>().unwrap_or(0);
    Ok(if neg { -v } else { v })
}

/// The text of a number. Two decimals stay, others lose the zeros at the end.
pub fn number_text(v: i64, dec: u32) -> String {
    let p = 10_i64.pow(dec);
    let sign = if v < 0 { "-" } else { "" };
    let (a, b) = (v.abs() / p, v.abs() % p);
    if dec == 0 {
        return format!("{sign}{a}");
    }
    let part = format!("{b:0width$}", width = dec as usize);
    let part = if dec == 2 { part.as_str() } else { part.trim_end_matches('0') };
    if part.is_empty() { format!("{sign}{a}") } else { format!("{sign}{a}.{part}") }
}

/// Tenths of a minute of arc, with a point or a comma. `34-12.5N`, `34 12.5 N`, `34°12.5'N`, `34°12'30"N`, `34.208`, `-34.2`.
pub fn position(text: &str, lat: bool, below: bool) -> Option<i64> {
    let up = text.trim().to_uppercase().replace('−', "-").replace(',', ".");
    let (neg, body) = up.strip_prefix('-').map_or((false, up.as_str()), |r| (true, r));
    let letters: Vec<char> = body.chars().filter(|c| c.is_alphabetic()).collect();
    let side = match (letters.as_slice(), lat) {
        ([], _) if neg => true,
        ([], _) => below,
        (['N'], true) | (['E'], false) if !neg => false,
        (['S'], true) | (['W'], false) if !neg => true,
        _ => return None,
    };
    let parts: Vec<&str> = body.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter(|p| !p.is_empty()).collect();
    let n: Vec<f64> = parts.iter().map(|p| p.parse::<f64>().ok()).collect::<Option<_>>()?;
    let minutes = match n.as_slice() {
        [d] => d * 60.0,
        [d, m] if d.fract() == 0.0 && *m < 60.0 => d * 60.0 + m,
        [d, m, s] if d.fract() == 0.0 && m.fract() == 0.0 && *m < 60.0 && *s < 60.0 => d * 60.0 + m + s / 60.0,
        _ => return None,
    };
    let v = (minutes * 10.0).round() as i64;
    (v <= if lat { 54_000 } else { 108_000 }).then_some(if side { -v } else { v })
}

pub fn position_text(v: i64, lat: bool) -> String {
    let a = v.abs();
    let side = match (lat, v < 0) {
        (true, false) => 'N',
        (true, true) => 'S',
        (false, false) => 'E',
        (false, true) => 'W',
    };
    if lat { format!("{:02}-{:02}.{}{side}", a / 600, a / 10 % 60, a % 10) } else { format!("{:03}-{:02}.{}{side}", a / 600, a / 10 % 60, a % 10) }
}

/// A time as text to UTC minutes. A time alone gets its date from `ctx`.
pub fn time(text: &str, ctx: &Ctx) -> Option<i64> {
    let t = text.trim().replace('T', " ");
    let local = match t.split_once(' ') {
        Some((d, c)) => day_of(d)? * DAY + clock(c)?,
        None => {
            let c = clock(&t)?;
            match ctx.after {
                Some(a) => {
                    let same = a.div_euclid(DAY) * DAY + c;
                    if same < a { same + DAY } else { same }
                }
                None => ctx.day * DAY + c,
            }
        }
    };
    Some(local - ctx.offset)
}

/// What to store for `v`, which the screen or a tool sent. Ok(None): the field is empty now.
pub fn parse(kind: Type, v: &Value, ctx: &Ctx) -> Result<Option<Value>, &'static str> {
    let text = match v {
        Value::Null => String::new(),
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => if *b { "yes".into() } else { String::new() },
        _ => String::new(),
    };
    match kind {
        Type::Port => {
            let name: String = if v.is_object() { v["name"].as_str().unwrap_or_default().trim().to_string() } else { text };
            if name.is_empty() {
                return Ok(None);
            }
            if name.chars().count() > 60 {
                return Err("bad.text");
            }
            let code = v["code"].as_str().filter(|c| c.len() == 5 && c.bytes().all(|b| b.is_ascii_alphanumeric()));
            return Ok(Some(json!({ "code": code, "name": name })));
        }
        Type::Anchorages => {
            let rows = v.as_array().map(Vec::as_slice).unwrap_or_default();
            if rows.len() > 20 {
                return Err("bad.range");
            }
            let mut after = ctx.after;
            let mut out = vec![];
            for r in rows {
                let place = r["place"].as_str().unwrap_or_default().trim();
                if place.chars().count() > 60 {
                    return Err("bad.text");
                }
                let mut one = |k: &str| -> Result<Option<i64>, &'static str> {
                    match r[k].as_str().unwrap_or_default().trim() {
                        "" => Ok(None),
                        t => {
                            let at = time(t, &Ctx { after, ..*ctx }).ok_or("bad.time")?;
                            after = Some(at + ctx.offset);
                            Ok(Some(at))
                        }
                    }
                };
                out.push(json!({ "place": place, "down": one("down")?, "up": one("up")? }));
            }
            return Ok((!out.is_empty()).then_some(Value::Array(out)));
        }
        _ => {}
    }
    if text.is_empty() {
        return Ok(None);
    }
    Ok(Some(match kind {
        Type::Text(max) | Type::Long(max) => {
            if text.chars().count() > max {
                return Err("bad.text");
            }
            json!(text)
        }
        Type::Num(dec, min, max) => {
            let n = number(&text, dec)?;
            if !(min..=max).contains(&n) {
                return Err("bad.range");
            }
            json!(n)
        }
        Type::Span => {
            let (h, m) = text.split_once(':').ok_or("bad.span").or_else(|e| text.bytes().all(|b| b.is_ascii_digit()).then_some((text.as_str(), "0")).ok_or(e))?;
            let (h, m) = (h.parse::<i64>().map_err(|_| "bad.span")?, m.parse::<i64>().map_err(|_| "bad.span")?);
            if !(0..60).contains(&m) || !(0..=999).contains(&h) {
                return Err("bad.span");
            }
            json!(h * 60 + m)
        }
        Type::Time => json!(time(&text, ctx).ok_or("bad.time")?),
        Type::Lat => json!(position(&text, true, ctx.south).ok_or("bad.lat")?),
        Type::Lon => json!(position(&text, false, ctx.west).ok_or("bad.lon")?),
        Type::Offset => json!(offset_of(&text).ok_or("bad.offset")?),
        Type::Pick(all) => json!(all.iter().find(|o| o.eq_ignore_ascii_case(&text)).ok_or("bad.choice")?),
        Type::Yes => match text.to_lowercase().as_str() {
            "yes" | "true" | "1" => json!(true),
            "no" | "false" | "0" => return Ok(None),
            _ => return Err("bad.choice"),
        },
        Type::Port | Type::Anchorages => unreachable!(),
    }))
}

/// What is stored, as the contract sends it. `offset` is the one of the report, or of the ETA for the ETA.
pub fn text(kind: Type, v: &Value, offset: i64) -> Value {
    let n = v.as_i64();
    match kind {
        Type::Num(dec, ..) => n.map_or(json!(""), |n| json!(number_text(n, dec))),
        Type::Span => n.map_or(json!(""), |n| json!(format!("{}:{:02}", n / 60, n % 60))),
        Type::Time => n.map_or(json!(""), |n| json!(time_text(n, offset))),
        Type::Lat => n.map_or(json!(""), |n| json!(position_text(n, true))),
        Type::Lon => n.map_or(json!(""), |n| json!(position_text(n, false))),
        Type::Offset => n.map_or(json!(""), |n| json!(offset_text(n))),
        Type::Yes => json!(if v.as_bool() == Some(true) { "yes" } else { "" }),
        Type::Anchorages => {
            let at = |t: &Value| t.as_i64().map_or(String::new(), |t| time_text(t, offset));
            v.as_array().into_iter().flatten().map(|r| json!({ "place": r["place"], "down": at(&r["down"]), "up": at(&r["up"]) })).collect()
        }
        Type::Text(_) | Type::Long(_) | Type::Pick(_) | Type::Port => v.clone(),
    }
}
