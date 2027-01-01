//! Ships, reports, templates and files as they are kept, and the rules of changing them.
use crate::bundle;
use crate::calc::{self, YEAR};
use crate::check::Around;
use crate::data::{self, REPORT, Report, SHIP, Ship};
use crate::model::{self, FIELDS, FUEL_TYPE, Fields, Kind, Type};
use crate::number;
use crate::ports;
use crate::value::{self, Ctx, DAY};
use plugin_kit::rpc::{Out, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{LANGS, db};
use std::path::{Path, PathBuf};

pub const MOST_SHIPS: i64 = 200;
pub const MOST_REPORTS: i64 = 100_000;
pub const MOST_TEMPLATES: i64 = 20;
pub const MOST_FILES: i64 = 10;
pub const FILE_MAX: usize = 5 * 1024 * 1024;
const MOST_SENDS: i64 = 20;
const KEPT_MS: i64 = 30 * 24 * 60 * 60 * 1000;
/// A report that is not saved yet comes after all others of its time.
pub const UNSAVED: i64 = i64::MAX;

pub fn now_min() -> i64 {
    plugin_kit::now_ms() / 60_000
}

/// The clock of this computer, in the steps a report can hold.
pub fn own_offset() -> i64 {
    i64::from(chrono::Local::now().offset().local_minus_utc()).div_euclid(900) * 15
}

// ---------- ships ----------
pub fn ships(c: &Connection) -> Out<Vec<Ship>> {
    Ok(db::all(c, &format!("SELECT {SHIP} FROM ships ORDER BY own DESC, name_key"), [], Ship::read)?)
}

/// The latest report with a time, all its fields.
pub fn latest(c: &Connection, ship: i64) -> Out<Option<Report>> {
    let sql = format!("SELECT {REPORT} FROM reports WHERE ship_id = ?1 AND deleted_at IS NULL AND base_at IS NOT NULL ORDER BY base_at DESC, id DESC LIMIT 1");
    Ok(db::one(c, &sql, [ship], Report::read)?)
}

/// Letters and digits for a ship's name. Korean is spelled out by sound.
pub fn suggest(name: &str) -> String {
    const FIRST: [&str; 19] = ["g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t", "p", "h"];
    const VOWEL: [&str; 21] = ["a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo", "we", "wi", "yu", "eu", "ui", "i"];
    const LAST: [&str; 28] =
        ["", "k", "k", "k", "n", "n", "n", "t", "l", "k", "m", "l", "l", "l", "p", "l", "m", "p", "p", "t", "t", "ng", "t", "t", "k", "t", "p", "t"];
    let name = name.trim();
    let name = ["M/V ", "MV ", "M.V. ", "M/T ", "MT "].iter().find_map(|p| name.get(..p.len()).filter(|n| n.eq_ignore_ascii_case(p)).map(|_| &name[p.len()..])).unwrap_or(name);
    let name = name.strip_suffix('호').filter(|n| n.chars().count() > 1).unwrap_or(name);
    let mut out = String::new();
    for ch in name.chars() {
        let n = (ch as usize).wrapping_sub(0xAC00);
        if n < 11_172 {
            out += FIRST[n / 588];
            out += VOWEL[n % 588 / 28];
            out += LAST[n % 28];
        } else if ch.is_ascii_alphanumeric() {
            out.push(ch);
        }
    }
    out.truncate(8);
    if out.len() < 2 { "SHIP".into() } else { out.to_uppercase() }
}

fn name_key(name: &str) -> String {
    name.trim().to_lowercase()
}

pub fn ship_named(c: &Connection, name: &str) -> Out<Option<i64>> {
    Ok(db::one(c, "SELECT id FROM ships WHERE name_key = ?1", [name_key(name)], |r| r.get(0))?)
}

/// A received ship gets its fuels from its reports.
pub fn new_ship(c: &Connection, name: &str, own: bool) -> Out<i64> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(user("bad.name"));
    }
    if ship_named(c, name)?.is_some() {
        return Err(user("bad.same_name"));
    }
    if db::count(c, "SELECT count(*) FROM ships", [])? >= MOST_SHIPS {
        return Err(user("error.too_many"));
    }
    let fuels = if own { json!(["HFO", "MGO"]) } else { json!([]) };
    c.execute("INSERT INTO ships (name, name_key, short, own, fuels) VALUES (?1, ?2, ?3, ?4, ?5)", params![name, name_key(name), suggest(name), own, fuels.to_string()])?;
    let id = c.last_insert_rowid();
    db::bump(c)?;
    Ok(id)
}

/// Fuels with a value in any report of the ship, deleted ones too: those can come back.
pub fn fuels_used(c: &Connection, ship: &Ship) -> Out<Vec<String>> {
    let mut out = vec![];
    for f in &ship.fuels {
        let key = format!("\"fuel.{}.", json!(f).as_str().unwrap_or_default().replace('\\', "\\\\").replace('"', "\\\""));
        if db::count(c, "SELECT EXISTS (SELECT 1 FROM reports WHERE ship_id = ?1 AND instr(fields, ?2) > 0)", (ship.id, key))? > 0 {
            out.push(f.clone());
        }
    }
    Ok(out)
}

/// One change of the screen: `from` is what it showed before, None when nobody looked.
#[derive(Debug, Clone)]
pub struct Change {
    pub key: String,
    pub from: Option<Value>,
    pub to: Value,
}

pub fn changes(args: &Value) -> Vec<Change> {
    let one = |c: &Value| Some(Change { key: c["key"].as_str()?.to_string(), from: c.get("from").cloned(), to: c["to"].clone() });
    args["changes"].as_array().into_iter().flatten().filter_map(one).collect()
}

/// What was refused, by field: a locale key, or the value there is now.
#[derive(Debug, Default)]
pub struct Said {
    pub errors: Map<String, Value>,
    pub conflicts: Map<String, Value>,
}

pub fn ship_value(s: &Ship, key: &str) -> Value {
    match key {
        "name" => json!(s.name),
        "short" => json!(s.short),
        "company" => json!(s.company),
        "imo" => json!(s.imo),
        "own" => json!(s.own),
        "numbering" => json!(s.numbering),
        "pitch" => json!(s.pitch.map_or(String::new(), |p| value::number_text(p, 3))),
        "fuels" => json!(s.fuels),
        "mail_to" => json!(s.mail_to),
        "mail_lang" => json!(s.mail_lang),
        "template_id" => json!(s.template_id),
        "master" => json!(s.master),
        "chief" => json!(s.chief),
        "author" => json!(s.author),
        _ => Value::Null,
    }
}

