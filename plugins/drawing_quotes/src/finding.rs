//! What was found in a drawing: its kinds, what each of them holds, how it is written, and what the person does with it.
use crate::parts;
use plugin_kit::db::{all, count, one};
use plugin_kit::rpc::{Out, s, user};
use plugin_kit::rusqlite::{Connection, Row};
use plugin_kit::serde_json::{Value, from_str, json};

pub const MOST: i64 = 2000;
pub const TEXT_MAX: usize = 500;
/// 100,000 mm, the largest size a part can have, and more than any angle.
const LARGEST: f64 = 100_000.0;

const KINDS: [(&str, &str); 25] = [
    ("number", "setup"), ("revision", "setup"), ("name", "setup"), ("unit", "setup"),
    ("material", "needs"), ("finish", "needs"), ("spec", "needs"), ("general_tolerance", "needs"), ("note", "needs"),
    ("hole", "features"), ("thread", "features"), ("countersink", "features"), ("counterbore", "features"), ("chamfer", "features"),
    ("surface", "features"), ("gdt", "features"), ("datum", "features"), ("weld", "features"), ("bend", "features"),
    ("dimension", "dims"),
    ("title_block", "areas"), ("notes", "areas"), ("detail", "areas"), ("section", "areas"), ("view", "areas"),
];

pub const FINISHES: [&str; 7] = ["anodize", "plating", "heat", "paint", "passivate", "deburr", "other"];

/// Each geometric tolerance with its sign.
pub const GDT: [(&str, &str); 14] = [
    ("position", "⌖"), ("flatness", "⏥"), ("straightness", "⏤"), ("circularity", "○"), ("cylindricity", "⌭"), ("profile_line", "⌒"), ("profile_surface", "⌓"),
    ("perpendicularity", "⟂"), ("parallelism", "∥"), ("angularity", "∠"), ("runout", "↗"), ("total_runout", "⌰"), ("concentricity", "◎"), ("symmetry", "⌯"),
];

pub fn kind(name: &str) -> Option<&'static str> {
    KINDS.iter().find(|k| k.0 == name).map(|k| k.0)
}

pub fn group(kind: &str) -> Option<&'static str> {
    KINDS.iter().find(|k| k.0 == kind).map(|k| k.1)
}

fn number(v: &Value) -> Out<Option<f64>> {
    match v {
        Value::Null => Ok(None),
        v => v.as_f64().filter(|n| (0.0..=LARGEST).contains(n)).map(Some).ok_or_else(|| user("error.bad_number")),
    }
}

fn above_zero(v: &Value) -> Out<f64> {
    number(v)?.filter(|n| *n > 0.0).ok_or_else(|| user("error.bad_number"))
}

fn times(v: &Value) -> Out<i64> {
    match v {
        Value::Null => Ok(1),
        v => v.as_i64().filter(|n| (1..=10_000).contains(n)).ok_or_else(|| user("error.bad_number")),
    }
}

fn one_of<'a>(v: &Value, names: &[&'a str]) -> Out<Option<&'a str>> {
    match v {
        Value::Null => Ok(None),
        v => names.iter().find(|n| v == **n).copied().map(Some).ok_or_else(|| user("error.bad_number")),
    }
}

fn short(v: &Value, most: usize) -> Out<String> {
    let text = v.as_str().unwrap_or_default().trim();
    match text.chars().count() {
        0 => Err(user("error.nothing")),
        n if n > most => Err(user("error.too_long")),
        _ => Ok(text.into()),
    }
}

fn texts(v: &Value) -> Out<Vec<String>> {
    v.as_array().into_iter().flatten().take(8).map(|t| short(t, 12)).collect()
}

