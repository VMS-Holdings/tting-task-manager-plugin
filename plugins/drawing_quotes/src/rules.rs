//! What a person has to decide before the price: rules that a part meets, and what its drawing leaves out.
use crate::finding::{self, nm, parsed};
use crate::scan::{self, Line, norm, squash};
use crate::{files, lines, parts};
use plugin_kit::db::{self, all, count, one};
use plugin_kit::rpc::{Out, lock, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{Env, now_ms};
use regex::{Regex, RegexBuilder};
use std::cell::OnceCell;
use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex};

const RULES: i64 = 200;
const EVIDENCE: usize = 100;
const TEXT_MAX: usize = 160;
const PATTERN_MAX: usize = 300;
const PATTERN_SIZE: usize = 1 << 20;
const MM_PER_IN: f64 = 25.4;
/// Not confirmed, not put away and not given up.
const UNFINISHED: &str = "confirmed_at IS NULL AND archived_at IS NULL AND status IN ('new', 'active', 'hold') AND source <> 'import'";

const NUMBERS: [&str; 10] = ["eq", "ne", "gt", "ge", "lt", "le", "between", "has", "none", "count_ge"];
const WORDS: [&str; 4] = ["eq", "ne", "has", "none"];

#[derive(Clone, Copy, PartialEq)]
enum Sort {
    /// Findings with a length, an angle or a plain number.
    Length,
    Angle,
    Plain,
    /// Findings that are there or not.
    Thing,
    /// The part's own values.
    PartLength,
    Volume,
    Area,
    Percent,
    Quantity,
    Words,
}

const SIGNALS: [(&str, Sort); 34] = [
    ("length", Sort::Length), ("diameter", Sort::Length), ("radius", Sort::Length), ("angle", Sort::Angle),
    ("tol_length", Sort::Length), ("tol_diameter", Sort::Length), ("tol_radius", Sort::Length), ("tol_angle", Sort::Angle), ("tol_gdt", Sort::Length),
    ("fit", Sort::Thing), ("hole", Sort::Length), ("thread", Sort::Length), ("countersink", Sort::Length), ("counterbore", Sort::Length), ("chamfer", Sort::Length),
    ("surface", Sort::Plain), ("gdt", Sort::Length), ("datum", Sort::Thing), ("weld", Sort::Thing), ("bend", Sort::Length),
    ("text", Sort::Words), ("pattern", Sort::Words), ("finish", Sort::Words), ("file", Sort::Thing),
    ("dim_s", Sort::PartLength), ("dim_m", Sort::PartLength), ("dim_l", Sort::PartLength), ("volume", Sort::Volume), ("area", Sort::Area), ("removal", Sort::Percent),
    ("quantity_min", Sort::Quantity), ("quantity_max", Sort::Quantity), ("customer", Sort::Words), ("material", Sort::Words),
];

fn sort_of(see: &str) -> Option<Sort> {
    SIGNALS.iter().find(|x| x.0 == see).map(|x| x.1)
}

fn pattern(text: &str) -> Out<Regex> {
    let made = RegexBuilder::new(text).size_limit(PATTERN_SIZE).dfa_size_limit(PATTERN_SIZE).nest_limit(50).build();
    made.map_err(|_| user("error.bad_pattern"))
}

// --- what a rule may say ---

fn condition(v: &Value) -> Out<Value> {
    let see = v["see"].as_str().unwrap_or_default();
    let sort = sort_of(see).ok_or_else(|| user("error.failed"))?;
    let op = v["op"].as_str().unwrap_or_default();
    let ops: &[&str] = match sort {
        Sort::Words => &WORDS,
        Sort::Thing => &["has", "none", "count_ge"],
        Sort::PartLength | Sort::Volume | Sort::Area | Sort::Percent | Sort::Quantity => &NUMBERS[..9],
        _ => &NUMBERS,
    };
    if !ops.contains(&op) {
        return Err(user("error.failed"));
    }
    let number = |k: &str| v[k].as_f64().filter(|n| n.is_finite() && (0.0..=1e12).contains(n)).ok_or_else(|| user("error.bad_number"));
    let (mut value, mut value2, mut count) = (Value::Null, Value::Null, Value::Null);
    if sort == Sort::Words {
        let text = s(v, "value");
        let blank_means_any = matches!(see, "customer" | "material" | "finish") && matches!(op, "has" | "none");
        if text.is_empty() && !blank_means_any {
            return Err(user("error.nothing"));
        }
        if text.chars().count() > PATTERN_MAX {
            return Err(user("error.too_long"));
        }
        if see == "pattern" {
            pattern(&text)?;
        }
        value = if text.is_empty() { Value::Null } else { json!(text) };
    } else if op == "count_ge" {
        count = json!(v["count"].as_i64().filter(|n| (1..=10_000).contains(n)).ok_or_else(|| user("error.bad_number"))?);
    } else if !matches!(op, "has" | "none") {
        value = json!(number("value")?);
        if op == "between" {
            let (a, b) = (number("value")?, number("value2")?);
            (value, value2) = (json!(a.min(b)), json!(a.max(b)));
        }
    }
    let unit = match sort {
        Sort::Length | Sort::PartLength | Sort::Volume | Sort::Area => json!(if v["unit"] == "in" { "in" } else { "mm" }),
        Sort::Angle => json!("deg"),
        _ => Value::Null,
    };
    Ok(json!({ "see": see, "op": op, "value": value, "value2": value2, "unit": unit, "count": count }))
}

/// The cases as they are kept, or why they cannot be.
fn cases(v: &Value) -> Out<Value> {
    let some = |v: &Value| v.as_array().filter(|a| !a.is_empty()).cloned().ok_or_else(|| user("error.nothing"));
    let list = some(v)?;
    let mut out = Vec::new();
    for case in &list {
        let all = some(&case["all"])?;
        if all.len() > 10 || list.len() > 10 {
            return Err(user("error.too_many"));
        }
        out.push(json!({ "all": all.iter().map(condition).collect::<Out<Vec<_>>>()? }));
    }
    Ok(json!(out))
}

fn within(text: String, most: usize) -> Out<String> {
    if text.chars().count() > most { Err(user("error.too_long")) } else { Ok(text) }
}

fn answers(c: &Connection, v: &Value, before: &Value) -> Out<Value> {
    let list = v.as_array().filter(|a| !a.is_empty()).ok_or_else(|| user("error.nothing"))?;
    if list.len() > 6 {
        return Err(user("error.too_many"));
    }
    let mut out: Vec<Value> = Vec::new();
    for a in list {
        let kind = a["kind"].as_str().filter(|k| matches!(*k, "no_quote" | "assign" | "process" | "add_line" | "named")).ok_or_else(|| user("error.failed"))?;
        let text = within(s(a, "text"), 80)?;
        if text.is_empty() {
            return Err(user("error.need_name"));
        }
        let given = within(s(a, "key"), 40)?;
        let free = |k: &str| !k.is_empty() && !out.iter().any(|o| o["key"] == k);
        let key = if free(&given) { given } else { (1..).map(|n| format!("a{n}")).find(|k| free(k) && !list.iter().any(|a| a["key"] == k.as_str())).unwrap_or_default() };
        let mut made = json!({ "key": key, "kind": kind, "text": text });
        if kind == "process" {
            let process = a["process"].as_i64().unwrap_or(0);
            if count(c, "SELECT count(*) FROM processes WHERE id = ?1", [process])? == 0 {
                return Err(user("error.gone"));
            }
            made["process"] = json!(process);
        }
        if kind == "add_line" {
            made["place"] = json!(if a["place"] == "outside" { "outside" } else { "inside" });
            // The screen sends back what it knows. An answer that stands for each finish stays one as long as its text does.
            let kept = |b: &Value| b["key"] == made["key"] && b["text"] == made["text"] && b["each"] == "finish";
            if a["each"] == "finish" || before.as_array().into_iter().flatten().any(kept) {
                made["each"] = json!("finish");
            }
        }
        out.push(made);
    }
    Ok(json!(out))
}

// --- whether a part meets a rule ---

/// One thing that speaks for a review. `key` is what it means and not where it is kept, so that a second reading of the drawing
/// brings nothing that was not seen before.
#[derive(Debug, Clone, PartialEq)]
struct Proof {
    key: String,
    group: &'static str,
    text: String,
    finding: Option<i64>,
}

impl Proof {
    fn json(&self) -> Value {
        json!({ "key": self.key, "group": self.group, "text": self.text, "finding": self.finding })
    }

    fn own(see: &str, text: String) -> Proof {
        Proof { key: format!("{see}:{text}"), group: "part", text, finding: None }
    }

    fn of(f: &Finding) -> Proof {
        Proof { key: format!("{}:{}", f.kind, squash(&f.text)), group: f.group, text: clip(&f.text), finding: Some(f.id) }
    }
}

fn clip(text: &str) -> String {
    text.chars().take(TEXT_MAX).collect()
}

struct Finding {
    id: i64,
    group: &'static str,
    kind: String,
    text: String,
    by_person: bool,
    page: Option<(i64, i64)>,
    value: Value,
    /// Its lengths are inches.
    inch: bool,
    place: Option<(i64, i64, [f64; 4])>,
}

struct File {
    id: i64,
    name: String,
    reading: bool,
    /// Read to the end.
    read: bool,
    /// Some of it was read, now or before.
    known: bool,
}

struct Facts {
    part: i64,
    found: Vec<Finding>,
    dims: [Option<i64>; 3],
    outer: bool,
    volume: Option<i64>,
    area: Option<i64>,
    quantities: Vec<i64>,
    customer: String,
    material: String,
    family: String,
    unit_set: bool,
    files: Vec<File>,
    lines: OnceCell<Vec<Arc<Vec<Line>>>>,
}

impl Facts {
    /// `None`: nothing is looked at any more, because the part is gone, confirmed or an old record.
    fn of(c: &Connection, part: i64) -> Out<Option<Facts>> {
        let sql = "SELECT dim_s, dim_m, dim_l, volume, area, quantities, customer, material, family, drawing_unit_set, drawing_unit = 'in', x IS NOT NULL AND y IS NOT NULL AND z IS NOT NULL
            FROM parts WHERE id = ?1 AND confirmed_at IS NULL AND source <> 'import'";
        let row = one(c, sql, [part], |r| {
            let facts = Facts {
                part, found: vec![], dims: [r.get(0)?, r.get(1)?, r.get(2)?], outer: r.get(11)?, volume: r.get(3)?, area: r.get(4)?, quantities: vec![],
                customer: r.get(6)?, material: r.get(7)?, family: r.get(8)?, unit_set: r.get(9)?, files: vec![], lines: OnceCell::new(),
            };
            Ok((facts, r.get::<_, String>(5)?, r.get::<_, bool>(10)?))
        })?;
        let Some((mut facts, quantities, drawing_in)) = row else { return Ok(None) };
        facts.quantities = parsed(&quantities)?.as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
        facts.files = all(c, "SELECT id, name, state = 'reading', state = 'read', way IS NOT NULL OR state = 'read' FROM files WHERE part_id = ?1 ORDER BY is_main DESC, id", [part], |r| {
            Ok(File { id: r.get(0)?, name: r.get(1)?, reading: r.get(2)?, read: r.get(3)?, known: r.get(4)? })
        })?;
        for f in finding::of_part(c, part)? {
            let kind = f["kind"].as_str().unwrap_or_default().to_string();
            let page = f["file"].as_i64().zip(f["page"].as_i64());
            let place = page.zip(finding::on_page(&f["box"])).map(|((file, page), b)| (file, page, b));
            facts.found.push(Finding {
                id: f["id"].as_i64().unwrap_or(0), group: finding::group(&kind).unwrap_or("needs"), text: f["text"].as_str().unwrap_or_default().into(),
                inch: f["value"]["unit"].as_str().map_or(drawing_in, |u| u == "in"), value: f["value"].clone(), kind, page, place, by_person: f["by"] == "person",
            });
        }
        Ok(Some(facts))
    }

