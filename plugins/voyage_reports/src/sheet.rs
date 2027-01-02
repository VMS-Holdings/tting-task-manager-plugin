//! Reports as rows: every field for a spreadsheet, and the file the emission plugin takes in.
use crate::bundle::stuck;
use crate::calc;
use crate::data::{self, REPORT, Report, Ship};
use crate::mail;
use crate::model::{self, Kind, Type};
use crate::say::{self, Say};
use crate::value;
use plugin_kit::db;
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::Connection;
use rust_xlsxwriter::{Format, FormatAlign, Workbook};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Empty,
    Text(String),
    /// A stored number and its decimals.
    Num(i64, u32),
}

impl Cell {
    pub fn text(t: impl Into<String>) -> Cell {
        let t = t.into();
        if t.is_empty() {
            Cell::Empty
        } else {
            Cell::Text(t)
        }
    }

    fn num(v: Option<i64>, dec: u32) -> Cell {
        v.map_or(Cell::Empty, |v| Cell::Num(v, dec))
    }
}

/// The first row holds the names.
pub type Rows = Vec<Vec<Cell>>;

pub fn csv(rows: &Rows) -> String {
    let mut out = String::from("\u{feff}");
    for row in rows {
        let line: Vec<String> = row
            .iter()
            .map(|c| match c {
                Cell::Empty => String::new(),
                Cell::Num(v, dec) => value::number_text(*v, *dec),
                Cell::Text(t) => {
                    // A spreadsheet would run such a text as a formula.
                    let safe = if t.starts_with(['=', '+', '-', '@', '\t', '\r']) {
                        format!("'{t}")
                    } else {
                        t.clone()
                    };
                    if safe.contains([',', '"', '\n', '\r']) {
                        format!("\"{}\"", safe.replace('"', "\"\""))
                    } else {
                        safe
                    }
                }
            })
            .collect();
        out.push_str(&line.join(","));
        out.push_str("\r\n");
    }
    out
}

/// `scope`: a line above the heads, saying what was picked.
pub fn xlsx(sheets: &[(String, Rows)], scope: Option<&str>) -> Out<Vec<u8>> {
    let top = u32::from(scope.is_some());
    let mut book = Workbook::new();
    let head = Format::new()
        .set_bold()
        .set_background_color(0xE6EFF0)
        .set_text_wrap()
        .set_align(FormatAlign::Top);
    let mut names = HashSet::new();
    for (name, rows) in sheets {
        let sheet = book.add_worksheet();
        let short: String = name
            .chars()
            .filter(|c| !"[]:*?/\\'".contains(*c))
            .take(28)
            .collect();
        let mut n = 1;
        let mut unique = short.clone();
        while unique.is_empty() || !names.insert(unique.to_lowercase()) {
            n += 1;
            unique = format!("{short} {n}");
        }
        sheet.set_name(&unique).map_err(stuck)?;
        if let Some(scope) = scope {
            sheet.write_string(0, 0, scope).map_err(stuck)?;
        }
        let mut wide: HashMap<u16, usize> = HashMap::new();
        for (y, row) in rows.iter().enumerate() {
            for (x, cell) in row.iter().enumerate() {
                let (y, x) = (y as u32 + top, x as u16);
                let size = match cell {
                    Cell::Empty => 0,
                    Cell::Text(t) => {
                        let letters = t
                            .lines()
                            .map(|l| {
                                l.chars()
                                    .map(|c| if c.is_ascii() { 1 } else { 2 })
                                    .sum::<usize>()
                            })
                            .max()
                            .unwrap_or(0);
                        if y == top {
                            sheet.write_string_with_format(y, x, t, &head)
                        } else {
                            sheet.write_string(y, x, t)
                        }
                        .map_err(stuck)?;
                        letters
                    }
                    Cell::Num(v, dec) => {
                        sheet
                            .write_number(y, x, *v as f64 / 10_f64.powi(*dec as i32))
                            .map_err(stuck)?;
                        10
                    }
                };
                let w = wide.entry(x).or_default();
                *w = (*w).max(size);
            }
        }
        for (x, w) in wide {
            sheet
                .set_column_width(x, w.clamp(6, 40) as f64 + 2.0)
                .map_err(stuck)?;
        }
        sheet.set_freeze_panes(top + 1, 0).map_err(stuck)?;
    }
    book.save_to_buffer().map_err(stuck)
}