fn set_ship(c: &Connection, s: &mut Ship, key: &str, to: &Value) -> Out<Option<&'static str>> {
    let text = match to {
        Value::Number(n) => n.to_string(),
        v => v.as_str().unwrap_or_default().trim().to_string(),
    };
    let long = |n: usize| text.chars().count() > n;
    let code = |t: &str| (2..=8).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_alphanumeric());
    let bad = match key {
        "name" => {
            if text.is_empty() || long(60) {
                Some("bad.name")
            } else if ship_named(c, &text)?.is_some_and(|id| id != s.id) {
                Some("bad.same_name")
            } else {
                s.name = text;
                None
            }
        }
        "short" | "company" => {
            let empty = key == "company" && text.is_empty();
            if !empty && !code(&text) {
                return Ok(Some("bad.short"));
            }
            *(if key == "short" { &mut s.short } else { &mut s.company }) = text.to_uppercase();
            None
        }
        "imo" => {
            if !text.is_empty() && !(text.len() == 7 && text.bytes().all(|b| b.is_ascii_digit())) {
                return Ok(Some("bad.imo"));
            }
            s.imo = text;
            None
        }
        "own" => match to.as_bool() {
            Some(on) => {
                s.own = on;
                None
            }
            None => Some("bad.choice"),
        },
        "numbering" => match number::wrong(&text) {
            None => {
                s.numbering = text;
                None
            }
            bad => bad,
        },
        "pitch" => {
            if text.is_empty() {
                s.pitch = None;
                return Ok(None);
            }
            match value::number(&text, 3) {
                Ok(p) if (500..=15_000).contains(&p) => {
                    s.pitch = Some(p);
                    None
                }
                _ => Some("bad.pitch"),
            }
        }
        "fuels" => {
            let mut all: Vec<String> = vec![];
            for f in to.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::trim).filter(|f| !f.is_empty()) {
                if f.chars().count() > 20 || f.contains(['.', '"', '\\']) {
                    return Ok(Some("bad.fuels"));
                }
                if !all.iter().any(|x| x.eq_ignore_ascii_case(f)) {
                    all.push(f.to_string());
                }
            }
            if !(1..=6).contains(&all.len()) {
                Some("bad.fuels")
            } else if s.id != 0 && fuels_used(c, s)?.iter().any(|f| !all.contains(f)) {
                Some("bad.fuel_used")
            } else {
                s.fuels = all;
                None
            }
        }
        "mail_to" => {
            if long(500) {
                return Ok(Some("bad.text"));
            }
            s.mail_to = text;
            None
        }
        "mail_lang" => {
            if !LANGS.contains(&text.as_str()) {
                return Ok(Some("bad.choice"));
            }
            s.mail_lang = text;
            None
        }
        "template_id" => {
            let id = to.as_i64();
            if (id.is_none() && !to.is_null() && !text.is_empty()) || (id.is_some() && db::count(c, "SELECT count(*) FROM templates WHERE id = ?1", [id])? == 0) {
                return Ok(Some("bad.choice"));
            }
            s.template_id = id;
            None
        }
        "master" | "chief" | "author" => {
            if long(60) {
                return Ok(Some("bad.text"));
            }
            *(match key {
                "master" => &mut s.master,
                "chief" => &mut s.chief,
                _ => &mut s.author,
            }) = text;
            None
        }
        _ => Some("bad.field"),
    };
    Ok(bad)
}

/// A new ship (`id` None) with anything wrong is not made. Of a ship that is there, the good changes are kept.
pub fn save_ship(c: &Connection, id: Option<i64>, changes: &[Change]) -> Out<(Option<i64>, Said)> {
    let mut said = Said::default();
    let mut ship = match id {
        Some(id) => data::ship(c, id)?,
        None => Ship {
            id: 0,
            name: String::new(),
            short: String::new(),
            company: String::new(),
            imo: String::new(),
            own: true,
            numbering: number::USUAL.into(),
            pitch: None,
            fuels: vec!["HFO".into(), "MGO".into()],
            mail_to: String::new(),
            mail_lang: "en".into(),
            template_id: None,
            master: String::new(),
            chief: String::new(),
            author: String::new(),
            sample: false,
        },
    };
    for ch in changes {
        let now = ship_value(&ship, &ch.key);
        if id.is_some() && now != ch.to && ch.from.as_ref().is_some_and(|f| *f != now) {
            said.conflicts.insert(ch.key.clone(), now);
        } else if let Some(bad) = set_ship(c, &mut ship, &ch.key, &ch.to)? {
            said.errors.insert(ch.key.clone(), json!(bad));
        }
    }
    let id = match id {
        Some(id) => id,
        None => {
            if ship.name.is_empty() && !said.errors.contains_key("name") {
                said.errors.insert("name".into(), json!("bad.name"));
            }
            if !said.errors.is_empty() {
                return Ok((None, said));
            }
            let id = new_ship(c, &ship.name, true)?;
            if ship.short.is_empty() {
                ship.short = suggest(&ship.name);
            }
            id
        }
    };
    c.execute(
        "UPDATE ships SET name = ?2, name_key = ?3, short = ?4, company = ?5, imo = ?6, own = ?7, pitch = ?8, fuels = ?9, mail_to = ?10, mail_lang = ?11,
         template_id = ?12, master = ?13, chief = ?14, author = ?15, numbering = ?16 WHERE id = ?1",
        params![id, ship.name, name_key(&ship.name), ship.short, ship.company, ship.imo, ship.own, ship.pitch, json!(ship.fuels).to_string(), ship.mail_to, ship.mail_lang, ship.template_id, ship.master, ship.chief, ship.author, ship.numbering],
    )?;
    db::bump(c)?;
    Ok((Some(id), said))
}

