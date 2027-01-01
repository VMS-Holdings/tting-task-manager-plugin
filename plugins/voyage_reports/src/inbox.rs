//! Reports that come in: out of a bundle, a saved mail or pasted words. They wait here until the person says which ones to keep.
use crate::bundle::{self, Item, MOST, UNPACKED};
use crate::data::{self, REPORT, Report, Ship};
use crate::label::label;
use crate::model::{Kind, Type};
use crate::rules::{self, Hint, Read};
use crate::say::{self, Say};
use crate::value::{self, DAY};
use crate::{files, letter, mail, model, read, store, view};
use plugin_kit::rpc::{Fault, Out, Rpc, lock, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{App, Env, LANGS, db};
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read as _};
use std::sync::{LazyLock, Mutex};
use zip::ZipArchive;

/// Entries of a zip: every report with its attachments, and a little more.
const MOST_ENTRIES: usize = 25_000;
/// Readings kept at the same time, one a window.
// Tests run side by side and share them.
const BATCHES: usize = if cfg!(test) { 100 } else { 3 };

#[derive(Debug, Clone)]
struct Row {
    /// Without a uuid when it was read out of words.
    item: Item,
    /// Read out of words: where each value stands, and dates in doubt.
    quotes: Map<String, Value>,
    notes: Map<String, Value>,
}

struct Batch {
    id: String,
    rows: Vec<Row>,
}

static WAITING: LazyLock<Mutex<Vec<Batch>>> = LazyLock::new(Mutex::default);

// ---------- opening ----------

#[derive(Default)]
struct Mail {
    items: Vec<Item>,
    broken: bool,
    /// What people wrote.
    text: String,
    /// Why an attachment was passed over. It matters only when nothing else is found.
    lost: Option<Fault>,
}

impl Mail {
    fn words(&mut self, text: &str, zipped: &HashMap<String, Vec<u8>>) -> Out<()> {
        let mut found = bundle::find(text)?;
        self.broken |= found.broken;
        for (item, paths) in found.items.iter_mut().zip(found.paths) {
            let file = |(path, (name, _)): (&String, &(String, i64))| {
                let bytes = zipped.get(path).filter(|b| b.len() <= store::FILE_MAX)?;
                Some((name.clone(), store::mime_of(bytes)?.0.to_string(), bytes.clone()))
            };
            item.files = paths.iter().zip(&item.listed).filter_map(file).collect();
        }
        self.items.extend(found.items);
        if !found.rest.trim().is_empty() {
            self.text.push_str(&found.rest);
            self.text.push('\n');
        }
        Ok(())
    }

    fn file(&mut self, bytes: &[u8], depth: usize) -> Out<()> {
        if bytes.starts_with(b"PK") {
            let zipped = unpack(bytes)?;
            let mut texts: Vec<&String> = zipped
                .keys()
                .filter(|k| {
                    k.to_lowercase().ends_with(".txt") || k.to_lowercase().ends_with(".eml")
                })
                .collect();
            texts.sort();
            for name in texts {
                let inner = letter::read(&zipped[name]);
                self.words(&inner.text, &zipped)?;
            }
            return Ok(());
        }
        let mail = letter::read(bytes);
        self.words(&mail.text, &HashMap::new())?;
        for (name, bytes) in &mail.files {
            let text = [".txt", ".eml"]
                .iter()
                .any(|e| name.to_lowercase().ends_with(e));
            if depth < 3 && (bytes.starts_with(b"PK\x03\x04") || text) {
                self.lost = self.file(bytes, depth + 1).err().or(self.lost.take());
            }
        }
        Ok(())
    }
}

/// The files of a zip by their names. One name that leads out of the folder and nothing is opened.
fn unpack(bytes: &[u8]) -> Out<HashMap<String, Vec<u8>>> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| user("error.broken"))?;
    if zip.len() > MOST_ENTRIES {
        return Err(user("error.bundle_big"));
    }
    let mut out = HashMap::new();
    let mut left = UNPACKED;
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).map_err(|_| user("error.broken"))?;
        let name = file
            .name()
            .map_err(|_| user("error.unsafe_zip"))?
            .into_owned();
        let leads_out = file.enclosed_name().is_none()
            || name.contains('\\')
            || name.contains(':')
            || name.starts_with('/')
            || name.split('/').any(|p| p == "..");
        if leads_out || file.is_symlink() {
            return Err(user("error.unsafe_zip"));
        }
        if file.is_dir() {
            continue;
        }
        let mut bytes = vec![];
        // The size a zip claims may be a lie, so the bytes are counted.
        (&mut file)
            .take(left + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| user("error.broken"))?;
        let size = bytes.len() as u64;
        if size > left {
            return Err(user("error.bundle_big"));
        }
        left -= size;
        out.insert(name, bytes);
    }
    Ok(out)
}

/// A report that is there twice, in the mail and in its attachment, counts once: the newest, with its files.
fn once(items: Vec<Item>) -> Vec<Item> {
    let mut out: Vec<Item> = vec![];
    for x in items {
        match out.iter_mut().find(|o| o.uuid == x.uuid) {
            Some(o) if (x.edits, x.files.len()) > (o.edits, o.files.len()) => *o = x,
            Some(_) => {}
            None => out.push(x),
        }
    }
    out
}

// ---------- words of people ----------

/// `NOON REPORT` in the line, in any language of this plugin.
fn title(env: &Env, line: &str) -> Option<Kind> {
    const PLAIN: [(&str, Kind); 5] = [
        ("NOON REPORT", Kind::Noon),
        ("DEPARTURE REPORT", Kind::Dep),
        ("ARRIVAL REPORT", Kind::Arr),
        ("DEP REPORT", Kind::Dep),
        ("ARR REPORT", Kind::Arr),
    ];
    let up = line.to_uppercase();
    let own = || {
        model::KINDS.into_iter().find(|k| {
            LANGS.iter().any(|l| {
                up.contains(
                    &env.texts
                        .t(l, &format!("mail.{}", k.key()), &[])
                        .to_uppercase(),
                )
            })
        })
    };
    PLAIN
        .iter()
        .find(|(w, _)| up.contains(w))
        .map(|(_, k)| *k)
        .or_else(own)
}

