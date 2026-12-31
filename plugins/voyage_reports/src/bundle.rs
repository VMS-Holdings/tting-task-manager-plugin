//! Reports as a block of letters that travels inside a mail.
//!
//! ```text
//! -----BEGIN VOYAGE REPORTS DATA-----
//! 1 <16 hex digits of the sha256 of the bytes below>
//! <base64 of a zip with one JSON file, 64 letters a line>
//! -----END VOYAGE REPORTS DATA-----
//! ```
use crate::data::{self, Report};
use crate::model::{self, Fields, Kind, Type};
use crate::{say, store, value};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use plugin_kit::rpc::{Fault, Out, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{self, Value, json};
use sha2::{Digest, Sha256};
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const BEGIN: &str = "-----BEGIN VOYAGE REPORTS DATA-----";
pub const END: &str = "-----END VOYAGE REPORTS DATA-----";
const VERSION: u32 = 1;
pub const UNPACKED: u64 = 200 * 1024 * 1024;
pub const MOST: usize = 2000;

/// A report on its way between two computers.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub uuid: String,
    pub edits: i64,
    pub ship_name: String,
    pub short: String,
    pub company: String,
    pub number: String,
    pub kind: Kind,
    pub fields: Fields,
    /// Name, mime, bytes.
    pub files: Vec<(String, String, Vec<u8>)>,
    /// Name and size of every attachment the report has, those that did not come along too.
    pub listed: Vec<(String, i64)>,
}

impl Item {
    /// Without its attachments, but it names them.
    pub fn of(c: &Connection, r: &Report) -> Out<Item> {
        let ship = data::ship(c, r.ship_id)?;
        Ok(Item {
            uuid: r.uuid.clone(),
            edits: r.edits,
            ship_name: ship.name.clone(),
            short: ship.short.clone(),
            company: ship.company.clone(),
            number: r.number.clone(),
            kind: r.kind,
            fields: r.fields.clone(),
            files: vec![],
            listed: store::files(c, r.id)?.into_iter().map(|f| (f.name, f.size)).collect(),
        })
    }
}

pub fn check_sum(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn stuck(e: impl std::fmt::Display) -> Fault {
    eprintln!("files: {e}");
    user("error.storage")
}

pub fn deflated() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)
}

/// `paths`: where the files of each item are in the zip around this block, by the place of the item. Empty in a mail.
pub fn write(items: &[Item], paths: &[Vec<String>]) -> Out<String> {
    let rows: Vec<Value> = items
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let mut v = json!({ "u": x.uuid, "e": x.edits, "s": x.ship_name, "a": x.short, "c": x.company, "n": x.number, "k": x.kind.key(), "f": x.fields });
            if !x.listed.is_empty() {
                let path = |n: usize| paths.get(i).and_then(|p| p.get(n));
                v["x"] = x.listed.iter().enumerate().map(|(n, (name, size))| json!([name, size, path(n)])).collect();
            }
            v
        })
        .collect();
    let mut zip = ZipWriter::new(Cursor::new(vec![]));
    zip.start_file("r", deflated()).map_err(stuck)?;
    zip.write_all(Value::Array(rows).to_string().as_bytes())
        .map_err(stuck)?;
    let bytes = zip.finish().map_err(stuck)?.into_inner();
    let text = BASE64_STANDARD.encode(&bytes);
    let mut out = format!("{BEGIN}\n{VERSION} {}\n", check_sum(&bytes));
    for line in text.as_bytes().chunks(64) {
        out.push_str(&String::from_utf8_lossy(line));
        out.push('\n');
    }
    out.push_str(END);
    Ok(out)
}

/// What the blocks of a text hold, and the text without them.
#[derive(Debug, Default)]
pub struct Found {
    pub items: Vec<Item>,
    /// Where in the zip around it the `listed` files of each item are. Empty: not there.
    pub paths: Vec<Vec<String>>,
    /// A block was cut or changed on its way.
    pub broken: bool,
    /// Whether there was any block.
    pub any: bool,
    pub rest: String,
}

/// Marks that a mail program puts before a line it quotes.
fn unquoted(line: &str) -> &str {
    line.trim_matches(|c: char| c.is_whitespace() || c == '>' || c == '|' || c == '\u{feff}')
}

/// Err only for a block of a newer version.
pub fn find(text: &str) -> Out<Found> {
    let mut out = Found::default();
    let mut rest = text;
    while let Some(at) = rest.find(BEGIN) {
        out.any = true;
        out.rest.push_str(&rest[..at]);
        let after = &rest[at + BEGIN.len()..];
        // A cut block runs into the next one.
        let next = after.find(BEGIN).unwrap_or(after.len());
        let Some(end) = after[..next].find(END) else {
            out.broken = true;
            // What follows a cut may be the words of a person: only what looks like the block goes.
            rest = after.trim_start_matches(|c: char| c != '\n');
            let words = rest
                .split_inclusive('\n')
                .take_while(|l| looks_coded(l))
                .map(str::len)
                .sum::<usize>();
            rest = &rest[words..];
            continue;
        };
        match open(&after[..end]) {
            Ok((items, paths)) => {
                out.items.extend(items);
                out.paths.extend(paths);
            }
            Err(Some(newer)) => return Err(newer),
            Err(None) => out.broken = true,
        }
        rest = &after[end + END.len()..];
    }
    out.rest.push_str(rest);
    if out.items.len() > MOST {
        return Err(user("error.bundle_big"));
    }
    Ok(out)
}

