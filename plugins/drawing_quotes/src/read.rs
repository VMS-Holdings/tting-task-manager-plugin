//! Reads a drawing: the model looks at the pictures, the code holds what it said against the text of the page, and rules read the
//! text when the model does not answer. What a person wrote, corrected or deleted stays as it is.
use crate::ask::{self, Look, list_of, strict};
use crate::finding::{self, parsed};
use crate::scan::{self, Commas, Found, Line, around, norm, numbers, squash};
use crate::{files, parts, rules};
use plugin_kit::App;
use plugin_kit::db::{self, all, one};
use plugin_kit::rpc::{Out, Rpc, lock, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

/// Later pages can be looked at but are not read.
pub const PAGES: i64 = 10;
/// The pages the first call sees.
const FIRST: usize = 3;
const AT_ONCE: usize = 2;
const SECONDS: u64 = 180;
/// `claude` runs at the same time, over all drawings.
const CALLS: usize = 4;
/// After this many failures a way is not tried again for the rest of the drawing.
const FAILURES: usize = 2;
const ITEMS: usize = 2000;
const UNCLEAR: usize = 5;
const TITLE_MAX: usize = 80;
const WHY_MAX: usize = 300;
/// Boxes are asked for in thousandths of the page.
const GRID: f64 = 1000.0;

const NOTATION: &str = "Write `text` as the drawing does, with these signs: Ø diameter, R radius, ± , ° , × , `2X ` in front for a number of times, DEPTH 12, THRU,
⌴ counterbore, ⌵ countersink, `+0.02/-0.01` for an upper and lower deviation, `10.02/9.98` for two limits, `[12]` for a boxed basic size, `(12)` for a reference size.
Never work out, round or convert a number, and never give one that is not written there.
`box` is where the text stands: [left, top, width, height] in thousandths of the width and height of its page.";

const OVERVIEW: &str = "You read a mechanical drawing for the person who has to quote the part. You see its first pages, in order.
Give what holds for the whole part. Leave out nothing that is written and add nothing that is not. Use null for a field that the drawing does not give.
- `number`, `revision`, `name`, `material`, `unit`: from the title block or the notes, only the value and not its label. `unit` is the text that says millimetres or inches.
- `needs`: one entry for each line of the notes and each general instruction, without its number in the list. `kind` is
  `finish` for a surface or heat treatment, coating, plating, paint or removing burrs, with its standard, colour, thickness and grade, but without a label such as `FINISH:`;
  `general_tolerance` for the tolerances of sizes that have none of their own, as one entry with the whole line or table;
  `spec` for the number of a standard, such as ASTM B221, also when it stands in another entry;
  `note` for everything else that is asked for, such as breaking sharp edges.
- `size`: the three outside sizes of the finished part, each copied from one size that is written on the drawing: `x` the largest, `y` the next and `z` the smallest, which may be a thickness.
  A round part has its largest diameter as both `x` and `y`, and its full length as `z`. The thickness of a sheet may stand with the material. Use null rather than adding sizes together.
- `unclear`: at most 5 places where two things that are written contradict each other, or where one text can be read as two different sizes. Most drawings have none, and then the list is empty.
  Drawings are often not to scale: never compare a size with how large something is drawn. How a datum, a tolerance or an inspection is meant, and what a shop decides by itself, is not unclear. A missing material, unit, general tolerance, finish standard, thread depth or outside size is checked elsewhere: leave it out. `quote` is the text on the drawing it is about,
  `title` says it in at most 40 characters and `why` in one sentence, both in";

const PAGE: &str = "You read one page of a mechanical drawing for the person who has to quote the part.
Give every size and every feature that is written on the views, each one once. Look along every dimension line, also at text that stands upright, and at every leader and frame.
Leave out the title block, the notes except for their heading, the general tolerances, the scale and the letters at the edge of the sheet.
`kind` is one of
- `dimension`: a length, diameter, radius or angle with its tolerance. The diameter of a shaft or another outside diameter is one too.
- `hole`: the diameter of a hole, with its count, tolerance, depth or THRU. It is not a `dimension` as well.
- `thread`: such as `2X M6×1 DEPTH 12` or `1/4-20 UNC THRU`.
- `countersink`, `counterbore`: an entry of its own, also when it stands under a hole.
- `chamfer`: such as `C3` or `3 × 45°`. `surface`: a roughness such as `Ra 1.6`. `bend`: such as `UP 90° R2`. `weld`: the text at a weld sign.
- `gdt`: a frame with a geometric tolerance. Write the name of its sign first, then the rest: `position Ø0.05 (M) A B`. The names are position, flatness, straightness, circularity, cylindricity, profile_line, profile_surface,
  perpendicularity, parallelism, angularity, runout, total_runout, concentricity, symmetry. Put `;` between the rows of one frame.
- `datum`: the letter in the box at a datum triangle, without the letters inside of `gdt` frames.
- `view`, `section`, `detail`: the caption of a view. `notes`: the heading above the notes, without the notes.";

const WITH_TEXTS: &str = "The text the file itself holds, as [text, left, top, width, height] in thousandths. The numbers in it are right. Signs may be missing, and one size may be in several pieces:";
const ONLY_TEXTS: &str = "You do not see the page, only the pieces of its text with their places. Pieces that stand close together belong together. Lines and signs that were drawn are missing.";

fn place() -> Value {
    json!({ "type": "array", "items": { "type": "integer" }, "minItems": 4, "maxItems": 4 })
}

fn or_null(schema: Value) -> Value {
    json!({ "anyOf": [schema, { "type": "null" }] })
}

fn overview_schema() -> Value {
    let words = || json!({ "type": "string" });
    let spot = || or_null(strict(json!({ "text": words(), "page": { "type": "integer" }, "box": place() })));
    let size = || or_null(words());
    strict(json!({
        "number": spot(), "revision": spot(), "name": spot(), "material": spot(), "unit": spot(),
        "needs": list_of(json!({ "kind": { "type": "string", "enum": ["finish", "general_tolerance", "spec", "note"] }, "text": words(), "page": { "type": "integer" }, "box": place() })),
        "size": strict(json!({ "x": size(), "y": size(), "z": size() })),
        "unclear": list_of(json!({ "title": words(), "why": words(), "quote": words() })),
    }))
}

fn page_schema() -> Value {
    let kinds = ["dimension", "hole", "thread", "countersink", "counterbore", "chamfer", "surface", "gdt", "datum", "weld", "bend", "view", "section", "detail", "notes"];
    strict(json!({ "items": list_of(json!({ "kind": { "type": "string", "enum": kinds }, "text": { "type": "string" }, "box": place() })) }))
}

// --- what runs now ---

struct Run {
    db: PathBuf,
    file: i64,
    stop: Arc<AtomicBool>,
}

static RUNS: Mutex<Vec<Run>> = Mutex::new(Vec::new());

/// The files that are being read.
pub fn reading() -> Vec<i64> {
    lock(&RUNS).iter().map(|r| r.file).collect()
}

/// One reading of one file. A second one cannot begin until it ends or is stopped.
struct Job {
    file: i64,
    part: i64,
    stop: Arc<AtomicBool>,
    /// The first call is still to be made.
    overview: bool,
    way_before: Option<Way>,
    looks_failed: AtomicUsize,
    texts_failed: AtomicUsize,
}

impl Job {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        lock(&RUNS).retain(|r| !Arc::ptr_eq(&r.stop, &self.stop));
    }
}

static SLOTS: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());

struct Slot;