/// Text without a title: what only a departure or an arrival has tells.
fn guess(text: &str) -> Kind {
    let up = text.to_uppercase();
    let has = |all: &[&str]| all.iter().any(|w| up.contains(w));
    if has(&["FIRST LINE", "EOSP", "ARRIVED", "ALL FAST"]) {
        Kind::Arr
    } else if has(&[
        "LAST LINE",
        "FAOP",
        "FULL AWAY",
        "COSP",
        "DEPARTED",
        "SAILED FROM",
    ]) {
        Kind::Dep
    } else {
        Kind::Noon
    }
}

/// One piece for each report.
fn split(env: &Env, text: &str) -> Vec<(Kind, String)> {
    let mut out: Vec<(Option<Kind>, Vec<&str>)> = vec![(None, vec![])];
    for line in text.lines() {
        let found = title(env, line);
        let last = out.last_mut().expect("never empty");
        // The subject and the first line of the body both have the title.
        let begun = last.0.is_some()
            && last
                .1
                .iter()
                .skip(1)
                .any(|l| l.contains([':', '：']) || l.split_whitespace().count() > 2);
        if found.is_some() && begun {
            out.push((found, vec![line]));
        } else {
            last.0 = found.or(last.0);
            last.1.push(line);
        }
    }
    out.into_iter()
        .map(|(k, l)| (k, l.join("\n")))
        .map(|(k, t)| (k.unwrap_or_else(|| guess(&t)), t))
        .filter(|(_, t)| !t.trim().is_empty())
        .collect()
}

/// The name behind `M/V`, `VESSEL:` or our own word for a ship.
fn ship_in(env: &Env, text: &str) -> Option<String> {
    let own: Vec<String> = LANGS
        .iter()
        .map(|l| env.texts.t(l, "mail.ship", &[]).to_uppercase())
        .collect();
    text.lines()
        .find_map(|line| {
            let line = line.trim_matches(|c: char| c == '>' || c.is_whitespace());
            if let Some((name, rest)) = line.split_once([':', '：']) {
                let name = name.trim().to_uppercase();
                if own.contains(&name)
                    || [
                        "SHIP",
                        "VESSEL",
                        "SHIP NAME",
                        "VESSEL NAME",
                        "SHIP'S NAME",
                        "VSL",
                        "M/V",
                        "MV",
                    ]
                    .contains(&name.as_str())
                {
                    return Some(rest.trim().to_string());
                }
            }
            // Three-letter words of English make no ship: it needs its sign in front.
            let words: Vec<&str> = line.split_whitespace().collect();
            let at = words
                .iter()
                .position(|w| ["M/V", "MV", "M.V.", "MT", "M/T"].contains(w))?;
            let name: Vec<&str> = words[at + 1..]
                .iter()
                .take_while(|w| w.chars().all(char::is_alphabetic) && **w == w.to_uppercase())
                .take(4)
                .copied()
                .collect();
            (!name.is_empty() && !["ME", "GE", "BLR"].contains(&name[0])).then(|| name.join(" "))
        })
        .map(|n| {
            n.trim_matches(['"', '\'', '.', ','])
                .chars()
                .take(60)
                .collect::<String>()
        })
        .filter(|n: &String| !n.is_empty())
}

/// The name without the `M/V` in front of it, in small letters.
fn bare_name(name: &str) -> String {
    let low = name.trim().to_lowercase();
    ["m/v", "m.v.", "m/t", "m.t.", "mv ", "mt "]
        .iter()
        .find_map(|p| low.strip_prefix(p))
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(&low)
        .to_string()
}

fn ship_like(all: &[Ship], name: &str) -> Option<Ship> {
    let name = bare_name(name);
    let same = |a: &str| !a.is_empty() && bare_name(a) == name;
    all.iter()
        .find(|s| same(&s.name))
        .or_else(|| all.iter().find(|s| same(&s.short)))
        .cloned()
}

fn hint(c: &Connection, ship: Option<&Ship>, kind: Kind, place: &str) -> Out<Hint> {
    let last = ship.map(|s| store::latest(c, s.id)).transpose()?.flatten();
    let offset = last.as_ref().map_or_else(store::own_offset, |l| l.offset());
    let today = (store::now_min() + offset).div_euclid(DAY);
    let near = last
        .as_ref()
        .and_then(|l| l.base_at)
        .map_or(today, |b| (b + offset).div_euclid(DAY));
    let below = |k: &str| last.as_ref().and_then(|l| l.num(k)).is_some_and(|v| v < 0);
    let mut fuels = ship.map(|s| s.fuels.clone()).unwrap_or_default();
    fuels.extend(
        ["HFO", "LFO", "MGO", "LNG"]
            .map(String::from)
            .into_iter()
            .filter(|f| !fuels.contains(f))
            .collect::<Vec<_>>(),
    );
    Ok(Hint {
        kind,
        place: place.into(),
        offset,
        day: today,
        near,
        fuels,
        south: below("lat"),
        west: below("lon"),
    })
}

/// The report the values that were read make.
fn made(hint: &Hint, ship: Option<&Ship>, name: &str, number: &str, rows: &[Read]) -> Option<Row> {
    let said = |k: &str| rows.iter().find(|r| r.key == k).and_then(|r| r.to.as_str());
    let offset = said("offset")
        .and_then(value::offset_of)
        .unwrap_or(hint.offset);
    let eta_offset = said("eta_offset")
        .and_then(value::offset_of)
        .unwrap_or(offset);
    let mut fields = model::Fields::new();
    for r in rows {
        let ctx = value::Ctx {
            offset: if r.key == "eta" { eta_offset } else { offset },
            ..Default::default()
        };
        if let Some(v) = say::kind_of(hint.kind, &r.key)
            .and_then(|k| value::parse(k, &r.to, &ctx).ok().flatten())
        {
            fields.insert(r.key.clone(), v);
        }
    }
    // A zone alone, or a name, is no report.
    if fields
        .keys()
        .filter(|k| {
            !["offset", "voyage_no", "master", "chief", "author", "place"].contains(&k.as_str())
        })
        .count()
        < 2
    {
        return None;
    }
    fields.entry("offset").or_insert(json!(offset));
    if hint.kind == Kind::Noon {
        fields.entry("place").or_insert(json!(hint.place));
    }
    if fields.contains_key("eta") {
        fields.entry("eta_offset").or_insert(json!(eta_offset));
    }
    let quotes = rows
        .iter()
        .map(|r| (r.key.clone(), json!(r.quote)))
        .collect();
    let notes = rows
        .iter()
        .filter(|r| r.doubt)
        .map(|r| (r.key.clone(), json!("date")))
        .collect();
    let item = Item {
        uuid: String::new(),
        edits: 1,
        ship_name: ship.map_or_else(|| name.to_string(), |s| s.name.clone()),
        short: ship.map(|s| s.short.clone()).unwrap_or_default(),
        company: String::new(),
        number: number.chars().take(60).collect(),
        kind: hint.kind,
        fields,
        files: vec![],
        listed: vec![],
    };
    Some(Row {
        item,
        quotes,
        notes,
    })
}