fn looks_coded(line: &str) -> bool {
    let l = unquoted(line);
    l.is_empty()
        || l.split_once(' ')
            .is_some_and(|(v, sum)| v.parse::<u32>().is_ok() && sum.len() == 16)
        || (l.len() >= 40 && !l.contains(' '))
}

type Opened = (Vec<Item>, Vec<Vec<String>>);

/// Err(None): cut or changed.
fn open(block: &str) -> Result<Opened, Option<Fault>> {
    let mut words = block.lines().map(unquoted).flat_map(str::split_whitespace);
    let version: u32 = words.next().and_then(|v| v.parse().ok()).ok_or(None)?;
    if version > VERSION {
        return Err(Some(user("error.newer")));
    }
    let sum = words.next().ok_or(None)?.to_string();
    let coded: String = words.collect();
    let bytes = BASE64_STANDARD.decode(coded).map_err(|_| None)?;
    if check_sum(&bytes) != sum {
        return Err(None);
    }
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| None)?;
    let mut json = vec![];
    zip.by_index(0)
        .map_err(|_| None)?
        .take(UNPACKED + 1)
        .read_to_end(&mut json)
        .map_err(|_| None)?;
    if json.len() as u64 > UNPACKED {
        return Err(Some(user("error.bundle_big")));
    }
    let rows: Vec<Value> = serde_json::from_slice(&json).map_err(|_| None)?;
    let items = rows
        .iter()
        .map(item)
        .collect::<Option<Vec<_>>>()
        .ok_or(None)?;
    let paths = rows
        .iter()
        .map(|r| listed(r).map(|x| x[2].as_str().unwrap_or_default().to_string()).collect())
        .collect();
    Ok((items, paths))
}

fn listed(v: &Value) -> impl Iterator<Item = &Value> {
    v["x"].as_array().into_iter().flatten().take(store::MOST_FILES as usize)
}

fn item(v: &Value) -> Option<Item> {
    let text = |k: &str, max: usize| {
        v[k].as_str()
            .unwrap_or_default()
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(max)
            .collect::<String>()
    };
    let kind = Kind::of(v["k"].as_str()?)?;
    let (uuid, ship_name) = (text("u", 64), text("s", 60));
    if uuid.is_empty() || ship_name.is_empty() {
        return None;
    }
    let fields = clean(kind, v["f"].as_object()?);
    let item = Item {
        uuid,
        edits: v["e"].as_i64()?.max(1),
        ship_name,
        short: text("a", 8),
        company: text("c", 8),
        number: text("n", 120),
        kind,
        fields,
        files: vec![],
        listed: listed(v).map(|x| (store::plain_name(x[0].as_str().unwrap_or_default()), x[1].as_i64().unwrap_or(0))).collect(),
    };
    Some(item)
}