/// The answer holds the files that nothing needs any more: see [`remove_files`].
pub fn delete_ship(c: &Connection, id: i64) -> Out<Vec<String>> {
    data::ship(c, id)?;
    let paths = db::all(c, "SELECT f.path FROM files f JOIN reports r ON r.id = f.report_id WHERE r.ship_id = ?1", [id], |r| r.get(0))?;
    c.execute("DELETE FROM ships WHERE id = ?1", [id])?;
    db::bump(c)?;
    Ok(paths)
}

// ---------- reports ----------
/// The time that orders the reports, UTC minutes.
pub fn base_of(kind: Kind, f: &Fields) -> Option<i64> {
    let at = |k: &str| f.get(k).and_then(Value::as_i64);
    match kind {
        Kind::Dep => at("full_away").or_else(|| at("last_line")),
        Kind::Noon => at("at"),
        Kind::Arr => at("first_line").or_else(|| at("standby")),
    }
}

fn rebase(r: &mut Report) {
    r.base_at = base_of(r.kind, &r.fields);
    r.base_day = r.base_at.map(|b| value::day_text((b + r.offset()).div_euclid(DAY)));
}

/// The first report of the voyage `r` is on. None: it has no voyage number or no time.
pub fn voyage_first(c: &Connection, r: &Report) -> Out<Option<i64>> {
    let key = r.text("voyage_no").trim().to_lowercase();
    let (Some(base), false, None) = (r.base_at, key.is_empty(), r.deleted_at) else { return Ok(None) };
    let sql = "SELECT id, base_at FROM reports INDEXED BY reports_by_voyage
               WHERE ship_id = ?1 AND voyage_key = ?2 AND deleted_at IS NULL AND base_at <= ?3 ORDER BY base_at DESC, id DESC";
    let mut stmt = c.prepare_cached(sql)?;
    let mut rows = stmt.query((r.ship_id, &key, base))?;
    let mut first = None;
    let mut next = base;
    while let Some(row) = rows.next()? {
        let (id, at): (i64, i64) = (row.get(0)?, row.get(1)?);
        if next - at > YEAR {
            break;
        }
        (first, next) = (Some(id), at);
    }
    Ok(first)
}

/// 2612 to 2613, V009 to V010, V999 to V1000. Without a digit at the end it stays.
pub fn next_voyage(no: &str) -> String {
    let digits = no.len() - no.bytes().rev().take_while(u8::is_ascii_digit).count();
    let (head, tail) = no.split_at(digits);
    if tail.is_empty() {
        return no.to_string();
    }
    let mut out = tail.as_bytes().to_vec();
    for i in (0..out.len()).rev() {
        if out[i] < b'9' {
            out[i] += 1;
            return format!("{head}{}", String::from_utf8_lossy(&out));
        }
        out[i] = b'0';
    }
    format!("{head}1{}", String::from_utf8_lossy(&out))
}

/// Where the clocks of a ship are, by its last report.
pub fn ship_offset(last: Option<&Report>) -> i64 {
    last.and_then(|l| l.num("offset")).unwrap_or_else(own_offset)
}

/// Today on the clocks of a ship.
pub fn ship_day(c: &Connection, ship: i64) -> Out<i64> {
    Ok((now_min() + ship_offset(latest(c, ship)?.as_ref())).div_euclid(DAY))
}

/// A new report with what is already known. Nothing is saved.
pub fn blank(c: &Connection, ship: &Ship, kind: Kind) -> Out<Report> {
    let last = latest(c, ship.id)?.map(calc::seen);
    let turn = match &last {
        Some(l) if l.kind == Kind::Noon => calc::turn(c, l)?,
        l => l.clone(),
    };
    let arrived = turn.as_ref().filter(|t| t.kind == Kind::Arr);
    let l = last.as_ref();
    let mut f = Fields::new();
    let mut put = |k: &str, v: Option<Value>| {
        if let Some(v) = v.filter(|v| !v.is_null() && v != "") {
            f.insert(k.to_string(), v);
        }
    };
    let field = |r: Option<&Report>, k: &str| r.and_then(|r| r.fields.get(k)).cloned();
    let person = |k: &str, own: &str| field(l, k).or_else(|| Some(json!(own)));
    let offset = ship_offset(l);
    let today = (now_min() + offset).div_euclid(DAY);
    let no = l.map(|l| l.text("voyage_no").trim().to_string()).unwrap_or_default();
    let over = arrived.is_some_and(|a| a.yes("last_port") && a.text("voyage_no").trim().eq_ignore_ascii_case(&no));
    put("voyage_no", Some(json!(if over { next_voyage(&no) } else { no })));
    put("author", person("author", &ship.author));
    put("offset", Some(json!(offset)));
    let in_port = l.is_some_and(|l| l.kind == Kind::Arr || l.in_port());
    let here = || field(l.filter(|l| l.in_port()), "port").or_else(|| field(arrived, "port"));
    match kind {
        Kind::Dep => put("port", here()),
        Kind::Arr => put("port", field(l, "next_port")),
        Kind::Noon => {
            put("at", Some(json!(today * DAY + DAY / 2 - offset)));
            put("place", Some(json!(if in_port { "port" } else { "sea" })));
            if in_port {
                put("port", here());
            }
        }
    }
    if kind == Kind::Dep || (kind == Kind::Noon && !in_port) {
        put("next_port", field(l, "next_port"));
        put("eta", field(l, "eta"));
        put("eta_offset", field(l.filter(|l| l.num("eta").is_some()), "eta_offset").or(Some(json!(offset))));
    }
    if kind == Kind::Dep {
        let unit: Option<String> = db::one(
            c,
            "SELECT json_extract(fields, '$.cargo_unit') FROM reports WHERE ship_id = ?1 AND kind = 'dep' AND deleted_at IS NULL AND base_at IS NOT NULL ORDER BY base_at DESC LIMIT 1",
            [ship.id],
            |r| r.get(0),
        )?
        .flatten();
        put("cargo_unit", Some(json!(unit.unwrap_or_else(|| "MT".into()))));
    }
    put("master", person("master", &ship.master));
    if kind == Kind::Arr {
        put("chief", Some(json!(ship.chief)));
    }
    let now = plugin_kit::now_ms();
    let mut r = Report {
        id: UNSAVED,
        uuid: String::new(),
        ship_id: ship.id,
        number: number::ahead(c, ship, (now_min() + offset).div_euclid(DAY))?.2,
        kind,
        auto: f.keys().cloned().collect(),
        fields: f,
        accepted: Map::new(),
        base_at: None,
        base_day: None,
        status: if ship.own { "draft" } else { "got" }.into(),
        edits: 1,
        created_at: now,
        changed_at: now,
        received_at: None,
        deleted_at: None,
        sample: false,
    };
    rebase(&mut r);
    Ok(r)
}