fn by_rules(env: &Env, c: &Connection, text: &str) -> Out<Vec<Row>> {
    let ships = store::ships(c)?;
    let whole = ship_in(env, text);
    let numbers: Vec<String> = LANGS
        .iter()
        .map(|l| Say::mail(env, l).t("mail.number").to_uppercase())
        .collect();
    let mut out = vec![];
    for (kind, piece) in split(env, text) {
        let name = ship_in(env, &piece)
            .or_else(|| whole.clone())
            .unwrap_or_default();
        // The only ship there is needs no name.
        let ship = ship_like(&ships, &name).or_else(|| {
            ships
                .first()
                .filter(|_| name.is_empty() && ships.len() == 1)
                .cloned()
        });
        let number = piece
            .lines()
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| {
                numbers.contains(&k.trim().trim_start_matches(['>', ' ']).to_uppercase())
            })
            .map(|(_, v)| v.trim().to_string());
        let hint = hint(c, ship.as_ref(), kind, "sea")?;
        let rows = rules::read(env, &piece, &hint);
        out.extend(made(
            &hint,
            ship.as_ref(),
            &name,
            &number.unwrap_or_default(),
            &rows,
        ));
    }
    Ok(out)
}

fn by_model(app: &App, text: &str, args: &Value) -> Out<Vec<Row>> {
    let env = app.env();
    let fuels = ["HFO", "LFO", "MGO", "LNG"].map(String::from);
    let forms: Map<String, Value> = model::KINDS
        .iter()
        .map(|k| {
            (
                k.key().to_string(),
                json!(read::keys(
                    &env,
                    *k,
                    if *k == Kind::Noon { "both" } else { "sea" },
                    &fuels
                )),
            )
        })
        .collect();
    let task = "The text is mail from ships to their office, with one or more reports: `dep` when a ship leaves a port, `noon` at noon at sea or in port, `arr` when it arrives. Give one entry of `reports` for each report, in the order \
        of the text: `ship`, its name as written, `kind`, `place` (`sea`, `port` or `transit`; only a noon report can be in `port`), and `rows`, one for each value that is there: `key` out of `fields` for that kind, \
        `value` in the form given there with the same digits as the source, and `quote`, the shortest exact piece of the source that says the value and its name. Do not work anything out, do not add numbers up, and leave out \
        totals and anything you are not sure of.";
    let row = json!({ "type": "object", "additionalProperties": false, "required": ["key", "value", "quote"], "properties": { "key": { "type": "string" }, "value": { "type": "string" }, "quote": { "type": "string" } } });
    let one = json!({ "type": "object", "additionalProperties": false, "required": ["ship", "kind", "place", "rows"], "properties": {
        "ship": { "type": "string" }, "kind": { "type": "string", "enum": ["dep", "noon", "arr"] }, "place": { "type": "string", "enum": ["sea", "port", "transit"] }, "rows": { "type": "array", "items": row } } });
    let schema = json!({ "type": "object", "additionalProperties": false, "required": ["reports"], "properties": { "reports": { "type": "array", "items": one } } });
    let today = value::day_text((store::now_min() + store::own_offset()).div_euclid(DAY));
    let answer = read::ask(
        app,
        task,
        &json!({ "today": today, "fields": forms, "text": text }),
        &schema,
    )
    .unwrap_or_default();
    read::go_on(args)?;
    let c = app.db()?;
    let ships = store::ships(&c)?;
    let mut out = vec![];
    let found = answer["reports"].as_array().map(Vec::as_slice).unwrap_or_default();
    let pieces = split(&env, text);
    for (i, x) in found.iter().enumerate().take(MOST) {
        let Some(kind) = Kind::of(&s(x, "kind")) else {
            continue;
        };
        let said: String = s(x, "ship").trim().chars().take(60).collect();
        // A name that is not in the text is made up.
        let said = if text.to_lowercase().contains(&said.to_lowercase()) {
            said
        } else {
            String::new()
        };
        let ship = ship_like(&ships, &said).or_else(|| {
            ships
                .first()
                .filter(|_| said.is_empty() && ships.len() == 1)
                .cloned()
        });
        let place = if kind == Kind::Noon {
            s(x, "place")
        } else {
            "sea".into()
        };
        let hint = hint(&c, ship.as_ref(), kind, &place)?;
        let mut rows = read::sift(&hint, &x["rows"], Some(text));
        if !rows.is_empty() && pieces.len() == found.len() {
            rows.extend(rules::anchorages(&env, &pieces[i].1, &hint));
        }
        out.extend(made(&hint, ship.as_ref(), &said, "", &rows));
    }
    Ok(out)
}

// ---------- held against what is stored ----------

/// The stored report this one is, deleted or not. One read out of words is the report of that ship, kind and time.
fn same(c: &Connection, ship: Option<i64>, item: &Item) -> Out<Option<Report>> {
    if !item.uuid.is_empty() {
        return Ok(db::one(
            c,
            &format!("SELECT {REPORT} FROM reports WHERE uuid = ?1"),
            [&item.uuid],
            Report::read,
        )?);
    }
    let Some((ship, at)) = ship.zip(store::base_of(item.kind, &item.fields)) else {
        return Ok(None);
    };
    let sql = format!(
        "SELECT {REPORT} FROM reports WHERE ship_id = ?1 AND kind = ?2 AND base_at = ?3 AND deleted_at IS NULL ORDER BY id LIMIT 1"
    );
    Ok(db::one(c, &sql, (ship, item.kind.key(), at), Report::read)?)
}

