//! A made-up part and six made-up past ones to look around with. Their drawings are in the program itself. They have materials and
//! process templates of their own, so that nothing of the person's mixes with them.
use crate::cost::Fields;
use crate::lines;
use crate::num::CURRENCIES;
use crate::parts;
use crate::{files, rules, setup};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, from_str, json};
use plugin_kit::{Env, db, now_ms};

const DAY: i64 = 86_400_000;
/// The answers given to the reviews of a past part, the first that a review has.
const ANSWERS: [&str; 3] = ["ok", "na", "as_is"];
/// The finding shown as not certain.
const UNSURE: &str = "14";

macro_rules! drawings {
    ($($id:literal),*) => {
        const DRAWINGS: &[(&str, &[u8], &[u8], &[u8], &str)] = &[$((
            $id,
            include_bytes!(concat!("../ui/sample/", $id, ".pdf")),
            include_bytes!(concat!("../ui/sample/", $id, ".png")),
            include_bytes!(concat!("../ui/sample/", $id, "-s.png")),
            include_str!(concat!("../ui/sample/", $id, ".json")),
        )),*];
    };
}
drawings!("br-1042", "br-0977", "br-0978", "sb-0412", "br-1103", "sh-2210", "pn-3308");

pub fn file(id: &str, what: &str) -> Option<&'static [u8]> {
    let (_, pdf, png, small, _) = DRAWINGS.iter().find(|d| d.0 == id)?;
    match what {
        "original" => Some(pdf),
        "1.png" => Some(png),
        "small.png" => Some(small),
        _ => None,
    }
}

/// Prices that are usual for a currency, in 1/10000 of its unit.
struct Prices {
    kg: i64,
    hour: i64,
    coat: i64,
    coat_each: i64,
    bar: i64,
    sheet: i64,
}

fn prices(currency: &str) -> Prices {
    let [kg, hour, coat, coat_each, bar, sheet] = match currency {
        "KRW" => [90_000_000, 600_000_000, 1_500_000_000, 25_000_000, 840_000_000, 960_000_000],
        "JPY" => [10_000_000, 70_000_000, 160_000_000, 2_800_000, 90_000_000, 100_000_000],
        "CNY" => [320_000, 1_800_000, 6_000_000, 100_000, 3_000_000, 3_800_000],
        "EUR" => [60_000, 600_000, 1_100_000, 20_000, 580_000, 650_000],
        "BRL" => [350_000, 1_400_000, 4_500_000, 80_000, 3_200_000, 3_800_000],
        _ => [65_000, 650_000, 1_200_000, 22_500, 620_000, 700_000],
    };
    Prices { kg, hour, coat, coat_each, bar, sheet }
}