    /// The text of the drawings. A page without any, such as a scan, has what was found on it, and what a person added counts always.
    fn lines(&self, c: &Connection) -> Out<impl Iterator<Item = &Line>> {
        if self.lines.get().is_none() {
            let mut out = Vec::new();
            let mut written = Vec::new();
            for f in &self.files {
                for (n, lines) in files_lines(c, f.id)? {
                    if !lines.is_empty() {
                        written.push((f.id, n));
                        out.push(lines);
                    }
                }
            }
            let more = self.found.iter().filter(|f| f.by_person || f.page.is_none_or(|p| !written.contains(&p)));
            out.push(Arc::new(more.map(|f| Line::new(&f.text, [0.0; 4], 0.0)).collect()));
            let _ = self.lines.set(out);
        }
        Ok(self.lines.get().into_iter().flatten().flat_map(|l| l.iter()))
    }

    fn kind(&self, kind: &str) -> impl Iterator<Item = &Finding> {
        self.found.iter().filter(move |f| f.kind == kind)
    }

    fn forms(&self, form: &str) -> impl Iterator<Item = &Finding> {
        self.kind("dimension").filter(move |f| f.value["form"] == form)
    }

    /// The findings a signal is about, each with its number: nm, millionths of a degree or millionths.
    fn signal(&self, see: &str) -> Vec<(&Finding, Option<i64>)> {
        let plain = |v: &Value| nm(v, false);
        let field = |kind: &str, k: &str| self.kind(kind).map(|f| (f, nm(&f.value[k], f.inch))).collect::<Vec<_>>();
        let tol = |list: Vec<&'_ Finding>, angle: bool| -> Vec<(&Finding, Option<i64>)> {
            let toleranced = |f: &&Finding| !f.value["tol"].is_null();
            let ids: Vec<i64> = list.into_iter().filter(toleranced).map(|f| f.id).collect();
            self.found.iter().filter(|f| ids.contains(&f.id)).map(|f| (f, small_side(&f.value["tol"], f.inch && !angle))).collect()
        };
        match see {
            "length" | "radius" => self.forms(see).map(|f| (f, nm(&f.value["value"], f.inch))).collect(),
            "diameter" => self.forms(see).map(|f| (f, nm(&f.value["value"], f.inch))).chain(field("hole", "d")).collect(),
            "angle" => self.forms(see).map(|f| (f, plain(&f.value["value"]))).collect(),
            "tol_length" => tol(self.forms("length").collect(), false),
            "tol_diameter" => tol(self.forms("diameter").chain(self.kind("hole")).collect(), false),
            "tol_radius" => tol(self.forms("radius").collect(), false),
            "tol_angle" => tol(self.forms("angle").collect(), true),
            "tol_gdt" | "gdt" => {
                let least = |f: &Finding| f.value["rows"].as_array().into_iter().flatten().filter_map(|r| nm(&r["tol"], f.inch)).min();
                self.kind("gdt").map(|f| (f, least(f))).collect()
            }
            "fit" => self.found.iter().filter(|f| f.value["tol"]["type"] == "fit").map(|f| (f, None)).collect(),
            "hole" | "countersink" | "counterbore" => field(see, "d"),
            "thread" => self.kind(see).map(|f| (f, f.value["grade"].as_str().and_then(scan::thread_size))).collect(),
            "chamfer" => field(see, "a"),
            "bend" => field(see, "r"),
            "surface" => self.kind(see).map(|f| (f, f.value["grade"].as_str().and_then(|g| scan::numbers(g).first().copied()))).collect(),
            _ => self.kind(see).map(|f| (f, None)).collect(),
        }
    }

    /// The finding whose text a piece of the drawing belongs to.
    fn holding(&self, text: &str) -> Option<&Finding> {
        let wanted = squash(text);
        self.found.iter().filter(|f| f.group == "needs").chain(&self.found).find(|f| squash(&f.text).contains(&wanted))
    }
}

/// The lines of the pages that are read. Putting them together takes longer than all the rules, so they are kept by what is written
/// on the page: another text is another key.
fn files_lines(c: &Connection, file: i64) -> Out<Vec<(i64, Arc<Vec<Line>>)>> {
    type Kept = Vec<((u64, usize, u64), Arc<Vec<Line>>)>;
    static KEPT: Mutex<Kept> = Mutex::new(Vec::new());
    const PAGES: usize = 60;
    let rows = all(c, "SELECT n, w, h, texts FROM pages WHERE file_id = ?1 AND n <= ?2 ORDER BY n", [file, crate::read::PAGES], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?, r.get::<_, f64>(2)?, r.get::<_, String>(3)?))
    })?;
    let mut out = Vec::new();
    for (n, w, h, texts) in rows {
        let wide = if h > 0.0 { w / h } else { 1.0 };
        let mut hash = DefaultHasher::new();
        texts.hash(&mut hash);
        let key = (hash.finish(), texts.len(), wide.to_bits());
        let known = {
            let mut kept = lock(&KEPT);
            kept.iter().position(|k| k.0 == key).map(|i| {
                let hit = kept.remove(i);
                kept.push(hit);
                kept[kept.len() - 1].1.clone()
            })
        };
        let lines = match known {
            Some(lines) => lines,
            None => {
                let lines = Arc::new(scan::lines(&files::texts(c, file, n)?, wide));
                let mut kept = lock(&KEPT);
                kept.push((key, lines.clone()));
                let over = kept.len().saturating_sub(PAGES);
                kept.drain(..over);
                lines
            }
        };
        out.push((n, lines));
    }
    Ok(out)
}

/// The tighter side of a tolerance. Limits count half of what lies between them. A fit and a mere maximum have no number.
fn small_side(tol: &Value, inch: bool) -> Option<i64> {
    let (up, down) = (nm(&tol["up"], inch)?, nm(&tol["down"], inch)?);
    match tol["type"].as_str()? {
        "limit" => Some((up - down) / 2),
        "pm" | "sep" => Some(match (up, down) { (0, d) => d, (u, 0) => u, (u, d) => u.min(d) }),
        _ => None,
    }
}

fn compare(op: &str, n: i64, a: i64, b: i64) -> bool {
    match op {
        "eq" => n == a,
        "ne" => n != a,
        "gt" => n > a,
        "ge" => n >= a,
        "lt" => n < a,
        "le" => n <= a,
        "between" => (a..=b).contains(&n),
        _ => false,
    }
}

/// What speaks for a condition, or `None` when the part does not meet it.
fn meets(c: &Connection, facts: &Facts, cond: &Value) -> Out<Option<Vec<Proof>>> {
    let text = |k: &str| cond[k].as_str().unwrap_or_default();
    let (see, op) = (text("see"), text("op"));
    let Some(sort) = sort_of(see) else { return Ok(None) };
    let absent = || vec![Proof { key: format!("none:{see}"), group: "part", text: String::new(), finding: None }];
    let each = if cond["unit"] == "in" { MM_PER_IN } else { 1.0 };
    // Volume and area are kept in thousandths, a percentage in hundredths.
    let scale = match sort {
        Sort::Length | Sort::PartLength => 1e6 * each,
        Sort::Volume => 1e3 * each.powi(3),
        Sort::Area => 1e3 * each.powi(2),
        Sort::Percent => 100.0,
        Sort::Quantity => 1.0,
        _ => 1e6,
    };
    let scaled = |k: &str| (cond[k].as_f64().unwrap_or(0.0) * scale).round() as i64;
    let (a, b) = (scaled("value"), scaled("value2"));
    Ok(match sort {
        Sort::Words => return words(c, facts, see, op, text("value")),
        Sort::Thing if see == "file" => match (op, facts.files.first()) {
            ("none", None) => Some(absent()),
            ("has", Some(f)) => Some(vec![Proof { key: "file".into(), group: "part", text: clip(&f.name), finding: None }]),
            ("count_ge", Some(f)) if facts.files.len() as i64 >= cond["count"].as_i64().unwrap_or(1) => Some(vec![Proof { key: "file".into(), group: "part", text: clip(&f.name), finding: None }]),
            _ => None,
        },
        Sort::PartLength | Sort::Volume | Sort::Area | Sort::Percent | Sort::Quantity => {
            let [s, m, l] = facts.dims;
            let removal = || {
                let whole = s? as f64 / 1e6 * m? as f64 / 1e6 * (l? as f64 / 1e6);
                Some(((1.0 - facts.volume? as f64 / 1e3 / whole) * 10_000.0).round() as i64)
            };
            let now = match see {
                "dim_s" => s,
                "dim_m" => m,
                "dim_l" => l,
                "volume" => facts.volume,
                "area" => facts.area,
                "removal" => removal(),
                "quantity_min" => facts.quantities.iter().min().copied(),
                _ => facts.quantities.iter().max().copied(),
            };
            let shown = |n: i64| {
                let n = n as f64 / scale * if sort == Sort::Percent { 1.0 } else { each.powi(match sort { Sort::Volume => 3, Sort::Area => 2, Sort::PartLength => 1, _ => 0 }) };
                let unit = match sort { Sort::PartLength => " mm", Sort::Volume => " mm³", Sort::Area => " mm²", Sort::Percent => " %", _ => "" };
                format!("{}{unit}", (n * 1e6).round() / 1e6)
            };
            match (op, now) {
                ("none", None) => Some(absent()),
                ("has", Some(n)) => Some(vec![Proof::own(see, shown(n))]),
                (op, Some(n)) if compare(op, n, a, b) => Some(vec![Proof::own(see, shown(n))]),
                _ => None,
            }
        }
        _ => {
            let found = facts.signal(see);
            let hits: Vec<Proof> = match op {
                "none" => return Ok(found.is_empty().then(absent)),
                "has" => found.iter().map(|f| Proof::of(f.0)).collect(),
                "count_ge" => {
                    let there: i64 = found.iter().map(|f| f.0.value["count"].as_i64().unwrap_or(1)).sum();
                    if there >= cond["count"].as_i64().unwrap_or(1) { found.iter().map(|f| Proof::of(f.0)).collect() } else { vec![] }
                }
                op => found.iter().filter(|f| f.1.is_some_and(|n| compare(op, n, a, b))).map(|f| Proof::of(f.0)).collect(),
            };
            (!hits.is_empty()).then_some(hits)
        }
    })
}

