//! What every screen needs: how many there are of each, the projects, the purposes and what the person chose to see.
use crate::book::{Book, Card};
use crate::reader::Reader;
use crate::{cards, dates, projects, purposes};
use plugin_kit::db::{bump, put_setting, rev, setting};
use plugin_kit::rpc::{Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

const COLUMNS: [&str; 11] = [
    "state",
    "used",
    "card",
    "amount",
    "purpose",
    "project",
    "user",
    "proofs",
    "doc_number",
    "posted",
    "approval",
];
const SIZES: [i64; 3] = [15, 30, 50];

fn prefs(c: &Connection) -> Rpc {
    let mut out =
        json!({ "columns": COLUMNS[..8], "size": SIZES[0], "keep": false, "filters": {} });
    let kept = setting(c, "prefs")?;
    for (k, v) in kept.as_object().into_iter().flatten() {
        out[k.as_str()] = v.clone();
    }
    Ok(out)
}

pub fn save_prefs(c: &Connection, args: &Value) -> Rpc {
    let mut kept = prefs(c)?;
    if let Some(columns) = args["columns"].as_array() {
        let mut out: Vec<&str> = vec![];
        for name in columns
            .iter()
            .filter_map(Value::as_str)
            .filter_map(|n| COLUMNS.into_iter().find(|c| *c == n))
        {
            if !out.contains(&name) {
                out.push(name);
            }
        }
        kept["columns"] = json!(out);
    }
    if let Some(size) = args["size"].as_i64() {
        kept["size"] = json!(
            SIZES
                .iter()
                .find(|s| **s == size)
                .ok_or_else(|| user("error.failed"))?
        );
    }
    if let Some(keep) = args["keep"].as_bool() {
        kept["keep"] = json!(keep);
    }
    if args["filters"].is_object() && args["filters"].to_string().len() < 4000 {
        kept["filters"] = args["filters"].clone();
    }
    put_setting(c, "prefs", &kept)?;
    if args["told"] == true {
        put_setting(c, "told", &json!(true))?;
    }
    bump(c)?;
    Ok(json!({}))
}

pub fn count_rev(c: &Connection, reader: &Reader) -> Rpc {
    Ok(json!({ "rev": rev(c)?, "reading": reader.progress() }))
}

pub fn read(c: &Connection, reader: &Reader) -> Rpc {
    let book = Book::read(c)?;
    let today = dates::iso(dates::today());
    let place = |p: &str| {
        book.cards
            .iter()
            .filter(|c| c.place == p && c.listed())
            .count()
    };
    let open = || book.requests.iter().filter(|r| r.state != "solved");
    let mut todo: HashMap<i64, usize> = HashMap::new();
    for card in book.cards.iter().filter(|c| c.place == "list") {
        for line in card.splits.iter().filter(|l| projects::is_short(card, l)) {
            *todo.entry(line.project.unwrap_or(0)).or_default() += 1;
        }
    }
    let todo = |id: i64| todo.get(&id).copied().unwrap_or(0);
    let rows: Vec<Value> = book
        .projects
        .iter()
        .map(|p| {
            let mut row = projects::json(p);
            row["todo"] = json!(todo(p.id));
            row
        })
        .collect();
    let often = |of: fn(&Card) -> String| {
        let mut n: BTreeMap<String, usize> = BTreeMap::new();
        book.cards
            .iter()
            .map(of)
            .filter(|v| !v.is_empty())
            .for_each(|v| *n.entry(v).or_default() += 1);
        let mut out: Vec<_> = n.into_iter().collect();
        out.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        out.into_iter().map(|(v, _)| v).collect::<Vec<_>>()
    };
    Ok(
        json!({ "rev": rev(c)?, "today": today, "empty": book.cards.is_empty(), "sample": book.cards.iter().any(|c| c.sample) || book.files.values().any(|f| f.sample) || book.projects.iter().any(|p| p.sample),
        "told": setting(c, "told")? == true,
        "menu": { "list": place("list"), "canceled": place("canceled"), "own": place("own"), "inbox": book.files.values().filter(|f| f.cards.is_empty()).count(), "checks": book.groups.len(),
            "requests": open().count(), "late": open().filter(|r| r.due < today).count() },
        "projects": rows, "none_todo": todo(0), "purposes": purposes::list(&book), "filters": { "cards": often(cards::card_name), "users": cards::people(&book), "currencies": often(|c| c.currency.clone()) },
        "prefs": prefs(c)?, "reader": reader.found(), "reading": reader.progress() }),
    )
}
