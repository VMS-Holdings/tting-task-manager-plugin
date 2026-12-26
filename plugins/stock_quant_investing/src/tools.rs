//! What an AI can do here: the same reports, watchlist and models as the screen. Code from GitHub is added, and a model removed,
//! only after the person allows it on a card.
use crate::app::{App, market_today, model_of, portfolios};
use crate::quant::{self, Quant};
use crate::signals::sig;
use crate::store::{self, Store, summary_rows};
use crate::vault::Texts;
use chrono::Utc;
use serde_json::{Map, Value, json};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

type Rpc = Result<Value, (i64, String)>;

const USER_ERROR: i64 = -32000;
const MODEL: &str = "edit_stock_model";
const RUN: &str = "stock_run";

struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    ask: bool,
}

const ACTS: [Act; 4] = [
    Act {
        name: "on",
        does: "Lets a model trade on paper again.",
        needs: &["id"],
        may: &[],
        ask: false,
    },
    Act {
        name: "off",
        does: "Rests a model. Its record stays.",
        needs: &["id"],
        may: &[],
        ask: false,
    },
    Act {
        name: "add",
        does: "Adds a model from a GitHub repository. Its code runs on the user's computer: only a repository the user named.",
        needs: &["repo", "commit", "entry"],
        may: &["deps", "description"],
        ask: true,
    },
    Act {
        name: "remove",
        does: "Removes a model that came from GitHub. A built-in one can only be turned off.",
        needs: &["id"],
        may: &[],
        ask: true,
    },
];

fn tool(name: &str, about: &str, read_only: bool, props: Value, need: &[&str]) -> Value {
    json!({ "name": name, "description": about, "annotations": { "readOnlyHint": read_only },
        "inputSchema": { "type": "object", "properties": props, "required": need, "additionalProperties": false } })
}