/// Random enough to be the only one, and in the form of a UUID.
fn uuid() -> String {
    use sha2::{Digest, Sha256};
    use std::hash::{BuildHasher, RandomState};
    let seed = format!("{}{:x}{:x}", plugin_kit::unique(), RandomState::new().hash_one(1), RandomState::new().hash_one(2));
    let mut b: Vec<u8> = Sha256::digest(seed.as_bytes()).to_vec();
    b.truncate(16);
    b[6] = b[6] & 0x0f | 0x40;
    b[8] = b[8] & 0x3f | 0x80;
    let hex: String = b.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..])
}

/// Saves all of a report. A new one gets its id, and its uuid when it has none.
pub fn put(c: &Connection, r: &mut Report) -> Out<()> {
    let key = r.text("voyage_no").trim().to_lowercase();
    let (fields, auto, accepted) = (Value::Object(r.fields.clone()).to_string(), json!(r.auto).to_string(), Value::Object(r.accepted.clone()).to_string());
    if r.id == UNSAVED {
        if db::count(c, "SELECT coalesce(max(id), 0) FROM reports", [])? >= MOST_REPORTS && db::count(c, "SELECT count(*) FROM reports", [])? >= MOST_REPORTS {
            return Err(user("error.too_many"));
        }
        if r.uuid.is_empty() {
            r.uuid = uuid();
        }
        c.execute(
            "INSERT INTO reports (uuid, ship_id, number, kind, fields, auto, accepted, voyage_key, base_at, base_day, status, edits, created_at, changed_at, received_at, deleted_at, sample)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
            params![r.uuid, r.ship_id, r.number, r.kind.key(), fields, auto, accepted, key, r.base_at, r.base_day, r.status, r.edits, r.created_at, r.changed_at, r.received_at, r.deleted_at, r.sample],
        )?;
        r.id = c.last_insert_rowid();
    } else {
        c.execute(
            "UPDATE reports SET uuid = ?2, ship_id = ?3, number = ?4, fields = ?5, auto = ?6, accepted = ?7, voyage_key = ?8, base_at = ?9, base_day = ?10, status = ?11, edits = ?12,
             changed_at = ?13, received_at = ?14, deleted_at = ?15 WHERE id = ?1",
            params![r.id, r.uuid, r.ship_id, r.number, fields, auto, accepted, key, r.base_at, r.base_day, r.status, r.edits, r.changed_at, r.received_at, r.deleted_at],
        )?;
    }
    db::bump(c)?;
    Ok(())
}

/// The type of a field of this report. None: it has no such field.
pub fn type_of(ship: &Ship, r: &Report, key: &str) -> Option<Type> {
    if let Some((name, part)) = model::fuel_of(key) {
        let known = ship.fuels.iter().any(|f| f == name) || r.fields.keys().any(|k| model::fuel_of(k).is_some_and(|(n, _)| n == name));
        return (known && model::fuel_parts(r.kind).contains(&part)).then_some(FUEL_TYPE);
    }
    model::field(r.kind, key).map(|f| f.kind)
}

/// The clock a time field is written in.
fn clock_of(r: &Report, key: &str) -> i64 {
    if key == "eta" { r.num("eta_offset").unwrap_or_else(|| r.offset()) } else { r.offset() }
}

/// What the contract sends for a field, empty ones too.
pub fn field_text(kind: Type, r: &Report, key: &str) -> Value {
    match r.fields.get(key) {
        Some(v) => value::text(kind, v, clock_of(r, key)),
        None => match kind {
            Type::Port => Value::Null,
            Type::Anchorages => json!([]),
            _ => json!(""),
        },
    }
}

/// What a field shows although nobody wrote it, because it follows from others.
pub fn derived(a: &Around, key: &str) -> Option<String> {
    match key {
        "hours" if a.r.kind == Kind::Noon && !a.r.in_port() && a.r.num("hours").is_none() => {
            calc::since(&a.r, a.last.as_ref()).and_then(|m| value::text(Type::Span, &json!(m), 0).as_str().map(String::from))
        }
        "eta_offset" if a.r.kind != Kind::Arr && !a.r.in_port() && a.r.num("eta_offset").is_none() => Some(value::offset_text(a.r.offset())),
        _ => None,
    }
}

/// The same value? Ports carry a label for the screen and may come as a name alone.
fn same(kind: Type, a: &Value, b: &Value) -> bool {
    match kind {
        Type::Port => {
            let part = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_string();
            part(a, "code") == part(b, "code") && part(a, "name") == part(b, "name")
        }
        Type::Anchorages => {
            let rows = |v: &Value| -> Vec<[String; 3]> { v.as_array().into_iter().flatten().map(|r| ["place", "down", "up"].map(|k| r[k].as_str().unwrap_or_default().to_string())).collect() };
            rows(a) == rows(b)
        }
        _ => a.as_str().unwrap_or_default().trim() == b.as_str().unwrap_or_default().trim(),
    }
}

fn context(a: &Around, r: &Report, key: &str) -> Ctx {
    let offset = clock_of(r, key);
    let local = |t: Option<i64>| t.map(|t| t + offset);
    let away = || a.dep_full_away().or_else(|| r.num("full_away"));
    let after = match FIELDS.iter().find(|f| f.key == key && f.is_on(r.kind)).map(|f| f.group) {
        Some("times") => {
            let before = FIELDS.iter().filter(|f| f.is_on(r.kind) && f.group == "times").take_while(|f| f.key != key);
            before.filter_map(|f| if f.key == "full_away" { away() } else { r.num(f.key) }).last()
        }
        Some("anchor") => away(),
        _ if key == "eta" => r.base_at,
        _ => None,
    };
    let below = |k: &str| r.num(k).or_else(|| a.last.as_ref()?.num(k)).is_some_and(|v| v < 0);
    Ctx { offset, after: local(after), day: (now_min() + offset).div_euclid(DAY), south: below("lat"), west: below("lon") }
}