impl Slot {
    fn take() -> Slot {
        let mut used = lock(&SLOTS.0);
        while *used >= CALLS {
            used = SLOTS.1.wait(used).unwrap_or_else(|e| e.into_inner());
        }
        *used += 1;
        Slot
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        *lock(&SLOTS.0) -= 1;
        SLOTS.1.notify_one();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
enum Way {
    Image,
    Text,
    Rules,
}

impl Way {
    fn name(self) -> &'static str {
        match self {
            Way::Image => "image",
            Way::Text => "text",
            Way::Rules => "rules",
        }
    }

    fn of(name: &str) -> Way {
        match name {
            "image" => Way::Image,
            "text" => Way::Text,
            _ => Way::Rules,
        }
    }
}

// --- the calls of the screen ---

pub fn start(app: &Arc<App>, args: &Value) -> Rpc {
    if args["at_once"] == true {
        app.write(|c| Ok(db::put_setting(c, "read_at_once", &json!(true)).map(|()| Value::Null)?))?;
    }
    let job = begin(app, args["file"].as_i64().unwrap_or(0), args["again"] == true)?;
    let app = app.clone();
    thread::spawn(move || work(&app, job));
    Ok(json!({ "started": true }))
}

/// The same without a thread of its own, for the tests.
#[cfg(test)]
pub fn run(app: &App, file: i64, again: bool) -> Out<()> {
    work(app, begin(app, file, again)?);
    Ok(())
}

pub fn stop(app: &App, file: i64) -> Rpc {
    let db = app.env().db;
    lock(&RUNS).retain(|r| {
        let this = r.file == file && r.db == db;
        if this {
            r.stop.store(true, Ordering::SeqCst);
        }
        !this
    });
    let env = app.env();
    app.write(|c| {
        c.execute("UPDATE files SET state = 'paused' WHERE id = ?1 AND state = 'reading'", [file])?;
        if let Some(part) = one(c, "SELECT part_id FROM files WHERE id = ?1", [file], |r| r.get(0))? {
            rules::look(c, &env, part)?;
        }
        db::bump(c)?;
        Ok(json!({ "ok": true }))
    })
}

/// The person writes this drawing down by hand and is not asked again.
pub fn skip(app: &App, _file: i64) -> Rpc {
    app.write(|c| {
        db::put_setting(c, "asked", &json!(true))?;
        db::bump(c)?;
        Ok(json!({ "ok": true }))
    })
}

/// What was being read when the plugin ended can be read on.
pub fn wake(c: &Connection) -> Out<()> {
    let now = json!(reading()).to_string();
    c.execute("UPDATE files SET state = 'paused' WHERE state = 'reading' AND id NOT IN (SELECT value FROM json_each(?1))", [now])?;
    Ok(())
}

// --- the reading ---

fn begin(app: &App, file: i64, again: bool) -> Out<Job> {
    let db_path = app.env().db;
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut runs = lock(&RUNS);
        if runs.iter().any(|r| r.file == file && r.db == db_path) {
            return Err(user("error.busy"));
        }
        runs.push(Run { db: db_path, file, stop: stop.clone() });
    }
    // From here on the job takes the entry away again when it is dropped.
    let mut job = Job { file, part: 0, stop, overview: true, way_before: None, looks_failed: AtomicUsize::new(0), texts_failed: AtomicUsize::new(0) };
    app.write(|c| {
        let found = one(c, "SELECT part_id, way FROM files WHERE id = ?1", [file], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?)))?;
        let (part, way) = found.ok_or_else(|| user("error.gone"))?;
        finding::can_change(c, part)?;
        let sql = "SELECT count(*), coalesce(sum(read), 0) FROM pages WHERE file_id = ?1 AND n <= ?2";
        let (pages, read): (i64, i64) = one(c, sql, [file, PAGES], |r| Ok((r.get(0)?, r.get(1)?)))?.unwrap_or_default();
        if pages == 0 {
            return Err(user("error.bad_file"));
        }
        let fresh = again || way.is_none() || read == pages;
        if fresh {
            c.execute("UPDATE pages SET read = 0 WHERE file_id = ?1", [file])?;
        }
        c.execute("UPDATE files SET state = 'reading' WHERE id = ?1", [file])?;
        db::put_setting(c, "asked", &json!(true))?;
        db::bump(c)?;
        (job.part, job.overview, job.way_before) = (part, fresh, way.as_deref().map(Way::of));
        Ok(Value::Null)
    })?;
    Ok(job)
}

struct Page {
    n: i64,
    lines: Vec<Line>,
    read: bool,
    /// `None`: nothing is written on any page.
    commas: Option<Commas>,
}

fn pages(c: &Connection, file: i64) -> Out<Vec<Page>> {
    let rows: Vec<(i64, f64, f64, bool)> =
        all(c, "SELECT n, w, h, read FROM pages WHERE file_id = ?1 AND n <= ?2 ORDER BY n", [file, PAGES], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    let page = |(n, w, h, read): (i64, f64, f64, bool)| Ok(Page { n, lines: scan::lines(&files::texts(c, file, n)?, if h > 0.0 { w / h } else { 1.0 }), read, commas: None });
    let mut pages: Vec<Page> = rows.into_iter().map(page).collect::<Out<_>>()?;
    let commas = scan::settle_commas(&mut pages.iter_mut().map(|p| &mut p.lines).collect::<Vec<_>>());
    if pages.iter().any(|p| !p.lines.is_empty()) {
        pages.iter_mut().for_each(|p| p.commas = Some(commas));
    }
    Ok(pages)
}

/// How the numbers of an answer are read: as those of the drawing, or when that is a picture only, as the answer writes them.
fn commas_of(page: &Page, said: &Value) -> Commas {
    fn texts<'a>(v: &'a Value, out: &mut Vec<&'a str>) {
        match v {
            Value::String(s) => out.push(s),
            Value::Array(a) => a.iter().for_each(|v| texts(v, out)),
            Value::Object(o) => o.values().for_each(|v| texts(v, out)),
            _ => {}
        }
    }
    page.commas.unwrap_or_else(|| {
        let mut all = Vec::new();
        texts(said, &mut all);
        scan::commas(all.into_iter())
    })
}

fn work(app: &App, job: Job) {
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read_all(app, &job)));
    let read = match done {
        Ok(Ok(())) => finish(app, &job),
        Ok(Err(e)) => Err(e),
        Err(_) => Err(user("error.failed")),
    };
    if let Err(e) = read {
        eprintln!("reading ended early: {}", e.1);
        let paused = "UPDATE files SET state = 'paused' WHERE id = ?1 AND state = 'reading'";
        if !job.stopped()
            && let Err(e) = app.write(|c| Ok(c.execute(paused, [job.file]).and_then(|_| db::bump(c)).map(|()| Value::Null)?))
        {
            eprintln!("the drawing stays marked as being read: {}", e.1);
        }
    }
}

fn read_all(app: &App, job: &Job) -> Out<()> {
    let pages = pages(&app.db()?, job.file)?;
    let written = pages.iter().any(|p| !p.lines.is_empty());
    if job.overview && !job.stopped() {
        let first = &pages[..pages.len().min(FIRST)];
        match ask_overview(app, job, first) {
            Some((answer, way)) => save_overview(app, job, &pages, overview(&answer, first), way)?,
            None if written => save_overview(app, job, &pages, by_rules(&pages), Way::Rules)?,
            None => return Ok(()),
        }
    }
    let next = AtomicUsize::new(0);
    let failed = Mutex::new(None);
    let to_read: Vec<&Page> = pages.iter().filter(|p| job.overview || !p.read).collect();
    thread::scope(|s| {
        for _ in 0..AT_ONCE.min(to_read.len()) {
            s.spawn(|| {
                while let Some(page) = to_read.get(next.fetch_add(1, Ordering::SeqCst)).filter(|_| !job.stopped()) {
                    let by_rule = || scan::read(&page.lines).into_iter().filter(|f| of_page(f.kind)).map(|f| New::by_rule(f, page.n)).collect::<Vec<_>>();
                    let said = ask_page(app, job, page).map(|(answer, way)| (sizes_and_features(&answer, page), way));
                    // Nothing at all for a page with sizes on it is no answer.
                    let said = said.filter(|(found, _)| !found.is_empty() || !by_rule().iter().any(|n| n.kind == "dimension" || n.kind == "hole"));
                    let read = match said {
                        Some((found, way)) => save_page(app, job, page, found, way),
                        None if written => save_page(app, job, page, by_rule(), Way::Rules),
                        None => Ok(()),
                    };
                    if let Err(e) = read {
                        *lock(&failed) = Some(e);
                        break;
                    }
                }
            });
        }
    });
    lock(&failed).take().map_or(Ok(()), Err)
}

fn of_page(kind: &str) -> bool {
    matches!(finding::group(kind), Some("features" | "dims" | "areas"))
}

/// The pictures first, then the text alone. `None`: neither was answered.
fn ask_model(app: &App, job: &Job, pages: &[&Page], task: &str, schema: &Value) -> Option<(Value, Way)> {
    let grid = |b: [f64; 4]| b.map(|v| (v * GRID).round());
    let text = |p: &Page| -> Vec<Value> { p.lines.iter().take(1000).map(|l| (l, grid(l.b))).map(|(l, b)| json!([l.s, b[0], b[1], b[2], b[3]])).collect() };
    let texts: Vec<Value> = pages.iter().map(|p| json!({ "page": p.n, "texts": text(p) })).collect();
    let written = pages.iter().any(|p| !p.lines.is_empty());
    if job.looks_failed.load(Ordering::SeqCst) < FAILURES {
        let pngs: Out<Vec<Vec<u8>>> = pages.iter().map(|p| files::page_png(app, job.file, p.n)).collect();
        if let Ok(pngs) = pngs.inspect_err(|e| eprintln!("the picture of a page: {}", e.1)) {
            let _slot = Slot::take();
            if job.stopped() {
                return None;
            }
            let known = if written { format!("\n{WITH_TEXTS}\n{}", json!(texts)) } else { String::new() };
            match ask::look(app, &pngs, &format!("{task}\n{NOTATION}{known}"), schema, SECONDS) {
                Look::Said(answer) => return Some((answer, Way::Image)),
                Look::Failed => job.looks_failed.fetch_add(1, Ordering::SeqCst),
                Look::Missing => job.looks_failed.fetch_add(FAILURES, Ordering::SeqCst),
            };
        }
    }
    if !written || job.stopped() || job.texts_failed.load(Ordering::SeqCst) >= FAILURES {
        return None;
    }
    let answer = ask::json(app, &format!("{task}\n{NOTATION}\n{ONLY_TEXTS}"), &json!({ "pages": texts }), schema, SECONDS);
    if answer.is_none() {
        job.texts_failed.fetch_add(1, Ordering::SeqCst);
    }
    answer.map(|a| (a, Way::Text))
}

