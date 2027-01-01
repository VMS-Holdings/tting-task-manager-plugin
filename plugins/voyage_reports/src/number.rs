//! The form of a ship's report numbers, such as `{company}-{ship}-{YYYYMM}-{0000}`.
use crate::data::Ship;
use crate::value;
use plugin_kit::db;
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::Connection;

pub const USUAL: &str = "{company}-{ship}-{YYYYMM}-{0000}";
const LONGEST: usize = 80;

enum Part<'a> {
    Company,
    Ship,
    Date(&'a str),
    Count(usize),
    Text(&'a str),
}

/// The parts of a form, or the locale key of what is wrong with it.
fn parts(form: &str) -> Result<Vec<Part<'_>>, &'static str> {
    if form.chars().count() > LONGEST {
        return Err("bad.text");
    }
    let mut out = vec![];
    let mut rest = form;
    while !rest.is_empty() {
        let Some(inside) = rest.strip_prefix('{') else {
            let (text, after) = rest.split_at(rest.find('{').unwrap_or(rest.len()));
            if !text.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_/.".contains(&b)) {
                return Err("bad.number_text");
            }
            out.push(Part::Text(text));
            rest = after;
            continue;
        };
        let (name, after) = inside.split_once('}').ok_or("bad.number_text")?;
        out.push(match name {
            "company" => Part::Company,
            "ship" => Part::Ship,
            "YYYYMM" | "YYMM" | "YYYY" | "YYYYMMDD" => Part::Date(name),
            _ if (3..=6).contains(&name.len()) && name.bytes().all(|b| b == b'0') => Part::Count(name.len()),
            _ => return Err("bad.number_text"),
        });
        rest = after;
    }
    if out.iter().filter(|p| matches!(p, Part::Count(_))).count() != 1 {
        return Err("bad.number_count");
    }
    if out.iter().filter(|p| matches!(p, Part::Date(_))).count() > 1 {
        return Err("bad.number_date");
    }
    Ok(out)
}

pub fn wrong(form: &str) -> Option<&'static str> {
    parts(form).err()
}

fn date(form: &str, day: i64) -> String {
    let all = value::day_text(day).replace('-', "");
    match form {
        "YYYYMM" => &all[..6],
        "YYMM" => &all[2..6],
        "YYYY" => &all[..4],
        _ => &all[..],
    }
    .to_string()
}

fn text(ship: &Ship, parts: &[Part], day: i64, n: i64) -> String {
    let mut out = String::new();
    // A name that is not there takes the letter behind it along.
    let mut skip = false;
    for p in parts {
        let part = match p {
            Part::Company => ship.company.clone(),
            Part::Ship => ship.short.clone(),
            Part::Date(form) => date(form, day),
            Part::Count(wide) => format!("{n:0wide$}"),
            Part::Text(t) => t[usize::from(skip)..].to_string(),
        };
        skip = part.is_empty() && matches!(p, Part::Company | Part::Ship);
        out.push_str(&part);
    }
    out
}

/// What the next report made on `day` gets: the period it is counted in, the count, the number. Nothing is taken yet.
pub fn ahead(c: &Connection, ship: &Ship, day: i64) -> Out<(String, i64, String)> {
    let form = parts(&ship.numbering).or_else(|_| parts(USUAL)).unwrap_or_default();
    let period = form.iter().find_map(|p| if let Part::Date(f) = p { Some(date(f, day)) } else { None }).unwrap_or_default();
    let last: Option<i64> = db::one(c, "SELECT n FROM counters WHERE ship_id = ?1 AND period = ?2", (ship.id, &period), |r| r.get(0))?;
    let mut n = last.unwrap_or(0) + 1;
    loop {
        let number = text(ship, &form, day, n);
        if db::count(c, "SELECT EXISTS (SELECT 1 FROM reports WHERE ship_id = ?1 AND number = ?2)", (ship.id, &number))? == 0 {
            return Ok((period, n, number));
        }
        n += 1;
    }
}

/// Takes the next number of a ship.
pub fn next(c: &Connection, ship: &Ship, day: i64) -> Out<String> {
    let (period, n, number) = ahead(c, ship, day)?;
    c.execute("INSERT INTO counters (ship_id, period, n) VALUES (?1, ?2, ?3) ON CONFLICT (ship_id, period) DO UPDATE SET n = excluded.n", (ship.id, period, n))?;
    Ok(number)
}