fn words(c: &Connection, facts: &Facts, see: &str, op: &str, value: &str) -> Out<Option<Vec<Proof>>> {
    let list: Vec<String> = value.split('|').map(|w| norm(w).to_uppercase()).filter(|w| !w.is_empty()).collect();
    let hits: Vec<Proof> = match see {
        "customer" | "material" => {
            let now = if see == "customer" { vec![&facts.customer] } else { vec![&facts.material, &facts.family] };
            let mut now: Vec<String> = now.into_iter().filter(|t| !t.trim().is_empty()).cloned().collect();
            if see == "material" && now.is_empty() {
                now.extend(facts.kind("material").map(|f| f.text.clone()));
            }
            let shown = now.first().cloned().unwrap_or_default();
            let fits = |t: &String| {
                let t = norm(t).to_uppercase();
                list.is_empty() || list.iter().any(|w| if matches!(op, "eq" | "ne") { t == *w } else { t.contains(w) })
            };
            let there = now.iter().any(fits);
            let differs = op == "ne" && !now.is_empty() && !there;
            return Ok(match op {
                "none" => (!there).then(|| vec![Proof { key: format!("none:{see}"), group: "part", text: String::new(), finding: None }]),
                _ => (differs || (op != "ne" && there)).then(|| vec![Proof::own(see, clip(&shown))]),
            });
        }
        "finish" => {
            let wanted = |f: &&Finding| list.is_empty() || list.iter().any(|w| f.value["word"].as_str().is_some_and(|x| x.to_uppercase() == *w));
            facts.kind("finish").filter(wanted).map(|f| Proof { key: format!("finish:{}", f.value["word"].as_str().unwrap_or_default()), ..Proof::of(f) }).collect()
        }
        "pattern" => {
            let pattern = pattern(value)?;
            let found = facts.lines(c)?.flat_map(|l| pattern.find_iter(&l.s).filter(|m| !m.is_empty()).map(|m| m.as_str().to_string()).collect::<Vec<_>>());
            parts_of_text(facts, found)
        }
        _ => {
            let there = |l: &&Line| {
                let text = norm(&l.s).to_uppercase();
                list.iter().any(|w| has_word(&text, w))
            };
            parts_of_text(facts, facts.lines(c)?.filter(there).map(|l| l.s.clone()))
        }
    };
    let there = !hits.is_empty();
    Ok(match op {
        "none" | "ne" => (!there).then(|| vec![Proof { key: format!("none:{see}"), group: "part", text: String::new(), finding: None }]),
        _ => there.then_some(hits),
    })
}

/// Each text once, and no more of them than are kept.
fn parts_of_text(facts: &Facts, texts: impl Iterator<Item = String>) -> Vec<Proof> {
    let mut seen = HashSet::new();
    let texts = texts.map(|t| (squash(&t), t)).filter(|t| seen.insert(t.0.clone())).take(EVIDENCE).collect::<Vec<_>>();
    let proof = |(key, text): (String, String)| {
        let holder = facts.holding(&text);
        Proof { key: format!("text:{key}"), group: holder.map_or("needs", |f| f.group), text: clip(&text), finding: holder.map(|f| f.id) }
    };
    texts.into_iter().map(proof).collect()
}

/// `TIN` is not in `CONTINUE`. Languages without spaces have no such edges.
fn has_word(text: &str, word: &str) -> bool {
    let joins = |a: Option<char>, b: Option<char>| a.zip(b).is_some_and(|(a, b)| a.is_ascii_alphanumeric() && b.is_ascii_alphanumeric());
    text.match_indices(word).any(|(at, _)| !joins(text[..at].chars().next_back(), word.chars().next()) && !joins(word.chars().next_back(), text[at + word.len()..].chars().next()))
}

/// What speaks for a rule, each thing once. `None`: the part does not meet it.
fn proofs(c: &Connection, facts: &Facts, cases: &Value) -> Out<Option<Vec<Proof>>> {
    let mut out: Vec<Proof> = Vec::new();
    let mut met = false;
    for case in cases.as_array().into_iter().flatten() {
        let mut found = Vec::new();
        let mut whole = true;
        for cond in case["all"].as_array().into_iter().flatten() {
            match meets(c, facts, cond)? {
                Some(more) => found.extend(more),
                None => {
                    whole = false;
                    break;
                }
            }
        }
        if whole {
            met = true;
            for p in found {
                if out.len() < EVIDENCE && !out.iter().any(|o| o.key == p.key) {
                    out.push(p);
                }
            }
        }
    }
    Ok(met.then_some(out))
}

// --- what a drawing leaves out ---

/// What says how a finish is to be made: a standard, a thickness, a colour or a grade.
fn finish_is_specified(text: &str) -> bool {
    const COLOURS: &str = r"(?i)\b(?:BLACK|CLEAR|NATURAL|RED|BLUE|GOLD|WHITE|GR[AE]Y|GREEN|SILVER|YELLOW|ORANGE|NEGRO|NATUREL|NOIR|ROJO|ROUGE|BLANCO|BLANC|PRETO|VERMELHO|AZUL|BLEU|RAL\s*\d+)\b|흑색|검정|백색|흰색|투명|은색|적색|청색|금색|회색|황색|무광|유광|黒|白|透明|銀色|赤|青|黑|银色|红|蓝|本色";
    const GRADES: &str = r"(?i)\b(?:TYPE|CLASS|GRADE|CL\.?|TIPO|CLASE|CLASSE)\s*(?:[IV]+|\d+)|\b(?:HRC|HRB|HV|HB|HS)\s*\d|\d\s*(?:HRC|HRB|HV|HB)\b|\bHARD[ -]?ANODI|경질|硬質|硬质|[123]\s*종|\b(?:MF|EP|EL|AA)[ZN\d-]";
    const THICK: &str = r"(?i)\d\s*(?:µm|μm|um\b|µ|μ|MICRONS?|MICRAS?|미크론|MIL\b)|\bT\s*=?\s*\d";
    let made = [scan::SPEC, COLOURS, GRADES, THICK].map(|p| pattern(p).is_ok_and(|p| p.is_match(&norm(text)) || p.is_match(text)));
    made.contains(&true)
}

/// What can be missing, with what shows it when it is.
type Missing = (&'static str, Option<Vec<Proof>>);

fn left_out(c: &Connection, facts: &Facts) -> Out<Vec<Missing>> {
    let missing = |is: bool| is.then(Vec::new);
    let material = missing(facts.material.trim().is_empty() && facts.kind("material").next().is_none());
    let dims = missing(!facts.outer);
    if facts.files.is_empty() {
        return Ok(vec![("material", material), ("dims", dims)]);
    }
    if facts.files.iter().any(|f| f.reading) || !facts.files.iter().any(|f| f.read) {
        // Nothing new is asked before the reading is over, but what the person fills in is seen.
        return Ok([("material", material), ("dims", dims)].into_iter().filter(|m| m.1.is_none()).collect());
    }
    let unit_written = facts.kind("unit").next().is_some() || facts.kind("dimension").any(|f| f.value["unit"].is_string()) || facts.lines(c)?.any(|l| scan::unit(&l.s).is_some());
    let general = facts.kind("general_tolerance").next().is_some();
    let bare = facts.kind("dimension").any(|f| f.value["tol"].is_null() && !matches!(f.value["role"].as_str(), Some("basic" | "reference")));
    let finishes: Vec<&Finding> = facts.kind("finish").collect();
    let on_the_line = |f: &Finding, other: &Finding| match (f.place, other.place) {
        (Some((file, page, a)), Some((other_file, other_page, b))) => file == other_file && page == other_page && (a[1] + a[3] / 2.0 - b[1] - b[3] / 2.0).abs() < 0.02,
        _ => false,
    };
    let specified = |f: &Finding| {
        let about = |o: &&Finding| o.group == "needs" && (o.id == f.id || (o.kind != "material" && o.kind != "general_tolerance" && (scan::finish_word(&o.text).is_some() || (o.kind == "spec" && on_the_line(f, o)))));
        facts.found.iter().filter(about).any(|o| finish_is_specified(&o.text))
    };
    let vague = !finishes.is_empty() && !finishes.iter().any(|f| specified(f));
    let threads: Vec<Proof> = facts.kind("thread").filter(|f| f.value["depth"].is_null() && f.value["through"] != true).map(Proof::of).collect();
    Ok(vec![
        ("material", material),
        ("unit", missing(!facts.unit_set && !unit_written)),
        ("tolerance", missing(!general && bare)),
        ("finish", vague.then(|| finishes.iter().map(|f| Proof { key: format!("finish:{}", f.value["word"].as_str().unwrap_or_default()), ..Proof::of(f) }).collect())),
        ("thread", (!threads.is_empty()).then_some(threads)),
        ("dims", dims),
    ])
}

// --- the reviews of a part ---

/// What a review is made from when it is new or open.
struct Face {
    rule: Option<i64>,
    missing: String,
    subject: String,
    name: String,
    about: String,
    answers: Value,
    assignee: String,
}

struct Kept {
    id: i64,
    state: String,
    evidence: Value,
    answered: bool,
}

/// Looks at the reviews again after something the rules see was changed. A confirmed part keeps what it has.
pub fn look(c: &Connection, env: &Env, part: i64) -> Out<()> {
    let rules = rules_on(c)?;
    if look_with(c, env, part, &rules)? {
        db::bump(c)?;
    }
    Ok(())
}

/// Every part that is not finished.
pub fn look_all(c: &Connection, env: &Env) -> Out<()> {
    let rules = rules_on(c)?;
    let mut changed = false;
    for part in unfinished(c)? {
        changed |= look_with(c, env, part, &rules)?;
    }
    if changed {
        db::bump(c)?;
    }
    Ok(())
}

fn unfinished(c: &Connection) -> Out<Vec<i64>> {
    Ok(all(c, &format!("SELECT id FROM parts WHERE {UNFINISHED}"), [], |r| r.get(0))?)
}

type Rule = (i64, String, String, Value, Value, String);

fn rules_on(c: &Connection) -> Out<Vec<Rule>> {
    let rows: Vec<(i64, String, String, String, String, String)> =
        all(c, "SELECT id, name, about, cases, answers, assignee FROM rules WHERE is_on = 1 ORDER BY id", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?;
    rows.into_iter().map(|r| Ok((r.0, r.1, r.2, parsed(&r.3)?, parsed(&r.4)?, r.5))).collect()
}

fn look_with(c: &Connection, env: &Env, part: i64, rules: &[Rule]) -> Out<bool> {
    let Some(facts) = Facts::of(c, part)? else { return Ok(false) };
    let mut changed = false;
    let mut seen = Vec::new();
    for (id, name, about, cases, answers, assignee) in rules {
        let subjects = by_finish(answers, proofs(c, &facts, cases)?);
        let before: Vec<String> = all(c, "SELECT DISTINCT subject FROM reviews WHERE part_id = ?1 AND rule_id = ?2", [part, *id], |r| r.get(0))?;
        let over = before.into_iter().filter(|s| !subjects.iter().any(|x| x.0 == *s)).map(|s| (s, None)).collect::<Vec<_>>();
        for (subject, proofs) in subjects.into_iter().map(|(s, p)| (s, Some(p))).chain(over) {
            let face = Face { rule: Some(*id), missing: String::new(), answers: named_after(env, answers, &subject), subject, name: name.clone(), about: about.clone(), assignee: assignee.clone() };
            changed |= settle(c, &facts, &face, proofs)?;
        }
        seen.push(*id);
    }
    let t = |key: &str| env.texts.t(&env.lang, key, &[]);
    for (missing, proofs) in left_out(c, &facts)? {
        let answers = json!([{ "key": "ask", "kind": "named", "text": t("missing.ask") }, { "key": "as_is", "kind": "named", "text": t("missing.as_is") }]);
        let face = Face { rule: None, missing: missing.into(), subject: String::new(), name: t(&format!("missing.{missing}")), about: t(&format!("missing.about.{missing}")), answers, assignee: String::new() };
        changed |= settle(c, &facts, &face, proofs)?;
    }
    // Rules that were turned off ask nothing any more, and neither does a drawing that is not there.
    let off = "SELECT id, answer IS NOT NULL FROM reviews WHERE part_id = ?1 AND (
        (rule_id IS NOT NULL AND state = 'open' AND rule_id NOT IN (SELECT value FROM json_each(?2)))
        OR (rule_id IS NULL AND (state = 'open' OR (state = 'resolved' AND EXISTS (SELECT 1 FROM json_each(evidence) WHERE json_extract(value, '$.off') IS NULL))) AND (
        (?3 AND missing IN ('unit', 'tolerance', 'finish', 'thread'))
        OR (missing LIKE 'ai:%' AND json_extract(evidence, '$[0].file') NOT IN (SELECT id FROM files WHERE part_id = ?1)))))";
    let none_read = !facts.files.iter().any(|f| f.known);
    for (id, answered) in all(c, off, (part, json!(seen).to_string(), none_read), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, bool>(1)?)))? {
        close(c, id, answered)?;
        changed = true;
    }
    Ok(changed)
}