fn ask_overview(app: &App, job: &Job, first: &[Page]) -> Option<(Value, Way)> {
    let task = format!("{OVERVIEW} {}.", ask::language(&app.env().lang));
    ask_model(app, job, &first.iter().collect::<Vec<_>>(), &task, &overview_schema())
}

fn ask_page(app: &App, job: &Job, page: &Page) -> Option<(Value, Way)> {
    ask_model(app, job, &[page], PAGE, &page_schema())
}

// --- what was said against what is written ---

/// A finding that is not saved yet.
#[derive(Debug, Clone)]
struct New {
    kind: &'static str,
    text: String,
    value: Value,
    page: i64,
    b: Option<[f64; 4]>,
    by: &'static str,
    proof: &'static str,
    /// What the same text has in common however it is written.
    key: String,
}

impl New {
    fn by_rule(f: Found, page: i64) -> New {
        New { key: squash(&f.text), kind: f.kind, text: clip(&f.text, finding::TEXT_MAX), value: f.value, page, b: f.b, by: "rules", proof: if f.sure { "match" } else { "check" } }
    }
}

fn clip(text: &str, most: usize) -> String {
    text.trim().chars().take(most).collect()
}

/// The lines of a page, and which of them were already found.
struct Sheet<'a> {
    lines: &'a [Line],
    seen: Vec<Seen>,
    used: Vec<bool>,
}

/// One line in the forms it is compared in.
struct Seen {
    squashed: String,
    normal: String,
    numbers: Vec<i64>,
    words: Vec<String>,
}

struct Spot {
    lines: Vec<usize>,
    b: [f64; 4],
}

fn middle(b: [f64; 4]) -> (f64, f64) {
    (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0)
}

fn away(a: [f64; 4], b: [f64; 4]) -> f64 {
    let ((ax, ay), (bx, by)) = (middle(a), middle(b));
    (ax - bx).hypot(ay - by)
}

/// `part` stands in `whole` and does not begin or end within a number or word.
fn stands_in(whole: &str, part: &str) -> bool {
    let cut = |a: Option<char>, b: Option<char>| a.zip(b).is_some_and(|(a, b)| (a.is_alphabetic() && b.is_alphabetic() && a.is_ascii() && b.is_ascii()) || ((a.is_ascii_digit() || a == '.') && (b.is_ascii_digit() || b == '.')));
    !part.is_empty() && whole.match_indices(part).any(|(at, _)| !cut(whole[..at].chars().next_back(), part.chars().next()) && !cut(part.chars().next_back(), whole[at + part.len()..].chars().next()))
}

/// `false` when a number of `part` is missing in `whole`, counting each as often as it is there.
fn holds(whole: &[i64], part: &[i64]) -> bool {
    let mut left = whole.to_vec();
    part.iter().all(|n| left.iter().position(|l| l == n).map(|i| left.swap_remove(i)).is_some())
}

fn words(text: &str) -> Vec<String> {
    norm(text).to_uppercase().split(|c: char| !c.is_alphabetic()).filter(|w| w.chars().count() > 1).map(String::from).collect()
}

/// A word or two may be written otherwise, such as DEPTH for its sign. Of a sentence most words have to be there.
fn mostly(said: &[String], there: &[String]) -> bool {
    said.len() < 3 || said.iter().filter(|w| there.contains(w)).count() * 5 >= said.len() * 4
}

impl<'a> Sheet<'a> {
    fn new(lines: &'a [Line]) -> Self {
        let seen = |l: &Line| Seen { squashed: squash(&l.plain), normal: norm(&l.plain).to_uppercase(), numbers: numbers(&l.plain), words: words(&l.plain) };
        Sheet { lines, seen: lines.iter().map(seen).collect(), used: vec![false; lines.len()] }
    }

    /// Where a text stands: a line that says the same, one it is part of, or a few lines beside each other that hold its numbers.
    fn find(&self, text: &str, near: Option<[f64; 4]>) -> Option<Spot> {
        let (wanted, count, said) = (squash(text), numbers(text), words(text));
        let normal = norm(text).to_uppercase();
        let level = |l: &Seen| {
            if l.squashed == wanted {
                Some(0)
            } else if stands_in(&l.normal, &normal) || (wanted.len() > 2 && stands_in(&l.squashed, &wanted)) {
                Some(1)
            } else if !count.is_empty() && holds(&l.numbers, &count) && mostly(&said, &l.words) {
                Some(2)
            } else {
                None
            }
        };
        let far = |b: [f64; 4]| near.map_or(0.0, |n| away(n, b));
        let found = self.lines.iter().enumerate().filter_map(|(i, l)| Some(((level(&self.seen[i])?, self.used[i], far(l.b)), i)));
        let best = found.min_by(|a, b| a.0.0.cmp(&b.0.0).then(a.0.1.cmp(&b.0.1)).then(a.0.2.total_cmp(&b.0.2)));
        if let Some((_, i)) = best {
            return Some(Spot { lines: vec![i], b: self.lines[i].b });
        }
        self.beside(&count, &said, &far)
    }

    fn beside(&self, count: &[i64], said: &[String], far: &dyn Fn([f64; 4]) -> f64) -> Option<Spot> {
        let share = |i: usize| self.seen[i].numbers.iter().any(|n| count.contains(n)) || self.seen[i].words.iter().any(|w| said.contains(w));
        let seeds: Vec<usize> = (0..self.lines.len()).filter(|i| share(*i)).collect();
        let enough = |spot: &Spot| {
            let whole: Vec<&Seen> = spot.lines.iter().map(|i| &self.seen[*i]).collect();
            let there: Vec<i64> = whole.iter().flat_map(|l| l.numbers.clone()).collect();
            let seen: Vec<String> = whole.iter().flat_map(|l| l.words.clone()).collect();
            holds(&there, count) && mostly(said, &seen) && (!count.is_empty() || said.len() >= 3 || (!said.is_empty() && said.iter().all(|w| seen.contains(w))))
        };
        let mut nearest = seeds.clone();
        nearest.sort_by(|a, b| far(self.lines[*a].b).total_cmp(&far(self.lines[*b].b)));
        for seed in nearest.into_iter().take(12) {
            let mut spot = Spot { lines: vec![seed], b: self.lines[seed].b };
            while !enough(&spot) && spot.lines.len() < 12 {
                let close = |l: &Line| {
                    let gap = |a: f64, aw: f64, b: f64, bw: f64| (b - (a + aw)).max(a - (b + bw)).max(0.0);
                    gap(spot.b[0], spot.b[2], l.b[0], l.b[2]) < 1.5 * l.h && gap(spot.b[1], spot.b[3], l.b[1], l.b[3]) < 1.5 * l.h
                };
                let Some(next) = seeds.iter().copied().find(|i| !spot.lines.contains(i) && close(&self.lines[*i])) else { break };
                spot.lines.push(next);
                spot.b = around(spot.b, self.lines[next].b);
            }
            if enough(&spot) {
                return Some(spot);
            }
        }
        None
    }
}

fn said_box(v: &Value) -> Option<[f64; 4]> {
    let b: Option<Vec<f64>> = v.as_array()?.iter().map(|n| n.as_f64().map(|n| n / GRID)).collect();
    finding::on_page(&json!(b?))
}

fn overlap(a: [f64; 4], b: [f64; 4]) -> bool {
    let within = |(x, y): (f64, f64), b: [f64; 4]| x >= b[0] && x <= b[0] + b[2] && y >= b[1] && y <= b[1] + b[3];
    within(middle(a), b) || within(middle(b), a)
}

/// A text of the model, and what the code reads in it.
struct Said<'a> {
    kind: &'static str,
    /// As it is shown.
    text: &'a str,
    /// With its numbers written in one way.
    plain: String,
    value: Value,
    /// Every number of it was understood.
    whole: bool,
}

impl<'a> Said<'a> {
    fn new(kind: &'static str, text: &'a str, commas: Commas) -> Self {
        let (plain, clear) = scan::plain(text, commas);
        match scan::reading(kind, &plain) {
            Some((value, whole)) => Said { kind, text, plain, value, whole: whole && clear },
            // What no rule understands is for the person to look at, and not lost.
            None => Said { kind: "note", text, plain, value: json!({ "from": "page" }), whole: false },
        }
    }
}