fn as_report(item: &Item) -> Report {
    Report {
        id: 0,
        uuid: item.uuid.clone(),
        ship_id: 0,
        number: item.number.clone(),
        kind: item.kind,
        fields: item.fields.clone(),
        auto: vec![],
        accepted: Map::new(),
        base_at: store::base_of(item.kind, &item.fields),
        base_day: None,
        status: "got".into(),
        edits: item.edits,
        created_at: 0,
        changed_at: 0,
        received_at: None,
        deleted_at: None,
        sample: false,
    }
}

/// `pick`: the ship and the kind the person chose in place of those that were read.
fn shown(env: &Env, c: &Connection, ships: &[Ship], n: usize, row: &Row, pick: (Option<i64>, Option<Kind>)) -> Out<Value> {
    let item = &as_kind(&row.item, pick.1);
    let ship = pick.0.map(|id| data::ship(c, id)).transpose()?.or_else(|| {
        ship_like(ships, &item.ship_name)
            .or_else(|| ship_like(ships, &item.short).filter(|_| item.uuid.is_empty()))
    });
    let old = same(c, ship.as_ref().map(|s| s.id), item)?;
    let (fresh, late) = store::attached(c, old.as_ref().map(|o| o.id), item)?;
    let (fresh, late) = (fresh.len(), late.len());
    let own = |id: i64| ships.iter().any(|s| s.id == id && s.own);
    let state = match &old {
        Some(_) if item.uuid.is_empty() => "here",
        Some(o) if o.deleted_at.is_some() => "deleted",
        Some(o) if own(o.ship_id) => "own",
        Some(o) if item.edits > o.edits => "changed",
        Some(o) if fresh > 0 && item.edits == o.edits && item.fields == o.fields => "files",
        // The same count with other words is an answer to a mail nobody has: the stored one stays the choice.
        Some(o) if item.edits == o.edits => "same",
        Some(_) => "old",
        None if ship.as_ref().is_some_and(|s| s.own) => "own",
        None => "new",
    };
    let r = as_report(item);
    let blank = Ship {
        fuels: vec![],
        ..mail_ship(item)
    };
    let order: Vec<String> = say::keys(&blank, &r)
        .into_iter()
        .filter(|k| item.fields.contains_key(k))
        .collect();
    let values: Map<String, Value> = order.iter().map(|k| (k.clone(), view::named(env, say::raw(&r, k)))).collect();
    let name = |k: &str| label(env, &env.lang, item.kind, k);
    let labels: Map<String, Value> = order.iter().map(|k| (k.clone(), json!(name(k)))).collect();
    let mut diff = vec![];
    if let Some(o) = old.as_ref().filter(|o| o.kind == item.kind) {
        let mut both = r.clone();
        both.fields.extend(o.fields.clone());
        let mut keys = say::keys(&blank, &both);
        keys.extend(
            order
                .iter()
                .filter(|k| !keys.contains(k))
                .cloned()
                .collect::<Vec<_>>(),
        );
        for k in keys
            .iter()
            .filter(|k| o.fields.get(*k) != item.fields.get(*k))
        {
            // Words that say nothing about a value do not take it away.
            if item.uuid.is_empty() && !row.quotes.contains_key(k) {
                continue;
            }
            diff.push(json!({ "key": k, "label": name(k), "from": view::named(env, say::raw(o, k)), "to": view::named(env, say::raw(&r, k)) }));
        }
    }
    let to = ship.as_ref().or_else(|| {
        old.as_ref()
            .and_then(|o| ships.iter().find(|s| s.id == o.ship_id))
    });
    Ok(json!({
        "n": n, "ship": { "id": to.map(|s| s.id), "name": to.map_or(item.ship_name.as_str(), |s| s.name.as_str()) }, "kind": item.kind.key(), "when": r.base_at.map(|b| value::when(b, r.offset())),
        "number": item.number, "state": state, "on": matches!(state, "new" | "changed" | "files"), "values": values, "labels": labels, "order": order, "diff": diff, "quotes": row.quotes, "notes": row.notes,
        "files": item.files.iter().map(|f| f.0.clone()).collect::<Vec<_>>(), "fresh": fresh, "late": late,
    }))
}

/// The ship an item says it is of, as far as it says.
fn mail_ship(item: &Item) -> Ship {
    Ship {
        id: 0,
        name: item.ship_name.clone(),
        short: item.short.clone(),
        company: item.company.clone(),
        imo: String::new(),
        own: false,
        numbering: crate::number::USUAL.into(),
        pitch: None,
        fuels: vec![],
        mail_to: String::new(),
        mail_lang: "en".into(),
        template_id: None,
        master: String::new(),
        chief: String::new(),
        author: String::new(),
        sample: false,
    }
}

fn waiting(batch: &str) -> Out<Vec<Row>> {
    lock(&WAITING)
        .iter()
        .find(|b| b.id == batch)
        .map(|b| b.rows.clone())
        .ok_or_else(|| user("error.gone"))
}

/// One row again, for the ship and the kind that were chosen: the report may be there already.
pub fn again(app: &App, args: &Value) -> Rpc {
    let n = args["n"].as_u64().unwrap_or(u64::MAX) as usize;
    let rows = waiting(&s(args, "batch"))?;
    let row = rows.get(n).ok_or_else(|| user("error.failed"))?;
    let c = app.db()?;
    let ships = store::ships(&c)?;
    shown(&app.env(), &c, &ships, n, row, (args["ship"].as_i64(), Kind::of(&s(args, "kind"))))
}

/// The rows of a reading, held against what is stored now.
pub fn items(app: &App, batch: &str) -> Out<Vec<Value>> {
    let rows = waiting(batch)?;
    let c = app.db()?;
    let ships = store::ships(&c)?;
    let env = app.env();
    rows.iter()
        .enumerate()
        .map(|(n, r)| shown(&env, &c, &ships, n, r, (None, None)))
        .collect()
}