fn tolerance(v: &Value) -> Out<Value> {
    if v.is_null() {
        return Ok(Value::Null);
    }
    let (up, down) = (number(&v["up"])?, number(&v["down"])?);
    let both = || up.zip(down).ok_or_else(|| user("error.bad_number"));
    let kind = one_of(&v["type"], &["pm", "sep", "limit", "max", "min", "fit"])?.ok_or_else(|| user("error.bad_number"))?;
    let (up, down, fit) = match kind {
        "pm" => {
            let v = up.or(down).ok_or_else(|| user("error.bad_number"))?;
            (Some(v), Some(v), None)
        }
        "sep" => both().map(|(u, d)| (Some(u), Some(d), None))?,
        "limit" => both().map(|(u, d)| (Some(u.max(d)), Some(u.min(d)), None))?,
        "fit" => (None, None, Some(short(&v["fit"], 12)?)),
        _ => (None, None, None),
    };
    Ok(json!({ "type": kind, "up": up, "down": down, "fit": fit }))
}

/// The value as it is kept: only the fields of its kind, each within its range.
pub fn checked(kind: &str, v: &Value) -> Out<Value> {
    Ok(match kind {
        "unit" => json!({ "unit": one_of(&v["unit"], &["mm", "in"])?.unwrap_or("mm") }),
        "finish" => json!({ "word": one_of(&v["word"], &FINISHES)?.unwrap_or("other") }),
        "hole" => json!({ "d": above_zero(&v["d"])?, "depth": number(&v["depth"])?, "through": v["through"] == true, "tol": tolerance(&v["tol"])?, "count": times(&v["count"])? }),
        "thread" => json!({ "grade": short(&v["grade"], 40)?, "pitch": number(&v["pitch"])?, "depth": number(&v["depth"])?, "through": v["through"] == true,
            "hand": one_of(&v["hand"], &["right", "left"])?.unwrap_or("right"), "count": times(&v["count"])? }),
        "countersink" => json!({ "d": above_zero(&v["d"])?, "angle": number(&v["angle"])?, "count": times(&v["count"])? }),
        "counterbore" => json!({ "d": above_zero(&v["d"])?, "depth": number(&v["depth"])?, "count": times(&v["count"])? }),
        "chamfer" => json!({ "a": above_zero(&v["a"])?, "b": number(&v["b"])?, "angle": number(&v["angle"])?, "count": times(&v["count"])? }),
        "surface" => json!({ "grade": short(&v["grade"], 40)?, "removal": v["removal"] != false }),
        "gdt" => {
            let rows = v["rows"].as_array().filter(|r| (1..=4).contains(&r.len())).ok_or_else(|| user("error.bad_number"))?;
            let names = GDT.map(|g| g.0);
            let row = |r: &Value| -> Out<Value> {
                let symbol = one_of(&r["symbol"], &names)?.ok_or_else(|| user("error.bad_number"))?;
                Ok(json!({ "symbol": symbol, "tol": number(&r["tol"])?, "dia": r["dia"] == true, "datums": texts(&r["datums"])?, "mods": texts(&r["mods"])? }))
            };
            json!({ "rows": rows.iter().map(row).collect::<Out<Vec<_>>>()? })
        }
        "datum" => json!({ "letter": short(&v["letter"], 3)? }),
        "bend" => json!({ "way": one_of(&v["way"], &["up", "down"])?.unwrap_or("up"), "angle": number(&v["angle"])?, "r": number(&v["r"])? }),
        "dimension" => json!({ "form": one_of(&v["form"], &["length", "diameter", "radius", "angle"])?.unwrap_or("length"),
            "value": number(&v["value"])?.ok_or_else(|| user("error.bad_number"))?, "unit": one_of(&v["unit"], &["mm", "in"])?, "tol": tolerance(&v["tol"])?,
            "count": times(&v["count"])?, "role": one_of(&v["role"], &["basic", "critical", "reference"])?, "mark": one_of(&v["mark"], &["typ", "stock"])? }),
        _ => json!({}),
    })
}

fn written(v: &Value) -> String {
    v.as_f64().map(|n| n.to_string()).unwrap_or_default()
}

