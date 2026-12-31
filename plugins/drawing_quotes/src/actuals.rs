//! Reads the times a job really took out of a note. Nothing is saved here: the person sees the fields first.
use crate::ask::{self, list_of, strict};
use crate::scan::{finish_word, norm, numbers};
use plugin_kit::App;
use plugin_kit::db::all;
use plugin_kit::rpc::{Rpc, s, user};
use plugin_kit::serde_json::{Value, json};
use regex::Regex;
use std::sync::LazyLock;

const TEXT_TOP: usize = 4000;
const SECONDS: u64 = 60;
/// 100,000 minutes.
const MOST_CS: f64 = 600_000_000.0;

const SYSTEM: &str = "You read a note about a finished machining job. The input is JSON: `note` is what a person wrote and `lines` are the operations of the job, each with its `id` and `name`.
Give a time only where the note says it, copied letter by letter with all of its parts and units: `3시간 10분`, `1h 30`, `14 min`. Never add up, divide, convert or shorten.
- `setup`: the time to set the job up once. `run`: the time for one piece. A time for a whole batch is neither: leave it in `caution`.
- Put a time to the operation the note names. When the note names none, setup and run both belong to the operation that cuts the part (milling, turning, cutting), not to one that only prepares, such as programming or inspection.
- `caution`: what the next person should watch out for, in the words of the note, without the times you gave. Empty when there is nothing.";

const HOURS: &str = "시간|時間|小时|小時|hours?|hrs?|horas?|heures?|h";
const MINUTES: &str = "분|分钟|分鐘|分|minutos?|minutes?|mins?|m";
const SECS: &str = "초|秒|segundos?|secondes?|seconds?|secs?|s";

/// Lines that prepare, look at or finish a part, and lines that cut it.
static BESIDE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)프로그램|프로그래밍|\bCAM\b|검사|측정|포장|세척|탈지|조립|출하|program|inspect|measur|\bpack|clean|wash|assembl|プログラム|検査|測定|梱包|洗浄|組立|编程|检验|检查|测量|包装|清洗|装配|inspec|contr[ôo]le|medici[óo]n|mesure|emball|embal|limpi|limpe|nettoy|montaje|montage|montagem").expect("a pattern of this file")
});
static CUTS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)밀링|선반|가공|절삭|절단|연삭|방전|드릴|보링|레이저|\bMCT\b|\bCNC\b|\bEDM\b|mill|turn|lathe|machin|cut|laser|grind|drill|\bbor|フライス|旋盤|切削|切断|研削|放電|レーザ|マシニング|加工|铣|车削|车床|切割|磨|钻|激光|fresa|torn|corte|rectif|tala|usin|tourn|coupe|perça|perfura|furaç|mecaniz").expect("a pattern of this file")
});
static SETUP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)준비|셋업|세팅|셋팅|\bset[ -]?up\b|段取り?|準備|准备|装夹|调机|preparaci[óo]n|preparaç[ãa]o|pr[ée]paration|r[ée]glage").expect("a pattern of this file"));
static RUN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)가공|개당|한\s*개|사이클|\brun(?:ning)?\b|\bcycle\b|\bper\s+(?:piece|part)\b|\beach\b|加工|1個|単件|单件|每件|mecanizado|por\s+pieza|por\s+pe[çc]a|usinagem|usinage|par\s+pi[èe]ce").expect("a pattern of this file")
});

/// A time in a text, in hundredths of a second, and where it stands.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Time {
    cs: i64,
    start: usize,
    end: usize,
}

