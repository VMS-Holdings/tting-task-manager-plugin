//! Files the person downloads: the employee list, the orgs and the moves as `.csv`. The list can come back through `table.rs`.
use crate::app::App;
use crate::book::Book;
use crate::day::{self, Day};
use crate::rpc::{Out, Rpc, user};
use crate::table::safe_cell;
use crate::words::Say;
use serde_json::{Value, json};
use std::collections::HashMap;

/// Columns of the employee list, as on the screen.
pub const PEOPLE: [&str; 13] = ["name", "status", "org", "post", "rank", "job", "work", "joined", "tenure", "number", "email", "phone", "exit"];
/// Enough for every move there is.
const ALL: usize = 1_000_000;

/// The one plural form of a text such as `{n, plural, one {# year} other {# years}}`. `Say` only fills in names.
pub fn plural(say: &Say, key: &str, n: i64) -> String {
    let text = say.w(key);
    let Some((from, inside)) = text.find("{n, plural,").map(|at| (at, &text[at + 11..])) else { return text.replace("{n}", &n.to_string()) };
    let one = match say.lang.as_str() {
        "en" | "es" => n == 1,
        "fr" | "pt-BR" => n < 2,
        _ => false,
    };
    let (mut depth, mut name, mut body) = (0, String::new(), String::new());
    let mut forms: HashMap<String, String> = HashMap::new();
    let mut end = inside.len();
    for (at, c) in inside.char_indices() {
        match c {
            '{' if depth == 0 => depth = 1,
            '}' if depth == 0 => {
                end = at + 1;
                break;
            }
            '}' if depth == 1 => {
                forms.insert(std::mem::take(&mut name).trim().to_string(), std::mem::take(&mut body));
                depth = 0;
            }
            c if depth == 0 => name.push(c),
            c => {
                depth += i32::from(c == '{') - i32::from(c == '}');
                body.push(c);
            }
        }
    }
    let form = forms.get(&format!("={n}")).or_else(|| forms.get("one").filter(|_| one)).or_else(|| forms.get("other")).cloned().unwrap_or_default();
    format!("{}{}{}", &text[..from], form.replace('#', &n.to_string()), &inside[end..])
}

/// `1년 8개월`
pub fn tenure(say: &Say, months: Option<i32>) -> String {
    let m = i64::from(months.unwrap_or(0));
    let part = |key: &str, n: i64| (n > 0).then(|| plural(say, key, n));
    [part("tenure.years", m / 12), part("tenure.months", m % 12)].into_iter().flatten().collect::<Vec<_>>().join(" ")
}