fn tolerance_text(t: &Value) -> String {
    let signed = |sign: &str, v: &Value| if v.as_f64() == Some(0.0) { "0".into() } else { format!("{sign}{}", written(v)) };
    match t["type"].as_str() {
        Some("pm") => format!(" ±{}", written(&t["up"])),
        Some("sep") => format!(" {}/{}", signed("+", &t["up"]), signed("-", &t["down"])),
        Some("max") => " MAX".into(),
        Some("min") => " MIN".into(),
        Some("fit") => format!(" {}", t["fit"].as_str().unwrap_or_default()),
        _ => String::new(),
    }
}

/// The value with its tolerance. Limits stand in place of the value.
fn toleranced(sign: &str, value: &Value, unit: &str, tol: &Value) -> String {
    if tol["type"] == "limit" {
        return format!("{sign}{}/{}{unit}", written(&tol["up"]), written(&tol["down"]));
    }
    format!("{sign}{}{unit}{}", written(value), tolerance_text(tol))
}

/// The value as a drawing writes it. Empty for the kinds that are nothing but their text.
pub fn text(kind: &str, v: &Value) -> String {
    let times = match v["count"].as_i64() {
        Some(n) if n > 1 => format!("{n}X "),
        _ => String::new(),
    };
    let depth = if v["through"] == true { " THRU".into() } else if v["depth"].is_number() { format!(" DEPTH {}", written(&v["depth"])) } else { String::new() };
    match kind {
        "unit" => v["unit"].as_str().unwrap_or_default().into(),
        "hole" => format!("{times}{}{depth}", toleranced("Ø", &v["d"], "", &v["tol"])),
        "thread" => format!("{times}{}{depth}{}", v["grade"].as_str().unwrap_or_default(), if v["hand"] == "left" { " LH" } else { "" }),
        "countersink" => format!("{times}⌵ Ø{}{}", written(&v["d"]), if v["angle"].is_number() { format!(" × {}°", written(&v["angle"])) } else { String::new() }),
        "counterbore" => format!("{times}⌴ Ø{}{depth}", written(&v["d"])),
        "chamfer" => match (v["a"].as_f64(), v["b"].as_f64(), v["angle"].as_f64()) {
            (Some(a), Some(b), _) if a != b => format!("{times}{a} × {b}"),
            (Some(a), _, Some(angle)) if angle != 45.0 => format!("{times}{a} × {angle}°"),
            _ => format!("{times}C{}", written(&v["a"])),
        },
        "surface" => v["grade"].as_str().unwrap_or_default().into(),
        "gdt" => {
            let words = |list: &Value| list.as_array().into_iter().flatten().filter_map(Value::as_str).map(|d| format!(" {d}")).collect::<String>();
            let sign = |r: &Value| GDT.iter().find(|g| r["symbol"] == g.0).map_or("", |g| g.1);
            let row = |r: &Value| format!("{} {}{}{}{}", sign(r), if r["dia"] == true { "Ø" } else { "" }, written(&r["tol"]), words(&r["mods"]), words(&r["datums"]));
            v["rows"].as_array().into_iter().flatten().map(row).collect::<Vec<_>>().join("; ")
        }
        "datum" => v["letter"].as_str().unwrap_or_default().into(),
        "bend" => {
            let part = |before: &str, v: &Value, after: &str| if v.is_number() { format!("{before}{}{after}", written(v)) } else { String::new() };
            format!("{}{}{}", if v["way"] == "down" { "DOWN" } else { "UP" }, part(" ", &v["angle"], "°"), part(" R", &v["r"], ""))
        }
        "dimension" => {
            let sign = match v["form"].as_str() { Some("diameter") => "Ø", Some("radius") => "R", _ => "" };
            let unit = if v["form"] == "angle" { "°" } else { match v["unit"].as_str() { Some("mm") => " mm", Some("in") => " in", _ => "" } };
            let size = toleranced(sign, &v["value"], unit, &v["tol"]);
            let size = match v["role"].as_str() { Some("basic") => format!("[{size}]"), Some("reference") => format!("({size})"), Some("critical") => format!("{size} CRITICAL"), _ => size };
            let mark = match v["mark"].as_str() { Some("typ") => " TYP", Some("stock") => " STOCK", _ => "" };
            format!("{times}{size}{mark}")
        }
        _ => String::new(),
    }
}