/// Every time of a text. Hours, minutes and seconds behind one another are one: `3시간 10분`, `1h30`, `2시간 반`.
fn times(text: &str) -> Vec<Time> {
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i)(\d+(?:\.\d+)?|\.\d+)(?:\s*(?:({HOURS})|({MINUTES})|({SECS})))?")).expect("a pattern of this file"));
    static HALF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:반(?:\s|$|[^가-힣])|半|(?:y|e|et|and)\s+(?:media|meia|demie|a\s+half)\b)").expect("a pattern of this file"));
    let mut out: Vec<Time> = Vec::new();
    // The part a next one can follow: 3 hours, 2 minutes, 1 seconds.
    let (mut seconds, mut last) = (0.0, 0);
    let mut open: Option<(usize, usize)> = None;
    let mut close = |open: &mut Option<(usize, usize)>, seconds: f64| {
        if let Some((start, end)) = open.take()
            && let Some(cs) = kept(seconds)
        {
            out.push(Time { cs, start, end });
        }
    };
    for m in NUMBER.captures_iter(text) {
        let (Some(whole), Some(n)) = (m.get(0), m[1].parse::<f64>().ok()) else { continue };
        let digits = m.get(1).map_or(whole.end(), |n| n.end());
        let unit = (2..=4).find_map(|i| m.get(i).map(|u| (5 - i, u)));
        // `4 holes` and `10mm` are no times: a unit in Latin letters ends with its word.
        let next = text[whole.end()..].chars().next();
        let unit = unit.filter(|(_, u)| !(u.as_str().is_ascii() && next.is_some_and(char::is_alphabetic)));
        let glued = open.filter(|o| o.1 == whole.start());
        let (rank, end) = match unit {
            Some((rank, _)) => (rank, whole.end()),
            None if glued.is_some() && last > 1 && !text[digits..].chars().next().is_some_and(|c| c.is_alphanumeric() || c == '%') => (last - 1, digits),
            None => {
                close(&mut open, seconds);
                continue;
            }
        };
        let value = n * [1.0, 60.0, 3600.0][rank - 1];
        let half = HALF.find(&text[end..]).filter(|_| rank > 1);
        let (value, end) = half.map_or((value, end), |h| (value + [30.0, 1800.0][rank - 2], end + h.as_str().trim_end().len()));
        let follows = open.is_some_and(|o| rank < last && text[o.1..whole.start()].chars().all(char::is_whitespace));
        if follows && let Some(o) = &mut open {
            seconds += value;
            o.1 = end;
        } else {
            close(&mut open, seconds);
            seconds = value;
            open = Some((whole.start(), end));
        }
        last = rank;
    }
    close(&mut open, seconds);
    out
}

fn kept(seconds: f64) -> Option<i64> {
    let cs = (seconds * 100.0).round();
    (0.0..=MOST_CS).contains(&cs).then_some(cs as i64)
}

/// A text that is nothing but a time, such as `3시간 10분`, `1.5h` or `1:30`. `unit` is that of a bare number.
pub fn whole_time(text: &str, unit: &str) -> Option<i64> {
    let text = norm(text);
    if let Ok(n) = text.parse::<f64>() {
        return kept(n * match unit { "h" => 3600.0, "s" => 1.0, _ => 60.0 });
    }
    if let Some((h, m)) = text.split_once(':').and_then(|(h, m)| Some((h.parse::<u32>().ok()?, m.parse::<u32>().ok().filter(|m| *m < 60)?))) {
        return kept(f64::from(h) * 3600.0 + f64::from(m) * 60.0);
    }
    times(&text).first().filter(|t| t.start == 0 && t.end == text.len()).map(|t| t.cs)
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Read {
    id: i64,
    setup: Option<i64>,
    run: Option<i64>,
}

fn squeezed(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase()
}

struct Operation {
    id: i64,
    name: String,
    inside: bool,
}

/// The one line that cuts the part, when that is settled.
fn cutting(lines: &[Operation]) -> Option<i64> {
    let one = |some: Vec<&Operation>| if let [only] = some[..] { Some(only.id) } else { None };
    let beside = |l: &Operation| !l.inside || BESIDE.is_match(&l.name) || finish_word(&l.name).is_some();
    one(lines.iter().collect())
        .or_else(|| one(lines.iter().filter(|l| !beside(l) && CUTS.is_match(&l.name)).collect()))
        .or_else(|| one(lines.iter().filter(|l| !beside(l)).collect()))
}

/// The line a text names, by the words only that line has. `준비` and `가공` stand in every note and name none.
fn named(text: &str, lines: &[Operation]) -> Option<i64> {
    let text = squeezed(text);
    let own = |l: &Operation| {
        let plain = RUN.replace_all(&SETUP.replace_all(&l.name, " "), " ").to_lowercase();
        let words = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 1);
        words.filter(|w| text.contains(*w)).map(|w| w.chars().count()).sum::<usize>()
    };
    let whole = |l: &Operation| if !l.name.trim().is_empty() && text.contains(&squeezed(&l.name)) { l.name.chars().count() } else { 0 };
    lines.iter().map(|l| (own(l).max(whole(l)), l.id)).filter(|l| l.0 > 0).max_by_key(|l| l.0).map(|l| l.1)
}