/// An operation inside: its text key, then quoted setup and run, then what they really took.
type Timed = (&'static str, i64, i64, Option<(i64, i64)>);

struct Past {
    id: &'static str,
    revision: &'static str,
    name: &'static str,
    material: &'static str,
    process: &'static str,
    sides: [f64; 3],
    days: i64,
    operations: &'static [Timed],
    coated: bool,
    caution: &'static str,
    outcome: &'static str,
}

const MINUTE: i64 = 6000;
/// 1.45 hours.
const PROGRAM: i64 = 87 * MINUTE;
const PROGRAMMED: Timed = ("program", PROGRAM, 0, Some((PROGRAM, 0)));

const PAST: [Past; 6] = [
    Past { id: "br-0977", revision: "B", name: "bracket", material: "al6061", process: "mill", sides: [118.0, 90.0, 70.0], days: 110,
        operations: &[PROGRAMMED, ("mill", 180 * MINUTE, 12 * MINUTE, Some((190 * MINUTE, 14 * MINUTE)))], coated: true, caution: "sample.caution_fillet", outcome: "won" },
    Past { id: "br-0978", revision: "A", name: "bracket_left", material: "al6061", process: "mill", sides: [116.0, 90.0, 70.0], days: 95,
        operations: &[("program", PROGRAM, 0, None), ("mill", 180 * MINUTE, 12 * MINUTE, None)], coated: true, caution: "", outcome: "lost" },
    Past { id: "sb-0412", revision: "A", name: "bracket_steel", material: "sus304", process: "mill", sides: [116.0, 90.0, 70.0], days: 150,
        operations: &[PROGRAMMED, ("mill", 240 * MINUTE, 26 * MINUTE, Some((265 * MINUTE, 31 * MINUTE)))], coated: false, caution: "sample.caution_tap", outcome: "won" },
    Past { id: "br-1103", revision: "C", name: "bracket_sensor", material: "al6061", process: "mill", sides: [110.0, 88.0, 72.0], days: 40,
        operations: &[PROGRAMMED, ("mill", 170 * MINUTE, 11 * MINUTE, Some((175 * MINUTE, 12 * MINUTE)))], coated: true, caution: "", outcome: "won" },
    Past { id: "sh-2210", revision: "A", name: "shaft", material: "s45c", process: "lathe", sides: [210.0, 42.0, 42.0], days: 70,
        operations: &[("lathe", 60 * MINUTE, 9 * MINUTE, Some((55 * MINUTE, 10 * MINUTE)))], coated: false, caution: "", outcome: "won" },
    Past { id: "pn-3308", revision: "A", name: "panel", material: "sus304", process: "sheet", sides: [360.0, 220.0, 20.0], days: 60,
        operations: &[("laser", 20 * MINUTE, 2 * MINUTE, Some((20 * MINUTE, 2 * MINUTE))), ("bend", 30 * MINUTE, MINUTE, Some((40 * MINUTE, MINUTE)))], coated: false, caution: "", outcome: "unknown" },
];

/// Adds the sample once. The answer is the part to open.
pub fn load(c: &Connection, env: &Env) -> Rpc {
    let there: Option<i64> = db::one(c, "SELECT id FROM parts WHERE sample = 1 ORDER BY confirmed_at IS NOT NULL, id LIMIT 1", [], |r| r.get(0))?;
    if let Some(id) = there {
        return Ok(json!({ "part": id }));
    }
    let t = |k: &str| env.texts.t(&env.lang, k, &[]);
    let currency = setup::defaults(c)?["currency"].as_str().filter(|x| CURRENCIES.iter().any(|(code, _)| code == x)).unwrap_or("USD").to_string();
    let money = prices(&currency);
    clear_lists(c)?;
    let stock = |key: &str, family: &str, density: f64, price: i64| -> Out<i64> {
        c.execute("INSERT INTO materials (name, family, density, price_e4, currency, sample) VALUES (?1, ?2, ?3, ?4, ?5, 1)", (t(&format!("seed.material.{key}")), t(&format!("seed.family.{family}")), density, price, &currency))?;
        Ok(c.last_insert_rowid())
    };
    let materials = [("al6061", stock("al6061", "aluminium", 2.7, money.kg)?), ("sus304", stock("sus304", "stainless", 8.0, money.kg)?), ("s45c", stock("s45c", "steel", 7.85, money.kg / 2)?)];
    let inside = |key: &str| json!({ "name": t(&format!("seed.operation.{key}")), "place": lines::INSIDE, "setup_unit": if key == "program" { "h" } else { "m" }, "run_unit": "m", "setup_rate_e4": money.hour, "run_rate_e4": money.hour });
    let process = |key: &str, yield_bp: i64, operations: Vec<Value>| -> Out<i64> {
        let prices = json!([{ "name": t("seed.price_all"), "scope": "all", "mode": "margin", "bp": 0 }]);
        c.execute("INSERT INTO processes (name, yield_bp, operations, prices, currency, sample) VALUES (?1, ?2, ?3, ?4, ?5, 1)", (t(&format!("seed.process.{key}")), yield_bp, json!(operations).to_string(), prices.to_string(), &currency))?;
        Ok(c.last_insert_rowid())
    };
    let processes = [("mill", process("mill", 9500, vec![inside("program"), inside("mill")])?), ("lathe", process("lathe", 9500, vec![inside("lathe")])?), ("sheet", process("sheet", 9500, vec![inside("laser"), inside("bend")])?)];
    let of = |all: &[(&str, i64)], key: &str| all.iter().find(|(k, _)| *k == key).map(|(_, id)| *id).ok_or_else(|| user("error.failed"));
    let now = now_ms();

    for (i, past) in PAST.iter().enumerate() {
        let at = now - past.days * DAY;
        let id = part(c, past.id, past.revision, &t(&format!("sample.{}", past.name)), of(&materials, past.material)?, of(&processes, past.process)?, past.sides, &currency, at)?;
        if past.coated {
            c.execute("UPDATE parts SET finishes = ?2 WHERE id = ?1", (id, json!([t("sample.anodize")]).to_string()))?;
        }
        rules::look(c, env, id)?;
        if i == 0 {
            answer(c, env, id)?;
        }
        material(c, id, past.process, &money)?;
        for (key, setup, run, real) in past.operations {
            let base = json!({ "setup_cs": setup, "run_cs": run, "setup_rate_e4": money.hour, "run_rate_e4": money.hour });
            operation(c, id, &t(&format!("seed.operation.{key}")), lines::INSIDE, &base, *key == "program", *real)?;
        }
        if past.coated {
            operation(c, id, &t("sample.anodize"), lines::OUTSIDE, &json!({ "min_e4": money.coat, "piece_e4": money.coat_each }), false, None)?;
        }
        c.execute("UPDATE price_lines SET bp = 2500 WHERE part_id = ?1", [id])?;
        c.execute("UPDATE parts SET caution = ?2, outcome = ?3 WHERE id = ?1", (id, if past.caution.is_empty() { String::new() } else { t(past.caution) }, past.outcome))?;
        lines::set_has_actual(c, id)?;
        lines::confirm_at(c, &mut parts::must(c, id)?, at)?;
    }

    let id = part(c, "br-1042", "A", &t("sample.bracket"), of(&materials, "al6061")?, of(&processes, "mill")?, [116.0, 90.0, 70.0], &currency, now)?;
    c.execute("UPDATE parts SET finishes = ?2 WHERE id = ?1", (id, json!([t("sample.anodize")]).to_string()))?;
    operation(c, id, &t("seed.operation.mill"), lines::INSIDE, &json!({ "setup_cs": 180 * MINUTE, "run_cs": 0 }), false, None)?;
    suggestions(c, id)?;
    parts::set_status(c, id, "active")?;
    rules::look(c, env, id)?;
    Ok(json!({ "part": id }))
}

#[allow(clippy::too_many_arguments)]
fn part(c: &Connection, drawing: &str, revision: &str, name: &str, material: i64, process: i64, sides: [f64; 3], currency: &str, at: i64) -> Out<i64> {
    let id = parts::insert(c, &json!({}), "drawing", "")?;
    c.execute(
        "UPDATE parts SET sample = 1, currency = ?2, created_at = ?3, yield_bp = 9500, unit = 'mm', drawing_unit = 'mm', quantities = '[1,10,50]', process_id = ?4, process = (SELECT name FROM processes WHERE id = ?4) WHERE id = ?1",
        (id, currency, at, process),
    )?;
    let set = json!({ "number": drawing.to_uppercase(), "revision": revision, "name": name, "material_id": material, "x": sides[0], "y": sides[1], "z": sides[2] });
    parts::set(c, id, &set)?;
    draw(c, id, drawing)?;
    Ok(id)
}

fn draw(c: &Connection, part: i64, id: &str) -> Out<()> {
    let (_, pdf, png, _, about) = DRAWINGS.iter().find(|d| d.0 == id).ok_or_else(|| user("error.failed"))?;
    let about: Value = from_str(about).map_err(|_| user("error.failed"))?;
    let side = |at: usize| png.get(at..at + 4).and_then(|b| b.try_into().ok()).map(u32::from_be_bytes);
    let file = files::add(c, part, &format!("{}.pdf", id.to_uppercase()), "pdf", pdf.len() as i64, 1, &format!("{}{id}", files::SAMPLE), "read")?;
    c.execute("UPDATE files SET way = 'image' WHERE id = ?1", [file])?;
    files::add_page(c, file, 1, &json!({ "w": side(16), "h": side(20), "texts": about["texts"] }), true)?;
    for f in about["findings"].as_array().into_iter().flatten() {
        let proof = if f["text"] == UNSURE { "check" } else { "match" };
        c.execute(
            "INSERT INTO findings (part_id, file_id, page, grp, kind, text, value, box, by, proof) VALUES (?1, ?2, 1, ?3, ?4, ?5, ?6, ?7, 'ai', ?8)",
            (part, file, s(f, "group"), s(f, "kind"), s(f, "text"), f["value"].to_string(), f["box"].to_string(), proof),
        )?;
    }
    Ok(())
}

/// The name on the drawing is still open, to show what a suggestion looks like.
fn suggestions(c: &Connection, part: i64) -> Out<()> {
    for (field, text, state) in [("number", None, "accepted"), ("revision", None, "accepted"), ("material", None, "accepted"), ("name", None, "open"), ("x", Some("116"), "accepted"), ("y", Some("90"), "accepted"), ("z", Some("70"), "accepted")] {
        c.execute(
            "INSERT INTO suggestions (part_id, field, value, state, finding_id) SELECT part_id, ?2, text, ?4, id FROM findings WHERE part_id = ?1 AND CASE WHEN ?3 IS NULL THEN kind = ?2 ELSE kind = 'dimension' AND text = ?3 END ORDER BY id LIMIT 1",
            (part, field, text, state),
        )?;
    }
    Ok(())
}

fn material(c: &Connection, part: i64, process: &str, money: &Prices) -> Out<()> {
    let p = parts::must(c, part)?;
    let (method, base) = match process {
        "lathe" => ("bar", json!({ "bar_length": 3000, "grip": 100, "kerf": 3, "facing": 2, "bar_e4": money.bar })),
        "sheet" => ("sheet", json!({ "sheet_l": 2438, "sheet_w": 1219, "gap": 3, "sheet_e4": money.sheet })),
        _ => {
            let stock = p.material_id.map(|id| setup::stock(c, id)).transpose()?.flatten().ok_or_else(|| user("error.failed"))?;
            let mut base = json!({ "allowance": 6, "per": "kg" });
            for (k, v) in stock.fields(&p.currency) {
                base[k] = v;
            }
            ("block", base)
        }
    };
    lines::put_new(c, part, &p.material, method, fields(&base), json!({ "kind": "materials" })).map(|_| ())
}

fn fields(v: &Value) -> Fields {
    v.as_object().cloned().unwrap_or_default()
}

fn operation(c: &Connection, part: i64, name: &str, place: &str, base: &Value, hours: bool, real: Option<(i64, i64)>) -> Out<()> {
    let id = lines::put_new(c, part, name, place, fields(base), json!({ "kind": "person" }))?;
    let (setup, run) = real.unzip();
    c.execute("UPDATE operations SET setup_unit = ?2, actual_setup_cs = ?3, actual_run_cs = ?4 WHERE id = ?1", (id, if hours { "h" } else { "m" }, setup, run))?;
    Ok(())
}

/// So that the reviews of the open part show how one like it was handled.
fn answer(c: &Connection, env: &Env, part: i64) -> Out<()> {
    for r in rules::reviews(c, part)?.iter().filter(|r| r["state"] == "open") {
        let keys: Vec<&str> = r["answers"].as_array().into_iter().flatten().filter_map(|a| a["key"].as_str()).collect();
        if let Some(key) = ANSWERS.iter().find(|k| keys.contains(k)) {
            rules::answer(c, env, &json!({ "id": r["id"], "rev": r["rev"], "key": key }))?;
        }
    }
    Ok(())
}

fn clear_lists(c: &Connection) -> Out<()> {
    c.execute("DELETE FROM processes WHERE sample = 1", [])?;
    c.execute("DELETE FROM materials WHERE sample = 1", [])?;
    Ok(())
}

/// Removes only what is made up. Gives the folders of drawings the person added to it.
pub fn clear(c: &Connection) -> Out<Vec<String>> {
    let ids: Vec<i64> = db::all(c, "SELECT id FROM parts WHERE sample = 1", [], |r| r.get(0))?;
    let mut folders = vec![];
    for id in ids {
        folders.extend(files::folders(c, id)?);
        c.execute("DELETE FROM parts WHERE id = ?1", [id])?;
    }
    clear_lists(c)?;
    db::bump(c)?;
    Ok(folders)
}