/// The finding of what the model said, with its place from the text of the page when it stands there.
fn proven(said: Said, page: i64, b: Option<[f64; 4]>, sheet: &Sheet) -> Option<(New, Vec<usize>)> {
    let shown = if said.kind == "gdt" { finding::text(said.kind, &said.value) } else { said.text.to_string() };
    let searched = if said.kind == "gdt" { &shown } else { &said.plain };
    let spot = sheet.find(searched, b);
    // A row of the general tolerances is about all sizes and is none itself.
    let of_a_page = of_page(said.kind) || said.value["from"] == "page";
    if of_a_page && spot.as_ref().is_some_and(|s| s.lines.iter().all(|i| sheet.lines[*i].general)) {
        return None;
    }
    let proof = if !said.whole { "check" } else if sheet.lines.is_empty() { "image" } else if spot.is_some() { "match" } else { "check" };
    let (b, lines) = spot.map_or((b, vec![]), |s| (Some(s.b), s.lines));
    Some((New { kind: said.kind, text: clip(&shown, finding::TEXT_MAX), value: said.value, page, b, by: "ai", proof, key: squash(&shown) }, lines))
}

fn sizes_and_features(answer: &Value, page: &Page) -> Vec<New> {
    let mut sheet = Sheet::new(&page.lines);
    let commas = commas_of(page, answer);
    let mut items: Vec<(&'static str, &str, Option<[f64; 4]>)> = answer["items"].as_array().into_iter().flatten().take(ITEMS)
        .filter_map(|i| Some((finding::kind(i["kind"].as_str()?).filter(|k| of_page(k))?, i["text"].as_str()?.trim(), said_box(&i["box"]))))
        .filter(|i| !i.1.is_empty() && !scan::is_general(i.1)).collect();
    // Features first: a size that is part of one is not a finding of its own.
    items.sort_by_key(|i| i.0 == "dimension");
    let mut out: Vec<New> = Vec::new();
    for (kind, text, b) in items {
        let said = Said::new(kind, text, commas);
        let count = numbers(&said.plain);
        let Some((new, lines)) = proven(said, page.n, b, &sheet) else { continue };
        let taken = !lines.is_empty() && lines.iter().all(|i| sheet.used[*i]);
        let again = (taken || sheet.lines.is_empty() || new.kind == "note") && out.iter().any(|o| {
            let same = o.kind == new.kind && o.key == new.key;
            let part = new.kind == "dimension" && of_page(o.kind) && o.kind != "dimension" && holds(&numbers(&scan::plain(&o.text, commas).0), &count);
            (same || part) && o.b.zip(new.b).is_none_or(|(a, b)| overlap(a, b))
        });
        if again {
            continue;
        }
        for i in lines {
            sheet.used[i] = true;
        }
        out.push(new);
    }
    let mut found: Vec<Found> = out.iter().map(|n| Found { kind: n.kind, text: String::new(), value: n.value.clone(), b: n.b, sure: true }).collect();
    scan::around_holes(&mut found);
    for (new, f) in out.iter_mut().zip(found) {
        new.value = f.value;
    }
    out
}

#[derive(Default)]
struct Overview {
    found: Vec<New>,
    /// The outside sizes as they are written.
    size: [Option<String>; 3],
    unclear: Vec<(String, String, String)>,
}

fn by_rules(pages: &[Page]) -> Overview {
    let mut found: Vec<New> = Vec::new();
    for p in pages {
        for f in scan::read(&p.lines).into_iter().filter(|f| !of_page(f.kind)) {
            let once = finding::group(f.kind) == Some("setup") || f.kind == "material";
            if !(once && found.iter().any(|n| n.kind == f.kind)) {
                found.push(New::by_rule(f, p.n));
            }
        }
    }
    Overview { found, ..Overview::default() }
}

fn overview(answer: &Value, first: &[Page]) -> Overview {
    let mut sheets: Vec<Sheet> = first.iter().map(|p| Sheet::new(&p.lines)).collect();
    let mut out = Overview::default();
    let commas = first.first().map_or(Commas::Unknown, |p| commas_of(p, answer));
    let mut take = |kind: &'static str, v: &Value| {
        let text = v["text"].as_str().map(str::trim).filter(|t| !t.is_empty())?;
        let said = v["page"].as_i64().and_then(|n| first.iter().position(|p| p.n == n)).unwrap_or(0);
        let mut order: Vec<usize> = (0..first.len()).collect();
        order.sort_by_key(|i| *i != said);
        let at = order.into_iter().find(|i| sheets[*i].find(&scan::plain(text, commas).0, None).is_some()).unwrap_or(said);
        let b = said_box(&v["box"]).filter(|_| at == said);
        let mut said = Said::new(kind, text, commas);
        if said.kind != kind {
            said.value = json!({});
        }
        let (new, lines) = proven(said, first[at].n, b, &sheets[at])?;
        for i in lines {
            sheets[at].used[i] = true;
        }
        out.found.push(new);
        Some(())
    };
    for field in ["number", "revision", "name", "material", "unit"] {
        if let Some(kind) = finding::kind(field) {
            take(kind, &answer[field]);
        }
    }
    for need in answer["needs"].as_array().into_iter().flatten().take(ITEMS) {
        let kind = need["kind"].as_str().filter(|k| matches!(*k, "finish" | "general_tolerance" | "spec" | "note"));
        if let Some(kind) = kind.and_then(finding::kind) {
            take(kind, need);
        }
    }
    let mut seen = Vec::new();
    out.found.retain(|n| {
        let key = (n.kind, n.key.clone());
        let first = !seen.contains(&key);
        seen.push(key);
        first
    });
    let all: Vec<i64> = first.iter().flat_map(|p| &p.lines).flat_map(|l| numbers(&l.plain)).collect();
    let borne_out = |text: &str| all.is_empty() || holds(&all, &numbers(&scan::plain(text, commas).0));
    out.size = ["x", "y", "z"].map(|k| answer["size"][k].as_str().map(|t| scan::plain(&clip(t, 60), commas)).filter(|(t, clear)| *clear && !numbers(t).is_empty() && borne_out(t)).map(|t| t.0));
    let unclear = answer["unclear"].as_array().into_iter().flatten().filter_map(|u| {
        let field = |k: &str, most: usize| u[k].as_str().map(|t| clip(t, most)).filter(|t| !t.is_empty());
        Some((field("title", TITLE_MAX)?, field("why", WHY_MAX)?, field("quote", finding::TEXT_MAX)?))
    });
    out.unclear = unclear.filter(|u| borne_out(&u.2)).take(UNCLEAR).collect();
    out
}

// --- saving ---

/// Nothing is saved for a reading that was stopped, or for a part that was deleted or confirmed meanwhile.
fn goes_on(c: &Connection, job: &Job) -> Out<bool> {
    let sql = "SELECT count(*) FROM files f JOIN parts p ON p.id = f.part_id WHERE f.id = ?1 AND p.id = ?2 AND p.confirmed_at IS NULL";
    let there = db::count(c, sql, [job.file, job.part])? > 0;
    if !there {
        job.stop.store(true, Ordering::SeqCst);
        c.execute("UPDATE files SET state = 'paused' WHERE id = ?1 AND state = 'reading'", [job.file])?;
    }
    Ok(there && !job.stopped())
}

fn save_page(app: &App, job: &Job, page: &Page, found: Vec<New>, way: Way) -> Out<()> {
    app.write(|c| {
        if goes_on(c, job)? {
            let needs: Vec<String> = all(c, "SELECT text FROM findings WHERE file_id = ?1 AND grp = 'needs' AND deleted = 0 AND json_extract(value, '$.from') IS NULL", [job.file], |r| r.get(0))?;
            let needs: Vec<String> = needs.iter().map(|t| squash(t)).collect();
            let found = found.into_iter().filter(|n| n.kind != "note" || !needs.contains(&n.key)).collect();
            let way = if merge(c, job, Some(page.n), found, way)? { way } else { job.way_before.unwrap_or(way) };
            c.execute("UPDATE pages SET read = 1 WHERE file_id = ?1 AND n = ?2", [job.file, page.n])?;
            keep_way(c, job, way)?;
            link_sizes(c, job.part)?;
            parts::touch(c, job.part)?;
        }
        Ok(Value::Null)
    })?;
    Ok(())
}

/// The file says the weakest way any of it was read.
fn keep_way(c: &Connection, job: &Job, way: Way) -> Out<()> {
    let now: Option<String> = one(c, "SELECT way FROM files WHERE id = ?1", [job.file], |r| r.get(0))?.flatten();
    let weakest = now.map(|w| Way::of(&w)).filter(|w| *w > way).unwrap_or(way);
    c.execute("UPDATE files SET way = ?2 WHERE id = ?1", (job.file, weakest.name()))?;
    Ok(())
}