/// Writes the good ones of `changes` into `r`, in the order of the screen: a time may lean on the one above it. Nothing is saved.
/// `strict`: a value that is no longer what the change says it was stays.
pub fn apply(a: &Around, r: &mut Report, changes: &[Change], strict: bool) -> Said {
    let mut said = Said::default();
    let was = r.clone();
    let rank = |k: &str| match k {
        "offset" => 0,
        "eta_offset" => 1,
        "place" => 2,
        _ => 3 + FIELDS.iter().position(|f| f.key == k && f.is_on(was.kind)).unwrap_or(FIELDS.len()),
    };
    let mut order: Vec<&Change> = changes.iter().collect();
    order.sort_by_key(|c| rank(&c.key));
    for ch in order {
        let key = ch.key.as_str();
        let locked = key == "full_away" && a.dep_full_away().is_some();
        let Some(kind) = type_of(&a.ship, &was, key).filter(|_| !locked) else {
            said.errors.insert(key.into(), json!("bad.field"));
            continue;
        };
        let to = match (&ch.to, kind) {
            (Value::String(s), Type::Port) => ports::exact(s).map_or_else(|| ch.to.clone(), |p| json!({ "code": p.code, "name": p.name })),
            _ => ch.to.clone(),
        };
        let now = field_text(kind, &was, key);
        if let Some(from) = ch.from.as_ref().filter(|f| strict && !same(kind, f, &now)) {
            let read = |v: &Value, r: &Report| value::parse(kind, v, &context(a, r, key)).ok();
            let shown = derived(a, key).is_some_and(|d| same(kind, from, &json!(d)));
            if !shown && read(from, &was) != Some(was.fields.get(key).cloned()) && read(&to, &was) != Some(was.fields.get(key).cloned()) {
                said.conflicts.insert(key.into(), now);
                continue;
            }
        }
        match value::parse(kind, &to, &context(a, r, key)) {
            Err(bad) => {
                said.errors.insert(key.into(), json!(bad));
            }
            Ok(new) => {
                if key == "offset" {
                    shift(r, new.as_ref().and_then(Value::as_i64).unwrap_or(0));
                }
                if key == "eta_offset"
                    && !r.auto.iter().any(|k| k == "eta")
                    && let Some(eta) = r.num("eta")
                {
                    let to = new.as_ref().and_then(Value::as_i64).unwrap_or_else(|| r.offset());
                    r.fields.insert("eta".into(), json!(eta + clock_of(r, "eta") - to));
                }
                if new.as_ref() == r.fields.get(key) {
                    continue;
                }
                r.auto.retain(|k| k != key);
                match new {
                    Some(v) => r.fields.insert(key.into(), v),
                    None => r.fields.remove(key),
                };
                if key == "eta" && r.num("eta_offset").is_none() {
                    r.fields.insert("eta_offset".into(), json!(r.offset()));
                    r.auto.push("eta_offset".into());
                }
                rebase(r);
            }
        }
    }
    rebase(r);
    said
}

/// The clocks were wrong, not what was read from them: every local time stays as it was written.
fn shift(r: &mut Report, to: i64) {
    let by = r.offset() - to;
    if by == 0 {
        return;
    }
    let own_eta = r.auto.iter().any(|k| k == "eta_offset") && r.num("eta_offset") == Some(r.offset()) && !r.auto.iter().any(|k| k == "eta");
    for f in FIELDS.iter().filter(|f| f.is_on(r.kind)) {
        if f.kind == Type::Time
            && (f.key != "eta" || own_eta)
            && let Some(v) = r.num(f.key)
        {
            r.fields.insert(f.key.into(), json!(v + by));
        }
    }
    if own_eta {
        r.fields.insert("eta_offset".into(), json!(to));
    }
    for row in r.fields.get_mut("anchorages").and_then(Value::as_array_mut).into_iter().flatten() {
        for k in ["down", "up"] {
            if let Some(v) = row[k].as_i64() {
                row[k] = json!(v + by);
            }
        }
    }
}

fn sent_fields(c: &Connection, report: i64) -> Out<Option<Fields>> {
    let text: Option<String> = db::one(c, "SELECT fields FROM sends WHERE report_id = ?1 ORDER BY id DESC LIMIT 1", [report], |r| r.get(0))?;
    Ok(text.and_then(|t| plugin_kit::serde_json::from_str(&t).ok()))
}

/// The ship and the report, when it can be written in here.
pub fn writable(c: &Connection, id: i64) -> Out<(Ship, Report)> {
    let r = data::report(c, id)?;
    let ship = data::ship(c, r.ship_id)?;
    if !ship.own {
        return Err(user("error.received"));
    }
    if r.deleted_at.is_some() {
        return Err(user("error.gone"));
    }
    Ok((ship, r))
}

/// Saves the good ones of `changes`. A new report (`id` None) is not made when none of them is good.
pub fn save(c: &Connection, id: Option<i64>, ship: i64, kind: Kind, changes: &[Change]) -> Out<(Report, Said)> {
    let (ship, mut r) = match id {
        Some(id) => writable(c, id)?,
        None => {
            let ship = data::ship(c, ship)?;
            if !ship.own {
                return Err(user("error.received"));
            }
            let r = blank(c, &ship, kind)?;
            (ship, r)
        }
    };
    let was = r.fields.clone();
    let around = Around::of(c, &ship, &r)?;
    let said = apply(&around, &mut r, changes, id.is_some());
    if id.is_none() {
        if !changes.is_empty() && said.errors.len() == changes.len() {
            return Ok((r, said));
        }
        r.number = number::next(c, &ship, (now_min() + r.offset()).div_euclid(DAY))?;
        put(c, &mut r)?;
    } else if r.fields != was {
        r.edits += 1;
        r.changed_at = plugin_kit::now_ms();
        r.status = match sent_fields(c, r.id)? {
            Some(sent) => if sent == r.fields { "sent" } else { "changed" },
            // It came from another computer, where it had been sent.
            None => if matches!(r.status.as_str(), "got" | "changed") { "changed" } else { "draft" },
        }
        .into();
        put(c, &mut r)?;
    }
    Ok((r, said))
}