/// Of a box a person or a model gave, what lies on the page. `None` when nothing does.
pub fn on_page(v: &Value) -> Option<[f64; 4]> {
    let b = v.as_array().filter(|b| b.len() == 4)?.iter().map(Value::as_f64).collect::<Option<Vec<_>>>()?;
    let (x0, y0, x1, y1) = (b[0].max(0.0), b[1].max(0.0), (b[0] + b[2]).min(1.0), (b[1] + b[3]).min(1.0));
    (b.iter().all(|n| n.is_finite()) && x1 - x0 > 1e-4 && y1 - y0 > 1e-4).then_some([x0, y0, x1 - x0, y1 - y0])
}

/// The length in nm. A value without a unit has the unit of the drawing.
pub fn nm(v: &Value, inch: bool) -> Option<i64> {
    v.as_f64().map(|n| (n * if inch { 25_400_000.0 } else { 1_000_000.0 }).round() as i64)
}

pub fn parsed(raw: &str) -> Out<Value> {
    from_str(raw).map_err(|e| {
        eprintln!("storage: {e}");
        user("error.storage")
    })
}

/// Whether the lengths of a finding are read as inches because neither it nor anyone says otherwise.
fn inch(kind: &str, value: &Value, drawing_in: bool) -> bool {
    let bare = match kind {
        "dimension" => value["unit"].is_null() && value["form"] != "angle",
        "hole" | "thread" | "countersink" | "counterbore" | "chamfer" | "gdt" | "bend" => true,
        _ => false,
    };
    drawing_in && bare
}

pub fn drawing_in(c: &Connection, part: i64) -> Out<bool> {
    Ok(one(c, "SELECT drawing_unit = 'in' FROM parts WHERE id = ?1", [part], |r| r.get(0))?.unwrap_or(false))
}

/// What is not deleted, in the shape of `part.findings`.
pub fn of_part(c: &Connection, part: i64) -> Out<Vec<Value>> {
    let drawing_in = drawing_in(c, part)?;
    let sql = "SELECT id, rev, file_id, page, grp, kind, text, value, box, by, proof FROM findings WHERE part_id = ?1 AND deleted = 0 ORDER BY file_id, page, id";
    let rows = all(c, sql, [part], |r: &Row| {
        let row = json!({ "id": r.get::<_, i64>(0)?, "rev": r.get::<_, i64>(1)?, "file": r.get::<_, Option<i64>>(2)?, "page": r.get::<_, Option<i64>>(3)?,
            "group": r.get::<_, String>(4)?, "kind": r.get::<_, String>(5)?, "text": r.get::<_, String>(6)?, "by": r.get::<_, String>(9)?, "proof": r.get::<_, String>(10)? });
        Ok((row, r.get::<_, String>(7)?, r.get::<_, Option<String>>(8)?))
    })?;
    let whole = |(mut row, value, b): (Value, String, Option<String>)| -> Out<Value> {
        row["value"] = parsed(&value)?;
        row["box"] = b.map_or(Ok(Value::Null), |b| parsed(&b))?;
        row["inch"] = json!(inch(row["kind"].as_str().unwrap_or_default(), &row["value"], drawing_in));
        Ok(row)
    };
    rows.into_iter().map(whole).collect()
}

/// `false`: there is no such part. A confirmed one is an error.
pub fn can_change(c: &Connection, part: i64) -> Out<bool> {
    match one(c, "SELECT confirmed_at IS NOT NULL FROM parts WHERE id = ?1", [part], |r| r.get(0))? {
        None => Ok(false),
        Some(true) => Err(user("error.confirmed")),
        Some(false) => Ok(true),
    }
}