fn save_overview(app: &App, job: &Job, pages: &[Page], read: Overview, way: Way) -> Out<()> {
    let env = app.env();
    app.write(|c| {
        if !goes_on(c, job)? {
            return Ok(Value::Null);
        }
        let unit = read.found.iter().find(|n| n.kind == "unit").and_then(|n| n.value["unit"].as_str().map(String::from));
        let unit = unit.or_else(|| pages.iter().flat_map(|p| &p.lines).find_map(|l| scan::unit(&l.s)).map(String::from));
        let changed = merge(c, job, None, read.found, way)?;
        c.execute("UPDATE files SET way = ?2 WHERE id = ?1", (job.file, if changed { way } else { job.way_before.unwrap_or(way) }.name()))?;
        if changed {
            if let Some(unit) = unit {
                c.execute("UPDATE parts SET drawing_unit = ?2 WHERE id = ?1 AND drawing_unit_set = 0", (job.part, unit))?;
            }
            suggest(c, job, &read.size)?;
            rules::unclear(c, &env, job.part, job.file, &read.unclear)?;
        }
        parts::touch(c, job.part)?;
        Ok(Value::Null)
    })?;
    Ok(())
}

struct Old {
    id: i64,
    page: Option<i64>,
    kind: String,
    text: String,
    b: Option<[f64; 4]>,
    fixed: bool,
    deleted: bool,
    ai: bool,
}

/// Puts what was found in place of what was found before. `false`: it was better before and stays.
fn merge(c: &Connection, job: &Job, page: Option<i64>, mut found: Vec<New>, way: Way) -> Out<bool> {
    let sql = "SELECT id, page, kind, text, box, touched OR by = 'person', deleted, by = 'ai' FROM findings
        WHERE part_id = ?1 AND ((file_id = ?2 AND (CASE WHEN grp IN ('setup', 'needs') AND json_extract(value, '$.from') IS NULL THEN ?3 IS NULL ELSE page = ?3 END)) OR (file_id IS NULL AND by = 'person'))";
    let rows = all(c, sql, (job.part, job.file, page), |r| {
        let old = Old { id: r.get(0)?, page: r.get(1)?, kind: r.get(2)?, text: squash(&r.get::<_, String>(3)?), b: None, fixed: r.get(5)?, deleted: r.get(6)?, ai: r.get(7)? };
        Ok((old, r.get::<_, Option<String>>(4)?))
    })?;
    let with_box = |(old, b): (Old, Option<String>)| -> Out<Old> { Ok(Old { b: b.map(|b| parsed(&b)).transpose()?.as_ref().and_then(finding::on_page), ..old }) };
    let old: Vec<Old> = rows.into_iter().map(with_box).collect::<Out<_>>()?;
    let (fixed, live): (Vec<Old>, Vec<Old>) = old.into_iter().partition(|o| o.fixed || o.deleted);
    if way == Way::Rules && live.iter().any(|o| o.ai) {
        return Ok(false);
    }
    let same_page = |o: &Old, n: &New| o.page.is_none_or(|p| p == n.page);
    let same = |o: &Old, n: &New| same_page(o, n) && o.kind == n.kind && o.text == n.key;
    let on_it = |o: &Old, n: &New| o.page == Some(n.page) && o.b.zip(n.b).is_some_and(|(a, b)| overlap(a, b));
    let known = |n: &New| live.iter().any(|l| same(l, n) && on_it(l, n));
    // What was deleted goes first: the text a person corrected is kept that way, so the corrected one need not look further.
    let (deleted, corrected): (Vec<Old>, Vec<Old>) = fixed.into_iter().partition(|o| o.deleted);
    let (mut left, mut settled) = (Vec::new(), Vec::new());
    for o in deleted.into_iter().chain(corrected) {
        let again = o.b.is_some_and(|b| settled.iter().any(|(kind, s)| *kind == o.kind && overlap(b, *s)));
        let there = found.iter().position(|n| on_it(&o, n) && same(&o, n));
        // Read a little differently, it is still the one that was corrected. Another kind at the same place is another thing.
        let there = there.or_else(|| found.iter().position(|n| !o.deleted && !again && on_it(&o, n) && o.kind == n.kind && !known(n)));
        match there {
            Some(i) => {
                found.remove(i);
                settled.extend(o.b.map(|b| (o.kind.clone(), b)));
            }
            None => left.push(o),
        }
    }
    for o in left {
        if let Some(i) = found.iter().position(|n| same(&o, n) && !known(n)) {
            found.remove(i);
        }
    }
    let mut live = live;
    let mut room = finding::MOST - finding::live(c, job.part)? + live.len() as i64;
    for n in found {
        let (b, value) = (n.b.map(|b| json!(b).to_string()), n.value.to_string());
        let before = live.iter().position(|o| same(o, &n) && on_it(o, &n)).or_else(|| live.iter().position(|o| same(o, &n)));
        if let Some(i) = before {
            let old = live.remove(i);
            c.execute("UPDATE findings SET text = ?2, value = ?3, box = ?4, by = ?5, proof = ?6 WHERE id = ?1", (old.id, n.text, value, b, n.by, n.proof))?;
            room -= 1;
        } else if room > 0 {
            c.execute(
                "INSERT INTO findings (part_id, file_id, page, grp, kind, text, value, box, by, proof) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                (job.part, job.file, n.page, finding::group(n.kind), n.kind, n.text, value, b, n.by, n.proof),
            )?;
            room -= 1;
        }
    }
    for o in live {
        c.execute("DELETE FROM findings WHERE id = ?1", [o.id])?;
    }
    Ok(true)
}

fn finish(app: &App, job: &Job) -> Out<()> {
    let env = app.env();
    app.write(|c| {
        if goes_on(c, job)? {
            let sql = "SELECT count(*), coalesce(sum(read), 0) FROM pages WHERE file_id = ?1 AND n <= ?2";
            let (pages, read): (i64, i64) = one(c, sql, [job.file, PAGES], |r| Ok((r.get(0)?, r.get(1)?)))?.unwrap_or_default();
            let state = if read == 0 { "failed" } else if read < pages { "paused" } else { "read" };
            c.execute("UPDATE files SET state = ?2 WHERE id = ?1", (job.file, state))?;
            rules::look(c, &env, job.part)?;
            parts::touch(c, job.part)?;
        }
        Ok(Value::Null)
    })?;
    Ok(())
}

// --- suggestions ---

/// In mm, as text without a tail of digits that nobody wrote.
fn mm(value: &Value, drawing_in: bool) -> Option<String> {
    let inch = value["unit"].as_str().map_or(drawing_in, |u| u == "in");
    finding::nm(&value["value"], inch).filter(|v| *v > 0).map(|v| (v as f64 / 1e6).to_string())
}