/// Fuels of these reports, those of their ships first.
fn fuels(ships: &HashMap<i64, Ship>, reports: &[Report]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for r in reports {
        out.extend(
            say::fuels(&ships[&r.ship_id], r)
                .into_iter()
                .filter(|f| !out.contains(f))
                .collect::<Vec<_>>(),
        );
    }
    out
}

fn ships(c: &Connection, reports: &[Report]) -> Out<HashMap<i64, Ship>> {
    let mut out = HashMap::new();
    for r in reports {
        if let std::collections::hash_map::Entry::Vacant(e) = out.entry(r.ship_id) {
            e.insert(data::ship(c, r.ship_id)?);
        }
    }
    Ok(out)
}

fn cell(say: &Say, r: &Report, key: &str) -> Cell {
    let (Some(kind), Some(v)) = (say::kind_of(r.kind, key), r.fields.get(key)) else {
        return Cell::Empty;
    };
    match kind {
        Type::Num(dec, ..) => Cell::num(v.as_i64(), dec),
        // Hours as a number can be added up.
        Type::Span => Cell::num(v.as_i64().map(|m| (m * 100 + 30).div_euclid(60)), 2),
        Type::Time => Cell::text(
            v.as_i64()
                .map(|t| value::time_text(t, say::offset_for(r, key)))
                .unwrap_or_default(),
        ),
        _ => Cell::text(say.value(r, key, v)),
    }
}

/// Every field of the screen, a report a row.
pub fn all(say: &Say, c: &Connection, reports: &[Report]) -> Out<Rows> {
    let ships = ships(c, reports)?;
    let kinds: Vec<Kind> = model::KINDS
        .into_iter()
        .filter(|k| reports.iter().any(|r| r.kind == *k))
        .collect();
    let fuels = fuels(&ships, reports);
    let mut keys: Vec<String> = vec![];
    let mut fueled = false;
    for f in model::FIELDS
        .iter()
        .filter(|f| kinds.iter().any(|k| f.is_on(*k)))
    {
        if !fueled
            && model::GROUPS.iter().position(|g| *g == f.group)
                > model::GROUPS.iter().position(|g| *g == "fuel")
        {
            fueled = true;
            for fuel in &fuels {
                for part in [
                    "in", "port_ge", "port_bl", "sea_me", "sea_ge", "sea_bl", "sb_me", "sb_ge",
                    "sb_bl", "rob",
                ] {
                    if kinds.iter().any(|k| model::fuel_parts(*k).contains(&part)) {
                        keys.push(model::fuel_key(fuel, part));
                    }
                }
            }
        }
        if !keys.iter().any(|k| k == f.key) {
            keys.push(f.key.into());
        }
    }
    let name = |key: &str| {
        let mut names: Vec<String> = kinds
            .iter()
            .filter(|k| say::kind_of(**k, key).is_some())
            .map(|k| say.label(*k, key))
            .collect();
        names.dedup();
        let unit = kinds
            .iter()
            .map(|k| say::unit_of(*k, key))
            .find(|u| !u.is_empty())
            .map(|u| say.unit(u))
            .filter(|u| !u.is_empty());
        let names = names.join(" / ");
        Cell::Text(unit.map_or(names.clone(), |u| format!("{names} ({u})")))
    };
    let first = ["mail.ship", "mail.number", "home.col_kind"].map(|k| Cell::Text(say.t(k)));
    let counted = ["mail.speed", "calc.rpm", "calc.slip"].map(|k| Cell::Text(say.t(k)));
    let mut out: Rows = vec![
        first
            .into_iter()
            .chain(keys.iter().map(|k| name(k)))
            .chain(counted)
            .collect(),
    ];
    for r in reports {
        let ship = &ships[&r.ship_id];
        let run = mail::run(c, ship, r)?;
        let mut row = vec![
            Cell::text(ship.name.clone()),
            Cell::text(r.number.clone()),
            Cell::Text(say.t(&format!("kind.{}", r.kind.key()))),
        ];
        row.extend(keys.iter().map(|k| cell(say, r, k)));
        row.extend([
            Cell::num(run.speed, 2),
            Cell::num(run.rpm, 2),
            Cell::num(run.slip, 2),
        ]);
        out.push(row);
    }
    Ok(out)
}

fn next(c: &Connection, r: &Report) -> Out<Option<i64>> {
    let sql = format!(
        "SELECT {REPORT} FROM reports WHERE ship_id = ?1 AND deleted_at IS NULL AND (base_at, id) > (?2, ?3) ORDER BY base_at, id LIMIT 1"
    );
    Ok(db::one(c, &sql, (r.ship_id, r.base_at, r.id), Report::read)?.map(|r| r.id))
}