/// Every time goes to the word before it, or else the one behind it. What is left is for the person to read.
fn by_rules(text: &str, lines: &[Operation]) -> (Vec<Read>, String) {
    let mut out: Vec<Read> = Vec::new();
    let mut left = Vec::new();
    let mut last = cutting(lines);
    for clause in sentences(text).split(['\n', ';', '。']).flat_map(clauses) {
        last = named(&clause, lines).or(last);
        let Some((time, id)) = times(&clause).first().copied().zip(last) else {
            left.push(clause);
            continue;
        };
        let nearest = |words: &Regex| {
            let before = words.find_iter(&clause[..time.start]).last().map(|m| time.start - m.end());
            before.or_else(|| words.find(&clause[time.end..]).map(|m| 1000 + m.start()))
        };
        let setup = match (nearest(&SETUP), nearest(&RUN)) {
            (Some(a), Some(b)) => a < b,
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (None, None) => {
                left.push(clause);
                continue;
            }
        };
        if !put(&mut out, id, setup, time.cs) {
            left.push(clause);
        }
    }
    let left: Vec<&str> = left.iter().map(|c| c.trim()).filter(|c| c.chars().any(char::is_alphanumeric)).collect();
    (out, left.join(". "))
}

/// `false`: the field has a time already.
fn put(out: &mut Vec<Read>, id: i64, setup: bool, cs: i64) -> bool {
    if !out.iter().any(|r| r.id == id) {
        out.push(Read { id, ..Read::default() });
    }
    let Some(row) = out.iter_mut().find(|r| r.id == id) else { return false };
    let field = if setup { &mut row.setup } else { &mut row.run };
    if field.is_some_and(|there| there != cs) {
        return false;
    }
    *field = Some(cs);
    true
}

/// Splits at commas, and so that no piece has two times. A point within a number is no end.
fn clauses(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for piece in text.split([',', '，', '、', '/']) {
        let found = times(piece);
        let ends = found.iter().take(found.len().saturating_sub(1)).map(|t| t.end).chain([piece.len()]);
        let mut from = 0;
        for end in ends {
            out.push(piece[from..end].to_string());
            from = end;
        }
    }
    out
}

fn schema() -> Value {
    let amount = || json!({ "anyOf": [{ "type": "string" }, { "type": "null" }] });
    strict(json!({ "lines": list_of(json!({ "id": { "type": "integer" }, "setup": amount(), "run": amount() })), "caution": { "type": "string" } }))
}

/// The time of the note that the model copied. The code reads it there, so that nothing can be left off or made up.
fn copied(said: &str, note: &str) -> Option<i64> {
    let wanted = squeezed(&norm(said));
    let there: Vec<(i64, String)> = times(note).iter().map(|t| (t.cs, squeezed(&note[t.start..t.end]))).collect();
    let digits = |s: &str| s.starts_with(|c: char| c.is_ascii_digit());
    let part = |whole: &str| whole.match_indices(&wanted).any(|(at, _)| !whole[..at].ends_with(|c: char| c.is_ascii_digit() || c == '.'));
    if wanted.is_empty() {
        return None;
    }
    there.iter().find(|t| t.1 == wanted).or_else(|| there.iter().find(|t| digits(&wanted) && part(&t.1))).map(|t| t.0).or_else(|| {
        // The model may copy a word more than the time, or write its units otherwise.
        let own = times(&norm(said));
        let clock = wanted.contains(':') && squeezed(note).contains(&wanted);
        if let [only] = own[..] { there.iter().find(|t| t.0 == only.cs).map(|t| t.0) } else if clock { whole_time(said, "m") } else { None }
    })
}

/// Keeps a time only when it stands in the note.
fn checked(answer: &Value, note: &str, lines: &[Operation]) -> (Vec<Read>, String) {
    // A note that names no line is about the one that cuts, whatever the model thinks.
    let only = if lines.iter().any(|l| named(note, std::slice::from_ref(l)).is_some()) { None } else { cutting(lines) };
    let mut said: Vec<(i64, bool, &str)> = Vec::new();
    for l in answer["lines"].as_array().into_iter().flatten() {
        let Some(id) = l["id"].as_i64().filter(|id| lines.iter().any(|x| x.id == *id)) else { continue };
        said.extend([(true, "setup"), (false, "run")].iter().filter_map(|(setup, k)| Some((id, *setup, l[*k].as_str()?))));
    }
    // What the model gave to that line itself comes before what is moved there.
    said.sort_by_key(|s| only.is_some_and(|o| o != s.0));
    let mut out: Vec<Read> = Vec::new();
    let mut caution: String = answer["caution"].as_str().unwrap_or_default().trim().chars().take(TEXT_TOP).collect();
    let there = numbers(note);
    if numbers(&caution).iter().any(|n| !there.contains(n)) {
        caution = by_rules(note, lines).1;
    }
    for (id, setup, text) in said {
        let kept = copied(text, note).is_some_and(|cs| put(&mut out, only.unwrap_or(id), setup, cs));
        // A time that cannot be kept is still something the person wrote.
        if !kept && !text.trim().is_empty() && squeezed(note).contains(&squeezed(text)) && !squeezed(&caution).contains(&squeezed(text)) {
            caution = [caution.as_str(), text.trim()].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join(". ");
        }
    }
    (out, caution)
}