/// Only fields a report of this kind has, with values this computer could have stored itself.
pub fn clean(kind: Kind, fields: &Fields) -> Fields {
    let zone = |k: &str| {
        fields
            .get(k)
            .and_then(Value::as_i64)
            .filter(|o| (-720..=840).contains(o))
    };
    let offset = zone("offset").unwrap_or(0);
    let sane = |t: &Value| t.is_null() || t.as_i64().is_some_and(|t| (0..200_000_000).contains(&t));
    let keep = |k: &String, v: &Value| -> Option<Value> {
        if model::fuel_of(k).is_some_and(|(name, _)| {
            name.is_empty() || name.chars().count() > 20 || name.contains('.')
        }) {
            return None;
        }
        // Far outside of anything a field holds, and safe to take the size of.
        if v.as_i64()
            .is_some_and(|n| !(-1_000_000_000_000..1_000_000_000_000).contains(&n))
        {
            return None;
        }
        let of = say::kind_of(kind, k)?;
        let ok = match of {
            Type::Time => v.is_i64() && sane(v),
            Type::Anchorages => v
                .as_array()?
                .iter()
                .all(|r| sane(&r["down"]) && sane(&r["up"])),
            Type::Text(_) | Type::Long(_) | Type::Pick(_) => v.is_string(),
            _ => true,
        };
        let ctx = value::Ctx {
            offset: if k == "eta" {
                zone("eta_offset").unwrap_or(offset)
            } else {
                offset
            },
            ..Default::default()
        };
        ok.then(|| {
            value::parse(of, &value::text(of, v, ctx.offset), &ctx)
                .ok()
                .flatten()
        })
        .flatten()
    };
    fields
        .iter()
        .filter_map(|(k, v)| Some((k.clone(), keep(k, v)?)))
        .collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn noon() -> Item {
        let fields = json!({
            "voyage_no": "2612", "offset": 480, "at": 29_954_160, "place": "sea", "next_port": { "code": "SGSIN", "name": "Singapore" }, "eta": 29_954_938,
            "eta_offset": 480, "to_go": 1790, "plan_speed": 1380, "lat": 2250, "lon": 63200, "dist": 3280, "hours": 1440, "revs": 114_800,
            "fuel.HFO.sea_me": 26400, "fuel.HFO.sea_ge": 2500, "fuel.HFO.sea_bl": 300, "fuel.HFO.rob": 1_028_600, "fuel.MGO.sea_me": 0, "fuel.MGO.rob": 117_800,
            "wind_dir": "NE", "wind_force": 5, "sea_height": 20, "sea_state": 4, "swell_dir": "NE", "swell_height": 15, "air_temp": 285, "sea_temp": 290, "pressure": 10105,
            "cyl_rob": 123_456, "mesys_rob": 200_000, "gesys_rob": 50_000, "water_rob": 1800, "remarks": "날씨가 좋고 항해에 이상이 없음.", "master": "한서준", "author": "이하늘"
        });
        Item {
            uuid: "7b0c2a54-7b1e-4f0e-9c0f-2f6f6f1f0a11".into(),
            edits: 3,
            ship_name: "솔빛호".into(),
            short: "SOLBIT".into(),
            company: "HAEDAM".into(),
            number: "HAEDAM-SOLBIT-202612-0010".into(),
            kind: Kind::Noon,
            fields: fields.as_object().unwrap().clone(),
            files: vec![],
            listed: vec![],
        }
    }

    #[test]
    fn a_report_survives_a_mail_and_takes_under_2_kb() {
        let block = write(&[noon()], &[]).unwrap();
        assert!(block.len() < 2048, "{}", block.len());
        assert!(block.lines().all(|l| l.len() <= 64));
        let mail = format!("Dear all,\n\n{}\n\nBest regards\nMaster", block);
        assert_eq!(find(&mail).unwrap().items, [noon()]);
        let quoted: String = mail.lines().map(|l| format!("> > {l}\r\n")).collect();
        let found = find(&quoted).unwrap();
        assert_eq!(
            (found.items.as_slice(), found.broken),
            ([noon()].as_slice(), false)
        );
        assert!(
            found.rest.contains("Dear all")
                && found.rest.contains("regards")
                && !found.rest.contains("DATA")
        );
    }

    #[test]
    fn a_cut_or_changed_block_is_broken_and_leaves_the_words() {
        let block = write(&[noon()], &[]).unwrap();
        let cut = format!(
            "DIST 328\n{}\nBest regards, the master of the ship",
            &block[..block.len() / 2]
        );
        let found = find(&cut).unwrap();
        assert!(found.broken && found.any && found.items.is_empty());
        assert!(
            found.rest.contains("DIST 328") && found.rest.contains("Best regards"),
            "{}",
            found.rest
        );
        let letter = block.char_indices().nth(200).unwrap();
        let changed = format!(
            "{}{}{}",
            &block[..letter.0],
            if letter.1 == 'A' { 'B' } else { 'A' },
            &block[letter.0 + 1..]
        );
        assert!(find(&changed).unwrap().broken);
        // The next block of the same text still counts.
        let two = format!("{}\n{block}", &block[..300]);
        let found = find(&two).unwrap();
        assert_eq!((found.items.len(), found.broken), (1, true));
        assert!(!find("no block here").unwrap().any);
    }

    #[test]
    fn a_newer_block_says_so() {
        let block = write(&[noon()], &[]).unwrap().replacen("\n1 ", "\n2 ", 1);
        assert_eq!(find(&block).unwrap_err().1, "error.newer");
    }

    #[test]
    fn fields_this_computer_would_not_store_are_left_out() {
        let bad = json!({ "offset": 480, "dist": -5, "at": i64::MAX, "nothing": 1, "place": "moon", "fuel.HFO.rob": "x", "fuel..rob": 1, "fuel.HFO.sb_me": 1, "lat": 99_999, "to_go": 10,
            "remarks": 5, "eta": "2026" });
        assert_eq!(
            Value::Object(clean(Kind::Noon, bad.as_object().unwrap())),
            json!({ "offset": 480, "to_go": 10 })
        );
        let anchor =
            json!({ "offset": 0, "anchorages": [{ "place": "Outer", "down": 100, "up": null }] });
        assert_eq!(
            Value::Object(clean(Kind::Arr, anchor.as_object().unwrap())),
            anchor
        );
    }
}