pub fn live(c: &Connection, part: i64) -> Out<i64> {
    Ok(count(c, "SELECT count(*) FROM findings WHERE part_id = ?1 AND deleted = 0", [part])?)
}

fn said(kind: &str, value: &Value, args: &Value) -> Out<String> {
    let given = s(args, "text");
    let text = if given.is_empty() { text(kind, value) } else { given };
    short(&json!(text), TEXT_MAX)
}

fn known(args: &Value) -> Out<&'static str> {
    args["kind"].as_str().and_then(kind).ok_or_else(|| user("error.failed"))
}

pub fn add(c: &Connection, args: &Value) -> Out<Value> {
    let part = args["part"].as_i64().unwrap_or(0);
    if !can_change(c, part)? {
        return Ok(json!({ "gone": true }));
    }
    let kind = known(args)?;
    let value = checked(kind, &args["value"])?;
    let text = said(kind, &value, args)?;
    if live(c, part)? >= MOST {
        return Err(user("error.too_many"));
    }
    let (file, page) = (args["file"].as_i64(), args["page"].as_i64());
    if let Some(file) = file {
        let pages: Option<i64> = one(c, "SELECT pages FROM files WHERE id = ?1 AND part_id = ?2", [file, part], |r| r.get(0))?;
        if !pages.is_some_and(|pages| page.is_none_or(|p| (1..=pages).contains(&p))) {
            return Err(user("error.gone"));
        }
    }
    let page = page.filter(|_| file.is_some());
    let place = page.and_then(|_| on_page(&args["box"])).map(|b| json!(b).to_string());
    c.execute(
        "INSERT INTO findings (part_id, file_id, page, grp, kind, text, value, box, by, touched) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'person', 1)",
        (part, file, page, group(kind), kind, text, value.to_string(), place),
    )?;
    let id = c.last_insert_rowid();
    parts::touch(c, part)?;
    Ok(json!({ "id": id, "part": part }))
}