pub fn read(app: &App, args: &Value) -> Rpc {
    let text = s(args, "text");
    if text.is_empty() {
        return Err(user("error.nothing"));
    }
    if text.chars().count() > TEXT_TOP {
        return Err(user("error.too_long"));
    }
    let text = text.lines().map(norm).collect::<Vec<_>>().join("\n");
    let sql = "SELECT id, name, place = 'inside' FROM operations WHERE part_id = ?1 ORDER BY pos, id";
    let lines: Vec<Operation> = all(&app.db()?, sql, [args["part"].as_i64()], |r| Ok(Operation { id: r.get(0)?, name: r.get(1)?, inside: r.get(2)? }))?;
    let input = json!({ "note": text, "lines": lines.iter().map(|l| json!({ "id": l.id, "name": l.name })).collect::<Vec<_>>() });
    let answer = if lines.is_empty() { None } else { ask::json(app, SYSTEM, &input, &schema(), SECONDS) };
    let (by, (rows, caution)) = match answer {
        Some(answer) => ("ai", checked(&answer, &text, &lines)),
        None => ("rules", by_rules(&text, &lines)),
    };
    let rows: Vec<Value> = rows.iter().map(|r| json!({ "id": r.id, "setup_cs": r.setup, "run_cs": r.run })).collect();
    Ok(json!({ "by": by, "lines": rows, "caution": caution }))
}