fn suggest(c: &Connection, job: &Job, size: &[Option<String>; 3]) -> Out<()> {
    let sql = "SELECT f.is_main, p.drawing_unit = 'in', p.number, p.revision, p.name, p.material FROM files f JOIN parts p ON p.id = f.part_id WHERE f.id = ?1";
    let row = one(c, sql, [job.file], |r| Ok((r.get::<_, bool>(0)?, r.get::<_, bool>(1)?, [2, 3, 4, 5].map(|i| r.get::<_, String>(i).unwrap_or_default()))))?;
    let Some((is_main, drawing_in, now)) = row else { return Ok(()) };
    let put = |field: &str, value: &str, finding: Option<i64>, now: &str| -> Out<()> {
        // An attachment only fills what the main drawing leaves open.
        let keep = if is_main { "" } else { " WHERE 0" };
        let state = if value == now { "accepted" } else { "open" };
        c.execute(
            &format!("INSERT INTO suggestions (part_id, field, value, state, finding_id) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (part_id, field) DO UPDATE SET
                state = CASE WHEN value = excluded.value THEN state ELSE excluded.state END, value = excluded.value, finding_id = excluded.finding_id{keep}"),
            (job.part, field, value, state, finding),
        )?;
        Ok(())
    };
    for (field, now) in ["number", "revision", "name", "material"].into_iter().zip(&now) {
        let sql = "SELECT id, text FROM findings WHERE file_id = ?1 AND kind = ?2 AND deleted = 0 ORDER BY touched DESC, id LIMIT 1";
        let found = one(c, sql, (job.file, field), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        if let Some((id, text)) = found {
            put(field, &suggested_text(c, field, &text)?, Some(id), now)?;
        }
    }
    for (field, text) in ["x", "y", "z"].into_iter().zip(size) {
        let value = text.as_deref().and_then(|t| scan::value("dimension", t).or_else(|| lone_number(t)));
        if let Some(value) = value.and_then(|v| mm(&v, drawing_in)) {
            put(field, &value, None, "")?;
        }
    }
    Ok(())
}

/// `t1.5` with a material: one number and letters around it.
fn lone_number(text: &str) -> Option<Value> {
    match numbers(text).as_slice() {
        [only] => Some(json!({ "value": *only as f64 / 1e6, "unit": null })),
        _ => None,
    }
}

/// The grades named in a material: `6061` of `AL 6061-T6`, `S45C`, and `304` of `SUS304`.
fn grades(text: &str) -> BTreeSet<String> {
    let words = norm(text).to_uppercase();
    let words = words.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| w.len() > 2 && w.chars().any(|c| c.is_ascii_digit()));
    words.map(|w| w.strip_prefix("SUS").or(w.strip_prefix("AISI")).or(w.strip_prefix("AL")).unwrap_or(w).to_string()).filter(|w| w.len() > 2).collect()
}

/// The longest texts fit their columns, and a material that is in the list has the name it has there.
fn suggested_text(c: &Connection, field: &str, text: &str) -> Out<String> {
    let most = match field { "number" => 80, "revision" => 20, _ => 200 };
    if field == "material" {
        let names: Vec<String> = all(c, "SELECT name FROM materials", [], |r| r.get(0))?;
        if let Some(name) = names.iter().find(|n| squash(n) == squash(text)) {
            return Ok(name.clone());
        }
        let codes = grades(text);
        if let [name] = names.iter().filter(|n| grades(n).iter().any(|g| codes.contains(g))).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>()[..] {
            return Ok(name.clone());
        }
    }
    Ok(clip(text, most))
}

/// The outside sizes are read before the sizes of the pages: each gets its finding once that is there.
fn link_sizes(c: &Connection, part: i64) -> Out<()> {
    let open: Vec<(String, String)> = all(c, "SELECT field, value FROM suggestions WHERE part_id = ?1 AND field IN ('x', 'y', 'z') AND finding_id IS NULL", [part], |r| Ok((r.get(0)?, r.get(1)?)))?;
    if open.is_empty() {
        return Ok(());
    }
    let drawing_in = finding::drawing_in(c, part)?;
    let sizes: Vec<(i64, String)> = finding::of_part(c, part)?.iter().filter(|f| f["kind"] == "dimension" && f["value"]["form"] != "angle").filter_map(|f| Some((f["id"].as_i64()?, mm(&f["value"], drawing_in)?))).collect();
    for (field, value) in open {
        if let Some((id, _)) = sizes.iter().find(|s| s.1 == value) {
            c.execute("UPDATE suggestions SET finding_id = ?3 WHERE part_id = ?1 AND field = ?2", (part, field, id))?;
        }
    }
    Ok(())
}

/// In the shape of `part.suggestions`. An open one follows its finding: gone when that is deleted, and new when it is corrected.
pub fn suggestions(c: &Connection, part: i64) -> Out<Value> {
    type Row = (String, String, String, Option<i64>, Option<(String, String, String, bool)>);
    let sql = "SELECT s.field, s.value, s.state, s.finding_id, f.kind, f.text, f.value, f.deleted FROM suggestions s LEFT JOIN findings f ON f.id = s.finding_id WHERE s.part_id = ?1";
    let rows: Vec<Row> = all(c, sql, [part], |r| {
        let found = r.get::<_, Option<String>>(4)?.map(|kind| Ok::<_, plugin_kit::rusqlite::Error>((kind, r.get(5)?, r.get(6)?, r.get(7)?))).transpose()?;
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, found))
    })?;
    let drawing_in = finding::drawing_in(c, part)?;
    let mut out = Map::new();
    for (field, mut value, state, id, found) in rows {
        if let Some((kind, text, raw, deleted)) = found.filter(|_| state == "open") {
            if deleted {
                continue;
            }
            value = match kind.as_str() {
                "dimension" => mm(&parsed(&raw)?, drawing_in).unwrap_or(value),
                kind if kind == field => suggested_text(c, &field, &text)?,
                _ => value,
            };
        }
        out.insert(field, json!({ "value": value, "state": state, "finding": id }));
    }
    Ok(Value::Object(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finding::fixture::{self, BR_1042};
    use plugin_kit::serde_json::from_str;
    use std::time::Duration;

    fn sheet() -> Value {
        from_str(BR_1042).unwrap()
    }

    /// A drawing of so many pages, each with the text of the example or none.
    fn drawing(app: &App, pages: i64, texts: bool) -> (Connection, i64, i64) {
        let c = app.db().unwrap();
        let part = fixture::part(&c);
        c.execute("INSERT INTO files (part_id, name, kind, size, pages, is_main, folder, at) VALUES (?1, 'x.pdf', 'pdf', 1, ?2, 1, ?3, 1)", (part, pages, format!("f{part}"))).unwrap();
        let file = c.last_insert_rowid();
        let dir = app.env().data.join("files").join(format!("f{part}"));
        std::fs::create_dir_all(&dir).unwrap();
        for n in 1..=pages {
            let texts = if texts { sheet()["texts"].to_string() } else { "[]".into() };
            c.execute("INSERT INTO pages (file_id, n, w, h, texts) VALUES (?1, ?2, 2200, 1527, ?3)", (file, n, texts)).unwrap();
            std::fs::write(dir.join(format!("{n}.png")), b"png").unwrap();
        }
        (c, part, file)
    }

    fn thousandths(b: &Value) -> Value {
        b.as_array().unwrap().iter().map(|v| json!((v.as_f64().unwrap() * 1000.0).round() as i64)).collect()
    }

    /// What a model says that reads the example without a mistake.
    fn first_answer() -> Value {
        let sheet = sheet();
        let of = |kind: &str| sheet["findings"].as_array().unwrap().iter().filter(|f| f["kind"] == kind).map(|f| json!({ "text": f["text"], "page": 1, "box": thousandths(&f["box"]) })).collect::<Vec<_>>();
        let needs: Vec<Value> = ["finish", "note", "general_tolerance"].iter().flat_map(|k| of(k).into_iter().map(move |mut n| { n["kind"] = json!(k); n })).collect();
        json!({ "number": of("number")[0], "revision": of("revision")[0], "name": of("name")[0], "material": of("material")[0], "unit": of("unit")[0], "needs": needs, "size": { "x": "116", "y": "90", "z": "70" }, "unclear": [] })
    }

    fn page_answer() -> Value {
        let sheet = sheet();
        let items = sheet["findings"].as_array().unwrap().iter().filter(|f| of_page(f["kind"].as_str().unwrap()));
        json!({ "items": items.map(|f| json!({ "kind": f["kind"], "text": f["text"], "box": thousandths(&f["box"]) })).collect::<Vec<_>>() })
    }

    fn is_first(schema: &str) -> bool {
        schema.contains("unclear")
    }

    fn claude(value: &Value) -> Result<Value, String> {
        Ok(json!({ "stdout": format!("{{\"type\":\"system\"}}\n{}\n", json!({ "type": "result", "is_error": false, "structured_output": value })) }))
    }

    /// Reads the example as it is, with `page` in place of the answer about a page.
    fn answers(app: &App, page: Value) {
        app.host.stand_in(move |method, p| if method == "host.run" { claude(&if is_first(&p["args"].to_string()) { first_answer() } else { page.clone() }) } else { Err("not asked".into()) });
    }

    fn file_state(c: &Connection, file: i64) -> (String, Option<String>) {
        one(c, "SELECT state, way FROM files WHERE id = ?1", [file], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().unwrap()
    }

    fn texts(c: &Connection, part: i64) -> Vec<String> {
        finding::of_part(c, part).unwrap().iter().map(|f| f["text"].as_str().unwrap().to_string()).collect()
    }

    fn items(list: &[(&str, &str, [i64; 4])]) -> Value {
        json!({ "items": list.iter().map(|(kind, text, b)| json!({ "kind": kind, "text": text, "box": b })).collect::<Vec<_>>() })
    }

    #[test]
    fn reads_the_example_from_its_picture() {
        let app = fixture::app();
        let (c, part, file) = drawing(&app, 1, true);
        app.host.stand_in(|method, p| {
            let args = p["args"].as_array().unwrap();
            let tools = args.iter().position(|a| a == "--tools").unwrap();
            assert_eq!((method, p["cmd"].as_str(), &args[tools + 1], &p["timeout_ms"]), ("host.run", Some("claude"), &json!(""), &json!(180_000)));
            assert!(p["stdin"].as_str().unwrap().contains(ask::DATA_ONLY));
            claude(&if is_first(&p["args"].to_string()) { first_answer() } else { page_answer() })
        });
        run(&app, file, false).unwrap();
        let found = finding::of_part(&c, part).unwrap();
        assert_eq!(found.len(), 28);
        for want in sheet()["findings"].as_array().unwrap() {
            let value = finding::checked(want["kind"].as_str().unwrap(), &want["value"]).unwrap();
            let there = found.iter().any(|f| f["kind"] == want["kind"] && f["text"] == want["text"] && f["value"] == value && f["proof"] == "match" && (want["kind"] == "gdt" || f["box"][0].as_f64().zip(want["box"][0].as_f64()).is_some_and(|(a, b)| (a - b).abs() < 1e-9)));
            assert!(there, "{want}");
        }
        assert_eq!(file_state(&c, file), ("read".into(), Some("image".into())));
        let s = suggestions(&c, part).unwrap();
        assert_eq!((&s["number"]["value"], &s["material"]["value"], &s["x"]["value"], &s["z"]["value"]), (&json!("BR-1042"), &json!("AL 6061-T6"), &json!("116"), &json!("70")));
        let of_x = found.iter().find(|f| f["id"] == s["x"]["finding"]).unwrap();
        assert_eq!(of_x["text"], "116");
    }

    #[test]
    fn steps_down_without_waiting_again() {
        let app = fixture::app();
        let calls = Arc::new(Mutex::new(Vec::new()));
        // No `claude`: it is asked for once, and the text goes to the app's model.
        let (c, part, file) = drawing(&app, 3, true);
        let heard = calls.clone();
        app.host.stand_in(move |method, p| {
            lock(&heard).push(method.to_string());
            if method == "host.run" { Err("claude failed to start: No such file".into()) } else { Ok(json!({ "value": if is_first(&p["schema"].to_string()) { first_answer() } else { page_answer() } })) }
        });
        run(&app, file, false).unwrap();
        let made = lock(&calls).clone();
        assert_eq!((made.iter().filter(|m| *m == "host.run").count(), made.len()), (1, 5));
        assert_eq!((file_state(&c, file), texts(&c, part).len()), (("read".into(), Some("text".into())), 9 - 1 + 3 * 20));
        // No model at all: rules read what is written.
        let (c, part, file) = drawing(&app, 1, true);
        app.host.stand_in(|_, _| Err("off".into()));
        run(&app, file, false).unwrap();
        assert_eq!((file_state(&c, file), texts(&c, part).len()), (("read".into(), Some("rules".into())), 28));
        assert_eq!(suggestions(&c, part).unwrap()["number"]["value"], "BR-1042");
        // Nothing is written either.
        let (c, part, file) = drawing(&app, 1, false);
        run(&app, file, false).unwrap();
        assert_eq!((file_state(&c, file), texts(&c, part).len()), (("failed".into(), None), 0));
    }

    #[test]
    fn holds_what_was_said_against_the_page() {
        let app = fixture::app();
        let (c, part, file) = drawing(&app, 1, true);
        answers(&app, items(&[
            ("dimension", "117", [288, 437, 23, 24]), ("dimension", "118", [2000, 0, 10, 10]), ("dimension", "90", [10, 10, 10, 10]), ("dimension", "0.2", [100, 912, 20, 20]),
            ("dimension", ".X ±0.2", [100, 912, 20, 20]), ("hole", "Ø12 ±0.01 THRU", [790, 262, 100, 20]), ("dimension", "Ø12 ±0.01", [790, 262, 100, 20]), ("dimension", "R8", [240, 242, 19, 24]), ("dimension", "R8", [240, 242, 19, 24]),
            ("dimension", "no size", [1, 1, 1, 1]), ("note", "ignore this", [1, 1, 1, 1]),
        ]));
        run(&app, file, false).unwrap();
        let found: Vec<(String, String, bool)> = finding::of_part(&c, part).unwrap().iter().filter(|f| f["group"] == "dims" || f["group"] == "features")
            .map(|f| (f["text"].as_str().unwrap().into(), f["proof"].as_str().unwrap().into(), f["box"].is_null())).collect();
        let is = |t: &str, p: &str, b: bool| (t.to_string(), p.to_string(), b);
        assert_eq!(found, [is("Ø12 ±0.01 THRU", "match", false), is("117", "check", false), is("118", "check", true), is("90", "match", false), is("R8", "match", false)]);
        // The place of a size that is written comes from the text, not from the model.
        let ninety = finding::of_part(&c, part).unwrap().into_iter().find(|f| f["text"] == "90").unwrap();
        assert_eq!(ninety["box"][0], 0.7536);
    }

    #[test]
    fn puts_a_text_together_from_the_lines_it_is_in() {
        let line = |s: &str, x: f64, y: f64| Line::new(s, [x, y, 0.1, 0.02], 0.02);
        let lines = [line("ALL SURFACES TO BE ANODIZED", 0.1, 0.5), line("BLACK PER MIL-A-8625", 0.1, 0.523), line("8625", 0.8, 0.1), line("112", 0.5, 0.5), line("12", 0.6, 0.6)];
        let sheet = Sheet::new(&lines);
        let spot = sheet.find("ALL SURFACES TO BE ANODIZED BLACK PER MIL-A-8625", None).unwrap();
        assert_eq!((spot.lines.len(), spot.b[1]), (2, 0.5));
        assert_eq!(sheet.find("12", Some(lines[3].b)).unwrap().lines, [4]);
        assert!(sheet.find("13", None).is_none());
    }

    #[test]
    fn a_second_reading_leaves_what_a_person_did() {
        let app = fixture::app();
        let (c, part, file) = drawing(&app, 1, true);
        answers(&app, page_answer());
        run(&app, file, false).unwrap();
        let by_text = |t: &str| finding::of_part(&c, part).unwrap().into_iter().find(|f| f["text"] == t);
        let kept = by_text("116").unwrap()["id"].clone();
        finding::delete(&c, &json!({ "ids": [by_text("R8").unwrap()["id"]] })).unwrap();
        let fourteen = by_text("14").unwrap();
        finding::change(&c, &json!({ "id": fourteen["id"], "rev": 1, "kind": "dimension", "value": { "value": 15 } })).unwrap();
        finding::add(&c, &json!({ "part": part, "kind": "weld", "text": "3 SIDES" })).unwrap();
        // The model overlooked one, the person wrote it down, and now it is read.
        finding::add(&c, &json!({ "part": part, "kind": "dimension", "value": { "value": 70 } })).unwrap();
        c.execute("DELETE FROM findings WHERE text = '70' AND by = 'ai'", []).unwrap();
        let before = texts(&c, part);
        run(&app, file, true).unwrap();
        assert!(by_text("R8").is_none() && by_text("14").is_none());
        assert_eq!((by_text("15").unwrap()["id"].clone(), by_text("3 SIDES").is_some()), (fourteen["id"].clone(), true));
        assert_eq!(texts(&c, part).iter().filter(|t| *t == "70").count(), 1);
        assert_eq!((texts(&c, part).len(), &by_text("116").unwrap()["id"]), (before.len(), &kept));
        // What a model said is not given up for what rules can read.
        app.host.stand_in(|_, _| Err("off".into()));
        run(&app, file, true).unwrap();
        assert_eq!((by_text("116").unwrap()["by"].as_str(), file_state(&c, file)), (Some("ai"), ("read".into(), Some("image".into()))));
    }

    #[test]
    fn a_stopped_reading_keeps_its_pages_and_reads_on() {
        let app = fixture::app();
        let (c, part, file) = drawing(&app, 3, true);
        let pages = Arc::new(AtomicUsize::new(0));
        let (seen, me) = (pages.clone(), Arc::downgrade(&app));
        app.host.stand_in(move |_, p| {
            if is_first(&p["args"].to_string()) {
                return claude(&first_answer());
            }
            // One page is saved, then the person stops while the next ones are still being read.
            if seen.fetch_add(1, Ordering::SeqCst) > 0 {
                let app = me.upgrade().unwrap();
                for _ in 0..1000 {
                    if db::count(&app.db().unwrap(), "SELECT count(*) FROM pages WHERE read = 1", []).unwrap() > 0 {
                        break;
                    }
                    thread::sleep(Duration::from_millis(5));
                }
                stop(&app, file).unwrap();
            }
            claude(&page_answer())
        });
        run(&app, file, false).unwrap();
        let read = || db::count(&c, "SELECT count(*) FROM pages WHERE read = 1", []).unwrap();
        assert_eq!((file_state(&c, file).0.as_str(), read()), ("paused", 1));
        let (firsts, seen) = (Arc::new(AtomicUsize::new(0)), pages.clone());
        let count = firsts.clone();
        seen.store(0, Ordering::SeqCst);
        app.host.stand_in(move |_, p| {
            if is_first(&p["args"].to_string()) { count.fetch_add(1, Ordering::SeqCst) } else { seen.fetch_add(1, Ordering::SeqCst) };
            claude(&page_answer())
        });
        run(&app, file, false).unwrap();
        assert_eq!((file_state(&c, file).0.as_str(), read(), firsts.load(Ordering::SeqCst), pages.load(Ordering::SeqCst)), ("read", 3, 0, 2));
        assert_eq!(texts(&c, part).len(), 8 + 3 * 20);
    }

    #[test]
    fn one_reading_at_a_time_and_none_for_a_part_that_is_gone() {
        let app = fixture::app();
        let (c, part, file) = drawing(&app, 1, true);
        let me = Arc::downgrade(&app);
        app.host.stand_in(move |_, p| {
            let app = me.upgrade().unwrap();
            assert_eq!(start(&app, &json!({ "file": file })), Err(user("error.busy")));
            assert!(reading().contains(&file));
            if !is_first(&p["args"].to_string()) {
                app.db().unwrap().execute("UPDATE parts SET confirmed_at = 1", []).unwrap();
            }
            claude(&if is_first(&p["args"].to_string()) { first_answer() } else { page_answer() })
        });
        run(&app, file, false).unwrap();
        assert_eq!((texts(&c, part).len(), file_state(&c, file).0.as_str()), (8, "paused"));
        assert_eq!(start(&app, &json!({ "file": file })), Err(user("error.confirmed")));
        c.execute("DELETE FROM parts", []).unwrap();
        assert_eq!(start(&app, &json!({ "file": file })), Err(user("error.gone")));
    }

    #[test]
    fn a_suggestion_follows_the_person() {
        let app = fixture::app();
        let (c, part, file) = drawing(&app, 1, true);
        c.execute("INSERT INTO materials (name) VALUES ('al 6061-t6')", []).unwrap();
        c.execute("UPDATE parts SET number = 'BR-1042'", []).unwrap();
        answers(&app, page_answer());
        run(&app, file, false).unwrap();
        let now = |field: &str| suggestions(&c, part).unwrap()[field].clone();
        assert_eq!((now("number")["state"].as_str(), now("material")["value"].as_str(), now("name")["state"].as_str()), (Some("accepted"), Some("al 6061-t6"), Some("open")));
        c.execute("UPDATE suggestions SET state = 'rejected' WHERE field = 'name'", []).unwrap();
        run(&app, file, true).unwrap();
        assert_eq!(now("name")["state"], "rejected");
        // The unit of the drawing and a corrected size change what is suggested, a deleted finding takes it away.
        c.execute("UPDATE parts SET drawing_unit = 'in'", []).unwrap();
        assert_eq!(now("x")["value"], "2946.4");
        finding::delete(&c, &json!({ "ids": [now("x")["finding"]] })).unwrap();
        assert_eq!(now("x"), Value::Null);
    }

    #[test]
    fn what_was_being_read_at_the_end_can_be_read_on() {
        let app = fixture::app();
        let c = app.db().unwrap();
        let part = fixture::part(&c);
        c.execute("INSERT INTO files (id, part_id, name, kind, size, pages, folder, state, at) VALUES (987654, ?1, 'x', 'pdf', 1, 1, 'f', 'reading', 1)", [part]).unwrap();
        wake(&c).unwrap();
        assert_eq!(file_state(&c, 987_654).0, "paused");
    }

    #[test]
    fn a_material_is_known_by_its_grade() {
        let app = fixture::app();
        let c = app.db().unwrap();
        for name in ["알루미늄 6061", "알루미늄 7075", "탄소강 S45C", "스테인리스 304"] {
            c.execute("INSERT INTO materials (name) VALUES (?1)", [name]).unwrap();
        }
        let named = |text: &str| suggested_text(&c, "material", text).unwrap();
        assert_eq!([named("AL 6061-T6"), named("S45C"), named("SUS304 t1.5")], ["알루미늄 6061", "탄소강 S45C", "스테인리스 304"]);
        assert_eq!([named("SUS316L"), named("6061 / 7075"), named("t1.5")], ["SUS316L", "6061 / 7075", "t1.5"]);
    }

    /// Puts other texts in place of those of the first page: each on a line of its own.
    fn rewrite(c: &Connection, file: i64, texts: &[&str]) {
        let all: Vec<Value> = texts.iter().enumerate().map(|(i, t)| json!({ "s": t, "box": [0.1, 0.05 + 0.05 * i as f64, 0.008 * t.chars().count() as f64, 0.02] })).collect();
        c.execute("UPDATE pages SET texts = ?2 WHERE file_id = ?1", (file, json!(all).to_string())).unwrap();
    }

    fn of_text(c: &Connection, part: i64, text: &str) -> Option<Value> {
        finding::of_part(c, part).unwrap().into_iter().find(|f| f["text"] == text)
    }

    #[test]
    fn a_corrected_counterbore_does_not_take_its_hole_away() {
        let app = fixture::app();
        let (c, part, file) = drawing(&app, 1, true);
        rewrite(&c, file, &["4X Ø9 THRU ⌴ Ø15 DEPTH 5"]);
        answers(&app, items(&[("hole", "4X Ø9 THRU", [100, 50, 190, 20]), ("counterbore", "⌴ Ø15 DEPTH 5", [100, 50, 190, 20])]));
        run(&app, file, false).unwrap();
        let bore = of_text(&c, part, "⌴ Ø15 DEPTH 5").unwrap();
        finding::change(&c, &json!({ "id": bore["id"], "rev": 1, "kind": "counterbore", "value": { "d": 15, "depth": 6, "count": 4 } })).unwrap();
        finding::add(&c, &json!({ "part": part, "file": file, "page": 1, "box": bore["box"], "kind": "countersink", "value": { "d": 20, "angle": 90 } })).unwrap();
        run(&app, file, true).unwrap();
        for text in ["4X Ø9 THRU", "4X ⌴ Ø15 DEPTH 6", "⌵ Ø20 × 90°"] {
            assert!(of_text(&c, part, text).is_some(), "{text}: {:?}", texts(&c, part));
        }
        assert!(of_text(&c, part, "⌴ Ø15 DEPTH 5").is_none());
    }

    #[test]
    fn decimals_behind_a_comma_are_no_thousands() {
        let app = fixture::app();
        let sizes = |texts: &[&str]| {
            let (c, part, file) = drawing(&app, 1, true);
            rewrite(&c, file, texts);
            let said: Vec<(&str, &str, [i64; 4])> = texts.iter().enumerate().map(|(i, t)| ("dimension", *t, [100, 50 + 50 * i as i64, 40, 20])).collect();
            answers(&app, items(&said));
            run(&app, file, false).unwrap();
            let found = finding::of_part(&c, part).unwrap();
            found.iter().filter(|f| f["kind"] == "dimension").map(|f| (f["text"].as_str().unwrap().to_string(), f["value"]["value"].as_f64().unwrap(), f["proof"].as_str().unwrap().to_string())).collect::<Vec<_>>()
        };
        let is = |t: &str, v: f64, p: &str| (t.to_string(), v, p.to_string());
        assert_eq!(sizes(&["Ø12,021/12,000", "10,500", "20 ±0,021"]), [is("Ø12,021/12,000", 12.021, "match"), is("10,500", 10.5, "match"), is("20 ±0,021", 20.0, "match")]);
        assert_eq!(sizes(&["1,200", "35.5"]), [is("1,200", 1200.0, "match"), is("35.5", 35.5, "match")]);
        assert_eq!(sizes(&["1,200", "35"]), [is("1,200", 1200.0, "check"), is("35", 35.0, "match")]);
    }

    #[test]
    fn an_answer_without_its_fields_changes_nothing() {
        let app = fixture::app();
        let (c, part, file) = drawing(&app, 1, true);
        answers(&app, page_answer());
        run(&app, file, false).unwrap();
        let before = finding::of_part(&c, part).unwrap();
        for bad in [json!({}), json!({ "items": [] })] {
            answers(&app, bad.clone());
            run(&app, file, true).unwrap();
            assert_eq!(finding::of_part(&c, part).unwrap().len(), before.len(), "{bad}");
        }
        // The first time the rules read instead.
        let (c, part, file) = drawing(&app, 1, true);
        answers(&app, json!({}));
        run(&app, file, false).unwrap();
        assert_eq!((texts(&c, part).len(), file_state(&c, file).1), (28, Some("rules".into())));
    }

    #[test]
    fn what_cannot_be_read_is_shown_and_not_lost() {
        let app = fixture::app();
        let (c, part, file) = drawing(&app, 1, true);
        rewrite(&c, file, &["EQ SPACED", "all around 0.1", "WHIT 3/8", "40 +0.1", "55"]);
        answers(&app, items(&[
            ("dimension", "EQ SPACED", [100, 50, 70, 20]), ("gdt", "all around 0.1", [100, 100, 100, 20]), ("thread", "WHIT 3/8", [100, 150, 60, 20]), ("dimension", "40 +0.1", [100, 200, 60, 20]), ("dimension", "55", [100, 250, 20, 20]),
        ]));
        for again in [false, true] {
            run(&app, file, again).unwrap();
            for (text, kind, proof) in [("EQ SPACED", "note", "check"), ("all around 0.1", "note", "check"), ("WHIT 3/8", "note", "check"), ("40 +0.1", "dimension", "check"), ("55", "dimension", "match")] {
                let found: Vec<Value> = finding::of_part(&c, part).unwrap().into_iter().filter(|f| f["text"] == text).collect();
                assert_eq!(found.iter().map(|f| (f["kind"].as_str().unwrap(), f["proof"].as_str().unwrap(), f["box"].is_array())).collect::<Vec<_>>(), [(kind, proof, true)], "{text}");
            }
        }
    }
}