pub fn accept(c: &Connection, id: i64, check: &str, on: bool) -> Out<()> {
    let (ship, mut r) = writable(c, id)?;
    if on {
        let all = crate::check::all(c, &Around::of(c, &ship, &r)?)?;
        let found = all.iter().find(|k| k.id == check && !k.stop).ok_or_else(|| user("error.gone"))?;
        r.accepted.insert(check.into(), json!(found.about));
        r.accepted.retain(|k, _| all.iter().any(|c| c.id == *k));
    } else {
        r.accepted.remove(check);
    }
    put(c, &mut r)
}

pub fn ids(args: &Value) -> Vec<i64> {
    let mut all: Vec<i64> = vec![];
    for id in args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64) {
        if !all.contains(&id) {
            all.push(id);
        }
    }
    all
}

/// Moves reports out of sight, or back.
pub fn set_deleted(c: &Connection, ids: &[i64], on: bool) -> Out<usize> {
    let mut n = 0;
    for id in ids {
        n += if on {
            c.execute("UPDATE reports SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL", (id, plugin_kit::now_ms()))?
        } else {
            c.execute("UPDATE reports SET deleted_at = NULL WHERE id = ?1 AND deleted_at IS NOT NULL", [id])?
        };
    }
    db::bump(c)?;
    Ok(n)
}

/// For good, and only reports that were deleted before. The answer holds the files nothing needs any more.
pub fn erase(c: &Connection, ids: &[i64]) -> Out<(usize, Vec<String>)> {
    let (mut n, mut paths) = (0, vec![]);
    for id in ids {
        paths.extend(db::all(c, "SELECT f.path FROM files f JOIN reports r ON r.id = f.report_id WHERE r.id = ?1 AND r.deleted_at IS NOT NULL", [id], |r| r.get::<_, String>(0))?);
        n += c.execute("DELETE FROM reports WHERE id = ?1 AND deleted_at IS NOT NULL", [id])?;
    }
    db::bump(c)?;
    Ok((n, paths))
}

/// Deleted reports still to be seen in the trash were deleted after this.
pub fn trash_from() -> i64 {
    plugin_kit::now_ms() - KEPT_MS
}

/// Erases what was deleted 30 days ago, and files no report knows.
pub fn sweep(c: &Connection) -> Out<()> {
    let old: Vec<i64> = db::all(c, "SELECT id FROM reports WHERE deleted_at IS NOT NULL AND deleted_at < ?1", [trash_from()], |r| r.get(0))?;
    if !old.is_empty() {
        let (_, paths) = erase(c, &old)?;
        remove_files(c, &paths);
    }
    let known: Vec<String> = db::all(c, "SELECT path FROM files", [], |r| r.get(0))?;
    for f in std::fs::read_dir(data_dir(c).join("files")).into_iter().flatten().flatten() {
        // A new file is there a moment before its report knows it.
        let settled = f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 3600);
        if settled && !known.contains(&format!("files/{}", f.file_name().to_string_lossy())) {
            let _ = std::fs::remove_file(f.path());
        }
    }
    Ok(())
}

pub fn next_batch(c: &Connection) -> Out<i64> {
    Ok(db::count(c, "SELECT coalesce(max(batch), 0) + 1 FROM sends", [])?)
}

/// `batch`: its number and how many reports went out in it.
pub fn add_send(c: &Connection, report: i64, at: i64, how: &str, batch: (i64, usize), fields: &Fields) -> Out<()> {
    c.execute(
        "INSERT INTO sends (report_id, at, how, batch, batch_size, fields) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![report, at, how, batch.0, batch.1 as i64, Value::Object(fields.clone()).to_string()],
    )?;
    Ok(())
}

pub fn ever_sent(c: &Connection, ship: i64) -> Out<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM sends s JOIN reports r ON r.id = s.report_id WHERE r.ship_id = ?1 AND r.deleted_at IS NULL)";
    Ok(db::count(c, sql, [ship])? > 0)
}

/// What went out together.
#[derive(Debug, Clone, PartialEq)]
pub struct Sent {
    pub at: i64,
    pub how: String,
    /// Those still here, in time, and their first and last day.
    pub ids: Vec<i64>,
    pub from: Option<String>,
    pub to: Option<String>,
    /// How many of them were changed since.
    pub changed: usize,
    /// How many are deleted.
    pub gone: usize,
}

/// The sendings of a ship since `after`, the latest first.
pub fn past_sends(c: &Connection, ship: i64, after: i64) -> Out<Vec<Sent>> {
    let sql = "SELECT s.batch, s.batch_size, s.at, s.how, s.fields, r.id, r.base_day, r.fields, r.deleted_at IS NULL
               FROM sends s CROSS JOIN reports r ON r.id = s.report_id WHERE s.at >= ?1 AND r.ship_id = ?2 ORDER BY s.at DESC, s.batch DESC, r.base_at IS NULL, r.base_at, r.id";
    let mut stmt = c.prepare_cached(sql)?;
    let mut rows = stmt.query((after, ship))?;
    let mut out: Vec<Sent> = vec![];
    let mut last = None;
    while let Some(row) = rows.next()? {
        let batch: i64 = row.get(0)?;
        if last != Some(batch) {
            last = Some(batch);
            out.push(Sent { at: row.get(2)?, how: row.get(3)?, ids: vec![], from: None, to: None, changed: 0, gone: row.get::<_, i64>(1)? as usize });
        }
        let Some(s) = out.last_mut().filter(|_| row.get(8).unwrap_or(false)) else { continue };
        s.ids.push(row.get(5)?);
        s.gone = s.gone.saturating_sub(1);
        if let Some(day) = row.get::<_, Option<String>>(6)? {
            s.from = Some(s.from.take().map_or(day.clone(), |f| f.min(day.clone())));
            s.to = Some(s.to.take().map_or(day.clone(), |t| t.max(day)));
        }
        let (sent, now): (String, String) = (row.get(4)?, row.get(7)?);
        let read = |t: &str| plugin_kit::serde_json::from_str::<Value>(t).unwrap_or_default();
        s.changed += usize::from(sent != now && read(&sent) != read(&now));
    }
    Ok(out)
}