/// The sentences of a note on lines of their own. A point within a number ends none.
fn sentences(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let digit = |i: Option<usize>| i.and_then(|i| chars.get(i)).is_some_and(char::is_ascii_digit);
    chars.iter().enumerate().map(|(i, c)| if *c == '.' && !(digit(Some(i + 1)) && (i == 0 || digit(i.checked_sub(1)) || chars[i - 1] == ' ')) { '\n' } else { *c }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finding::fixture;

    fn lines(names: &[&str]) -> Vec<Operation> {
        names.iter().enumerate().map(|(i, n)| Operation { id: i as i64 + 1, name: n.to_string(), inside: true }).collect()
    }

    fn read_by_rules(text: &str, names: &[&str]) -> (Vec<Read>, String) {
        by_rules(text, &lines(names))
    }

    #[test]
    fn rules_read_setup_and_run() {
        let row = |id, setup, run| Read { id, setup, run };
        assert_eq!(read_by_rules("준비 190분, 개당 14분. 필렛 공구 조심", &["밀링"]), (vec![row(1, Some(1_140_000), Some(84_000))], "필렛 공구 조심".into()));
        assert_eq!(read_by_rules("setup 1.5h, run 90 s each", &["Mill"]).0, [row(1, Some(540_000), Some(9_000))]);
        assert_eq!(read_by_rules("밀링 준비 3시간 10분 가공 14분\n선반 준비 20분", &["밀링", "선반"]).0, [row(1, Some(1_140_000), Some(84_000)), row(2, Some(120_000), None)]);
        assert_eq!(read_by_rules("190분 준비", &["밀링"]).0, [row(1, Some(1_140_000), None)]);
    }

    #[test]
    fn what_no_operation_is_named_for_stays_a_note() {
        assert_eq!(read_by_rules("준비 30분", &["밀링", "선반"]), (vec![], "준비 30분".into()));
        assert_eq!(read_by_rules("공구 2개 파손", &["밀링"]), (vec![], "공구 2개 파손".into()));
    }

    #[test]
    fn reads_a_cell_that_is_a_time() {
        for (text, unit, cs) in [("190", "m", Some(1_140_000)), ("1,5", "h", Some(540_000)), ("3시간 10분", "m", Some(1_140_000)), ("1:30", "m", Some(540_000)), ("45초", "m", Some(4_500)), ("1h30", "m", Some(540_000)), ("2시간 반", "m", Some(900_000)), ("4 holes", "m", None), ("18O", "m", None), ("약 5분", "m", None), ("-3", "m", None), ("100001", "m", None)] {
            assert_eq!(whole_time(text, unit), cs, "{text}");
        }
    }

    #[test]
    fn a_time_the_note_does_not_say_is_dropped() {
        let app = fixture::app();
        let c = app.db().unwrap();
        let part = fixture::part(&c);
        c.execute("INSERT INTO operations (part_id, pos, name) VALUES (?1, 0, '밀링')", [part]).unwrap();
        let id = c.last_insert_rowid();
        app.host.stand_in(move |_, _| Ok(json!({ "value": { "lines": [{ "id": id, "setup": "190분", "run": "7분" }, { "id": 99, "setup": "190분", "run": null }], "caution": "공구 조심" } })));
        let got = read(&app, &json!({ "part": part, "text": "준비 190분, 10개에 70분. 공구 조심" })).unwrap();
        assert_eq!(got, json!({ "by": "ai", "lines": [{ "id": id, "setup_cs": 1_140_000, "run_cs": null }], "caution": "공구 조심" }));
        app.host.stand_in(|_, _| Err("no model".into()));
        assert_eq!(read(&app, &json!({ "part": part, "text": "준비 1.5시간" })).unwrap(), json!({ "by": "rules", "lines": [{ "id": id, "setup_cs": 540_000, "run_cs": null }], "caution": "" }));
        assert!(read(&app, &json!({ "part": part, "text": " " })).is_err());
    }

    #[test]
    fn hours_and_minutes_are_one_time() {
        let said = |text: &str| times(text).iter().map(|t| t.cs / 6_000).collect::<Vec<_>>();
        assert_eq!(said("셋업 3시간 10분 걸렸고 한 개에 14분. 드릴이 두 번"), [190, 14]);
        assert_eq!(said("3시간 10분걸림, 준비는 1시간30분이고"), [190, 90]);
        assert_eq!(said("setup 2 h 15 min, run 1h30 each, 4 holes 10mm deep, 2 m"), [135, 90, 2]);
        assert_eq!(said("1시간 반 걸림, 3시간 10개"), [90, 180]);
        assert_eq!(said("段取り2時間30分 加工14分"), [150, 14]);
        assert_eq!(said("2 heures et demie"), [150]);
    }

    #[test]
    fn the_time_the_model_copied_is_read_in_the_note() {
        let note = "셋업 3시간 10분 걸렸고 한 개에 14분. 1:30 뒤 교체";
        for (text, minutes) in [("3시간 10분", Some(190)), ("3시간", Some(190)), ("10분", Some(190)), ("14분", Some(14)), ("4분", None), ("190분", Some(190)), ("15분", None), ("", None), ("1:30", Some(90))] {
            assert_eq!(copied(text, note).map(|cs| cs / 6_000), minutes, "{text}");
        }
    }

    #[test]
    fn a_note_that_names_no_line_is_about_the_one_that_cuts() {
        let of = |names: &[&str]| cutting(&lines(names));
        assert_eq!((of(&["프로그램 준비", "CNC 밀링"]), of(&["CNC programming", "CNC milling", "Inspection"]), of(&["레이저 절단", "절곡"])), (Some(2), Some(2), Some(1)));
        assert_eq!((of(&["밀링", "선반"]), of(&["검사", "조립"]), of(&["아노다이징", "가공"])), (None, None, Some(2)));
        let (note, two) = ("준비 190분, 개당 14분. 필렛 공구 조심", lines(&["프로그램 준비", "CNC 밀링"]));
        let want = (vec![Read { id: 2, setup: Some(1_140_000), run: Some(84_000) }], "필렛 공구 조심".to_string());
        assert_eq!(by_rules(note, &two), want);
        let answer = json!({ "lines": [{ "id": 1, "setup": "190분", "run": null }, { "id": 2, "setup": null, "run": "14분" }], "caution": "필렛 공구 조심" });
        assert_eq!(checked(&answer, note, &two), want);
        // Named, each keeps its own.
        let note = "프로그램 60분, 밀링 준비 190분";
        let answer = json!({ "lines": [{ "id": 1, "setup": "60분", "run": null }, { "id": 2, "setup": "190분", "run": null }], "caution": "" });
        assert_eq!(checked(&answer, note, &two).0, [Read { id: 1, setup: Some(360_000), run: None }, Read { id: 2, setup: Some(1_140_000), run: None }]);
    }

    #[test]
    fn a_time_that_finds_no_place_stays_in_the_note() {
        let two = lines(&["프로그램 준비", "CNC 밀링"]);
        let answer = json!({ "lines": [{ "id": 1, "setup": "60분", "run": null }, { "id": 2, "setup": "190분", "run": null }], "caution": "공구 조심" });
        assert_eq!(checked(&answer, "준비 190분, 또 60분. 공구 조심", &two), (vec![Read { id: 2, setup: Some(1_140_000), run: None }], "공구 조심. 60분".into()));
    }
}