/// Rows of the emission plugin, and whether the standby fuel of a departure waits for a report that is not among them.
/// There a departure leaves the berth and a row holds what was burnt since the row before, so the standby goes to the next row.
pub fn emission(c: &Connection, reports: &[Report]) -> Out<(Rows, bool)> {
    let ships = ships(c, reports)?;
    let fuels = fuels(&ships, reports);
    let heads = [
        "ship",
        "imo",
        "time_utc",
        "event",
        "port",
        "to_port",
        "purpose",
        "voyage_no",
        "distance_nm",
        "cargo_t",
        "shore_kwh",
        "note",
    ]
    .map(String::from);
    let of_fuel = |f: &String| {
        [
            format!("{f}_main"),
            format!("{f}_aux"),
            format!("{f}_boiler"),
            format!("rob_{f}"),
            format!("bunker_{f}"),
        ]
    };
    let mut out: Rows = vec![
        heads
            .into_iter()
            .chain(fuels.iter().flat_map(of_fuel))
            .map(Cell::Text)
            .collect(),
    ];
    let ids: HashSet<i64> = reports.iter().map(|r| r.id).collect();
    let mut later = false;
    let add = |all: &[Option<i64>]| all.iter().flatten().copied().reduce(|a, b| a + b);
    for stored in reports {
        let r = &calc::seen(stored.clone());
        let ship = &ships[&r.ship_id];
        let left = calc::before(c, r)?.filter(|b| b.kind == Kind::Dep);
        let from_left =
            |f: &str, by: &str| left.as_ref().and_then(|l| l.fuel(f, &format!("sb_{by}")));
        let port = |k: &str| {
            r.port(k)
                .map(|(code, name)| code.unwrap_or(name))
                .unwrap_or_default()
        };
        // Without the distance of the run the standby alone would pass for all of it.
        let whole = |rest: &[Option<i64>]| r.num("dist").map(|d| d + rest.iter().flatten().sum::<i64>());
        let left_sb = left.as_ref().and_then(|l| l.num("sb_dist"));
        let (time, dist) = match r.kind {
            Kind::Dep => (r.num("last_line").or(r.base_at), None),
            Kind::Noon => (
                r.base_at,
                whole(&[left_sb]),
            ),
            Kind::Arr => (
                r.num("first_line").or(r.base_at),
                whole(&[r.num("sb_dist"), left_sb]),
            ),
        };
        let note: String = r
            .text("remarks")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(300)
            .collect();
        let mut row = vec![
            Cell::text(ship.name.clone()),
            Cell::text(ship.imo.clone()),
            Cell::text(time.map(|t| value::time_text(t, 0)).unwrap_or_default()),
            Cell::text(r.kind.key()),
            Cell::text(port("port")),
            Cell::text(port("next_port")),
            Cell::Empty,
            Cell::text(r.text("voyage_no")),
            Cell::num(dist, 1),
            Cell::num(r.num("cargo").filter(|_| r.text("cargo_unit") == "MT"), 3),
            Cell::Empty,
            Cell::text(note),
        ];
        let mut standby = false;
        for f in &fuels {
            for by in ["me", "ge", "bl"] {
                let part = |when: &str| r.fuel(f, &format!("{when}_{by}"));
                let burnt = match r.kind {
                    Kind::Dep => part("port"),
                    Kind::Noon => add(&[part("sea"), from_left(f, by)]),
                    Kind::Arr => add(&[part("sea"), part("sb"), from_left(f, by)]),
                };
                standby |= r.kind == Kind::Dep && part("sb").is_some_and(|v| v > 0);
                row.push(Cell::num(burnt, 3));
            }
            let after = if r.kind == Kind::Dep {
                calc::used(r, f, "sb").all().unwrap_or(0)
            } else {
                0
            };
            row.push(Cell::num(r.fuel(f, "rob").map(|v| v + after), 3));
            row.push(Cell::num(r.fuel(f, "in"), 3));
        }
        if standby && !next(c, r)?.is_some_and(|n| ids.contains(&n)) {
            later = true;
        }
        out.push(row);
    }
    Ok((out, later))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::say::tests::{made, report};

    fn find<'a>(rows: &'a Rows, row: usize, name: &str) -> Option<&'a Cell> {
        let at = rows
            .first()?
            .iter()
            .position(|c| matches!(c, Cell::Text(t) if t == name))?;
        rows.get(row)?.get(at)
    }

    fn reports(m: &crate::say::tests::Made, ids: &[i64]) -> Vec<Report> {
        mail::reports(&m.app.db().unwrap(), ids).unwrap()
    }

    #[test]
    fn standby_goes_to_the_row_after_the_departure() {
        let m = made("ko");
        let c = m.app.db().unwrap();
        let arr = report(
            &m.app,
            m.ship,
            "arr",
            &[
                ("standby", "2026-12-26 23:00"),
                ("first_line", "2026-12-27 02:00"),
                ("dist", "179"),
                ("sb_dist", "14"),
                ("revs", "60000"),
                ("fuel.HFO.sea_me", "13"),
                ("fuel.HFO.sb_me", "1.5"),
                ("fuel.HFO.rob", "1160.5"),
                ("port", "SGSIN"),
            ],
        );
        let (rows, later) =
            emission(&c, &reports(&m, &[m.ids[3], m.ids[4], m.ids[5], arr])).unwrap();
        let num = |row: usize, name: &str| match find(&rows, row, name) {
            Some(Cell::Num(v, dec)) => value::number_text(*v, *dec),
            other => format!("{other:?}"),
        };
        assert_eq!(
            (num(1, "rob_HFO"), num(1, "HFO_aux"), num(1, "HFO_boiler")),
            ("1236.8".into(), "2.4".into(), "0.8".into())
        );
        assert_eq!(find(&rows, 1, "distance_nm"), Some(&Cell::Empty));
        assert_eq!(find(&rows, 1, "HFO_main"), Some(&Cell::Empty));
        assert_eq!(
            find(&rows, 1, "time_utc"),
            Some(&Cell::Text("2026-12-24 00:30".into()))
        );
        assert_eq!(
            (
                num(2, "HFO_main"),
                num(2, "distance_nm"),
                num(3, "distance_nm"),
                num(4, "distance_nm")
            ),
            ("29.1".into(), "355".into(), "350".into(), "193".into())
        );
        assert_eq!(
            (
                find(&rows, 1, "port"),
                find(&rows, 1, "to_port"),
                num(1, "cargo_t")
            ),
            (
                Some(&Cell::Text("KRPUS".into())),
                Some(&Cell::Text("SGSIN".into())),
                "48000.5".into()
            )
        );
        assert!(!later);
        assert!(emission(&c, &reports(&m, &[m.ids[3]])).unwrap().1);
    }

    #[test]
    fn a_distance_that_is_not_known_stays_empty() {
        let m = made("ko");
        let c = m.app.db().unwrap();
        for (i, kind) in [(1, "noon"), (2, "arr")] {
            crate::say::tests::change(&m.app, Some(m.ids[i]), m.ship, kind, plugin_kit::serde_json::json!([{ "key": "dist", "to": "" }]));
        }
        let (rows, _) = emission(&c, &reports(&m, &m.ids[..3])).unwrap();
        assert_eq!([find(&rows, 2, "distance_nm"), find(&rows, 3, "distance_nm")], [Some(&Cell::Empty); 2]);
    }

    #[test]
    fn a_text_never_becomes_a_formula() {
        let rows = vec![vec![
            Cell::text("=1+1"),
            Cell::text("a,\"b\"\nc"),
            Cell::Num(-160, 2),
            Cell::Num(1_028_600, 3),
            Cell::Empty,
            Cell::text("-x"),
        ]];
        assert_eq!(
            csv(&rows),
            "\u{feff}'=1+1,\"a,\"\"b\"\"\nc\",-1.60,1028.6,,'-x\r\n"
        );
    }

    #[test]
    fn every_field_has_a_column_and_numbers_are_numbers() {
        let m = made("ko");
        let c = m.app.db().unwrap();
        let env = m.app.env();
        let say = Say::paper(&env, "ko");
        let all_of = reports(&m, &m.ids);
        let rows = all(&say, &c, &all_of).unwrap();
        assert_eq!(rows.len(), 7);
        assert!(rows.iter().all(|r| r.len() == rows[0].len()));
        for (i, r) in all_of.iter().enumerate() {
            for (k, v) in &r.fields {
                let shown = cell(&say, r, k);
                assert!(rows[i + 1].contains(&shown), "{k}: {v}");
            }
        }
        assert!(
            rows[5].contains(&Cell::Num(1_204_600, 3)) && rows[5].contains(&Cell::Num(1384, 2))
        );
        let book = xlsx(&[("보고".into(), rows.clone()), ("보고".into(), rows)], Some("8건")).unwrap();
        assert!(book.starts_with(b"PK"));
    }
}