pub fn mark_sent(c: &Connection, ids: &[i64], how: &str) -> Out<usize> {
    let how = if how == "file" { "file" } else { "text" };
    let (batch, now) = (next_batch(c)?, plugin_kit::now_ms());
    for id in ids {
        let (_, r) = writable(c, *id)?;
        add_send(c, *id, now, how, (batch, ids.len()), &r.fields)?;
        // The first one and the latest stay.
        c.execute(
            "DELETE FROM sends WHERE report_id = ?1 AND id <> (SELECT min(id) FROM sends WHERE report_id = ?1)
             AND id NOT IN (SELECT id FROM sends WHERE report_id = ?1 ORDER BY id DESC LIMIT ?2)",
            (id, MOST_SENDS - 1),
        )?;
        c.execute("UPDATE reports SET status = 'sent' WHERE id = ?1", [id])?;
    }
    db::bump(c)?;
    Ok(ids.len())
}

type Came<'a> = &'a (String, String, Vec<u8>);

/// Attachments that came with a report and are not here yet, and the names of those still to come. The same name and size is the same file.
pub fn attached<'a>(c: &Connection, report: Option<i64>, x: &'a bundle::Item) -> Out<(Vec<Came<'a>>, Vec<String>)> {
    let mut here: Vec<(String, i64)> = report.map_or(Ok(vec![]), |id| files(c, id))?.into_iter().map(|f| (f.name, f.size)).collect();
    let take = |all: &mut Vec<(String, i64)>, name: &str, size: i64| all.iter().position(|f| f.0 == name && f.1 == size).map(|i| all.swap_remove(i)).is_some();
    let mut came: Vec<(String, i64)> = x.files.iter().map(|f| (f.0.clone(), f.2.len() as i64)).collect();
    let mut late = vec![];
    let mut known = here.clone();
    for (name, size) in &x.listed {
        if !take(&mut came, name, *size) && !take(&mut known, name, *size) {
            late.push(name.clone());
        }
    }
    let fresh = x.files.iter().filter(|f| !take(&mut here, &f.0, f.2.len() as i64)).collect();
    Ok((fresh, late))
}

/// What is here stays: a report may come again without its attachments.
fn keep_attached(c: &Connection, report: i64, x: &bundle::Item) -> Out<()> {
    for (name, _, bytes) in attached(c, Some(report), x)?.0 {
        put_file(c, report, name, bytes)?;
    }
    Ok(())
}

/// Keeps a report that came from a ship. `replace` is the report it takes the place of, deleted or not.
/// Read out of words (no uuid), it only brings the values it has. The count of edits goes up on an own ship only: it tells the reader ashore of a change.
pub fn put_received(c: &Connection, ship: i64, x: &bundle::Item, replace: Option<i64>) -> Out<i64> {
    let mut to = data::ship(c, ship)?;
    let known: Option<i64> = db::one(c, "SELECT id FROM reports WHERE uuid = ?1", [&x.uuid], |r| r.get(0))?;
    let now = plugin_kit::now_ms();
    if let Some(id) = known {
        // Only attachments that came later: the report stays as it is.
        let r = data::report(c, id)?;
        if r.deleted_at.is_none() && (r.ship_id, r.edits) == (ship, x.edits) && r.fields == x.fields && !attached(c, known, x)?.0.is_empty() {
            keep_attached(c, id, x)?;
            db::bump(c)?;
            return Ok(id);
        }
    }
    let mut r = match replace.or(known) {
        Some(id) => {
            if known.is_some_and(|k| k != id) {
                return Err(user("error.changed"));
            }
            data::report(c, id)?
        }
        None => {
            let mut r = blank(c, &to, x.kind)?;
            r.auto.clear();
            r
        }
    };
    let is_new = r.id == UNSAVED;
    if r.kind != x.kind {
        return Err(user("error.failed"));
    }
    if x.uuid.is_empty() && !is_new {
        r.auto.retain(|k| !x.fields.contains_key(k));
        let was = r.fields.clone();
        r.fields.extend(x.fields.clone());
        if r.fields != was {
            r.edits += i64::from(to.own);
            if r.status == "sent" {
                r.status = "changed".into();
            }
        }
    } else {
        r.fields = x.fields.clone();
        r.auto.clear();
        r.edits = x.edits.max(1);
        r.status = "got".into();
        r.received_at = Some(now);
    }
    r.ship_id = ship;
    (r.changed_at, r.deleted_at) = (now, None);
    if !x.uuid.is_empty() {
        r.uuid = x.uuid.clone();
    }
    rebase(&mut r);
    if to.company.is_empty() && !x.company.is_empty() {
        to.company = x.company.clone();
        c.execute("UPDATE ships SET company = ?2 WHERE id = ?1", (ship, &to.company))?;
    }
    if !x.number.is_empty() {
        r.number = x.number.clone();
    } else if is_new {
        r.number = number::next(c, &to, (r.base_at.unwrap_or_else(now_min) + r.offset()).div_euclid(DAY))?;
    }
    put(c, &mut r)?;
    let fuels = calc::fuels(&to, &[&r]);
    if fuels != to.fuels {
        c.execute("UPDATE ships SET fuels = ?2 WHERE id = ?1", (ship, json!(fuels).to_string()))?;
    }
    keep_attached(c, r.id, x)?;
    Ok(r.id)
}

// ---------- files ----------
/// Where the plugin keeps its files: the folder of its database.
pub fn data_dir(c: &Connection) -> PathBuf {
    let db = c.path().map(PathBuf::from).unwrap_or_default();
    plugin_kit::app_env("PLUGIN_DATA").map_or_else(|| db.parent().map(Path::to_path_buf).unwrap_or_default(), PathBuf::from)
}

pub fn mime_of(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some(("image/png", "png")),
        [0xff, 0xd8, 0xff, ..] => Some(("image/jpeg", "jpg")),
        [b'%', b'P', b'D', b'F', ..] => Some(("application/pdf", "pdf")),
        _ => None,
    }
}

pub fn add_file(c: &Connection, report: i64, name: &str, bytes: &[u8]) -> Out<i64> {
    mime_of(bytes).ok_or_else(|| user("error.file_kind"))?;
    if db::count(c, "SELECT count(*) FROM files WHERE report_id = ?1", [report])? >= MOST_FILES {
        return Err(user("error.attach_many"));
    }
    put_file(c, report, name, bytes)
}