pub fn csv(rows: &[Vec<String>]) -> String {
    let cell = |s: &String| {
        let s = safe_cell(s);
        if s.contains([',', '"', '\n', '\r', ';', '\t']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
    };
    // The mark makes sheets read it as UTF-8.
    rows.iter().fold("\u{feff}".to_string(), |out, r| out + &r.iter().map(cell).collect::<Vec<_>>().join(",") + "\r\n")
}

fn heads(say: &Say, keys: &[&str]) -> Vec<String> {
    keys.iter().map(|k| say.w(k)).collect()
}

pub fn people(say: &Say, book: &Book, d: Day, ids: Option<Vec<i64>>) -> Vec<Vec<String>> {
    let mut out = vec![PEOPLE.iter().map(|f| say.w(&format!("field.{f}"))).collect::<Vec<_>>()];
    let ids = ids.unwrap_or_else(|| book.people.iter().map(|p| p.id).collect());
    for p in ids.into_iter().filter_map(|id| book.person(id)) {
        let a = book.attrs(p, d);
        out.push(vec![
            p.name.clone(),
            say.status(&book.status(p, d)),
            a.org.map(|o| say.path(book, o)).unwrap_or_default(),
            a.post,
            a.rank,
            a.job,
            say.work(&a.work),
            day::write(p.joined),
            tenure(say, book.tenure(p, d)),
            p.number.clone().unwrap_or_default(),
            p.email.clone(),
            p.phone.clone(),
            book.exit(p.id).map(|e| day::write(e.0)).unwrap_or_default(),
        ]);
    }
    out
}

fn orgs(say: &Say, book: &Book, d: Day) -> Vec<Vec<String>> {
    let mut out = vec![heads(say, &["file.parent", "file.org", "field.lead", "file.lead_post", "file.direct", "file.total"])];
    let mut next = vec![crate::book::COMPANY];
    while let Some(id) = next.pop() {
        let mut under: Vec<_> = book.children(id).collect();
        under.sort_by_key(|o| std::cmp::Reverse((o.pos, o.id)));
        next.extend(under.iter().map(|o| o.id));
        let Some(o) = book.org(id).filter(|o| o.on(d)) else { continue };
        let members = book.members(id, d);
        let lead = members.first().map(|p| (p, book.attrs(p, d))).filter(|(_, a)| a.lead);
        let (name, post) = lead.map(|(p, a)| (p.name.clone(), a.post)).unwrap_or_default();
        let parent = o.parent.map(|p| say.path(book, p)).unwrap_or_default();
        out.push(vec![parent, o.name.clone(), name, post, members.len().to_string(), book.crowd(Some(id), d).len().to_string()]);
    }
    out
}

/// One line for each changed value of the moves that the list shows. Reasons, notes and what is written in a record stay out.
fn moves(app: &App, say: &Say, book: &Book, filter: &Value) -> Out<Vec<Vec<String>>> {
    let mut ask = if filter.is_object() { filter.clone() } else { json!({}) };
    ask["limit"] = json!(ALL);
    let found = app.call("moves", &ask)?;
    let mut out = vec![heads(say, &["field.date", "field.status", "field.kind", "field.name", "field.number", "file.item", "file.from", "file.to", "field.labels", "file.batch", "file.at"])];
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    for b in found["batches"].as_array().into_iter().flatten() {
        let at = b["at"].as_i64().and_then(chrono::DateTime::from_timestamp_millis).map(|t| day::write(t.with_timezone(&chrono::Local).date_naive())).unwrap_or_default();
        for r in b["rows"].as_array().into_iter().flatten() {
            let kind = text(&r["kind"]);
            let number = r["person"].as_i64().and_then(|p| book.person(p)).and_then(|p| p.number.clone()).unwrap_or_default();
            let labels = r["labels"].as_array().into_iter().flatten().map(text).collect::<Vec<_>>().join(", ");
            let mut items: Vec<[String; 3]> = r["diffs"].as_array().into_iter().flatten().map(|d| [say.w(&format!("field.{}", text(&d["f"]))), text(&d["from"]), text(&d["to"])]).collect();
            if items.is_empty() {
                items.push(if kind == "note" { [say.w("field.note_title"), String::new(), text(&r["title"])] } else { Default::default() });
            }
            for [item, from, to] in items {
                out.push(vec![
                    text(&r["date"]), say.w(&format!("state.{}", text(&r["state"]))), say.w(&format!("kind.{kind}")), text(&r["name"]), number.clone(),
                    item, from, to, labels.clone(), text(&b["title"]), at.clone(),
                ]);
            }
        }
    }
    Ok(out)
}

pub fn export(app: &App, args: &Value) -> Rpc {
    let (book, say) = (app.book(&app.db()?)?, app.say());
    let what = args["what"].as_str().unwrap_or_default();
    let d = args["date"].as_str().and_then(day::read).unwrap_or_else(day::today);
    let ids = args["ids"].as_array().map(|a| a.iter().filter_map(Value::as_i64).collect());
    let rows = match what {
        "people" => people(&say, &book, d, ids),
        "orgs" => orgs(&say, &book, d),
        "moves" => moves(app, &say, &book, &args["filter"])?,
        _ => return Err(user("error.need")),
    };
    let name: String = say.w(&format!("file.{what}")).chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    let file = format!("{name}-{}.csv", day::write(d));
    let env = app.env();
    let dir = env.db.parent().map(|p| p.join("exports")).ok_or_else(|| user("error.storage"))?;
    let failed = |e: std::io::Error| {
        eprintln!("export: {e}");
        user("error.storage")
    };
    std::fs::create_dir_all(&dir).map_err(failed)?;
    std::fs::write(dir.join(&file), csv(&rows)).map_err(failed)?;
    Ok(json!({ "file": format!("exports/{file}") }))
}