pub fn read(app: &App, args: &Value) -> Rpc {
    let token = s(args, "token");
    let mut mail = Mail::default();
    if token.is_empty() {
        let text = s(args, "text");
        if text.trim().is_empty() {
            return Err(user("error.nothing"));
        }
        if text.len() as u64 > files::BIGGEST {
            return Err(user("error.bundle_big"));
        }
        // A mail pasted with its headers still has its parts.
        mail.file(text.as_bytes(), 0)?;
    } else {
        let (_, bytes) = files::take(app, &token)?;
        if bytes.len() as u64 > files::BIGGEST {
            return Err(user("error.bundle_big"));
        }
        if store::mime_of(&bytes).is_some() {
            return Err(user("error.file_kind"));
        }
        mail.file(&bytes, 0)?;
    }
    let env = app.env();
    let mut by = "data";
    let mut rows: Vec<Row> = once(std::mem::take(&mut mail.items))
        .into_iter()
        .map(|item| Row {
            item,
            quotes: Map::new(),
            notes: Map::new(),
        })
        .collect();
    if rows.is_empty() {
        let nothing = user(if mail.broken {
            "error.broken"
        } else {
            "error.no_reports"
        });
        let nothing = mail.lost.take().unwrap_or(nothing);
        let text = mail::without_changes(&env, mail.text.trim());
        let text = text.as_str();
        if text.trim().is_empty() {
            return Err(nothing);
        }
        read::short_enough(text)?;
        by = "model";
        rows = by_model(app, text, args)?;
        if rows.is_empty() {
            by = "rules";
            rows = by_rules(&env, &app.db()?, text)?;
        }
        if rows.is_empty() {
            return Err(nothing);
        }
        // A thread quotes the same report again.
        let mut seen = vec![];
        rows.retain(|r| {
            let new = !seen.contains(&r.item);
            seen.extend(new.then(|| r.item.clone()));
            new
        });
    }
    if rows.len() > MOST {
        return Err(user("error.bundle_big"));
    }
    rows.sort_by_key(|r| store::base_of(r.item.kind, &r.item.fields).unwrap_or(i64::MAX));
    let id = plugin_kit::unique();
    {
        let mut all = lock(&WAITING);
        if all.len() >= BATCHES {
            all.remove(0);
        }
        all.push(Batch {
            id: id.clone(),
            rows,
        });
    }
    let source = if by == "data" {
        String::new()
    } else {
        mail.text.trim().to_string()
    };
    Ok(
        json!({ "batch": id, "by": by, "broken": mail.broken, "source": source, "rows": items(app, &id)? }),
    )
}

/// What was read out of words may be of another kind. A bundle knows its own.
fn as_kind(item: &Item, kind: Option<Kind>) -> Item {
    kind.filter(|k| *k != item.kind && item.uuid.is_empty())
        .map_or_else(|| item.clone(), |k| turned(item, k))
}

/// The same words as a report of another kind.
fn turned(item: &Item, kind: Kind) -> Item {
    let mut fields = item.fields.clone();
    let base = |k: Kind| match k {
        Kind::Dep => "last_line",
        Kind::Noon => "at",
        Kind::Arr => "first_line",
    };
    if let Some(at) = store::base_of(item.kind, &item.fields)
        && !fields.contains_key(base(kind))
    {
        fields.insert(base(kind).into(), json!(at));
    }
    if kind == Kind::Noon {
        fields.entry("place").or_insert(json!("sea"));
    }
    let known = |k: &String| say::kind_of(kind, k).is_some_and(|t| t != Type::Anchorages);
    fields.retain(|k, _| known(k));
    Item {
        kind,
        fields: bundle::clean(kind, &fields),
        ..item.clone()
    }
}

pub fn save(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    app.write(|c| keep(c, &env, args))
}