/// What a file is called, without a folder.
pub fn plain_name(name: &str) -> String {
    let name: String = name.rsplit(['/', '\\']).next().unwrap_or_default().chars().filter(|c| !c.is_control()).take(120).collect();
    name.trim().to_string()
}

fn put_file(c: &Connection, report: i64, name: &str, bytes: &[u8]) -> Out<i64> {
    let (mime, end) = mime_of(bytes).ok_or_else(|| user("error.file_kind"))?;
    if bytes.len() > FILE_MAX {
        return Err(user("error.attach_big"));
    }
    let name = Some(plain_name(name)).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("file.{end}"));
    let path = format!("files/{}.{end}", plugin_kit::unique());
    let full = data_dir(c).join(&path);
    let kept = std::fs::create_dir_all(full.parent().unwrap_or(&full)).and_then(|()| std::fs::write(&full, bytes));
    if let Err(e) = kept {
        eprintln!("file: {e}");
        return Err(user("error.storage"));
    }
    c.execute("INSERT INTO files (report_id, name, mime, size, path) VALUES (?1, ?2, ?3, ?4, ?5)", params![report, name, mime, bytes.len() as i64, path])?;
    let id = c.last_insert_rowid();
    db::bump(c)?;
    Ok(id)
}

pub struct File {
    pub id: i64,
    pub report: i64,
    pub name: String,
    pub mime: String,
    pub size: i64,
    pub path: String,
}

const FILE: &str = "SELECT id, report_id, name, mime, size, path FROM files";

fn file_row(r: &plugin_kit::rusqlite::Row) -> plugin_kit::rusqlite::Result<File> {
    Ok(File { id: r.get(0)?, report: r.get(1)?, name: r.get(2)?, mime: r.get(3)?, size: r.get(4)?, path: r.get(5)? })
}

pub fn files(c: &Connection, report: i64) -> Out<Vec<File>> {
    Ok(db::all(c, &format!("{FILE} WHERE report_id = ?1 ORDER BY id"), [report], file_row)?)
}

pub fn file(c: &Connection, id: i64) -> Out<File> {
    db::one(c, &format!("{FILE} WHERE id = ?1"), [id], file_row)?.ok_or_else(|| user("error.gone"))
}

pub fn file_bytes(c: &Connection, f: &File) -> Out<Vec<u8>> {
    std::fs::read(data_dir(c).join(&f.path)).map_err(|_| user("error.gone"))
}

/// The answer is the file nothing needs any more.
pub fn remove_file(c: &Connection, id: i64) -> Out<String> {
    let f = file(c, id)?;
    writable(c, f.report)?;
    c.execute("DELETE FROM files WHERE id = ?1", [id])?;
    db::bump(c)?;
    Ok(f.path)
}

pub fn remove_files(c: &Connection, paths: &[String]) {
    let dir = data_dir(c);
    for p in paths {
        let _ = std::fs::remove_file(dir.join(p));
    }
}

// ---------- templates ----------
#[derive(Debug, Clone, Hash)]
pub struct Template {
    pub id: i64,
    pub name: String,
    pub subject: String,
    pub body: String,
    /// Ships that use it.
    pub used: i64,
}

const TEMPLATE: &str = "SELECT t.id, t.name, t.subject, t.body, (SELECT count(*) FROM ships s WHERE s.template_id = t.id) FROM templates t";

fn template_row(r: &plugin_kit::rusqlite::Row) -> plugin_kit::rusqlite::Result<Template> {
    Ok(Template { id: r.get(0)?, name: r.get(1)?, subject: r.get(2)?, body: r.get(3)?, used: r.get(4)? })
}

impl Template {
    pub fn json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "subject": self.subject, "body": self.body, "used": self.used })
    }
}

pub fn templates(c: &Connection) -> Out<Vec<Template>> {
    Ok(db::all(c, &format!("{TEMPLATE} ORDER BY t.name, t.id"), [], template_row)?)
}

pub fn template(c: &Connection, id: i64) -> Out<Template> {
    db::one(c, &format!("{TEMPLATE} WHERE t.id = ?1"), [id], template_row)?.ok_or_else(|| user("error.gone"))
}

/// `args`: `{ id, name, subject, body, from }`. Texts that are not there stay as they are.
pub fn save_template(c: &Connection, args: &Value) -> Out<(Template, Map<String, Value>)> {
    let id = args["id"].as_i64();
    let was = match id {
        Some(id) => template(c, id)?,
        None => Template { id: 0, name: String::new(), subject: String::new(), body: String::new(), used: 0 },
    };
    let mut now = was.clone();
    let mut conflicts = Map::new();
    for (key, stored, to) in [("name", &was.name, &mut now.name), ("subject", &was.subject, &mut now.subject), ("body", &was.body, &mut now.body)] {
        let Some(new) = args[key].as_str().map(|t| if key == "body" { t.trim_end() } else { t.trim() }) else { continue };
        let moved = id.is_some() && args["from"][key].as_str().is_some_and(|f| f != stored.as_str());
        if moved && new != stored.as_str() {
            conflicts.insert(key.into(), json!(stored));
        } else {
            *to = new.to_string();
        }
    }
    if now.name.is_empty() || now.name.chars().count() > 60 {
        return Err(user("bad.template_name"));
    }
    if now.body.chars().count() > 20_000 || now.subject.chars().count() > 500 {
        return Err(user("bad.text"));
    }
    if !crate::mail::unknown(&now.subject, &now.body).is_empty() {
        return Err(user("bad.template_field"));
    }
    let id = match id {
        Some(id) => {
            c.execute("UPDATE templates SET name = ?2, subject = ?3, body = ?4 WHERE id = ?1", (id, &now.name, &now.subject, &now.body))?;
            id
        }
        None => {
            if db::count(c, "SELECT count(*) FROM templates", [])? >= MOST_TEMPLATES {
                return Err(user("error.too_many"));
            }
            c.execute("INSERT INTO templates (name, subject, body) VALUES (?1, ?2, ?3)", (&now.name, &now.subject, &now.body))?;
            c.last_insert_rowid()
        }
    };
    db::bump(c)?;
    Ok((template(c, id)?, conflicts))
}

pub fn delete_template(c: &Connection, id: i64) -> Out<()> {
    template(c, id)?;
    c.execute("DELETE FROM templates WHERE id = ?1", [id])?;
    db::bump(c)?;
    Ok(())
}