pub fn change(c: &Connection, args: &Value) -> Out<Value> {
    type Now = (i64, i64, String, String, String, bool);
    let sql = "SELECT part_id, rev, kind, text, value, touched = 0 FROM findings WHERE id = ?1 AND deleted = 0";
    let now: Option<Now> = one(c, sql, [args["id"].as_i64()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?;
    let Some((part, rev, old_kind, old_text, old_value, untouched)) = now else { return Ok(json!({ "gone": true })) };
    can_change(c, part)?;
    if args["rev"].as_i64() != Some(rev) {
        return Ok(json!({ "conflict": { "rev": rev, "now": { "kind": old_kind, "text": old_text, "value": parsed(&old_value)? } } }));
    }
    let kind = known(args)?;
    let value = checked(kind, &args["value"])?;
    let text = said(kind, &value, args)?;
    if untouched && (kind != old_kind || text != old_text) {
        // What it said before is kept as deleted, so that the next reading does not add it beside the corrected one.
        c.execute(
            "INSERT INTO findings (part_id, file_id, page, grp, kind, text, value, box, by, proof, touched, deleted)
             SELECT part_id, file_id, page, grp, kind, text, value, box, by, proof, 1, 1 FROM findings WHERE id = ?1",
            [args["id"].as_i64()],
        )?;
    }
    c.execute(
        "UPDATE findings SET grp = ?2, kind = ?3, text = ?4, value = ?5, proof = 'none', touched = 1, rev = rev + 1 WHERE id = ?1",
        (args["id"].as_i64(), group(kind), kind, text, value.to_string()),
    )?;
    parts::touch(c, part)?;
    Ok(json!({ "part": part }))
}

pub fn delete(c: &Connection, args: &Value) -> Out<Value> {
    mark(c, args, true)
}

pub fn restore(c: &Connection, args: &Value) -> Out<Value> {
    mark(c, args, false)
}

fn mark(c: &Connection, args: &Value, deleted: bool) -> Out<Value> {
    let ids: Vec<i64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    if ids.is_empty() {
        return Err(user("error.nothing"));
    }
    if ids.len() as i64 > MOST {
        return Err(user("error.too_many"));
    }
    let mut part = None;
    for id in ids {
        let Some(owner) = one(c, "SELECT part_id FROM findings WHERE id = ?1 AND deleted <> ?2", (id, deleted), |r| r.get::<_, i64>(0))? else { continue };
        if part.is_some_and(|p| p != owner) {
            return Err(user("error.failed"));
        }
        if part.is_none() {
            can_change(c, owner)?;
            part = Some(owner);
        }
        c.execute("UPDATE findings SET deleted = ?2, touched = 1, rev = rev + 1 WHERE id = ?1", (id, deleted))?;
    }
    let Some(part) = part else { return Ok(json!({ "gone": true })) };
    if live(c, part)? > MOST {
        return Err(user("error.too_many"));
    }
    parts::touch(c, part)?;
    Ok(json!({ "part": part }))
}

/// What the tests of the server's reading, rules and import share.
#[cfg(test)]
pub mod fixture {
    use super::*;
    use plugin_kit::App;
    use std::sync::Arc;

    pub fn app() -> Arc<App> {
        App::test(crate::app::This, env!("CARGO_MANIFEST_DIR"), "ko")
    }

    pub fn part(c: &Connection) -> i64 {
        c.execute("INSERT INTO parts (currency, created_at, changed_at) VALUES ('KRW', 1, 1)", []).unwrap();
        c.last_insert_rowid()
    }

    pub fn put(c: &Connection, part: i64, kind: &str, text: &str, value: Value) -> i64 {
        let value = checked(kind, &value).unwrap();
        c.execute(
            "INSERT INTO findings (part_id, grp, kind, text, value, by) VALUES (?1, ?2, ?3, ?4, ?5, 'ai')",
            (part, group(kind), kind, text, value.to_string()),
        )
        .unwrap();
        c.last_insert_rowid()
    }

    /// An example drawing: the pieces of its text, and what is in it.
    pub const BR_1042: &str = include_str!("../ui/sample/br-1042.json");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_value_as_a_drawing_does() {
        let cases = [
            ("dimension", json!({ "form": "diameter", "value": 12, "tol": { "type": "pm", "up": 0.01 } }), "Ø12 ±0.01"),
            ("dimension", json!({ "form": "length", "value": 10, "tol": { "type": "limit", "up": 9.98, "down": 10.02 } }), "10.02/9.98"),
            ("dimension", json!({ "form": "length", "value": 10, "unit": "in", "count": 2, "tol": { "type": "sep", "up": 0.021, "down": 0 }, "mark": "typ" }), "2X 10 in +0.021/0 TYP"),
            ("dimension", json!({ "form": "angle", "value": 45, "role": "basic" }), "[45°]"),
            ("hole", json!({ "d": 9, "through": true, "count": 4, "tol": { "type": "fit", "fit": "H7" } }), "4X Ø9 H7 THRU"),
            ("thread", json!({ "grade": "M6×1", "depth": 12, "hand": "left" }), "M6×1 DEPTH 12 LH"),
            ("chamfer", json!({ "a": 3, "b": 3, "angle": 45, "count": 2 }), "2X C3"),
            ("chamfer", json!({ "a": 3, "angle": 30 }), "3 × 30°"),
            ("gdt", json!({ "rows": [{ "symbol": "position", "tol": 0.05, "dia": true, "datums": ["A", "B"], "mods": ["Ⓜ"] }] }), "⌖ Ø0.05 Ⓜ A B"),
            ("bend", json!({ "way": "down", "angle": 90, "r": 2 }), "DOWN 90° R2"),
            ("note", json!({}), ""),
        ];
        for (kind, value, want) in cases {
            assert_eq!(text(kind, &checked(kind, &value).unwrap()), want);
        }
    }

    #[test]
    fn refuses_what_no_drawing_holds() {
        for (kind, value) in [
            ("dimension", json!({ "value": -1 })), ("dimension", json!({ "value": 100_001 })), ("dimension", json!({})), ("hole", json!({ "d": 0 })),
            ("hole", json!({ "d": 3, "count": 0 })), ("gdt", json!({ "rows": [] })), ("dimension", json!({ "value": 1, "tol": { "type": "sep", "up": 1 } })),
            ("dimension", json!({ "value": 1, "form": "area" })),
        ] {
            assert!(checked(kind, &value).is_err(), "{kind} {value}");
        }
    }

    #[test]
    fn a_person_adds_changes_deletes_and_restores() {
        let app = fixture::app();
        let c = app.db().unwrap();
        let part = fixture::part(&c);
        let added = add(&c, &json!({ "part": part, "kind": "hole", "value": { "d": 5, "through": true }, "box": [0, 0, 1, 1] })).unwrap();
        let shown = &of_part(&c, part).unwrap()[0];
        assert_eq!((shown["text"].as_str(), shown["by"].as_str(), &shown["box"]), (Some("Ø5 THRU"), Some("person"), &Value::Null));
        let id = added["id"].clone();
        let stale = change(&c, &json!({ "id": id, "rev": 9, "kind": "hole", "value": { "d": 6 } })).unwrap();
        assert_eq!((stale["conflict"]["rev"].as_i64(), stale["conflict"]["now"]["text"].as_str()), (Some(1), Some("Ø5 THRU")));
        change(&c, &json!({ "id": id, "rev": 1, "kind": "hole", "value": { "d": 6 } })).unwrap();
        assert_eq!(of_part(&c, part).unwrap()[0]["text"], "Ø6");
        delete(&c, &json!({ "ids": [id] })).unwrap();
        assert!(of_part(&c, part).unwrap().is_empty());
        assert_eq!(change(&c, &json!({ "id": id, "rev": 3 })).unwrap()["gone"], true);
        restore(&c, &json!({ "ids": [id] })).unwrap();
        assert_eq!(of_part(&c, part).unwrap().len(), 1);
        c.execute("UPDATE parts SET confirmed_at = 1", []).unwrap();
        assert_eq!(delete(&c, &json!({ "ids": [id] })), Err(user("error.confirmed")));
        assert_eq!(add(&c, &json!({ "part": 99 })).unwrap()["gone"], true);
    }

    #[test]
    fn a_value_without_a_unit_follows_the_drawing() {
        let app = fixture::app();
        let c = app.db().unwrap();
        let part = fixture::part(&c);
        fixture::put(&c, part, "dimension", "1", json!({ "value": 1 }));
        fixture::put(&c, part, "dimension", "1 mm", json!({ "value": 1, "unit": "mm" }));
        fixture::put(&c, part, "dimension", "45°", json!({ "value": 45, "form": "angle" }));
        c.execute("UPDATE parts SET drawing_unit = 'in'", []).unwrap();
        let read: Vec<Value> = of_part(&c, part).unwrap().iter().map(|f| f["inch"].clone()).collect();
        assert_eq!(read, [json!(true), json!(false), json!(false)]);
        assert_eq!((nm(&json!(0.005), true), nm(&json!(0.02), false)), (Some(127_000), Some(20_000)));
    }

    #[test]
    fn holds_no_more_than_the_limit() {
        let app = fixture::app();
        let c = app.db().unwrap();
        let part = fixture::part(&c);
        let sql = "WITH RECURSIVE n (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?2) INSERT INTO findings (part_id, grp, kind, text, by) SELECT ?1, 'needs', 'note', 'x', 'ai' FROM n";
        c.execute(sql, (part, MOST)).unwrap();
        assert_eq!(add(&c, &json!({ "part": part, "kind": "note", "text": "y" })), Err(user("error.too_many")));
    }
}