/// A rule with an answer for each finish asks about every finish by itself: one may be sent out and another not.
fn by_finish(answers: &Value, proofs: Option<Vec<Proof>>) -> Vec<(String, Vec<Proof>)> {
    let Some(proofs) = proofs else { return vec![] };
    let word = |p: &Proof| p.key.strip_prefix("finish:").map(String::from);
    let mut words: Vec<String> = proofs.iter().filter_map(word).collect();
    words.dedup();
    if words.is_empty() || !answers.as_array().into_iter().flatten().any(|a| a["each"] == "finish") {
        return vec![(String::new(), proofs)];
    }
    let of = |w: String| {
        let own = proofs.iter().filter(|p| word(p).is_none_or(|x| x == w)).cloned().collect();
        (w, own)
    };
    words.into_iter().map(of).collect()
}

/// The answer that adds a line for the finish, with its name as the name of the line.
fn named_after(env: &Env, answers: &Value, finish: &str) -> Value {
    let one = |a: &Value| {
        let mut a = a.clone();
        if a["each"] == "finish" && !finish.is_empty() {
            a["key"] = json!(format!("{}:{finish}", a["key"].as_str().unwrap_or_default()));
            a["text"] = json!(env.texts.t(&env.lang, &format!("seed.finish.{finish}"), &[]));
        }
        a
    };
    answers.as_array().into_iter().flatten().map(one).collect()
}

/// An open review whose reason is gone leaves the list. One that had been answered before goes back to that answer.
fn close(c: &Connection, id: i64, answered: bool) -> Out<()> {
    let state = if answered { "resolved" } else { "gone" };
    c.execute("UPDATE reviews SET state = ?2, fresh = 0, evidence = (SELECT coalesce(json_group_array(json_set(value, '$.off', json('true'))), '[]') FROM json_each(evidence)), rev = rev + 1 WHERE id = ?1", (id, state))?;
    Ok(())
}

/// What was there before stays as `off`, so that it is known when it comes back.
fn merged(before: &Value, now: &[Proof]) -> (Value, bool) {
    let old: Vec<&Value> = before.as_array().into_iter().flatten().collect();
    let unseen = now.iter().any(|p| !old.iter().any(|o| o["key"] == p.key.as_str()));
    let gone = old.iter().filter(|o| !now.iter().any(|p| o["key"] == p.key.as_str())).map(|o| {
        let mut o = (*o).clone();
        o["off"] = json!(true);
        o
    });
    (now.iter().map(Proof::json).chain(gone).collect(), unseen)
}

/// Brings one review in line with what speaks for it now. `true`: it changed.
fn settle(c: &Connection, facts: &Facts, face: &Face, proofs: Option<Vec<Proof>>) -> Out<bool> {
    let sql = "SELECT id, state, evidence, answer IS NOT NULL, name, about, answers FROM reviews WHERE part_id = ?1 AND rule_id IS ?2 AND missing = ?3 AND subject = ?4 ORDER BY id DESC LIMIT 1";
    let row = one(c, sql, (facts.part, face.rule, &face.missing, &face.subject), |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, bool>(3)?, [r.get::<_, String>(4)?, r.get(5)?, r.get(6)?]))
    })?;
    let answers = face.answers.to_string();
    let Some((id, state, evidence, answered, shown)) = row else {
        let Some(proofs) = proofs else { return Ok(false) };
        let evidence: Value = proofs.iter().map(Proof::json).collect();
        c.execute(
            "INSERT INTO reviews (part_id, rule_id, missing, name, about, evidence, answers, assignee, subject) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            (facts.part, face.rule, &face.missing, &face.name, &face.about, evidence.to_string(), answers, &face.assignee, &face.subject),
        )?;
        return Ok(true);
    };
    let kept = Kept { id, evidence: parsed(&evidence)?, state, answered };
    let Some(proofs) = proofs else {
        return Ok(match kept.state.as_str() {
            // What was filled in stays to be seen. What a rule no longer asks does not.
            "open" if !face.missing.is_empty() && !kept.answered => {
                c.execute("UPDATE reviews SET state = 'filled', fresh = 0, rev = rev + 1 WHERE id = ?1", [kept.id])?;
                true
            }
            "open" => {
                close(c, kept.id, kept.answered)?;
                true
            }
            "resolved" => {
                let (off, _) = merged(&kept.evidence, &[]);
                keep_evidence(c, &kept, &off)?
            }
            _ => false,
        });
    };
    let (evidence, unseen) = merged(&kept.evidence, &proofs);
    if kept.state == "resolved" && !unseen {
        return keep_evidence(c, &kept, &evidence);
    }
    let same = kept.state == "open" && kept.evidence == evidence && shown == [face.name.clone(), face.about.clone(), answers.clone()];
    if same {
        return Ok(false);
    }
    let reopened = kept.state == "resolved";
    c.execute(
        "UPDATE reviews SET state = 'open', fresh = CASE WHEN ?2 THEN 1 WHEN state = 'open' THEN fresh ELSE 0 END, name = ?3, about = ?4, evidence = ?5, answers = ?6, rev = rev + 1 WHERE id = ?1",
        (kept.id, reopened, &face.name, &face.about, evidence.to_string(), answers),
    )?;
    Ok(true)
}

fn keep_evidence(c: &Connection, kept: &Kept, evidence: &Value) -> Out<bool> {
    if kept.evidence == *evidence {
        return Ok(false);
    }
    c.execute("UPDATE reviews SET evidence = ?2 WHERE id = ?1", (kept.id, evidence.to_string()))?;
    Ok(true)
}