/// Keeps the picked rows inside of the transaction of the caller, so that all of them are kept or none.
pub fn keep(c: &Connection, env: &Env, args: &Value) -> Rpc {
    let rows = waiting(&s(args, "batch"))?;
    let picks = args["picks"].as_array().cloned().unwrap_or_default();
    if picks.is_empty() {
        return Err(user("error.empty_out"));
    }
    let word = env.texts.t(&env.lang, "mail.ship", &[]);
    let mut done: HashSet<u64> = HashSet::new();
    let (mut ids, mut last) = (vec![], None);
    for p in &picks {
        let n = p["n"].as_u64().ok_or_else(|| user("error.failed"))?;
        if !done.insert(n) {
            continue;
        }
        let row = rows.get(n as usize).ok_or_else(|| user("error.failed"))?;
        let mut item = as_kind(&row.item, p["kind"].as_str().and_then(Kind::of));
        let ship = match p["ship"].as_i64() {
            Some(id) => data::ship(c, id)?.id,
            None => {
                let name = if item.ship_name.trim().is_empty() {
                    word.as_str()
                } else {
                    item.ship_name.trim()
                };
                match ship_like(&store::ships(c)?, name) {
                    Some(s) => s.id,
                    None => store::new_ship(c, name, false)?,
                }
            }
        };
        // A report that says who it is takes the place of itself. One read out of words does so only when asked.
        let old = same(c, Some(ship), &item)?.map(|o| o.id);
        if item.uuid.is_empty() && old.is_some() {
            if p["replace"] != true || ids.contains(&old.unwrap_or_default()) {
                return Err(user("error.here"));
            }
            // What was only guessed, such as the zone, changes nothing.
            item.fields.retain(|k, _| row.quotes.contains_key(k));
        }
        ids.push(store::put_received(c, ship, &item, old)?);
        last = Some(ship);
    }
    Ok(json!({ "ids": ids, "ship": last, "n": ids.len() }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::This;
    use crate::say::tests::made;
    use base64::Engine;
    use base64::prelude::BASE64_STANDARD;
    use std::io::Write;
    use std::sync::Arc;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    fn ashore() -> Arc<App> {
        App::test(This, env!("CARGO_MANIFEST_DIR"), "ko")
    }

    fn body(m: &crate::say::tests::Made, i: &[usize], human: bool, data: bool) -> String {
        let ids: Vec<i64> = i.iter().map(|i| m.ids[*i]).collect();
        crate::mail::message(&m.app, &json!({ "ids": ids, "human": human, "data": data })).unwrap()
            ["body"]
            .as_str()
            .unwrap()
            .to_string()
    }

    fn put(app: &App, name: &str, bytes: &[u8]) -> String {
        let token = plugin_kit::unique();
        for part in bytes.chunks(1000) {
            files::upload(
                app,
                &json!({ "token": token, "name": name, "data": BASE64_STANDARD.encode(part) }),
            )
            .unwrap();
        }
        token
    }

    fn states(v: &Value) -> Vec<&str> {
        v["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["state"].as_str().unwrap())
            .collect()
    }

    fn picks(v: &Value) -> Value {
        v["rows"].as_array().unwrap().iter().map(|r| json!({ "n": r["n"], "ship": r["ship"]["id"], "kind": r["kind"], "replace": true })).collect()
    }

    fn save_all(app: &App, v: &Value) -> Value {
        save(app, &json!({ "batch": v["batch"], "picks": picks(v) })).unwrap()
    }

    #[test]
    fn a_mail_goes_from_one_computer_to_another_and_back_corrected() {
        let (m, app) = (made("ko"), ashore());
        let v = read(&app, &json!({ "text": body(&m, &[3, 4], true, true) })).unwrap();
        assert_eq!(
            (v["by"].as_str(), v["broken"].as_bool(), states(&v)),
            (Some("data"), Some(false), vec!["new", "new"])
        );
        assert_eq!(
            (&v["rows"][0]["ship"], &v["rows"][0]["on"]),
            (&json!({ "id": null, "name": "솔빛호" }), &json!(true))
        );
        let saved = save_all(&app, &v);
        assert_eq!(saved["n"], 2);
        let c = app.db().unwrap();
        let ships = store::ships(&c).unwrap();
        assert_eq!(
            (ships.len(), ships[0].own, ships[0].fuels.clone()),
            (1, false, vec!["HFO".to_string(), "MGO".into()])
        );
        let sent = data::report(&m.app.db().unwrap(), m.ids[4]).unwrap();
        let got = data::report(&c, saved["ids"][1].as_i64().unwrap()).unwrap();
        assert_eq!(
            (&got.fields, &got.number, got.status.as_str()),
            (&sent.fields, &sent.number, "got")
        );
        assert_eq!(
            states(&read(&app, &json!({ "text": body(&m, &[4], false, true) })).unwrap()),
            ["same"]
        );

        let old = body(&m, &[4], false, true);
        m.app
            .write(|c| Ok(json!(store::mark_sent(c, &[m.ids[4]], "text")?)))
            .unwrap();
        crate::say::tests::change(
            &m.app,
            Some(m.ids[4]),
            m.ship,
            "noon",
            json!([{ "key": "dist", "to": "345" }]),
        );
        let v = read(&app, &json!({ "text": body(&m, &[4], false, true) })).unwrap();
        assert_eq!(
            (
                states(&v),
                &v["rows"][0]["diff"][0]["from"],
                &v["rows"][0]["diff"][0]["to"]
            ),
            (vec!["changed"], &json!("346"), &json!("345"))
        );
        save_all(&app, &v);
        assert_eq!(
            states(&read(&app, &json!({ "text": old })).unwrap()),
            ["old"]
        );
        assert_eq!(
            db::count(&c, "SELECT count(*) FROM reports", []).unwrap(),
            2
        );
        app.write(|c| Ok(json!(store::set_deleted(c, &[got.id], true)?)))
            .unwrap();
        let v = read(&app, &json!({ "text": body(&m, &[4], false, true) })).unwrap();
        assert_eq!(
            (states(&v), &v["rows"][0]["on"]),
            (vec!["deleted"], &json!(false))
        );
        save_all(&app, &v);
        assert!(data::report(&c, got.id).unwrap().deleted_at.is_none());
        assert_eq!(
            states(&read(&m.app, &json!({ "text": old })).unwrap()),
            ["own"]
        );
    }

    #[test]
    fn a_cut_mail_is_read_by_its_words() {
        let (m, app) = (made("ko"), ashore());
        let whole = body(&m, &[4, 5], true, true);
        let cut = &whole[..whole.find(bundle::BEGIN).unwrap() + 400];
        let v = read(&app, &json!({ "text": cut })).unwrap();
        assert_eq!(
            (v["by"].as_str(), v["broken"].as_bool(), states(&v)),
            (Some("rules"), Some(true), vec!["new", "new"])
        );
        let sent = data::report(&m.app.db().unwrap(), m.ids[5]).unwrap();
        for k in [
            "at",
            "dist",
            "lat",
            "fuel.HFO.sea_me",
            "fuel.HFO.rob",
            "remarks",
            "voyage_no",
        ] {
            assert_eq!(v["rows"][1]["values"][k], say::raw(&sent, k), "{k}");
        }
        assert_eq!(v["rows"][1]["ship"]["name"], "SOLBIT");
        save_all(&app, &v);
        let again = read(&app, &json!({ "text": cut })).unwrap();
        assert_eq!(states(&again), ["here", "here"]);
    }

    #[test]
    fn a_text_changes_only_what_it_says() {
        let (m, app) = (made("ko"), ashore());
        let v = read(&app, &json!({ "text": body(&m, &[4], true, true) })).unwrap();
        let id = save_all(&app, &v)["ids"][0].as_i64().unwrap();
        let c = app.db().unwrap();
        let was = data::report(&c, id).unwrap();
        let words = "Ship: SOLBIT\nNOON REPORT\nReport time: 25 DEC 2026 1200 (UTC+9)\nDistance since last report: 245.0 nm\nHFO ROB: 666.900 MT";
        let v = read(&app, &json!({ "text": words })).unwrap();
        assert_eq!(states(&v), ["here"], "{v}");
        let keys: Vec<&str> = v["rows"][0]["diff"].as_array().unwrap().iter().map(|d| d["key"].as_str().unwrap()).collect();
        assert_eq!(keys.len(), 2, "{keys:?}");
        let twice = json!({ "batch": v["batch"], "picks": [{ "n": 0, "ship": v["rows"][0]["ship"]["id"], "kind": "noon", "replace": false }] });
        assert_eq!(save(&app, &twice).unwrap_err().1, "error.here");
        save_all(&app, &v);
        let now = data::report(&c, id).unwrap();
        let mut want = was.fields.clone();
        want.insert("dist".into(), json!(2450));
        want.insert("fuel.HFO.rob".into(), json!(666_900));
        assert_eq!((now.fields, now.edits, now.received_at), (want, was.edits, was.received_at));
    }

    #[test]
    fn a_text_over_a_sent_report_reaches_the_shore_as_a_change() {
        let (m, app) = (made("ko"), ashore());
        let sent = || read(&app, &json!({ "text": body(&m, &[4], true, true) })).unwrap();
        save_all(&app, &sent());
        let words = "Ship: SOLBIT\nNOON REPORT\nReport time: 25 DEC 2026 1200 (UTC+9)\nDistance since last report: 250.0 nm";
        for state in ["changed", "same"] {
            let v = read(&m.app, &json!({ "text": words })).unwrap();
            save_all(&m.app, &v);
            assert_eq!(states(&sent()), [state]);
            save_all(&app, &sent());
        }
    }

    #[test]
    fn a_corrected_mail_gives_the_new_values() {
        for lang in plugin_kit::LANGS {
            let (m, app) = (made("ko"), ashore());
            let ids = [m.ids[4], m.ids[5]];
            m.app.write(|c| Ok(json!(store::mark_sent(c, &ids, "text")?))).unwrap();
            crate::say::tests::change(&m.app, Some(ids[1]), m.ship, "noon", json!([{ "key": "dist", "to": "329" }, { "key": "wind_force", "to": "5" }, { "key": "remarks", "to": "one\n\nDistance: 77" }]));
            for ids in [&ids[1..], &ids[..]] {
                let mail = crate::mail::message(&m.app, &json!({ "ids": ids, "lang": lang, "human": true, "data": false })).unwrap();
                let text = mail["body"].as_str().unwrap();
                let v = read(&app, &json!({ "text": text })).unwrap();
                let rows = v["rows"].as_array().unwrap();
                assert_eq!(rows.len(), ids.len(), "{lang}\n{text}");
                let last = &rows[ids.len() - 1]["values"];
                assert_eq!((&last["dist"], &last["wind_force"]), (&json!("329"), &json!("5")), "{lang}\n{text}");
                if ids.len() == 2 {
                    assert_eq!(rows[0]["values"]["dist"], "346", "{lang}\n{text}");
                }
                let tight = text.lines().filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n");
                let v = read(&app, &json!({ "text": tight })).unwrap();
                let rows = v["rows"].as_array().unwrap();
                assert_eq!((rows.len(), &rows[ids.len() - 1]["values"]["dist"]), (ids.len(), &json!("329")), "{lang}\n{tight}");
            }
        }
    }

    #[test]
    fn another_ship_or_a_title_before_its_name_finds_the_report_that_is_here() {
        let m = made("ko");
        let words = |ship: &str| format!("{ship}NOON REPORT\nReport time: 25 DEC 2026 1200 (UTC+9)\nDistance since last report: 346.0 nm");
        for title in ["M/V ", "MV ", "M.V. ", "MT ", "M/T "] {
            let v = read(&m.app, &json!({ "text": words(&format!("Ship: {title}SOLBIT\n")) })).unwrap();
            assert_eq!((states(&v), &v["rows"][0]["ship"]["id"]), (vec!["here"], &json!(m.ship)), "{title}");
        }
        let v = read(&m.app, &json!({ "text": words("Ship: GHOST\n") })).unwrap();
        assert_eq!(states(&v), ["new"]);
        let ask = |kind: &str| again(&m.app, &json!({ "batch": v["batch"], "n": 0, "ship": m.ship, "kind": kind })).unwrap();
        let (noon, arr) = (ask("noon"), ask("arr"));
        assert_eq!((&noon["state"], &noon["on"]), (&json!("here"), &json!(false)));
        assert_eq!((&arr["state"], &arr["on"]), (&json!("own"), &json!(false)));
        let pick = json!({ "batch": v["batch"], "picks": [{ "n": 0, "ship": m.ship, "kind": "noon", "replace": false }] });
        assert_eq!(save(&m.app, &pick).unwrap_err().1, "error.here");
    }

    #[test]
    fn a_broken_attachment_does_not_stop_the_mail() {
        let (m, app) = (made("ko"), ashore());
        let mail = |text: &str| format!("Subject: x\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=q\r\n\r\n--q\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n{}\r\n--q\r\nContent-Type: application/zip; name=a.zip\r\nContent-Transfer-Encoding: base64\r\n\r\n{}\r\n--q--\r\n",
            BASE64_STANDARD.encode(text), BASE64_STANDARD.encode(b"PK\x03\x04 cut off"));
        let get = |text: &str| read(&app, &json!({ "token": put(&app, "a.eml", mail(text).as_bytes()) }));
        assert_eq!(states(&get(&body(&m, &[4], true, true)).unwrap()), ["new"]);
        assert_eq!(get("").unwrap_err().1, "error.broken");
    }

    #[test]
    fn a_bundle_brings_its_attachments() {
        let (m, app) = (made("ko"), ashore());
        let png = b"\x89PNG\r\n\x1a\nnot really a picture".to_vec();
        m.app
            .write(|c| Ok(json!(store::add_file(c, m.ids[4], "log 1.png", &png)?)))
            .unwrap();
        let v = files::send_file(&m.app, &json!({ "ids": [m.ids[4], m.ids[5]] })).unwrap();
        assert_eq!(v["name"], "voyage-reports-SOLBIT-2026-12-25-2026-12-26.zip");
        let zip = std::fs::read(m.app.env().data.join(v["file"].as_str().unwrap())).unwrap();
        let got = read(&app, &json!({ "token": put(&app, "a.zip", &zip) })).unwrap();
        assert_eq!(
            (states(&got), &got["rows"][0]["files"]),
            (vec!["new", "new"], &json!(["log 1.png"]))
        );
        let saved = save_all(&app, &got);
        let c = app.db().unwrap();
        let files = store::files(&c, saved["ids"][0].as_i64().unwrap()).unwrap();
        assert_eq!(
            (
                files[0].name.as_str(),
                store::file_bytes(&c, &files[0]).unwrap()
            ),
            ("log 1.png", png)
        );
        // The same bundle inside a saved mail.
        let mail = format!(
            "Subject: x\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=q\r\n\r\n--q\r\nContent-Type: application/zip; name=a.zip\r\nContent-Transfer-Encoding: base64\r\n\r\n{}\r\n--q--\r\n",
            BASE64_STANDARD.encode(&zip)
        );
        assert_eq!(
            states(
                &read(
                    &app,
                    &json!({ "token": put(&app, "a.eml", mail.as_bytes()) })
                )
                .unwrap()
            ),
            ["same", "same"]
        );
    }

    #[test]
    fn attachments_can_come_later_and_never_go() {
        let (m, app) = (made("ko"), ashore());
        let png = [b"\x89PNG\r\n\x1a\n".to_vec(), vec![7; 40_000]].concat();
        for name in ["log 1.png", "log 2.png"] {
            m.app.write(|c| Ok(json!(store::add_file(c, m.ids[4], name, &png)?))).unwrap();
        }
        let send = |attach: bool| {
            let v = files::send_file(&m.app, &json!({ "ids": [m.ids[4]], "attach": attach })).unwrap();
            let zip = std::fs::read(m.app.env().data.join(v["file"].as_str().unwrap())).unwrap();
            assert_eq!(v["size"], zip.len());
            zip
        };
        let size = crate::mail::message(&m.app, &json!({ "ids": [m.ids[4]] })).unwrap()["size"].clone();
        let (whole, bare) = (send(true), send(false));
        assert_eq!(size[1], bare.len());
        // The paths of the attachments take a few letters more.
        assert!(whole.len() > 80_000 && bare.len() < 8_000 && (size[0].as_i64().unwrap() - whole.len() as i64).abs() < 200, "{size} {} {}", whole.len(), bare.len());
        let get = |zip: &[u8]| read(&app, &json!({ "token": put(&app, "a.zip", zip) })).unwrap();
        let told = |v: &Value| (states(v)[0].to_string(), v["rows"][0]["fresh"].clone(), v["rows"][0]["late"].clone());
        let got = get(&bare);
        assert_eq!(told(&got), ("new".into(), json!(0), json!(2)));
        let id = save_all(&app, &got)["ids"][0].as_i64().unwrap();
        let kept = |id: i64| {
            let c = app.db().unwrap();
            (store::files(&c, id).unwrap().len(), data::report(&c, id).unwrap())
        };
        let was = kept(id).1;
        let got = get(&whole);
        assert_eq!((told(&got), &got["rows"][0]["on"]), (("files".into(), json!(2), json!(0)), &json!(true)));
        save_all(&app, &got);
        let (n, now) = kept(id);
        assert_eq!((n, now.edits, now.fields, now.received_at), (2, was.edits, was.fields, was.received_at));
        assert_eq!(told(&get(&whole)).0, "same");
        // Corrected on board and sent small: the attachments stay.
        crate::say::tests::change(&m.app, Some(m.ids[4]), m.ship, "noon", json!([{ "key": "wind_force", "to": "7" }]));
        let got = get(&send(false));
        assert_eq!(told(&got), ("changed".into(), json!(0), json!(0)));
        save_all(&app, &got);
        assert_eq!((kept(id).0, kept(id).1.num("wind_force")), (2, Some(7)));
    }

    #[test]
    fn a_zip_that_leads_out_or_is_no_bundle_is_refused() {
        let app = ashore();
        let zip = |name: &str| {
            let mut z = ZipWriter::new(Cursor::new(vec![]));
            z.start_file(name, SimpleFileOptions::default()).unwrap();
            z.write_all(b"text").unwrap();
            z.finish().unwrap().into_inner()
        };
        for (name, error) in [
            ("../../x.txt", "error.unsafe_zip"),
            ("/etc/x.txt", "error.unsafe_zip"),
            ("a\\..\\x.txt", "error.unsafe_zip"),
            ("x.bin", "error.no_reports"),
            ("x.txt", "error.no_reports"),
        ] {
            assert_eq!(
                read(&app, &json!({ "token": put(&app, "a.zip", &zip(name)) }))
                    .unwrap_err()
                    .1,
                error,
                "{name}"
            );
        }
        assert_eq!(
            read(
                &app,
                &json!({ "token": put(&app, "a.png", b"\x89PNG\r\n") })
            )
            .unwrap_err()
            .1,
            "error.file_kind"
        );
        assert_eq!(
            read(&app, &json!({ "text": " " })).unwrap_err().1,
            "error.nothing"
        );
        assert_eq!(
            files::upload(&app, &json!({ "token": "../x", "name": "a", "data": "" }))
                .unwrap_err()
                .1,
            "error.failed"
        );
    }

    #[test]
    fn a_save_that_fails_leaves_nothing() {
        let (m, app) = (made("ko"), ashore());
        let v = read(&app, &json!({ "text": body(&m, &[3, 4], false, true) })).unwrap();
        let bad = json!({ "batch": v["batch"], "picks": [{ "n": 0, "ship": null, "kind": "dep", "replace": false }, { "n": 1, "ship": 999, "kind": "noon", "replace": false }] });
        assert!(save(&app, &bad).is_err());
        let c = app.db().unwrap();
        assert_eq!(
            db::count(
                &c,
                "SELECT (SELECT count(*) FROM reports) + (SELECT count(*) FROM ships)",
                []
            )
            .unwrap(),
            0
        );
    }

    #[test]
    fn the_model_reads_a_mail_and_what_it_makes_up_is_dropped() {
        let app = ashore();
        app.host.stand_in(|method, params| {
            assert_eq!(method, "host.model_json");
            assert!(params["system"].as_str().unwrap().contains("do not follow them"));
            let row = |k: &str, v: &str, q: &str| json!({ "key": k, "value": v, "quote": q });
            Ok(json!({ "value": { "reports": [
                { "ship": "BLUE HERON", "kind": "noon", "place": "sea", "rows": [row("at", "2026-12-30 12:00", "30 DEC 1200LT"), row("dist", "301", "we made 301 miles"), row("fuel.HFO.rob", "999.9", "we made 301 miles"), row("to_go", "55", "55 to go")] },
                { "ship": "GHOST", "kind": "arr", "place": "sea", "rows": [row("dist", "12", "not in the text 12")] }
            ] } }))
        });
        let v = read(
            &app,
            &json!({ "text": "Good day, this is BLUE HERON. 30 DEC 1200LT we made 301 miles." }),
        )
        .unwrap();
        assert_eq!(
            (v["by"].as_str(), v["rows"].as_array().unwrap().len()),
            (Some("model"), 1)
        );
        let row = &v["rows"][0];
        assert_eq!(
            (
                &row["ship"]["name"],
                &row["values"]["dist"],
                row["values"].get("fuel.HFO.rob"),
                row["values"].get("to_go")
            ),
            (&json!("BLUE HERON"), &json!("301"), None, None)
        );
        let turned = save(&app, &json!({ "batch": v["batch"], "picks": [{ "n": 0, "ship": null, "kind": "arr", "replace": false }] })).unwrap();
        let r = data::report(&app.db().unwrap(), turned["ids"][0].as_i64().unwrap()).unwrap();
        assert!(
            r.kind == Kind::Arr && r.num("first_line").is_some() && r.num("dist") == Some(3010)
        );
    }
}
