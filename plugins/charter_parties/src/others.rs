//! Names to choose from while typing: those written before, and those other plugins have. Another plugin never holds this up: what it
//! says late is there with the next letter.
use crate::doc::{rows, text};
use crate::store;
use crate::{clock, tasks};
use plugin_kit::App;
use plugin_kit::rpc::{Out, Rpc, lock, s};
use plugin_kit::serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, Weak, mpsc};
use std::time::{Duration, Instant};

const SHOWN: usize = 8;
const WAIT: Duration = Duration::from_millis(250);
const FRESH: Duration = Duration::from_secs(60);

type Key = (PathBuf, &'static str, String);
/// Names another plugin gave. No names yet: it is being asked.
type Kept = HashMap<Key, (Instant, Option<Vec<String>>)>;
static KEPT: LazyLock<Mutex<Kept>> = LazyLock::new(Mutex::default);
static APPS: LazyLock<Mutex<HashMap<PathBuf, Weak<App>>>> = LazyLock::new(Mutex::default);

/// Keeps the running plugin, for threads that ask on after the screen got its answer.
pub fn started(app: &Arc<App>) {
    lock(&APPS).insert(app.env().db, Arc::downgrade(app));
}

fn ask(app: &App, plugin: &'static str, q: &str) -> Vec<String> {
    let names = |v: &Value, list: &str, keep: &dyn Fn(&Value) -> bool| -> Vec<String> {
        let all = v[list].as_array().into_iter().flatten().filter(|r| keep(r)).filter_map(|r| r["name"].as_str());
        all.map(|n| n.trim().chars().filter(|c| !c.is_control()).take(crate::doc::NAME).collect::<String>()).filter(|n| !n.is_empty()).take(2_000).collect()
    };
    if plugin == "customer_management" {
        let v = app.host.plugin(plugin, "customer_management_companies", json!({ "q": q, "limit": 20 }));
        return v.map(|v| names(&v["result"], "companies", &|_| true)).unwrap_or_default();
    }
    let today = clock::show_day(clock::today());
    let v = app.host.plugin(plugin, "hr_records_own_staff", json!({}));
    v.map(|v| names(&v["result"], "people", &|p| p["left"].as_str().is_none_or(|left| left.is_empty() || left >= today.as_str()))).unwrap_or_default()
}

/// What the other plugin said within the last minute, or says within a moment.
fn names(app: &App, plugin: &'static str, q: &str) -> Vec<String> {
    let path = app.env().db;
    let key: Key = (path.clone(), plugin, q.to_lowercase());
    let old = {
        let mut kept = lock(&KEPT);
        let found = kept.get(&key).cloned();
        if let Some((at, names)) = &found && at.elapsed() < FRESH {
            return names.clone().unwrap_or_default();
        }
        if kept.len() > 500 {
            kept.clear();
        }
        let old = found.and_then(|f| f.1);
        kept.insert(key.clone(), (Instant::now(), old.clone()));
        old
    };
    let Some(running) = lock(&APPS).get(&path).and_then(Weak::upgrade) else { return old.unwrap_or_default() };
    let (tx, rx) = mpsc::channel();
    let q = q.to_string();
    std::thread::spawn(move || {
        let names = ask(&running, plugin, &q);
        lock(&KEPT).insert(key, (Instant::now(), Some(names.clone())));
        let _ = tx.send(names);
    });
    rx.recv_timeout(WAIT).unwrap_or_else(|_| old.unwrap_or_default())
}

fn own(app: &App, field: &str) -> Out<HashMap<String, usize>> {
    let all = store::all(app)?;
    let mut out: HashMap<String, usize> = HashMap::new();
    let mut add = |name: &str| {
        if !name.trim().is_empty() {
            *out.entry(name.trim().to_string()).or_default() += 1;
        }
    };
    for r in &all.recs {
        let d = &r.doc;
        match field {
            "vessel" => ["vessel", "nominated"].iter().for_each(|k| add(text(d, k))),
            "party" => ["party", "supplier", "receiver"].iter().for_each(|k| add(text(d, k))),
            "broker" => rows(d, "comms").iter().filter(|c| c["address"] != true).for_each(|c| add(text(c, "name"))),
            "port" => {
                ["delivery", "redelivery"].iter().for_each(|p| add(text(&d[*p], "port")));
                rows(d, "ports").iter().chain(rows(d, "options")).for_each(|p| add(text(p, "port")));
            }
            "cargo" => {
                add(text(d, "cargo"));
                rows(d, "cargoes").iter().for_each(|c| add(text(c, "name")));
            }
            _ => add(text(d, "coordinator")),
        }
    }
    if field == "staff" {
        all.tasks.iter().for_each(|t: &tasks::Task| add(&t.coordinator));
    }
    Ok(out)
}

pub fn suggest(app: &App, args: &Value) -> Rpc {
    let (field, q) = (s(args, "field"), s(args, "q").chars().take(crate::doc::NAME).collect::<String>());
    let low = q.to_lowercase();
    // The start of a name first, then the start of a word in it, then anywhere.
    let rank = |name: &str| {
        let n = name.to_lowercase();
        if n.starts_with(&low) { Some(0) } else if n.split_whitespace().any(|w| w.starts_with(&low)) { Some(1) } else { n.contains(&low).then_some(2) }
    };
    let mut found: Vec<(usize, usize, String)> = own(app, &field)?.into_iter().filter_map(|(n, times)| Some((rank(&n)?, usize::MAX - times, n))).collect();
    found.sort();
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<Value> = found.into_iter().filter(|x| seen.insert(x.2.to_lowercase())).take(SHOWN).map(|x| json!({ "name": x.2, "from": null })).collect();
    let other = match field.as_str() {
        "party" | "broker" => Some(("customer_management", "customers")),
        "staff" => Some(("hr_records", "staff")),
        _ => None,
    };
    if let Some((plugin, from)) = other && out.len() < SHOWN {
        let asked = if plugin == "hr_records" { "" } else { q.as_str() };
        let mut more: Vec<(usize, String)> = names(app, plugin, asked).into_iter().filter_map(|n| Some((rank(&n)?, n))).collect();
        more.sort();
        out.extend(more.into_iter().filter(|x| seen.insert(x.1.to_lowercase())).map(|x| json!({ "name": x.1, "from": from })));
        out.truncate(SHOWN);
    }
    Ok(json!({ "rows": out }))
}