fn edit_model() -> Value {
    let list = |of: &[&str]| {
        of.iter()
            .map(|k| format!("`{k}`"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let lines: Vec<String> = ACTS
        .iter()
        .map(|a| {
            let may = if a.may.is_empty() {
                String::new()
            } else {
                format!("; may take {}", list(a.may))
            };
            let card = if a.ask {
                " The user approves it on a card."
            } else {
                ""
            };
            format!(
                "- `{}`: {} Needs {}{may}.{card}",
                a.name,
                a.does,
                list(a.needs)
            )
        })
        .collect();
    let names: Vec<&str> = ACTS.iter().map(|a| a.name).collect();
    let text = |about: &str| json!({ "type": "string", "description": about });
    let mut v = tool(
        MODEL,
        &format!(
            "Changes the quant models that trade on paper.\n{}",
            lines.join("\n")
        ),
        false,
        json!({
            "action": { "type": "string", "enum": names },
            "id": text("Model id from stock_paper"),
            "repo": text("https://github.com/owner/name"),
            "commit": text("The full 40-character commit sha"),
            "entry": text("Python file in the repository that reads universe.csv and writes signals.json, such as predict.py"),
            "deps": text("More packages, pinned: numpy==2.1.3, pandas==2.2.3"),
            "description": text("What the model does, in one line"),
        }),
        &["action"],
    );
    v["ask"] = json!(
        ACTS.iter()
            .filter(|a| a.ask)
            .map(|a| a.name)
            .collect::<Vec<_>>()
    );
    v
}

/// `outside`: for an assistant that runs without the app, where no report can be made and no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let market = json!({ "type": "string", "enum": ["kr", "us"] });
    let mut all = vec![
        tool(
            "stock_report",
            "Daily report of the market-cap leaders in Korea (kr) or the US (us) from the tting-task-manager stock quant investing plugin. Each stock has six signals from -2 to 2 (technical, fundamental, quant, flows, news, relative strength) and their total. Returns the strongest and weakest stocks, the user's watchlist and the quant model board. Paper trading only; no orders are placed.",
            true,
            json!({
                "market": market,
                "date": { "type": "string", "description": "YYYY-MM-DD. Latest when omitted." },
                "top": { "type": "integer", "minimum": 1, "maximum": 200, "description": "How many strongest and weakest stocks (default 10)" }
            }),
            &[],
        ),
        tool(
            "stock_lookup",
            "Latest report for one stock: price, the six signals with their inputs, news summary and headlines, quant model scores.",
            true,
            json!({ "ticker": { "type": "string", "description": "005930 or AAPL" } }),
            &["ticker"],
        ),
        tool(
            "stock_watchlist",
            "List, add or remove the user's watchlist stocks.",
            false,
            json!({
                "action": { "type": "string", "enum": ["list", "add", "remove"] },
                "ticker": { "type": "string" }, "market": market, "note": { "type": "string" }
            }),
            &["action"],
        ),
        tool(
            "stock_paper",
            "Quant model paper trading: each model's status (active, bench, disabled), two-week paper return and the rotation schedule. With `model`, what that model bought and how it did.",
            true,
            json!({ "model": { "type": "string", "description": "Model id, to read its portfolios" } }),
            &[],
        ),
    ];
    if !outside {
        let about = format!(
            "{} Also when the next report of each market is due (`next`), even before the first one, and how the last ones ended (`last`).",
            all[0]["description"].as_str().unwrap_or_default()
        );
        all[0]["description"] = json!(about);
        all.push(tool(
            RUN,
            "Makes today's report now instead of waiting for its time. It takes several minutes and uses the model for news. stock_report says how far it is, in `making`.",
            false,
            json!({ "market": { "type": "string", "enum": ["kr", "us", "both"], "description": "Default: the markets in the settings" } }),
            &[],
        ));
        all.push(edit_model());
    }
    all
}

fn tell(text: impl Into<String>) -> (i64, String) {
    (USER_ERROR, text.into())
}

fn answer(said: impl Into<String>, data: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": data }))
}

fn report(store: &Store, args: &Value) -> Rpc {
    let arg = |k: &str| args[k].as_str().map(str::trim).filter(|s| !s.is_empty());
    let Some(rep) = store.report(arg("date"), arg("market")) else {
        return Err(tell("error.no_report"));
    };
    let top = args["top"].as_u64().unwrap_or(10).clamp(1, 200) as usize;
    let mut rows = summary_rows(&rep);
    rows.sort_by_key(|r| -sig(&r["composite"]));
    let watch = store.watchlist();
    let mine: Vec<&Value> = rows
        .iter()
        .filter(|r| watch.iter().any(|w| w["ticker"] == r["ticker"]))
        .collect();
    let name_of = |r: Option<&Value>| {
        r.map(|r| format!("{} ({})", r["name"].as_str().unwrap_or(""), r["composite"]))
            .unwrap_or_else(|| "-".into())
    };
    let summary = format!(
        "{} report {} · {} stocks · strongest {} · weakest {}",
        rep["market"].as_str().unwrap_or("").to_uppercase(),
        rep["date"].as_str().unwrap_or(""),
        rows.len(),
        name_of(rows.first()),
        name_of(rows.last())
    );
    answer(
        summary,
        json!({
            "date": rep["date"], "market": rep["market"], "data_date": rep["data_date"], "index": rep["index"],
            "top": rows.iter().take(top).collect::<Vec<_>>(), "bottom": rows.iter().rev().take(top).collect::<Vec<_>>(),
            "watchlist": mine, "quant_models": rep["quant_models"], "vault_file": rep["vault_file"], "errors": rep["errors"],
        }),
    )
}

fn lookup(store: &Store, args: &Value) -> Rpc {
    let t = store::clean_ticker(args["ticker"].as_str().unwrap_or_default()).map_err(tell)?;
    let (mut s, meta) = store
        .find_stock(&t)
        .ok_or_else(|| tell(format!("{t} is not in the recent reports.")))?;
    if let Some(o) = s.as_object_mut() {
        o.remove("closes");
    }
    let summary = format!(
        "{} ({t}) {} · price {} · total {} {}",
        s["name"].as_str().unwrap_or(""),
        meta["date"].as_str().unwrap_or(""),
        s["price"],
        s["composite"],
        s["label"].as_str().unwrap_or("")
    );
    let watching = store.watchlist().iter().any(|w| w["ticker"] == t);
    answer(
        summary,
        json!({ "stock": s, "meta": meta, "watching": watching }),
    )
}

fn watchlist(store: &Store, args: &Value) -> Rpc {
    let arg = |k: &str| args[k].as_str().map(str::trim).filter(|s| !s.is_empty());
    let ticker = arg("ticker").unwrap_or_default();
    match arg("action").unwrap_or("list") {
        "add" => {
            let today = market_today("kr", Utc::now());
            let v = store
                .watch_add(ticker, arg("market"), arg("note"), &today)
                .map_err(tell)?;
            answer(
                format!(
                    "Added {} to the watchlist",
                    v["ticker"].as_str().unwrap_or("")
                ),
                v,
            )
        }
        "remove" => {
            let r = store.watch_remove(ticker).map_err(tell)?;
            answer(
                if r {
                    "Removed"
                } else {
                    "It was not on the watchlist"
                },
                json!({ "removed": r }),
            )
        }
        _ => {
            let items = store.watchlist();
            let list: Vec<&str> = items.iter().filter_map(|i| i["ticker"].as_str()).collect();
            answer(
                format!("{} stocks: {}", items.len(), list.join(", ")),
                json!({ "items": items }),
            )
        }
    }
}

fn paper(store: &Store, args: &Value) -> Rpc {
    let q = Quant {
        host: None,
        store: store.clone(),
        windows: false,
    };
    let (reg, paper) = (q.registry(), q.paper());
    let board = quant::board(&paper, &reg, &market_today("kr", Utc::now()));
    if let Some(id) = args["model"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let mut m = board
            .into_iter()
            .find(|m| m["id"] == id)
            .ok_or_else(|| tell(format!("No model with the id {id}.")))?;
        let own = portfolios(store, &reg, &paper)
            .into_iter()
            .find(|p| p["id"] == id);
        for k in ["portfolios", "closed"] {
            m[k] = own.as_ref().map_or(json!([]), |p| p[k].clone());
        }
        return answer(format!("{id}: {}", m["status"].as_str().unwrap_or("")), m);
    }
    let active: Vec<&str> = board
        .iter()
        .filter(|m| m["status"] == "active")
        .filter_map(|m| m["id"].as_str())
        .collect();
    answer(
        format!("Active models: {}", active.join(", ")),
        json!({ "models": board, "rotation": quant::rotation(&paper, &reg) }),
    )
}

/// What needs only the plugin's file. `None` for the tools that need the app.
pub fn read(store: &Store, name: &str, args: &Value) -> Option<Rpc> {
    match name {
        "stock_report" => Some(report(store, args)),
        "stock_lookup" => Some(lookup(store, args)),
        "stock_watchlist" => Some(watchlist(store, args)),
        "stock_paper" => Some(paper(store, args)),
        _ => None,
    }
}

fn find(name: &str, args: &Value) -> Result<&'static Act, (i64, String)> {
    if name != MODEL {
        return Err(tell(format!("unknown tool {name}")));
    }
    let said = args["action"].as_str().unwrap_or_default();
    let act = ACTS.iter().find(|a| a.name == said).ok_or_else(|| {
        let names: Vec<&str> = ACTS.iter().map(|a| a.name).collect();
        tell(format!("`action` must be one of: {}", names.join(", ")))
    })?;
    if let Some(k) = act
        .needs
        .iter()
        .find(|k| args[**k].as_str().is_none_or(|s| s.trim().is_empty()))
    {
        return Err(tell(format!("`{said}` needs `{k}`")));
    }
    let takes = |k: &str| k == "action" || act.needs.contains(&k) || act.may.contains(&k);
    match args
        .as_object()
        .into_iter()
        .flatten()
        .find(|(k, _)| !takes(k))
    {
        Some((k, _)) => Err(tell(format!("`{said}` does not take `{k}`"))),
        None => Ok(act),
    }
}

/// A card before it is put in words: keys of the locale files, and what the person has to check.
#[derive(Hash)]
struct Card {
    title: &'static str,
    rows: Vec<(&'static str, String)>,
    note: &'static str,
}

impl Card {
    fn stamp(&self) -> Value {
        let mut h = DefaultHasher::new();
        self.hash(&mut h);
        json!(format!("{:x}", h.finish()))
    }
}

fn card_of(app: &App, act: &Act, args: &Value) -> Result<Card, (i64, String)> {
    if act.name == "add" {
        let m = model_of(args)?;
        let mut rows = vec![
            ("ui.repo", m.repo.unwrap_or_default()),
            ("ui.commit", m.commit.unwrap_or_default()),
            ("ui.entry_file", m.entry),
        ];
        if !m.deps.is_empty() {
            rows.push(("ui.deps", m.deps.join("\n")));
        }
        return Ok(Card {
            title: "card.add",
            rows,
            note: "card.add_note",
        });
    }
    let id = args["id"].as_str().unwrap_or_default().trim();
    let reg = app.quant().registry();
    let m = reg
        .models
        .iter()
        .find(|m| m.id == id)
        .ok_or_else(|| tell(format!("No model with the id {id}.")))?;
    let Some(repo) = m.repo.as_ref().filter(|_| m.kind == "github") else {
        return Err(tell(format!(
            "{id} is built in. It can be turned off, not removed."
        )));
    };
    let rows = vec![("ui.col_model", id.to_string()), ("ui.repo", repo.clone())];
    Ok(Card {
        title: "card.remove",
        rows,
        note: "card.remove_note",
    })
}

/// Errors of the screen are keys of the locale files.
fn words(app: &App, (code, text): (i64, String)) -> (i64, String) {
    let known = text.starts_with("error.") && !text.contains(' ');
    let said = if known {
        app.texts("en").t(&text, &[])
    } else {
        text
    };
    (code, said)
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = || {
        let card = card_of(app, find(name, args)?, args)?;
        let texts: Texts = app.texts(lang);
        let t = |key: &str| texts.t(key, &[]);
        let mut rows: Vec<Value> = card
            .rows
            .iter()
            .map(|(k, v)| json!({ "label": t(k), "value": v }))
            .collect();
        rows.push(json!({ "label": t("card.note"), "value": t(card.note) }));
        Ok(json!({ "title": t(card.title), "rows": rows, "stamp": card.stamp() }))
    };
    make().map_err(|e| words(app, e))
}

fn run(app: &Arc<App>, name: &str, args: &Value, stamp: Option<&Value>) -> Rpc {
    if name == RUN {
        let market = args["market"].as_str().unwrap_or_default();
        let r = app.call("run_now", &json!({ "market": market }))?;
        let said = if r["started"] == true {
            "Started. It takes several minutes, and the app tells the user when it is done."
        } else {
            "Not started: a report is being made already."
        };
        return answer(
            said,
            json!({ "started": r["started"], "making": app.making() }),
        );
    }
    let act = find(name, args)?;
    if act.ask {
        let now = card_of(app, act, args)?.stamp();
        match stamp {
            Some(s) if *s == now => {}
            Some(_) => {
                return Err(tell(
                    "What this would do changed after the user approved it, so nothing was done. Call it again to show a new card.",
                ));
            }
            None => {
                return Err(tell(
                    "This needs the user's approval on a card in the app. Nothing was done.",
                ));
            }
        }
    }
    let id = args["id"].as_str().unwrap_or_default().trim();
    match act.name {
        "add" => {
            let r = app.call("quant_add", args)?;
            answer(
                format!(
                    "Added {}. It joins with the next report.",
                    r["id"].as_str().unwrap_or("")
                ),
                r,
            )
        }
        "remove" => answer(
            format!("Removed {id}."),
            app.call("quant_remove", &json!({ "id": id }))?,
        ),
        on => {
            let r = app.call("quant_toggle", &json!({ "id": id, "enabled": on == "on" }))?;
            answer(format!("{id} is {on}."), r)
        }
    }
}

pub fn call(app: &Arc<App>, name: &str, args: &Value, stamp: Option<&Value>) -> Rpc {
    let r = read(&app.store(), name, args)
        .unwrap_or_else(|| run(app, name, args, stamp))
        .map_err(|e| words(app, e));
    if name != "stock_report" {
        return r;
    }
    let mut r = r.or_else(|(_, why)| answer(why, json!({ "date": null })))?;
    let more: Map<String, Value> = app.plan();
    more.into_iter().for_each(|(k, v)| r["result"][k] = v);
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::METHODS;
    use std::path::Path;

    /// Every button of the screen, and the tool and action that does it.
    const COVERED: [(&str, &str); 10] = [
        ("status", "stock_report"),
        ("report", "stock_report"),
        ("stock", "stock_lookup"),
        ("run_now", "stock_run"),
        ("watch_add", "stock_watchlist add"),
        ("watch_remove", "stock_watchlist remove"),
        ("paper", "stock_paper"),
        ("quant_add", "edit_stock_model add"),
        ("quant_toggle", "edit_stock_model on"),
        ("quant_remove", "edit_stock_model remove"),
    ];

    fn app(name: &str) -> Arc<App> {
        let data = std::env::temp_dir().join(format!("sqi-tools-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        App::test(Path::new(env!("CARGO_MANIFEST_DIR")), &data)
    }

    fn model() -> Value {
        json!({ "action": "add", "repo": "https://github.com/a/b", "commit": "a".repeat(40), "entry": "predict.py", "deps": "numpy==2.1.3" })
    }

    #[test]
    fn every_button_has_a_tool() {
        let mut named: Vec<&str> = COVERED.iter().map(|x| x.0).collect();
        let mut all = METHODS.to_vec();
        named.sort_unstable();
        all.sort_unstable();
        assert_eq!(named, all);
        let tools = list(false);
        for (method, by) in COVERED {
            let (tool, act) = by.split_once(' ').unwrap_or((by, ""));
            let t = tools.iter().find(|t| t["name"] == tool).expect(method);
            let acts = &t["inputSchema"]["properties"]["action"]["enum"];
            assert!(
                act.is_empty() || acts.as_array().unwrap().contains(&json!(act)),
                "{method}"
            );
        }
        assert!(
            list(true)
                .iter()
                .all(|t| t["ask"].is_null() && t["name"] != RUN)
        );
    }

    #[test]
    fn code_from_github_waits_for_the_card() {
        let app = app("add");
        let shown = card(&app, MODEL, &model(), "ko").unwrap();
        assert_eq!(shown["title"], "GitHub 모델을 추가할까요?");
        assert_eq!(
            shown["rows"][0],
            json!({ "label": "저장소", "value": "https://github.com/a/b" })
        );
        assert_eq!(shown["rows"][3]["value"], "numpy==2.1.3");
        let before = app.quant().registry().models.len();
        assert!(call(&app, MODEL, &model(), None).is_err());
        assert!(
            call(&app, MODEL, &model(), Some(&json!("x")))
                .unwrap_err()
                .1
                .contains("changed after")
        );
        assert_eq!(app.quant().registry().models.len(), before);
        let r = call(&app, MODEL, &model(), Some(&shown["stamp"])).unwrap();
        assert_eq!(r["result"]["id"], "a-b");

        let args = json!({ "action": "remove", "id": "a-b" });
        let shown = card(&app, MODEL, &args, "ko").unwrap();
        call(&app, MODEL, &args, Some(&shown["stamp"])).unwrap();
        assert_eq!(app.quant().registry().models.len(), before);
    }

    #[test]
    fn what_cannot_be_done_has_no_card() {
        let app = app("wrong");
        let mut bad = model();
        bad["commit"] = json!("main");
        assert_eq!(
            card(&app, MODEL, &bad, "ko").unwrap_err().1,
            app.texts("en").t("error.bad_commit", &[])
        );
        let built_in = app.quant().registry().models[0].id.clone();
        let args = json!({ "action": "remove", "id": built_in });
        assert!(
            card(&app, MODEL, &args, "ko")
                .unwrap_err()
                .1
                .contains("built in")
        );
        let e = call(
            &app,
            MODEL,
            &json!({ "action": "on", "id": "x", "repo": "y" }),
            None,
        )
        .unwrap_err();
        assert_eq!(e.1, "`on` does not take `repo`");
        let off = call(
            &app,
            MODEL,
            &json!({ "action": "off", "id": built_in }),
            None,
        )
        .unwrap();
        assert_eq!(off["result"]["enabled"], false);
    }

    #[test]
    fn reads_reports_and_portfolios() {
        let app = app("read");
        let r = call(&app, "stock_report", &json!({}), None).unwrap();
        assert!(r["summary"].as_str().unwrap().contains("no report"), "{r}");
        assert!(r["result"]["next"]["us"].is_string(), "{r}");
        assert!(
            read(&app.store(), "stock_report", &json!({}))
                .unwrap()
                .is_err()
        );
        let stock = json!({ "ticker": "005930", "name": "Samsung", "price": 100, "composite": 3, "closes": [1, 2], "signals": {} });
        app.store()
            .save_report(&json!({ "date": "2026-12-24", "market": "kr", "stocks": [stock] }))
            .unwrap();
        let r = call(&app, "stock_report", &json!({ "market": "kr" }), None).unwrap();
        assert_eq!(r["result"]["top"][0]["ticker"], "005930");
        assert_eq!(r["result"]["making"], Value::Null);
        assert!(r["result"]["next"]["kr"].is_string(), "{r}");
        let r = call(&app, "stock_lookup", &json!({ "ticker": "005930" }), None).unwrap();
        assert!(r["result"]["stock"]["closes"].is_null());
        let id = app.quant().registry().models[0].id.clone();
        let r = call(&app, "stock_paper", &json!({ "model": id }), None).unwrap();
        assert_eq!(r["result"]["portfolios"], json!([]));
        call(
            &app,
            "stock_watchlist",
            &json!({ "action": "add", "ticker": "aapl" }),
            None,
        )
        .unwrap();
        assert_eq!(app.store().watchlist().len(), 1);
    }
}