/// What the model thinks is unclear in one drawing: title, reason and the text it is about. It takes the place of what was asked about
/// that drawing before. Answered ones stay, and are not asked twice.
pub fn unclear(c: &Connection, env: &Env, part: i64, file: i64, found: &[(String, String, String)]) -> Out<()> {
    let sql = "DELETE FROM reviews WHERE part_id = ?1 AND missing LIKE 'ai:%' AND state <> 'resolved' AND json_extract(evidence, '$[0].file') = ?2";
    c.execute(sql, [part, file])?;
    let kept: Vec<(String, String)> = all(c, "SELECT missing, evidence FROM reviews WHERE part_id = ?1 AND missing LIKE 'ai:%'", [part], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let known: Vec<Value> = kept.iter().map(|k| parsed(&k.1)).collect::<Out<_>>()?;
    let mut n = kept.iter().filter_map(|k| k.0[3..].parse::<i64>().ok()).max().unwrap_or(0);
    let t = |key: &str| env.texts.t(&env.lang, key, &[]);
    let answers = json!([{ "key": "ask", "kind": "named", "text": t("missing.ask") }, { "key": "as_is", "kind": "named", "text": t("missing.as_is") }]).to_string();
    let findings = finding::of_part(c, part)?;
    for (title, why, quote) in found {
        let key = format!("quote:{}", squash(quote));
        if known.iter().any(|e| e[0]["key"] == key.as_str() && e[0]["file"] == file) {
            continue;
        }
        n += 1;
        let holder = findings.iter().find(|f| f["file"] == file && f["text"].as_str().is_some_and(|t| squash(t) == squash(quote)));
        let evidence = json!([{ "key": key, "group": holder.map_or(json!("needs"), |f| f["group"].clone()), "text": clip(quote), "finding": holder.map(|f| f["id"].clone()), "file": file }]);
        c.execute("INSERT INTO reviews (part_id, missing, name, about, evidence, answers) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", (part, format!("ai:{n}"), title, why, evidence.to_string(), &answers))?;
    }
    Ok(())
}

/// In the shape of `part.reviews`, the open ones first.
pub fn reviews(c: &Connection, part: i64) -> Out<Vec<Value>> {
    let sql = "SELECT id, rev, rule_id, missing, name, about, evidence, answers, assignee, state, answer, fresh FROM reviews WHERE part_id = ?1 AND state <> 'gone' ORDER BY state <> 'open', missing <> '', id";
    let rows = all(c, sql, [part], |r| {
        let row = json!({ "id": r.get::<_, i64>(0)?, "rev": r.get::<_, i64>(1)?, "rule": r.get::<_, Option<i64>>(2)?, "missing": r.get::<_, String>(3)?, "name": r.get::<_, String>(4)?,
            "about": r.get::<_, String>(5)?, "assignee": r.get::<_, String>(8)?, "state": r.get::<_, String>(9)?, "fresh": r.get::<_, bool>(11)? });
        Ok((row, r.get::<_, String>(6)?, r.get::<_, String>(7)?, r.get::<_, Option<String>>(10)?))
    })?;
    let whole = |(mut row, evidence, answers, answer): (Value, String, String, Option<String>)| -> Out<Value> {
        let evidence = parsed(&evidence)?;
        row["evidence"] = evidence.as_array().into_iter().flatten().filter(|e| e["off"] != true && e["text"] != "").cloned().collect();
        row["answers"] = parsed(&answers)?;
        row["answer"] = answer.map_or(Ok(Value::Null), |a| parsed(&a))?;
        Ok(row)
    };
    rows.into_iter().map(whole).collect()
}

pub fn open_count(c: &Connection, part: i64) -> Out<i64> {
    Ok(count(c, "SELECT count(*) FROM reviews WHERE part_id = ?1 AND state = 'open'", [part])?)
}

// --- answers ---

struct Review {
    id: i64,
    part: i64,
    rev: i64,
    state: String,
    answers: Value,
    answer: Value,
}

fn review(c: &Connection, id: &Value) -> Out<Option<Review>> {
    let row = one(c, "SELECT id, part_id, rev, state, answers, answer FROM reviews WHERE id = ?1 AND state <> 'gone'", [id.as_i64()], |r| {
        Ok((Review { id: r.get(0)?, part: r.get(1)?, rev: r.get(2)?, state: r.get(3)?, answers: Value::Null, answer: Value::Null }, r.get::<_, String>(4)?, r.get::<_, Option<String>>(5)?))
    })?;
    let Some((mut review, answers, answer)) = row else { return Ok(None) };
    finding::can_change(c, review.part)?;
    review.answers = parsed(&answers)?;
    review.answer = answer.map_or(Ok(Value::Null), |a| parsed(&a))?;
    Ok(Some(review))
}

pub fn answer(c: &Connection, _env: &Env, args: &Value) -> Out<Value> {
    let Some(r) = review(c, &args["id"])? else { return Ok(json!({ "gone": true })) };
    if args["rev"].as_i64() != Some(r.rev) {
        return Ok(json!({ "conflict": { "rev": r.rev, "now": { "key": r.answer["key"] } } }));
    }
    let chosen = r.answers.as_array().into_iter().flatten().find(|a| a["key"] == args["key"] && a["key"].is_string()).cloned().ok_or_else(|| user("error.failed"))?;
    if r.state == "resolved" && r.answer["key"] == chosen["key"] {
        return Ok(json!({ "part": r.part }));
    }
    take_back(c, &r)?;
    let text = s(&chosen, "text");
    match chosen["kind"].as_str() {
        Some("no_quote") => {
            if status(c, r.part)? != "no_quote" {
                parts::set_status(c, r.part, "no_quote")?;
            }
        }
        Some("assign") => {
            c.execute("UPDATE reviews SET assignee = ?2 WHERE id = ?1", (r.id, &text))?;
        }
        Some("process") => {
            let process = chosen["process"].as_i64().unwrap_or(0);
            if count(c, "SELECT count(*) FROM processes WHERE id = ?1", [process])? == 0 {
                return Err(user("error.gone"));
            }
            // Lines that are there already may be the person's own.
            let has_lines = count(c, "SELECT count(*) FROM operations WHERE part_id = ?1", [r.part])? > 0;
            parts::set_process(c, r.part, process, has_lines)?;
        }
        Some("add_line") => {
            // A line of this review that is still there was changed by the person: the work is in the cost already.
            let same = r.answer["key"] == chosen["key"];
            let there = count(c, "SELECT count(*) FROM operations WHERE review_id = ?1 AND part_id = ?2 AND (?3 OR name = ?4)", (r.id, r.part, same, &text))?;
            if there == 0 {
                lines::add_from_review(c, r.part, &text, chosen["place"] == "outside", r.id)?;
            }
        }
        _ => {}
    }
    let now = now_ms();
    let answer = json!({ "key": chosen["key"], "text": text, "at": now, "kind": chosen["kind"] }).to_string();
    c.execute("UPDATE reviews SET state = 'resolved', answer = ?2, resolved_at = ?3, fresh = 0, rev = rev + 1 WHERE id = ?1", (r.id, answer, now))?;
    parts::touch(c, r.part)?;
    Ok(json!({ "part": r.part }))
}

fn status(c: &Connection, part: i64) -> Out<String> {
    Ok(one(c, "SELECT status FROM parts WHERE id = ?1", [part], |r| r.get(0))?.unwrap_or_default())
}

/// Undoes what an answer did to the part, as far as the person did not change it since.
fn take_back(c: &Connection, r: &Review) -> Out<()> {
    match r.answer["kind"].as_str() {
        Some("add_line") => lines::drop_untouched(c, r.id),
        Some("no_quote") => {
            let others = count(c, "SELECT count(*) FROM reviews WHERE part_id = ?1 AND id <> ?2 AND state = 'resolved' AND json_extract(answer, '$.kind') = 'no_quote'", [r.part, r.id])?;
            if others == 0 && status(c, r.part)? == "no_quote" {
                let before: Option<String> = one(c, "SELECT status_before FROM parts WHERE id = ?1", [r.part], |r| r.get(0))?.flatten();
                parts::set_status(c, r.part, before.as_deref().filter(|b| *b != "no_quote").unwrap_or("active"))?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

pub fn cancel(c: &Connection, env: &Env, args: &Value) -> Out<Value> {
    let Some(r) = review(c, &args["id"])? else { return Ok(json!({ "gone": true })) };
    if !r.answer.is_null() {
        take_back(c, &r)?;
        c.execute("UPDATE reviews SET state = 'open', answer = NULL, resolved_at = NULL, fresh = 0, rev = rev + 1 WHERE id = ?1", [r.id])?;
        look(c, env, r.part)?;
        parts::touch(c, r.part)?;
    }
    Ok(json!({ "part": r.part }))
}

pub fn assign(c: &Connection, _env: &Env, args: &Value) -> Out<Value> {
    let Some(r) = review(c, &args["id"])? else { return Ok(json!({ "gone": true })) };
    let name = within(s(args, "name"), 80)?;
    c.execute("UPDATE reviews SET assignee = ?2, rev = rev + 1 WHERE id = ?1", (r.id, name))?;
    parts::touch(c, r.part)?;
    Ok(json!({ "part": r.part }))
}

/// The last five other parts that the same thing was asked about.
pub fn past(c: &Connection, _env: &Env, args: &Value) -> Out<Value> {
    let sql = "SELECT p.id, p.number, p.name, r.answer, r.resolved_at FROM reviews me JOIN parts mine ON mine.id = me.part_id
        JOIN reviews r ON r.part_id <> me.part_id AND r.state IN ('open', 'resolved') AND ((r.rule_id = me.rule_id AND r.subject = me.subject) OR (me.missing <> '' AND me.missing NOT LIKE 'ai:%' AND r.missing = me.missing))
        JOIN parts p ON p.id = r.part_id AND p.sample = mine.sample WHERE me.id = ?1 ORDER BY r.resolved_at IS NULL, r.resolved_at DESC, r.id DESC LIMIT 5";
    let rows = all(c, sql, [args["id"].as_i64()], |r| {
        Ok((json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "at": r.get::<_, Option<i64>>(4)? }), r.get::<_, Option<String>>(3)?))
    })?;
    let whole = |(mut row, answer): (Value, Option<String>)| -> Out<Value> {
        let answer = answer.map_or(Ok(Value::Null), |a| parsed(&a))?;
        row["answer"] = if answer.is_null() { Value::Null } else { json!({ "key": answer["key"], "text": answer["text"] }) };
        Ok(row)
    };
    Ok(json!({ "items": rows.into_iter().map(whole).collect::<Out<Vec<_>>>()? }))
}

// --- the rules themselves ---

pub fn list(c: &Connection, _env: &Env, _args: &Value) -> Out<Value> {
    let rows = all(c, "SELECT id, rev, name, about, assignee, is_on, cases, answers FROM rules ORDER BY id", [], |r| {
        let row = json!({ "id": r.get::<_, i64>(0)?, "rev": r.get::<_, i64>(1)?, "name": r.get::<_, String>(2)?, "about": r.get::<_, String>(3)?, "assignee": r.get::<_, String>(4)?, "on": r.get::<_, bool>(5)? });
        Ok((row, r.get::<_, String>(6)?, r.get::<_, String>(7)?))
    })?;
    let whole = |(mut row, cases, answers): (Value, String, String)| -> Out<Value> {
        (row["cases"], row["answers"]) = (parsed(&cases)?, parsed(&answers)?);
        Ok(row)
    };
    let rules = rows.into_iter().map(whole).collect::<Out<Vec<_>>>()?;
    let mut hits = json!({});
    for r in &rules {
        hits[r["id"].to_string()] = json!(0);
    }
    let sql = format!("SELECT rule_id, count(DISTINCT part_id) FROM reviews WHERE rule_id IS NOT NULL AND state IN ('open', 'resolved')
        AND EXISTS (SELECT 1 FROM json_each(evidence) WHERE json_extract(value, '$.off') IS NULL) AND part_id IN (SELECT id FROM parts WHERE {UNFINISHED}) GROUP BY rule_id");
    for (id, n) in all(c, &sql, [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
        hits[id.to_string()] = json!(n);
    }
    Ok(json!({ "rules": rules, "hits": hits }))
}

fn listed(c: &Connection, env: &Env, id: Value) -> Out<Value> {
    let mut out = list(c, env, &Value::Null)?;
    out["id"] = id;
    Ok(out)
}

pub fn save(c: &Connection, env: &Env, args: &Value) -> Out<Value> {
    let id = args["id"].as_i64();
    let now: Option<(i64, String, String)> = one(c, "SELECT rev, name, answers FROM rules WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    if id.is_some() && now.is_none() {
        return Ok(json!({ "gone": true }));
    }
    if let Some((rev, name, _)) = now.as_ref().filter(|n| args["rev"].as_i64() != Some(n.0)) {
        return Ok(json!({ "conflict": { "rev": rev, "now": { "name": name } } }));
    }
    let name = within(s(args, "name"), 80)?;
    if name.is_empty() {
        return Err(user("error.need_name"));
    }
    let (about, assignee) = (within(s(args, "about"), 300)?, within(s(args, "assignee"), 80)?);
    let before = now.as_ref().map_or(Ok(Value::Null), |n| parsed(&n.2))?;
    let (cases, answers, on) = (cases(&args["cases"])?, answers(c, &args["answers"], &before)?, args["on"] != false);
    let id = match id {
        Some(id) => {
            let sql = "UPDATE rules SET name = ?2, about = ?3, cases = ?4, answers = ?5, assignee = ?6, is_on = ?7, rev = rev + 1 WHERE id = ?1";
            c.execute(sql, (id, name, about, cases.to_string(), answers.to_string(), assignee, on))?;
            id
        }
        None => {
            if count(c, "SELECT count(*) FROM rules", [])? >= RULES {
                return Err(user("error.too_many"));
            }
            insert(c, &name, &about, &cases, &answers, &assignee, on)?
        }
    };
    look_all(c, env)?;
    db::bump(c)?;
    listed(c, env, json!(id))
}

fn insert(c: &Connection, name: &str, about: &str, cases: &Value, answers: &Value, assignee: &str, on: bool) -> Out<i64> {
    let sql = "INSERT INTO rules (name, about, cases, answers, assignee, is_on) VALUES (?1, ?2, ?3, ?4, ?5, ?6)";
    c.execute(sql, (name, about, cases.to_string(), answers.to_string(), assignee, on))?;
    Ok(c.last_insert_rowid())
}

pub fn turn(c: &Connection, env: &Env, args: &Value) -> Out<Value> {
    let id = args["id"].as_i64();
    if c.execute("UPDATE rules SET is_on = ?2, rev = rev + 1 WHERE id = ?1", (id, args["on"] == true))? == 0 {
        return Ok(json!({ "gone": true }));
    }
    look_all(c, env)?;
    db::bump(c)?;
    listed(c, env, json!(id))
}

/// What was asked and not answered goes with the rule. What was answered stays under the name it had.
pub fn delete(c: &Connection, env: &Env, args: &Value) -> Out<Value> {
    let id = args["id"].as_i64();
    if count(c, "SELECT count(*) FROM rules WHERE id = ?1", [id])? == 0 {
        return Ok(json!({ "gone": true }));
    }
    for review in all(c, "SELECT id FROM reviews WHERE rule_id = ?1 AND state = 'open' AND answer IS NOT NULL", [id], |r| r.get::<_, i64>(0))? {
        close(c, review, true)?;
    }
    c.execute("DELETE FROM reviews WHERE rule_id = ?1 AND state <> 'resolved'", [id])?;
    c.execute("DELETE FROM rules WHERE id = ?1", [id])?;
    db::bump(c)?;
    listed(c, env, json!(id))
}

/// How many unfinished parts would meet these cases. Saves nothing.
pub fn test(c: &Connection, _env: &Env, args: &Value) -> Out<Value> {
    let cases = match cases(&args["cases"]) {
        Ok(cases) => cases,
        Err(e) => return Ok(json!({ "hits": 0, "bad": e.1.trim_start_matches("error.").trim_start_matches("bad_") })),
    };
    let mut hits = 0;
    for part in unfinished(c)? {
        if let Some(facts) = Facts::of(c, part)? {
            hits += i64::from(proofs(c, &facts, &cases)?.is_some());
        }
    }
    Ok(json!({ "hits": hits, "bad": null }))
}

/// The rules a new storage begins with, once, in the language of the person.
pub fn seed(c: &Connection, env: &Env) -> Out<()> {
    if db::setting(c, "rules_seeded")? == true {
        return Ok(());
    }
    let t = |key: &str| env.texts.t(&env.lang, &format!("seed.{key}"), &[]);
    let is = |see: &str, op: &str, value: Value, unit: Value, count: Value| json!({ "all": [{ "see": see, "op": op, "value": value, "value2": null, "unit": unit, "count": count }] });
    let tight = |see: &str| is(see, "le", json!(0.02), json!("mm"), Value::Null);
    let no = || json!({ "key": "no", "kind": "no_quote", "text": t("answer.no") });
    let named = |key: &str, text: &str| json!({ "key": key, "kind": "named", "text": t(text) });
    let rules = [
        ("tight", json!([tight("tol_length"), tight("tol_diameter"), tight("tol_radius"), tight("tol_gdt"), is("tol_angle", "le", json!(0.5), json!("deg"), Value::Null), is("fit", "has", Value::Null, Value::Null, Value::Null)]),
            json!([no(), named("out", "answer.out"), named("ok", "answer.in_house"), { "key": "check", "kind": "add_line", "text": t("answer.inspection"), "place": "inside" }])),
        ("size", json!([is("dim_l", "ge", json!(300), json!("mm"), Value::Null)]), json!([no(), named("out", "answer.out"), named("ok", "answer.can_make")])),
        ("complex", json!([is("gdt", "count_ge", Value::Null, json!("mm"), json!(7)), is("datum", "count_ge", Value::Null, Value::Null, json!(5))]),
            json!([{ "key": "who", "kind": "assign", "text": t("answer.programmer") }, named("ok", "answer.checked")])),
        ("finish", json!([is("finish", "has", json!("anodize|plating|heat|paint|passivate|deburr"), Value::Null, Value::Null)]),
            json!([{ "key": "line", "kind": "add_line", "text": t("answer.finish_line"), "place": "outside", "each": "finish" }, named("na", "answer.na")])),
        ("spec", json!([is("pattern", "has", json!(scan::SPEC), Value::Null, Value::Null)]), json!([named("have", "answer.have"), named("get", "answer.get")])),
    ];
    for (key, of, with) in rules {
        insert(c, &t(&format!("{key}.name")), &t(&format!("{key}.about")), &cases(&of)?, &answers(c, &with, &Value::Null)?, "", true)?;
    }
    db::put_setting(c, "rules_seeded", &json!(true))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finding::fixture::{self, BR_1042, put};
    use plugin_kit::serde_json::from_str;

    fn seeded() -> (std::sync::Arc<plugin_kit::App>, Connection, Env, i64) {
        let app = fixture::app();
        let (c, env) = (app.db().unwrap(), app.env());
        seed(&c, &env).unwrap();
        let part = fixture::part(&c);
        c.execute("UPDATE parts SET x = 116000000, y = 90000000, z = 70000000, dim_s = 70000000, dim_m = 90000000, dim_l = 116000000, material = '알루미늄 6061', family = '알루미늄'", []).unwrap();
        (app, c, env, part)
    }

    /// The example with its text, read to the end.
    fn example(c: &Connection, part: i64) -> i64 {
        let sheet: Value = from_str(BR_1042).unwrap();
        c.execute("INSERT INTO files (part_id, name, kind, size, pages, is_main, folder, state, at) VALUES (?1, 'BR-1042.pdf', 'pdf', 1, 1, 1, '1', 'read', 1)", [part]).unwrap();
        let file = c.last_insert_rowid();
        c.execute("INSERT INTO pages (file_id, n, w, h, texts, read) VALUES (?1, 1, 2200, 1527, ?2, 1)", (file, sheet["texts"].to_string())).unwrap();
        for f in sheet["findings"].as_array().unwrap() {
            let id = put(c, part, f["kind"].as_str().unwrap(), f["text"].as_str().unwrap(), f["value"].clone());
            c.execute("UPDATE findings SET file_id = ?2, page = 1, box = ?3 WHERE id = ?1", (id, file, f["box"].to_string())).unwrap();
        }
        file
    }

    fn names(c: &Connection, part: i64) -> Vec<(String, String)> {
        reviews(c, part).unwrap().iter().map(|r| (r["name"].as_str().unwrap().into(), r["state"].as_str().unwrap().into())).collect()
    }

    fn one_rule(c: &Connection, env: &Env, cases: Value, answers: Value) -> i64 {
        c.execute("DELETE FROM reviews", []).unwrap();
        c.execute("DELETE FROM rules", []).unwrap();
        save(c, env, &json!({ "name": "r", "cases": cases, "answers": answers })).unwrap()["id"].as_i64().unwrap()
    }

    fn named() -> Value {
        json!([{ "key": "ok", "kind": "named", "text": "확인함" }])
    }

    fn only(see: &str, op: &str, value: Value) -> Value {
        json!([{ "all": [{ "see": see, "op": op, "value": value, "value2": 100, "unit": "mm", "count": value }] }])
    }

    fn hits(c: &Connection, env: &Env, cases: Value) -> i64 {
        let got = test(c, env, &json!({ "cases": cases })).unwrap();
        assert_eq!(got["bad"], Value::Null, "{cases}");
        got["hits"].as_i64().unwrap()
    }

    #[test]
    fn the_example_has_exactly_three_reviews() {
        let (_app, c, env, part) = seeded();
        example(&c, part);
        look(&c, &env, part).unwrap();
        let open = |name: &str| (name.to_string(), "open".to_string());
        assert_eq!(names(&c, part), [open("빡빡한 공차"), open("후처리 있음"), open("후처리 규격이 안 적혀 있어요")]);
        let all = reviews(&c, part).unwrap();
        assert_eq!(all[0]["evidence"].as_array().unwrap().iter().map(|e| e["text"].as_str().unwrap()).collect::<Vec<_>>(), ["Ø12 ±0.01 THRU"]);
        assert_eq!(all[1]["answers"][0], json!({ "key": "line:anodize", "kind": "add_line", "text": "아노다이징", "place": "outside", "each": "finish" }));
        assert_eq!(open_count(&c, part).unwrap(), 3);
        // Nothing changed, so nothing is written.
        let rev = db::rev(&c).unwrap();
        look(&c, &env, part).unwrap();
        assert_eq!(db::rev(&c).unwrap(), rev);
    }

    #[test]
    fn the_tighter_side_of_a_tolerance() {
        let side = |v: Value| small_side(&v, false);
        assert_eq!(side(json!({ "type": "sep", "up": 0.02, "down": 0.005 })), Some(5_000));
        assert_eq!(side(json!({ "type": "sep", "up": 0.021, "down": 0 })), Some(21_000));
        assert_eq!(side(json!({ "type": "limit", "up": 10.02, "down": 9.98 })), Some(20_000));
        assert_eq!(side(json!({ "type": "sep", "up": 0, "down": 0 })), Some(0));
        assert_eq!(side(json!({ "type": "max", "up": null, "down": null })), None);
        assert_eq!(small_side(&json!({ "type": "pm", "up": 0.005, "down": 0.005 }), true), Some(127_000));
    }

    #[test]
    fn compares_in_millimetres_whatever_the_unit() {
        let (_app, c, env, part) = seeded();
        put(&c, part, "dimension", "1 ±0.0005", json!({ "value": 1, "tol": { "type": "pm", "up": 0.0005 } }));
        assert_eq!((hits(&c, &env, only("length", "le", json!(1))), hits(&c, &env, only("tol_length", "le", json!(0.0126)))), (1, 1));
        c.execute("UPDATE parts SET drawing_unit = 'in'", []).unwrap();
        assert_eq!((hits(&c, &env, only("length", "le", json!(1))), hits(&c, &env, only("length", "eq", json!(25.4)))), (0, 1));
        assert_eq!((hits(&c, &env, only("tol_length", "le", json!(0.0126))), hits(&c, &env, only("tol_length", "le", json!(0.0127)))), (0, 1));
    }

    #[test]
    fn sees_every_signal() {
        let (_app, c, env, part) = seeded();
        for (kind, text, value) in [
            ("hole", "4X Ø9 H7", json!({ "d": 9, "count": 4, "tol": { "type": "fit", "fit": "H7" } })), ("thread", "1/4-20 UNC", json!({ "grade": "1/4-20 UNC", "through": true })),
            ("surface", "Ra 0.8", json!({ "grade": "Ra 0.8" })), ("gdt", "⏥ 0.02", json!({ "rows": [{ "symbol": "flatness", "tol": 0.02 }] })), ("datum", "A", json!({ "letter": "A" })),
            ("dimension", "45° ±0.5°", json!({ "form": "angle", "value": 45, "tol": { "type": "pm", "up": 0.5 } })), ("dimension", "R8", json!({ "form": "radius", "value": 8 })),
            ("chamfer", "C3", json!({ "a": 3, "b": 3, "angle": 45 })), ("finish", "HARD CHROME PLATING", json!({ "word": "plating" })), ("note", "PACK IN TINFOIL, 납기 엄수", json!({})), ("spec", "ASTM B221", json!({})),
        ] {
            put(&c, part, kind, text, value);
        }
        c.execute("UPDATE parts SET volume = 124488000, area = 5000, customer = '한빛정밀', quantities = '[1,10,50]'", []).unwrap();
        for (see, op, value, want) in [
            ("diameter", "eq", json!(9), 1), ("hole", "count_ge", json!(4), 1), ("hole", "count_ge", json!(5), 0), ("thread", "lt", json!(6.36), 1), ("thread", "gt", json!(6.36), 0), ("fit", "has", json!(null), 1),
            ("surface", "le", json!(0.8), 1), ("surface", "lt", json!(0.8), 0), ("tol_gdt", "le", json!(0.02), 1), ("gdt", "count_ge", json!(2), 0), ("datum", "has", json!(null), 1), ("weld", "none", json!(null), 1), ("bend", "has", json!(null), 0),
            ("tol_angle", "le", json!(0.5), 1), ("tol_angle", "lt", json!(0.5), 0), ("radius", "between", json!(7), 1), ("radius", "between", json!(9), 0), ("chamfer", "ne", json!(3), 0), ("length", "none", json!(null), 1),
            ("finish", "has", json!("heat|plating"), 1), ("finish", "none", json!("heat"), 1), ("text", "has", json!("tin"), 0), ("text", "has", json!("엄수|tinfoil"), 1), ("text", "none", json!("weld"), 1),
            ("pattern", "has", json!(r"\bASTM B\d+"), 1), ("pattern", "none", json!("OPEN \\d"), 1), ("file", "none", json!(null), 1), ("dim_l", "ge", json!(116), 1), ("dim_s", "gt", json!(70), 0),
            ("volume", "eq", json!(124_488), 1), ("removal", "between", json!(82.97), 1), ("removal", "lt", json!(82.97), 0), ("area", "le", json!(5), 1), ("quantity_max", "ge", json!(50), 1), ("quantity_min", "gt", json!(1), 0),
            ("customer", "eq", json!("한빛"), 0), ("customer", "has", json!("한빛"), 1), ("customer", "none", json!(null), 0), ("material", "has", json!("sts|알루미늄"), 1), ("material", "ne", json!("황동"), 1),
        ] {
            assert_eq!(hits(&c, &env, only(see, op, value.clone())), want, "{see} {op} {value}");
        }
        let both = |b: i64| json!([{ "all": [{ "see": "radius", "op": "eq", "value": 8 }, { "see": "dim_l", "op": "ge", "value": b }] }]);
        assert_eq!((hits(&c, &env, both(100)), hits(&c, &env, both(200))), (1, 0));
    }

    #[test]
    fn open_5_is_no_standard() {
        let pattern = pattern(scan::SPEC).unwrap();
        assert!(["ASTM B221", "MIL-A-8625", "KS D 6701", "ISO 2768", "EN10025"].iter().all(|t| pattern.is_match(t)));
        assert!(!["OPEN 5", "BR-1042", "6061-T6"].iter().any(|t| pattern.is_match(t)));
    }

    #[test]
    fn refuses_what_cannot_be_kept() {
        let (_app, c, env, _) = seeded();
        let bad = |cases: Value| test(&c, &env, &json!({ "cases": cases })).unwrap()["bad"].clone();
        assert_eq!(bad(only("pattern", "has", json!("("))), "pattern");
        assert_eq!(bad(only("pattern", "has", json!("(a{1000}){1000}"))), "pattern");
        assert_eq!(bad(only("dim_l", "ge", Value::Null)), "number");
        assert_eq!(bad(json!([])), "nothing");
        let save = |name: &str, answers: Value| save(&c, &env, &json!({ "name": name, "cases": only("file", "has", Value::Null), "answers": answers }));
        assert_eq!(save("", named()), Err(user("error.need_name")));
        assert_eq!(save("r", json!([])), Err(user("error.nothing")));
        assert_eq!(save("r", json!([{ "kind": "process", "text": "x", "process": 9 }])), Err(user("error.gone")));
    }

    #[test]
    fn an_answered_review_comes_back_only_for_what_was_not_seen() {
        let (_app, c, env, part) = seeded();
        one_rule(&c, &env, only("radius", "le", json!(8)), named());
        let first = put(&c, part, "dimension", "R8", json!({ "form": "radius", "value": 8 }));
        look(&c, &env, part).unwrap();
        let now = || reviews(&c, part).unwrap().remove(0);
        answer(&c, &env, &json!({ "id": now()["id"], "rev": now()["rev"], "key": "ok" })).unwrap();
        // The same thing found again under another id, gone, and back again.
        c.execute("DELETE FROM findings WHERE id = ?1", [first]).unwrap();
        look(&c, &env, part).unwrap();
        assert_eq!((now()["state"].as_str(), now()["evidence"].as_array().unwrap().len()), (Some("resolved"), 0));
        put(&c, part, "dimension", "R 8", json!({ "form": "radius", "value": 8 }));
        look(&c, &env, part).unwrap();
        assert_eq!((now()["state"].as_str(), now()["evidence"].as_array().unwrap().len()), (Some("resolved"), 1));
        let new = put(&c, part, "dimension", "R5", json!({ "form": "radius", "value": 5 }));
        look(&c, &env, part).unwrap();
        assert_eq!((now()["state"].as_str(), &now()["fresh"], now()["answer"]["key"].as_str()), (Some("open"), &json!(true), Some("ok")));
        // Without the new reason the answer holds again.
        c.execute("DELETE FROM findings WHERE id = ?1", [new]).unwrap();
        c.execute("DELETE FROM findings", []).unwrap();
        look(&c, &env, part).unwrap();
        assert_eq!((now()["state"].as_str(), &now()["fresh"]), (Some("resolved"), &json!(false)));
    }

    #[test]
    fn an_open_review_goes_with_its_reason_and_its_rule() {
        let (_app, c, env, part) = seeded();
        let rule = one_rule(&c, &env, only("dim_l", "ge", json!(100)), named());
        assert_eq!(names(&c, part), [("r".to_string(), "open".to_string())]);
        c.execute("UPDATE parts SET dim_l = 50000000", []).unwrap();
        look(&c, &env, part).unwrap();
        assert!(names(&c, part).is_empty());
        c.execute("UPDATE parts SET dim_l = 200000000", []).unwrap();
        look(&c, &env, part).unwrap();
        assert_eq!((names(&c, part).len(), &list(&c, &env, &Value::Null).unwrap()["hits"][rule.to_string()]), (1, &json!(1)));
        turn(&c, &env, &json!({ "id": rule, "on": false })).unwrap();
        assert!(names(&c, part).is_empty());
        turn(&c, &env, &json!({ "id": rule, "on": true })).unwrap();
        let r = reviews(&c, part).unwrap().remove(0);
        answer(&c, &env, &json!({ "id": r["id"], "rev": r["rev"], "key": "ok" })).unwrap();
        delete(&c, &env, &json!({ "id": rule })).unwrap();
        assert_eq!(names(&c, part), [("r".to_string(), "resolved".to_string())]);
        assert_eq!(delete(&c, &env, &json!({ "id": rule })).unwrap()["gone"], true);
    }

    #[test]
    fn taking_an_answer_back_takes_back_what_it_did() {
        let (_app, c, env, part) = seeded();
        c.execute("UPDATE parts SET status = 'hold'", []).unwrap();
        let answers = json!([{ "key": "no", "kind": "no_quote", "text": "견적 안 함" }, { "key": "check", "kind": "add_line", "text": "검사" }, { "key": "who", "kind": "assign", "text": "민준" }]);
        one_rule(&c, &env, only("dim_l", "ge", json!(100)), answers);
        let now = || reviews(&c, part).unwrap().remove(0);
        let choose = |key: &str| answer(&c, &env, &json!({ "id": now()["id"], "rev": now()["rev"], "key": key })).unwrap();
        let ops = || count(&c, "SELECT count(*) FROM operations", []).unwrap();
        choose("check");
        choose("check");
        assert_eq!(ops(), 1);
        choose("no");
        assert_eq!((ops(), status(&c, part).unwrap()), (0, "no_quote".into()));
        choose("who");
        assert_eq!((status(&c, part).unwrap(), now()["assignee"].as_str()), ("hold".into(), Some("민준")));
        choose("check");
        c.execute("UPDATE operations SET rev = 2", []).unwrap();
        cancel(&c, &env, &json!({ "id": now()["id"] })).unwrap();
        assert_eq!((ops(), now()["state"].as_str(), &now()["answer"]), (1, Some("open"), &Value::Null));
        let stale = answer(&c, &env, &json!({ "id": now()["id"], "rev": 1, "key": "no" })).unwrap();
        assert_eq!(stale["conflict"]["rev"], now()["rev"]);
    }

    #[test]
    fn a_confirmed_part_is_left_alone() {
        let (_app, c, env, part) = seeded();
        c.execute("UPDATE parts SET confirmed_at = 1, material = '', dim_l = 900000000", []).unwrap();
        look(&c, &env, part).unwrap();
        look_all(&c, &env).unwrap();
        assert!(names(&c, part).is_empty());
    }

    #[test]
    fn asks_for_what_the_drawing_leaves_out() {
        let (_app, c, env, part) = seeded();
        c.execute("DELETE FROM rules", []).unwrap();
        c.execute("UPDATE parts SET material = '', x = NULL", []).unwrap();
        let missing = || reviews(&c, part).unwrap().iter().filter(|r| r["state"] == "open").map(|r| r["missing"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        look(&c, &env, part).unwrap();
        assert_eq!(missing(), ["material", "dims"]);
        c.execute("INSERT INTO files (part_id, name, kind, size, pages, folder, state, at) VALUES (?1, 'a.png', 'png', 1, 1, '1', 'reading', 1)", [part]).unwrap();
        put(&c, part, "dimension", "20", json!({ "value": 20 }));
        put(&c, part, "thread", "M6", json!({ "grade": "M6" }));
        let finish = put(&c, part, "finish", "ANODIZE", json!({ "word": "anodize" }));
        look(&c, &env, part).unwrap();
        assert_eq!(missing(), ["material", "dims"]);
        c.execute("UPDATE files SET state = 'read'", []).unwrap();
        look(&c, &env, part).unwrap();
        assert_eq!(missing(), ["material", "dims", "unit", "tolerance", "finish", "thread"]);
        c.execute("UPDATE parts SET material = 'POM', x = 1, drawing_unit_set = 1", []).unwrap();
        c.execute("UPDATE findings SET text = 'ANODIZE BLACK' WHERE id = ?1", [finish]).unwrap();
        c.execute("UPDATE findings SET value = json_set(value, '$.through', json('true')) WHERE kind = 'thread'", []).unwrap();
        put(&c, part, "general_tolerance", ".X ±0.2", json!({}));
        look(&c, &env, part).unwrap();
        assert_eq!((missing().len(), names(&c, part).iter().filter(|n| n.1 == "filled").count()), (0, 6));
    }

    #[test]
    fn a_finish_is_specified_by_a_standard_thickness_colour_or_grade() {
        for text in ["ANODIZE PER MIL-A-8625", "아노다이징 10 µm", "흑색 아노다이징", "HARD ANODIZE", "ANODIZE TYPE II", "HEAT TREAT 45 HRC", "白アルマイト 透明"] {
            assert!(finish_is_specified(text), "{text}");
        }
        for text in ["ANODIZE", "아노다이징 처리", "ZINC PLATING", "BREAK SHARP EDGES C0.3"] {
            assert!(!finish_is_specified(text), "{text}");
        }
    }

    #[test]
    fn shows_what_was_done_with_the_same_question() {
        let (_app, c, env, part) = seeded();
        let other = fixture::part(&c);
        c.execute("UPDATE parts SET dim_l = 400000000, number = 'P-' || id", []).unwrap();
        one_rule(&c, &env, only("dim_l", "ge", json!(300)), named());
        let theirs = reviews(&c, other).unwrap().remove(0);
        answer(&c, &env, &json!({ "id": theirs["id"], "rev": theirs["rev"], "key": "ok" })).unwrap();
        let mine = reviews(&c, part).unwrap().remove(0);
        let got = past(&c, &env, &json!({ "id": mine["id"] })).unwrap();
        assert_eq!((&got["items"][0]["id"], &got["items"][0]["answer"]), (&json!(other), &json!({ "key": "ok", "text": "확인함" })));
        assert_eq!(got["items"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn a_seeded_rule_survives_being_saved_by_the_screen() {
        let (_app, c, env, _) = seeded();
        seed(&c, &env).unwrap();
        let all = list(&c, &env, &Value::Null).unwrap();
        assert_eq!(all["rules"].as_array().unwrap().len(), 5);
        let mut rule = all["rules"][3].clone();
        // The screen knows nothing of `each`.
        rule["answers"][0].as_object_mut().unwrap().remove("each");
        let saved = save(&c, &env, &rule).unwrap();
        assert_eq!(saved["rules"][3]["answers"][0]["each"], "finish");
        assert_eq!(save(&c, &env, &rule).unwrap()["conflict"]["rev"], 2);
    }

    #[test]
    fn what_the_model_found_unclear_is_asked_once() {
        let (_app, c, env, part) = seeded();
        c.execute("DELETE FROM rules", []).unwrap();
        let found = |quote: &str| ("두 값이 달라요".to_string(), "앞과 옆이 달라요".to_string(), quote.to_string());
        c.execute("INSERT INTO files (id, part_id, name, kind, size, pages, folder, at) VALUES (7, ?1, 'a', 'pdf', 1, 1, 'a', 1), (8, ?1, 'b', 'pdf', 1, 1, 'b', 1)", [part]).unwrap();
        unclear(&c, &env, part, 7, &[found("70"), found("72")]).unwrap();
        let first = reviews(&c, part).unwrap().remove(0);
        assert_eq!((first["missing"].as_str(), first["answers"].as_array().unwrap().len()), (Some("ai:1"), 2));
        answer(&c, &env, &json!({ "id": first["id"], "rev": first["rev"], "key": "ask" })).unwrap();
        unclear(&c, &env, part, 7, &[found("70"), found("9")]).unwrap();
        look(&c, &env, part).unwrap();
        assert_eq!(reviews(&c, part).unwrap().iter().map(|r| r["evidence"][0]["text"].as_str().unwrap().to_string()).collect::<Vec<_>>(), ["9", "70"]);
        // Another drawing of the part has questions of its own, and they go with it.
        unclear(&c, &env, part, 8, &[found("5")]).unwrap();
        look(&c, &env, part).unwrap();
        let quotes = || reviews(&c, part).unwrap().iter().filter(|r| r["state"] == "open").map(|r| r["evidence"][0]["text"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(quotes(), ["9", "5"]);
        c.execute("DELETE FROM files WHERE id = 7", []).unwrap();
        look(&c, &env, part).unwrap();
        assert_eq!(quotes(), ["5"]);
    }

    fn add_file(c: &Connection, part: i64, texts: &Value, state: &str) -> i64 {
        c.execute("INSERT INTO files (part_id, name, kind, size, pages, folder, state, way, at) VALUES (?1, 'x', 'pdf', 1, 1, 'x', ?2, 'image', 1)", (part, state)).unwrap();
        let file = c.last_insert_rowid();
        c.execute("INSERT INTO pages (file_id, n, w, h, texts, read) VALUES (?1, 1, 2200, 1527, ?2, 1)", (file, texts.to_string())).unwrap();
        file
    }

    #[test]
    fn a_scan_beside_a_drawing_with_text_counts_too() {
        let (_app, c, env, part) = seeded();
        example(&c, part);
        let scan = add_file(&c, part, &json!([]), "read");
        let spec = put(&c, part, "spec", "ASTM B221", json!({}));
        c.execute("UPDATE findings SET file_id = ?2, page = 1, box = '[0.1,0.1,0.1,0.1]' WHERE id = ?1", [spec, scan]).unwrap();
        look(&c, &env, part).unwrap();
        assert!(names(&c, part).iter().any(|n| n.0 == "규격 번호 있음"));
        // On the page with text a model's own words do not count, a person's do.
        c.execute("UPDATE findings SET file_id = (SELECT min(id) FROM files) WHERE id = ?1", [spec]).unwrap();
        look(&c, &env, part).unwrap();
        assert!(!names(&c, part).iter().any(|n| n.0 == "규격 번호 있음"));
        c.execute("UPDATE findings SET by = 'person' WHERE id = ?1", [spec]).unwrap();
        look(&c, &env, part).unwrap();
        assert!(names(&c, part).iter().any(|n| n.0 == "규격 번호 있음"));
    }

    #[test]
    fn a_deleted_drawing_takes_its_questions_along() {
        let (_app, c, env, part) = seeded();
        c.execute("DELETE FROM rules", []).unwrap();
        c.execute("UPDATE parts SET material = '', drawing_unit_set = 0", []).unwrap();
        let file = add_file(&c, part, &json!([]), "read");
        for (kind, text, value) in [("dimension", "60", json!({ "value": 60 })), ("thread", "M6", json!({ "grade": "M6" })), ("finish", "ANODIZE", json!({ "word": "anodize" }))] {
            let id = put(&c, part, kind, text, value);
            c.execute("UPDATE findings SET file_id = ?2, page = 1 WHERE id = ?1", [id, file]).unwrap();
        }
        look(&c, &env, part).unwrap();
        assert_eq!(open_count(&c, part).unwrap(), 5);
        c.execute("DELETE FROM files", []).unwrap();
        look(&c, &env, part).unwrap();
        assert_eq!(reviews(&c, part).unwrap().iter().map(|r| r["missing"].as_str().unwrap().to_string()).collect::<Vec<_>>(), ["material"]);
    }

    #[test]
    fn the_same_answer_again_does_not_add_the_work_twice() {
        let (_app, c, env, part) = seeded();
        one_rule(&c, &env, only("radius", "le", json!(8)), json!([{ "key": "check", "kind": "add_line", "text": "검사" }, { "key": "ok", "kind": "named", "text": "확인함" }]));
        put(&c, part, "dimension", "R8", json!({ "form": "radius", "value": 8 }));
        look(&c, &env, part).unwrap();
        let now = || reviews(&c, part).unwrap().remove(0);
        let choose = |key: &str| answer(&c, &env, &json!({ "id": now()["id"], "rev": now()["rev"], "key": key })).unwrap();
        let ops = || count(&c, "SELECT count(*) FROM operations", []).unwrap();
        choose("check");
        c.execute("UPDATE operations SET rev = 2, name = '치수 검사', base = '{\"setup_cs\":60000}'", []).unwrap();
        put(&c, part, "dimension", "R5", json!({ "form": "radius", "value": 5 }));
        look(&c, &env, part).unwrap();
        assert_eq!(now()["state"], "open");
        choose("check");
        assert_eq!(ops(), 1);
        choose("ok");
        c.execute("UPDATE operations SET name = '검사'", []).unwrap();
        choose("check");
        assert_eq!(ops(), 1);
    }

    #[test]
    fn each_finish_is_asked_about_by_itself() {
        let (_app, c, env, part) = seeded();
        put(&c, part, "finish", "ANODIZE BLACK", json!({ "word": "anodize" }));
        let deburr = put(&c, part, "finish", "DEBURR ALL EDGES", json!({ "word": "deburr" }));
        look(&c, &env, part).unwrap();
        let finishes = || reviews(&c, part).unwrap().into_iter().filter(|r| r["name"] == "후처리 있음").collect::<Vec<_>>();
        assert_eq!(finishes().iter().map(|r| (r["evidence"][0]["text"].as_str().unwrap().to_string(), r["evidence"].as_array().unwrap().len(), r["answers"].as_array().unwrap().len())).collect::<Vec<_>>(), [("ANODIZE BLACK".into(), 1, 2), ("DEBURR ALL EDGES".into(), 1, 2)]);
        for r in finishes() {
            answer(&c, &env, &json!({ "id": r["id"], "rev": r["rev"], "key": r["answers"][0]["key"] })).unwrap();
        }
        let lines: Vec<String> = all(&c, "SELECT name FROM operations WHERE place = 'outside' ORDER BY id", [], |r| r.get(0)).unwrap();
        assert_eq!(lines, ["아노다이징", "버 제거"]);
        let rule = list(&c, &env, &Value::Null).unwrap()["rules"][3]["id"].to_string();
        assert_eq!(list(&c, &env, &Value::Null).unwrap()["hits"][rule], 1);
        cancel(&c, &env, &json!({ "id": finishes()[1]["id"] })).unwrap();
        c.execute("DELETE FROM findings WHERE id = ?1", [deburr]).unwrap();
        look(&c, &env, part).unwrap();
        assert_eq!(finishes().len(), 1);
    }

    #[test]
    fn a_crowded_page_does_not_hold_up_the_storage() {
        let (_app, c, env, part) = seeded();
        // Shaped as a dense sheet: columns of short pieces, some of them two pieces to a line.
        let texts = |n: usize| (0..n).map(|i| json!({ "s": if i % 3 == 0 { format!("{}", 10 + i % 90) } else { format!("±0.{}", 1 + i % 9) }, "box": [0.02 + 0.016 * (i % 60) as f64, 0.01 + 0.0095 * (i / 60) as f64, 0.012, 0.006] })).collect::<Vec<_>>();
        let spent = |n: usize| {
            c.execute("DELETE FROM files", []).unwrap();
            add_file(&c, part, &json!(texts(n)), "read");
            let first = std::time::Instant::now();
            look(&c, &env, part).unwrap();
            let first = first.elapsed();
            let next = std::time::Instant::now();
            finding::add(&c, &json!({ "part": part, "kind": "note", "text": "x" })).unwrap();
            look(&c, &env, part).unwrap();
            (first.as_secs_f64(), next.elapsed().as_secs_f64())
        };
        let (small, large) = (spent(1500), spent(6000));
        eprintln!("1,500 pieces {small:?}, 6,000 pieces {large:?}, 3,000 pieces {:?}", spent(3000));
        // Four times as much text, not sixteen times as long.
        assert!(large.0 < 9.0 * small.0.max(0.01), "{small:?} {large:?}");
        assert!(large.1 < 2.0, "{large:?}");
    }
}
