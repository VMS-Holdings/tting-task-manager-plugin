//! What an AI can do here: the same as the screen. Code from GitHub is added, a model removed, and an order written into the
//! paper account only after the person allows it on a card.
use crate::app::{App, market_today, model_of, portfolios};
use crate::desk;
use crate::plan;
use crate::quant::{self, Quant};
use crate::signals::sig;
use crate::store::{self, Store, summary_rows};
use crate::vault::Texts;
use chrono::Utc;
use serde_json::{Map, Value, json};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::Arc;

type Rpc = Result<Value, (i64, String)>;

const USER_ERROR: i64 = -32000;
const REPORT: &str = "stock_report";
const LOOKUP: &str = "stock_lookup";
const RUN: &str = "stock_run";
const WATCHLIST: &str = "stock_watchlist";
const EDIT_WATCHLIST: &str = "edit_stock_watchlist";
const PAPER: &str = "stock_paper";
const EDIT_MODEL: &str = "edit_stock_model";
const INVESTOR: &str = "stock_investor";
const CONGRESS: &str = "stock_congress";
const FOLLOW: &str = "stock_congress_follow";
const SPLIT: &str = "stock_split";
const ACCOUNT: &str = "stock_account";
const EDIT_ACCOUNT: &str = "edit_stock_account";
const ORDERS: &str = "stock_orders";
const EDIT_ORDERS: &str = "edit_stock_orders";
const TRADES: usize = 100;
/// Of each report when nothing was searched for: a single one can list thousands of trades.
const TRADES_EACH: usize = 8;
/// Days with a report that are named.
const DATES: usize = 60;
/// The app shows twelve rows of a card, so orders share rows and the limits always fit.
const ORDERS_A_ROW: usize = 10;
const ORDER_ROWS: usize = 8;

struct Act {
    tool: &'static str,
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    ask: bool,
    /// The method of the screen it does the work of.
    covers: &'static str,
}

const ACTS: [Act; 11] = [
    Act {
        tool: EDIT_WATCHLIST,
        name: "add",
        does: "Adds a stock. For one that is on the list already it changes the `note`, and the stock moves to the end.",
        needs: &["ticker"],
        may: &["market", "note"],
        ask: false,
        covers: "watch_add",
    },
    Act {
        tool: EDIT_WATCHLIST,
        name: "remove",
        does: "Removes a stock and its note. `was` has what was there.",
        needs: &["ticker"],
        may: &[],
        ask: false,
        covers: "watch_remove",
    },
    Act {
        tool: EDIT_MODEL,
        name: "on",
        does: "Lets a model trade on paper again.",
        needs: &["id"],
        may: &[],
        ask: false,
        covers: "quant_toggle",
    },
    Act {
        tool: EDIT_MODEL,
        name: "off",
        does: "Rests a model. Its record stays.",
        needs: &["id"],
        may: &[],
        ask: false,
        covers: "quant_toggle",
    },
    Act {
        tool: EDIT_MODEL,
        name: "add",
        does: "Adds a model from a GitHub repository. Its code runs on the user's computer: only a repository the user named.",
        needs: &["repo", "commit", "entry"],
        may: &["deps", "description"],
        ask: true,
        covers: "quant_add",
    },
    Act {
        tool: EDIT_MODEL,
        name: "remove",
        does: "Removes a model that came from GitHub. A built-in one can only be turned off.",
        needs: &["id"],
        may: &[],
        ask: true,
        covers: "quant_remove",
    },
    Act {
        tool: EDIT_ACCOUNT,
        name: "reset",
        does: "Empties the paper account and its history.",
        needs: &[],
        may: &[],
        ask: true,
        covers: "account_reset",
    },
    Act {
        tool: EDIT_ORDERS,
        name: "draft",
        does: "Writes the split of stock_split as an order sheet. It replaces the sheet that waits. Nothing is bought yet, and a budget or limit it changes stays only once an order of it is approved.",
        needs: &["from"],
        may: TERMS,
        ask: false,
        covers: "plan_draft",
    },
    Act {
        tool: EDIT_ORDERS,
        name: "add",
        does: "Adds one order to the sheet. Without `amount` a sale sells all of it. An order over a limit is not written, and `stop` says how much would fit.",
        needs: &["side", "ticker"],
        may: &["amount"],
        ask: false,
        covers: "plan_order",
    },
    Act {
        tool: EDIT_ORDERS,
        name: "refuse",
        does: "Drops waiting orders: `ids`, or all of them.",
        needs: &[],
        may: &["ids"],
        ask: false,
        covers: "order_refuse",
    },
    Act {
        tool: EDIT_ORDERS,
        name: "approve",
        does: "Writes waiting orders into the paper account at today's prices: `ids`, or all of them.",
        needs: &[],
        may: &["ids"],
        ask: true,
        covers: "order_approve",
    },
];

const TERMS: &[&str] = &[
    "investor", "top", "budget", "currency", "cash_pct", "max_pct",
];

/// `covers`: the methods of the screen it does the work of.
fn tool(
    name: &str,
    covers: &[&str],
    about: &str,
    read_only: bool,
    props: Value,
    need: &[&str],
) -> Value {
    json!({ "name": name, "description": about, "annotations": { "readOnlyHint": read_only }, "covers": covers,
        "inputSchema": { "type": "object", "properties": props, "required": need, "additionalProperties": false } })
}

/// A tool with an `action`: its description lists what each one does and needs.
fn acts(name: &str, about: &str, mut props: Value) -> Value {
    let mine: Vec<&Act> = ACTS.iter().filter(|a| a.tool == name).collect();
    let list = |of: &[&str]| {
        of.iter()
            .map(|k| format!("`{k}`"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let lines: Vec<String> = mine
        .iter()
        .map(|a| {
            let mut line = format!("- `{}`: {}", a.name, a.does);
            if !a.needs.is_empty() {
                line += &format!(" Needs {}.", list(a.needs));
            }
            if !a.may.is_empty() {
                line += &format!(" May take {}.", list(a.may));
            }
            if a.ask {
                line += " The user approves it on a card.";
            }
            line
        })
        .collect();
    let names: Vec<&str> = mine.iter().map(|a| a.name).collect();
    props["action"] = json!({ "type": "string", "enum": names });
    let covers: Vec<&str> = mine.iter().map(|a| a.covers).collect();
    let mut v = tool(
        name,
        &covers,
        &format!("{about}\n{}", lines.join("\n")),
        false,
        props,
        &["action"],
    );
    let ask: Vec<&str> = mine.iter().filter(|a| a.ask).map(|a| a.name).collect();
    if !ask.is_empty() {
        v["ask"] = json!(ask);
    }
    v
}

fn text_of(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn number_of(about: &str) -> Value {
    json!({ "type": "number", "description": about })
}

/// What a budget is split over, and its limits.
fn terms() -> Value {
    json!({
        "from": { "type": "string", "enum": ["investor", "watchlist"] },
        "investor": text_of("Whose holdings to follow: a person, a firm or a CIK, as for stock_investor"),
        "top": number_of("How many of the largest holdings (default 5, at most 30)"),
        "budget": number_of("All the money put in, in the account's currency. The budget so far when omitted."),
        "currency": { "type": "string", "enum": plan::CURRENCIES, "description": "Only before the first trade of the account" },
        "cash_pct": number_of("Percent of the account kept as cash. Changes the user's limit: leave it out unless the user said this number."),
        "max_pct": number_of("Most percent of the account in one stock. Changes the user's limit: leave it out unless the user said this number."),
    })
}

fn edit_model() -> Value {
    acts(
        EDIT_MODEL,
        "Changes the quant models that trade on paper.",
        json!({
            "id": text_of("Model id from stock_paper"),
            "repo": text_of("https://github.com/owner/name"),
            "commit": text_of("The full 40-character commit sha"),
            "entry": text_of("Python file in the repository that reads universe.csv and writes signals.json, such as predict.py"),
            "deps": text_of("More packages, pinned: numpy==2.1.3, pandas==2.2.3"),
            "description": text_of("What the model does, in one line"),
        }),
    )
}

/// The budget, the paper account and the orders that wait for the user.
fn plan_tools() -> [Value; 5] {
    let mut sheet = terms();
    sheet["side"] = json!({ "type": "string", "enum": ["buy", "sell"] });
    sheet["ticker"] = text_of("005930 or AAPL");
    sheet["amount"] = number_of("In the account's currency");
    sheet["ids"] = json!({ "type": "array", "items": { "type": "integer" }, "description": "Order ids from `waiting` of stock_orders" });
    [
        tool(
            SPLIT,
            &["plan_preview"],
            "Splits a budget over an investor's largest holdings, or evenly over the watchlist, and changes nothing. To split a budget, always call this or `draft` of edit_stock_orders and show those amounts: never work them out yourself. The account has limits (`cash_pct`, `max_pct`) that the user set; keep them, and when a stock is cut to fit, say so. Every amount is in the account's `currency`; only `price` is in `price_currency`.",
            true,
            terms(),
            &["from"],
        ),
        tool(
            ACCOUNT,
            &["account"],
            "The user's paper account: budget, limits, cash, positions with their return, and how many orders wait for the user (`waiting_total`; stock_orders has them). Every amount is in the account's `currency`; only `price` is in `price_currency`.",
            true,
            json!({}),
            &[],
        ),
        acts(
            EDIT_ACCOUNT,
            "Starts the user's paper account over. Its budget and limits change with an order sheet: `draft` of edit_stock_orders.",
            json!({}),
        ),
        tool(
            ORDERS,
            &["account"],
            "The order sheet of the paper account: the orders that wait for the user (`waiting`) and the last decided ones (`decided`), with how many there are of each. Every amount is in the account's `currency`; only `price` is in `price_currency`.",
            true,
            json!({}),
            &[],
        ),
        acts(
            EDIT_ORDERS,
            "The user's order sheet: how much of each stock to buy or sell on paper. No order ever reaches a broker, and no stock is bought or sold in the account before the user approves it. To split a budget, always call stock_split or `draft` and show those amounts: never work them out yourself. The account has limits (`cash_pct`, `max_pct`) that the user set; keep them, and when a stock is cut to fit, say so. Every amount is in the account's `currency`; only `price` is in `price_currency`.",
            sheet,
        ),
    ]
}

/// `outside`: for an assistant that runs without the app, where no report can be made and no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let market = json!({ "type": "string", "enum": ["kr", "us"] });
    let mut all = vec![
        tool(
            REPORT,
            &["status", "report"],
            "Daily report of the market-cap leaders in Korea (kr) or the US (us) from the tting-task-manager stock quant investing plugin. Each stock has six signals from -2 to 2 (technical, fundamental, quant, flows, news, relative strength) and their total. Returns the strongest and weakest stocks, the user's watchlist and the quant model board. Paper trading only; no orders are placed. `dates` lists the days that have a report.",
            true,
            json!({
                "market": market,
                "date": { "type": "string", "description": "YYYY-MM-DD. Latest when omitted." },
                "top": { "type": "integer", "minimum": 1, "maximum": 200, "description": "How many strongest and weakest stocks (default 10)" }
            }),
            &[],
        ),
        tool(
            LOOKUP,
            &["stock"],
            "Latest report for one stock: price, the six signals with their inputs, news summary and headlines, quant model scores.",
            true,
            json!({ "ticker": text_of("005930 or AAPL") }),
            &["ticker"],
        ),
        tool(
            WATCHLIST,
            &["status"],
            "The user's watchlist stocks with their notes.",
            true,
            json!({}),
            &[],
        ),
        acts(
            EDIT_WATCHLIST,
            "Changes the user's watchlist.",
            json!({
                "ticker": text_of("005930 or AAPL"), "market": market,
                "note": text_of("The user's own note. Without it the one that is there stays; \"\" empties it."),
            }),
        ),
        tool(
            PAPER,
            &["paper", "status"],
            "Quant model paper trading: each model's status (active, bench, disabled), two-week paper return and the rotation schedule. With `model`, what that model bought and how it did: `closed` has the last ten of `closed_total`.",
            true,
            json!({ "model": { "type": "string", "description": "Model id, to read its portfolios" } }),
            &[],
        ),
        tool(
            INVESTOR,
            &["investors", "investor", "investor_find"],
            "What a well-known investor or a large US manager holds, from its quarterly 13F report to the SEC: weight of each stock, and what was bought, sold or left since the quarter before. Without `name`, the managers that can be opened. The report is of the end of a quarter and up to 45 days late, lists only US long positions, and is filed by the firm, not by the person. Say the `period` when you answer.",
            true,
            json!({ "name": text_of("A person, a firm or a CIK: Warren Buffett, Berkshire, 1067983") }),
            &[],
        ),
        tool(
            CONGRESS,
            &["congress", "congress_filing"],
            "Stock trades that members of the US House reported in the last weeks, newest first: who, what, when, bought or sold, and the amount as the range the law asks for. Reports come up to 45 days after the trade (`late`: days). Senators are not here. `reports` has how many trades each one lists; a `scanned` one has no readable text, only its `url`. Without `find`, `trades` has a few of each report; `report` gives all of one. At most 100 trades come at once. `follows` has the members the user follows.",
            true,
            json!({
                "find": text_of("A member's name, a seat such as CA11, or a ticker"),
                "followed": { "type": "boolean", "description": "Only the members the user follows" },
                "days": { "type": "integer", "minimum": 1, "maximum": 400, "description": "Filed within so many days (default 45). Older reports than `covers_from` are not here." },
                "report": text_of("`id` of one of the `reports`, for all of its trades. Nothing else narrows it then."),
                "skip": { "type": "integer", "minimum": 0, "description": "Leaves out the first trades, to read on after the 100 before" },
            }),
            &[],
        ),
    ];
    if outside {
        // Only the app reads it.
        for o in all.iter_mut().filter_map(Value::as_object_mut) {
            o.remove("covers");
        }
        return all;
    }
    let about = format!(
        "{} Also when the next report of each market is due (`next`), even before the first one, and how the last ones ended (`last`).",
        all[0]["description"].as_str().unwrap_or_default()
    );
    all[0]["description"] = json!(about);
    all.push(tool(
        RUN,
        &["run_now"],
        "Makes today's report now instead of waiting for its time. It takes several minutes and uses the model for news. stock_report says how far it is, in `making`.",
        false,
        json!({ "market": { "type": "string", "enum": ["kr", "us", "both"], "description": "Default: the markets in the settings" } }),
        &[],
    ));
    all.push(tool(
        FOLLOW,
        &["congress_follow"],
        "Follows a member of the US House, or stops. Reports of followed members can be shown alone, and the app can alert on them only.",
        false,
        json!({
            "member": text_of("`member` from stock_congress, letter for letter"),
            "seat": text_of("`seat` from stock_congress"),
            "on": { "type": "boolean" },
        }),
        &["member", "seat", "on"],
    ));
    all.push(edit_model());
    all.extend(plan_tools());
    all
}

/// The methods a person allows each time the assistant presses for them on the screen: the work of every action with a card,
/// and the address that goes to the SEC.
pub fn asks() -> Vec<&'static str> {
    let cards = ACTS.iter().filter(|a| a.ask).map(|a| a.covers);
    cards.chain(["contact_set"]).collect()
}

/// The methods without a tool, and why.
pub fn left_out() -> Value {
    json!({
        "contact_set": "The person's own e-mail address. It goes to the SEC with every request, so only the person types it, and no tool gives it out.",
        "widget": "The short form the widgets draw of what stock_report, stock_watchlist, stock_account and stock_orders give.",
        "rev": "Only a number the widgets ask for every few seconds, to see whether something changed.",
    })
}

/// Every table, and the tools that read and change it.
pub fn data() -> Value {
    json!({
        "reports": { "reads": [REPORT, LOOKUP], "changes": [RUN] },
        "watchlist": { "reads": [WATCHLIST, REPORT], "changes": [EDIT_WATCHLIST] },
        "orders": { "reads": [ORDERS, ACCOUNT], "changes": [EDIT_ORDERS, EDIT_ACCOUNT] },
        "house_follows": { "reads": [CONGRESS], "changes": [FOLLOW] },
        "house_filings": { "reads": [CONGRESS], "changes": [], "why": "What the US House published. The plugin reads it from there by itself." },
        "investors": { "reads": [INVESTOR], "changes": [], "why": "What the firms reported to the SEC. Opening one with stock_investor reads and keeps it." },
        "cusips": { "reads": [INVESTOR], "changes": [], "why": "Which ticker belongs to a security number, looked up by the plugin itself." },
        "kv": { "reads": [PAPER, ACCOUNT, REPORT], "changes": [EDIT_MODEL, EDIT_ORDERS, EDIT_ACCOUNT, RUN],
            "why": "Holds the models and the paper account. The person's e-mail address for the SEC is in it too, and no tool reads or changes that." },
    })
}

/// Some assistants send every argument there is, with null for those they do not use.
fn meant(args: &Value) -> Value {
    let given = args.as_object().into_iter().flatten();
    Value::Object(
        given
            .filter(|(_, v)| !v.is_null())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    )
}

/// The action a call names, once its arguments fit the tool.
fn checked(
    tools: &[Value],
    name: &str,
    args: &Value,
) -> Result<Option<&'static Act>, (i64, String)> {
    let Some(tool) = tools.iter().find(|t| t["name"] == name) else {
        return Err(tell(format!("unknown tool {name}")));
    };
    let act = ACTS
        .iter()
        .any(|a| a.tool == name)
        .then(|| find(name, args))
        .transpose()?;
    let schema = &tool["inputSchema"];
    for (k, v) in args.as_object().into_iter().flatten() {
        let of = &schema["properties"][k];
        let fits = match of["type"].as_str() {
            None => return Err(tell(format!("{name} does not take `{k}`"))),
            Some("string") => v.is_string(),
            Some("boolean") => v.is_boolean(),
            Some("integer") => v.is_i64() || v.is_u64(),
            Some("number") => v.is_number(),
            _ => true,
        };
        if !fits {
            return Err(tell(format!("`{k}` must be of the type {}", of["type"])));
        }
        if let Some(list) = of["enum"].as_array().filter(|list| !list.contains(v)) {
            return Err(tell(format!("`{k}` must be one of: {}", json!(list))));
        }
    }
    let need = schema["required"].as_array().into_iter().flatten();
    match need.filter_map(Value::as_str).find(|k| args[*k].is_null()) {
        Some(k) => Err(tell(format!("{name} needs `{k}`"))),
        None => Ok(act),
    }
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
    let mut dates = store.reports();
    dates.retain(|(_, m)| arg("market").is_none_or(|x| x == m));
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
            "dates": dates.iter().take(DATES).map(|(d, m)| json!({ "date": d, "market": m })).collect::<Vec<_>>(),
            "dates_total": dates.len(),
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

fn watchlist(store: &Store) -> Rpc {
    let items = store.watchlist();
    let list: Vec<&str> = items.iter().filter_map(|i| i["ticker"].as_str()).collect();
    answer(
        format!("{} stocks: {}", items.len(), list.join(", ")),
        json!({ "items": items }),
    )
}

fn edit_watchlist(store: &Store, act: &str, args: &Value) -> Rpc {
    let ticker = args["ticker"].as_str().unwrap_or_default();
    if act == "add" {
        let today = market_today("kr", Utc::now());
        let note = args["note"].as_str().map(str::trim);
        let v = store
            .watch_add(ticker, args["market"].as_str(), note, &today)
            .map_err(tell)?;
        let said = format!("{} is on the watchlist", v["ticker"].as_str().unwrap_or(""));
        return answer(said, v);
    }
    let t = store::clean_ticker(ticker).map_err(tell)?;
    let was = store.watchlist().into_iter().find(|w| w["ticker"] == t);
    let removed = store.watch_remove(&t).map_err(tell)?;
    answer(
        if removed {
            "Removed"
        } else {
            "It was not on the watchlist"
        },
        json!({ "removed": removed, "was": was }),
    )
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
        m["closed_total"] = m["closed"].take();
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

fn known_investors(store: &Store, plugin: &Path) -> Rpc {
    let english = Texts::load(plugin, "en");
    let mut list = desk::investors(store)["investors"].take();
    for i in list.as_array_mut().into_iter().flatten() {
        if let Some(id) = i["id"].as_str() {
            i["person"] = json!(english.t(&format!("investor.{id}"), &[]));
        }
    }
    answer(
        "Managers that can be opened by name. Any other US manager with a 13F report can be looked up too.",
        json!({ "investors": list }),
    )
}

fn holdings(v: Value) -> Rpc {
    let top: Vec<String> = v["holdings"]
        .as_array()
        .into_iter()
        .flatten()
        .take(5)
        .map(|h| {
            format!(
                "{} {:.1}%",
                h["ticker"].as_str().or(h["name"].as_str()).unwrap_or(""),
                h["weight"].as_f64().unwrap_or(0.0)
            )
        })
        .collect();
    let old = if v["old"] == true {
        " · a newer report should be out by now, so this firm may have stopped filing"
    } else {
        ""
    };
    let said = format!(
        "{} · holdings on {} · filed {}{old} · {}",
        v["name"].as_str().unwrap_or(""),
        v["period"].as_str().unwrap_or(""),
        v["filed"].as_str().unwrap_or(""),
        top.join(", ")
    );
    answer(said, v)
}

/// Trades one by one, so that a search for a stock does not bring a member's whole report.
fn congress(store: &Store, args: &Value) -> Rpc {
    let one = args["report"].as_str().map(str::trim);
    let filings = match one {
        Some(id) => vec![
            store
                .filing(id)
                .ok_or_else(|| tell(format!("No report with the id {id}.")))?,
        ],
        None => desk::filings(store, args),
    };
    let follows = store.follows();
    let want = args["find"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_ascii_uppercase()
        .replace('.', "-");
    let by_stock = one.is_none()
        && filings.iter().any(|f| {
            f.trades
                .iter()
                .any(|t| t.ticker.as_deref() == Some(want.as_str()))
        });
    let each = if want.is_empty() && one.is_none() {
        TRADES_EACH
    } else {
        usize::MAX
    };
    let mut trades: Vec<Value> = Vec::new();
    let mut reports: Vec<Value> = Vec::new();
    for f in &filings {
        let mut v = desk::filing_view(f, &follows, each);
        let of_it = v["trades"].take();
        for t in of_it.as_array().into_iter().flatten() {
            if by_stock && t["ticker"] != want.as_str() {
                continue;
            }
            trades.push(json!({
                "member": f.member, "seat": f.seat, "filed": f.filed, "date": t["date"], "late": t["late"],
                "owner": match t["owner"].as_str() { Some("SP") => "spouse", Some("JT") => "joint", Some("DC") => "child", _ => "member" },
                "side": t["side"], "partial": t["partial"], "ticker": t["ticker"], "asset": t["asset"],
                "option": t["code"] == "OP", "amount": t["amount"], "note": t["note"],
            }));
        }
        if let Some(o) = v.as_object_mut() {
            o.remove("trades");
        }
        reports.push(v);
    }
    let total: usize = if by_stock {
        trades.len()
    } else {
        filings.iter().map(|f| f.trades.len()).sum()
    };
    let skip = args["skip"].as_u64().unwrap_or(0) as usize;
    let trades: Vec<Value> = trades.into_iter().skip(skip).take(TRADES).collect();
    let mut said = format!(
        "{} reports · {total} trades, {} of them here",
        filings.len(),
        trades.len()
    );
    let from = desk::covered_from(store);
    let asked = args["days"].as_i64().map(|d| {
        (desk::us_today(Utc::now()) - chrono::Duration::days(d.clamp(1, 400))).to_string()
    });
    if let (Some(from), Some(asked)) = (&from, &asked)
        && asked < from
    {
        said += &format!(
            ". Reports filed before {from} were not read, so this is not the whole time asked for"
        );
    }
    answer(
        said,
        json!({
            "reports": reports, "trades": trades, "trades_total": total, "covers_from": from,
            "follows": follows.iter().map(|(seat, member)| json!({ "seat": seat, "member": member })).collect::<Vec<_>>(),
        }),
    )
}

/// What needs only the plugin's file. `None` for the tools that need the app.
fn read(store: &Store, plugin: &Path, name: &str, args: &Value) -> Option<Rpc> {
    let who = args["name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    match name {
        INVESTOR => Some(match who {
            None => known_investors(store, plugin),
            Some(who) => desk::known_cik(store, plugin, who)
                .and_then(|cik| desk::kept_investor(store, &cik))
                .map_or_else(|| Err(tell("error.not_read_yet")), holdings),
        }),
        CONGRESS => Some(congress(store, args)),
        REPORT => Some(report(store, args)),
        LOOKUP => Some(lookup(store, args)),
        WATCHLIST => Some(watchlist(store)),
        EDIT_WATCHLIST => Some(edit_watchlist(
            store,
            args["action"].as_str().unwrap_or_default(),
            args,
        )),
        PAPER => Some(paper(store, args)),
        _ => None,
    }
}

/// A call from an assistant that runs without the app.
pub fn outside(store: &Store, plugin: &Path, name: &str, args: &Value) -> Rpc {
    let args = meant(args);
    checked(&list(true), name, &args)?;
    read(store, plugin, name, &args).unwrap_or_else(|| Err(tell(format!("unknown tool {name}"))))
}

fn find(name: &str, args: &Value) -> Result<&'static Act, (i64, String)> {
    let mine: Vec<&'static Act> = ACTS.iter().filter(|a| a.tool == name).collect();
    if mine.is_empty() {
        return Err(tell(format!("unknown tool {name}")));
    }
    let said = args["action"].as_str().unwrap_or_default();
    let act = mine
        .iter()
        .find(|a| a.name == said)
        .copied()
        .ok_or_else(|| {
            let names: Vec<&str> = mine.iter().map(|a| a.name).collect();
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

fn order_line(o: &plan::Order, currency: &str) -> String {
    let name: String = o.name.chars().take(60).collect();
    format!("{} {name} · {}", o.ticker, plan::money(o.amount, currency))
}

fn card_of(app: &App, act: &Act, args: &Value) -> Result<Card, (i64, String)> {
    if [EDIT_ACCOUNT, EDIT_ORDERS].contains(&act.tool) {
        let store = app.store();
        let acct = store.account();
        if act.tool == EDIT_ACCOUNT {
            let total = acct.ok().flatten().map_or("-".to_string(), |a| {
                plan::money(a.total().round(), &a.currency)
            });
            return Ok(Card {
                title: "card.reset",
                rows: vec![("plan.total", total)],
                note: "card.reset_note",
            });
        }
        let acct = acct.map_err(tell)?.ok_or(tell("error.no_orders"))?;
        let list = desk::waiting(&store, desk::ids(args)?.as_deref());
        if list.is_empty() {
            return Err(tell("error.no_orders"));
        }
        let currency = &acct.currency;
        let mut rows: Vec<(&'static str, String)> = Vec::new();
        for (key, sell) in [("plan.sell", true), ("plan.buy", false)] {
            let of: Vec<&plan::Order> =
                list.iter().filter(|o| (o.side == "sell") == sell).collect();
            rows.extend(of.chunks(ORDERS_A_ROW).map(|part| {
                let lines: Vec<String> = part.iter().map(|o| order_line(o, currency)).collect();
                (key, lines.join("\n"))
            }));
        }
        if rows.len() > ORDER_ROWS {
            return Err(tell(
                "Too many orders for one card. Approve them in parts, with `ids`.",
            ));
        }
        // A draft may have changed the limits, so they are part of what is approved.
        rows.push(("plan.budget", plan::money(acct.budget, currency)));
        rows.push(("plan.max_pct", acct.max_pct.to_string()));
        rows.push(("plan.cash_pct", acct.cash_pct.to_string()));
        return Ok(Card {
            title: "card.orders",
            rows,
            note: "card.orders_note",
        });
    }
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

/// Errors of the screen are keys of the locale files. They name tabs and buttons, so they come in the language the user sees.
fn words(app: &App, (code, text): (i64, String)) -> (i64, String) {
    let known = text.starts_with("error.") && !text.contains(' ');
    let said = if known {
        app.texts(&app.lang()).t(&text, &[])
    } else {
        text
    };
    (code, said)
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = || {
        let args = meant(args);
        let act = checked(&list(false), name, &args)?
            .filter(|a| a.ask)
            .ok_or_else(|| tell(format!("{name} shows no card for this.")))?;
        let card = card_of(app, act, &args)?;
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

/// `currency` of a stock's price reads like that of its amount, so in an answer it has another name.
fn price_currency(mut v: Value) -> Value {
    match &mut v {
        Value::Array(list) => list.iter_mut().for_each(|x| *x = price_currency(x.take())),
        Value::Object(row) => {
            if row.contains_key("ticker")
                && let Some(of) = row.remove("currency")
            {
                row.insert("price_currency".into(), of);
            }
            row.values_mut().for_each(|x| *x = price_currency(x.take()));
        }
        _ => {}
    }
    v
}

/// What a split could not take in, for the assistant to pass on.
fn unfit(v: &Value) -> String {
    let none: Vec<&str> = v["unpriced"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut said = String::new();
    if !none.is_empty() {
        said = format!(
            " No price was found for {}: tell the user.",
            none.join(", ")
        );
    }
    if v["unlisted"].as_u64().is_some_and(|n| n > 0) {
        said += &format!(
            " {} of the holdings have no US ticker and were left out: tell the user.",
            v["unlisted"]
        );
    }
    said
}

/// The arguments of a split as the screen sends them.
fn split_args(app: &Arc<App>, args: &Value) -> Result<Value, (i64, String)> {
    let mut args = args.clone();
    if args["from"] == "investor" {
        let who = args["investor"].as_str().unwrap_or_default().to_string();
        args["cik"] = json!(find_cik(app, &who)?);
    }
    Ok(args)
}

fn count(v: &Value, k: &str) -> usize {
    v[k].as_array().map_or(0, Vec::len)
}

fn held(v: &Value) -> String {
    let money = |k: &str| {
        plan::money(
            v[k].as_f64().unwrap_or(0.0).round(),
            v["currency"].as_str().unwrap_or("USD"),
        )
    };
    format!(
        "Paper account {} · cash {} · {} stocks · {} orders wait for the user",
        money("total"),
        money("cash"),
        count(v, "positions"),
        v["waiting_total"]
    )
}

/// The budget, the account and the order sheet: what only looks.
fn look_at_plan(app: &Arc<App>, name: &str, args: &Value) -> Rpc {
    if name == SPLIT {
        let v = price_currency(app.call("plan_preview", &split_args(app, args)?)?);
        let said = format!(
            "{} stocks, {} orders if drafted. Nothing was written.{}",
            count(&v, "rows"),
            v["orders"],
            unfit(&v)
        );
        return answer(said, v);
    }
    let mut v = price_currency(desk::account(app)?);
    if name == ACCOUNT {
        let said = held(&v);
        for k in ["waiting", "history", "history_total"] {
            v.as_object_mut().and_then(|o| o.remove(k));
        }
        return answer(said, v);
    }
    let said = format!(
        "{} orders wait for the user · {} decided, {} of them here",
        v["waiting_total"],
        v["history_total"],
        count(&v, "history")
    );
    answer(
        said,
        json!({
            "currency": v["currency"], "budget": v["budget"], "cash_pct": v["cash_pct"], "max_pct": v["max_pct"],
            "waiting": v["waiting"], "waiting_total": v["waiting_total"], "decided": v["history"], "decided_total": v["history_total"],
        }),
    )
}

fn edit_orders(app: &Arc<App>, act: &Act, args: &Value) -> Rpc {
    match act.name {
        "draft" => {
            let v = price_currency(desk::plan_draft(app, &split_args(app, args)?, true)?);
            let why = match v["idle"].as_str() {
                None => None,
                Some("unpriced") => Some("none of these stocks has a price today"),
                Some("small") => Some("no share of the budget reaches the smallest order"),
                Some(_) => Some("the account matches this split already"),
            };
            let said = why.map_or_else(
                || format!(
                    "Drafted. {}. Nothing is bought until the user approves. When the user refuses the whole sheet, the budget and the limits go back too.",
                    held(&v)
                ),
                |why| format!("No orders: {why}. Nothing was written: the budget, the limits and the orders that wait stay as they were."),
            );
            answer(said + &unfit(&v), v)
        }
        "add" => {
            let v = price_currency(app.call("plan_order", args)?);
            let said = if v["stop"].is_null() {
                "Added to the sheet. Nothing is bought or sold until the user approves."
            } else {
                "Not written: it breaks a limit. `why`: max is the most one stock may take, cash is the cash that may be spent, shares is more than is held. `limit` is the amount that would fit."
            };
            answer(said, v)
        }
        decided => {
            let v = price_currency(app.call(act.covers, &json!({ "ids": args["ids"] }))?);
            let word = if decided == "approve" {
                "written into the paper account"
            } else {
                "dropped"
            };
            let stopped = count(&v, "stopped");
            let left = if stopped > 0 {
                format!(" {stopped} still wait because they break a limit: see `stopped`.")
            } else {
                String::new()
            };
            answer(
                format!(
                    "{} orders {word}.{left} No broker was used.",
                    count(&v, "done")
                ),
                v,
            )
        }
    }
}

/// A manager by name: a known one, else the only match of a search at the SEC.
fn find_cik(app: &Arc<App>, who: &str) -> Result<String, (i64, String)> {
    if let Some(cik) = desk::known_cik(&app.store(), &app.dir(), who) {
        return Ok(cik);
    }
    let found = app.call("investor_find", &json!({ "name": who }))?;
    let list = found["found"].as_array().cloned().unwrap_or_default();
    match list.as_slice() {
        [] => Err(tell(format!(
            "No US manager named {who} files 13F reports. Try the name of the firm."
        ))),
        [one] => Ok(one["cik"].as_str().unwrap_or_default().to_string()),
        many => {
            let names: Vec<String> = many
                .iter()
                .map(|m| {
                    format!(
                        "{} (CIK {})",
                        m["name"].as_str().unwrap_or(""),
                        m["cik"].as_str().unwrap_or("")
                    )
                })
                .collect();
            Err(tell(format!(
                "Several managers match. Call again with one CIK: {}",
                names.join("; ")
            )))
        }
    }
}

/// Only a member somebody can be shown: a name with a typing error would be followed without ever bringing anything.
fn follow(app: &Arc<App>, args: &Value) -> Rpc {
    let store = app.store();
    let is = |seat: &str, member: &str| args["seat"] == seat && args["member"] == member;
    let followed = store.follows().iter().any(|(s, m)| is(s, m));
    if args["on"] == true && !followed && !store.filings("").iter().any(|f| is(&f.seat, &f.member))
    {
        return Err(tell(
            "No report here is from this member with this seat. Take `member` and `seat` from stock_congress.",
        ));
    }
    let r = app.call("congress_follow", args)?;
    let said = match (args["on"] == true, followed) {
        (true, _) => "Followed.",
        (false, true) => "No longer followed.",
        (false, false) => "This member was not followed.",
    };
    answer(said, r)
}

fn start(app: &Arc<App>, args: &Value) -> Rpc {
    let r = app.call("run_now", args)?;
    let said = if r["started"] == true {
        "Started. It takes several minutes, and the app tells the user when it is done."
    } else {
        "Not started: a report is being made already."
    };
    answer(
        said,
        json!({ "started": r["started"], "making": app.making() }),
    )
}

fn run(app: &Arc<App>, act: &Act, args: &Value, stamp: Option<&Value>) -> Rpc {
    let mut args = args.clone();
    if act.covers == "order_approve" {
        // Only what the card showed: a draft that runs meanwhile makes other orders.
        let list = desk::waiting(&app.store(), desk::ids(&args)?.as_deref());
        args["ids"] = json!(list.iter().map(|o| o.id).collect::<Vec<_>>());
    }
    let args = &args;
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
    if act.tool == EDIT_ORDERS {
        return edit_orders(app, act, args);
    }
    if act.tool == EDIT_ACCOUNT {
        let v = price_currency(app.call(act.covers, &json!({}))?);
        return answer("The paper account is empty.", v);
    }
    let id = args["id"].as_str().unwrap_or_default().trim();
    match act.name {
        "add" => {
            let r = app.call(act.covers, args)?;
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
            app.call(act.covers, &json!({ "id": id }))?,
        ),
        on => {
            let r = app.call(act.covers, &json!({ "id": id, "enabled": on == "on" }))?;
            answer(format!("{id} is {on}."), r)
        }
    }
}

/// The tools that look at the web when the app runs them.
fn look(app: &Arc<App>, name: &str, args: &Value) -> Option<Rpc> {
    if name == INVESTOR {
        let who = args["name"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())?;
        let open = || holdings(app.call("investor", &json!({ "cik": find_cik(app, who)? }))?);
        return Some(open());
    }
    if name == CONGRESS {
        let state = desk::congress(app, args);
        let mut r = congress(&app.store(), args);
        if let Ok(r) = r.as_mut() {
            r["result"]["checked_at"] = state["checked_at"].clone();
            r["result"]["reading"] = state["job"].clone();
            if !state["job"].is_null() {
                let said = r["summary"].as_str().unwrap_or_default();
                r["summary"] = json!(format!(
                    "{said}. Reports are being read now, so more may come in a minute."
                ));
            }
        }
        return Some(r);
    }
    None
}

pub fn call(app: &Arc<App>, name: &str, args: &Value, stamp: Option<&Value>) -> Rpc {
    let args = &meant(args);
    let act = checked(&list(false), name, args)?;
    let r = look(app, name, args)
        .or_else(|| read(&app.store(), &app.dir(), name, args))
        .unwrap_or_else(|| match (act, name) {
            (Some(act), _) => run(app, act, args, stamp),
            (_, FOLLOW) => follow(app, args),
            (_, RUN) => start(app, args),
            _ => look_at_plan(app, name, args),
        })
        .map_err(|e| words(app, e));
    if name != REPORT {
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

    fn app(name: &str) -> Arc<App> {
        let data = std::env::temp_dir().join(format!("sqi-tools-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        App::test(Path::new(env!("CARGO_MANIFEST_DIR")), &data)
    }

    fn model() -> Value {
        json!({ "action": "add", "repo": "https://github.com/a/b", "commit": "a".repeat(40), "entry": "predict.py", "deps": "numpy==2.1.3" })
    }

    fn names(v: &Value) -> Vec<&str> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect()
    }

    #[test]
    fn every_button_has_a_tool_or_a_reason() {
        let tools = list(false);
        let mut named: Vec<&str> = tools.iter().flat_map(|t| names(&t["covers"])).collect();
        let out = left_out();
        named.extend(out.as_object().unwrap().keys().map(String::as_str));
        named.sort_unstable();
        named.dedup();
        let mut all = [&METHODS[..], &desk::METHODS[..]].concat();
        all.sort_unstable();
        assert_eq!(named, all);
        assert_eq!(
            asks(),
            [
                "quant_add",
                "quant_remove",
                "account_reset",
                "order_approve",
                "contact_set"
            ]
        );
        assert!(
            list(true)
                .iter()
                .all(|t| t["ask"].is_null() && t["covers"].is_null() && t["name"] != RUN)
        );
    }

    #[test]
    fn every_table_has_its_tools() {
        let app = app("tables");
        app.store().put("x", &json!(1)).unwrap();
        let conn = rusqlite::Connection::open(app.store().db).unwrap();
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
            .unwrap();
        let tables: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .flatten()
            .collect();
        let data = data();
        let mut named: Vec<&str> = data
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        named.sort_unstable();
        assert_eq!(named, tables);
    }

    #[test]
    fn a_tool_that_changes_is_about_one_kind_of_thing() {
        let edits: Vec<&str> = list(false)
            .iter()
            .filter(|t| t["annotations"]["readOnlyHint"] == false)
            .map(|t| {
                let name = t["name"].as_str().unwrap();
                [
                    EDIT_WATCHLIST,
                    RUN,
                    FOLLOW,
                    EDIT_MODEL,
                    EDIT_ACCOUNT,
                    EDIT_ORDERS,
                ]
                .into_iter()
                .find(|x| *x == name)
                .expect(name)
            })
            .collect();
        assert_eq!(edits.len(), 6);
        let app = app("kinds");
        for (tool, action) in [
            (EDIT_ACCOUNT, "approve"),
            (EDIT_ORDERS, "reset"),
            (EDIT_WATCHLIST, "list"),
        ] {
            let e = call(&app, tool, &json!({ "action": action }), None).unwrap_err();
            assert!(e.1.starts_with("`action` must be one of"), "{}", e.1);
        }
    }

    #[test]
    fn null_is_as_good_as_nothing_and_what_does_not_fit_is_refused() {
        let app = app("args");
        let watch = |args: Value| call(&app, EDIT_WATCHLIST, &args, None);
        watch(json!({ "action": "add", "ticker": "AAPL", "note": "mine" })).unwrap();
        let r = watch(json!({ "action": "add", "ticker": "AAPL", "note": null, "market": null }));
        assert_eq!(r.unwrap()["result"]["note"], "mine");
        for (tool, args) in [
            (EDIT_WATCHLIST, json!({ "action": "add", "ticker": null })),
            (
                EDIT_WATCHLIST,
                json!({ "action": "add", "ticker": "AAPL", "note": 5 }),
            ),
            (
                EDIT_WATCHLIST,
                json!({ "action": "add", "ticker": "AAPL", "market": "jp" }),
            ),
            (WATCHLIST, json!({ "ticker": "AAPL" })),
            (REPORT, json!({ "day": "2026-12-24" })),
            (REPORT, json!({ "market": "jp" })),
            (CONGRESS, json!({ "senators": true })),
            (FOLLOW, json!({ "member": "A", "seat": "B" })),
            (
                FOLLOW,
                json!({ "member": "Nobody", "seat": "XX01", "on": true }),
            ),
            (
                EDIT_ORDERS,
                json!({ "action": "add", "side": "hold", "ticker": "A" }),
            ),
            (SPLIT, json!({})),
            ("stock_plan", json!({ "action": "account" })),
        ] {
            assert!(call(&app, tool, &args, None).is_err(), "{tool} {args}");
        }
        let store = app.store();
        assert_eq!(store.watchlist()[0]["note"], "mine");
        assert!(store.follows().is_empty());
        let e = outside(&store, &app.dir(), FOLLOW, &json!({})).unwrap_err();
        assert_eq!(e.1, format!("unknown tool {FOLLOW}"));
        let r = watch(json!({ "action": "remove", "ticker": "AAPL" })).unwrap();
        assert_eq!(r["result"]["was"]["note"], "mine");
    }

    #[test]
    fn a_long_report_is_read_to_its_end() {
        let app = app("long");
        let trade = crate::house::Trade {
            ticker: Some("AAPL".into()),
            side: "buy".into(),
            ..Default::default()
        };
        let f = crate::house::Filing {
            id: "7".into(),
            member: "Alex Sample".into(),
            seat: "CA11".into(),
            filed: "2020-01-02".into(),
            trades: vec![trade; 130],
            ..Default::default()
        };
        app.store().save_filing(&f).unwrap();
        let read = |args: Value| congress(&app.store(), &args).unwrap()["result"].take();
        let first = read(json!({ "report": "7" }));
        assert_eq!(
            (count(&first, "trades"), &first["trades_total"]),
            (100, &json!(130))
        );
        assert_eq!(
            count(&read(json!({ "report": "7", "skip": 100 })), "trades"),
            30
        );
        let args = json!({ "member": "Alex Sample", "seat": "CA11", "on": true });
        call(&app, FOLLOW, &args, None).unwrap();
        assert_eq!(
            read(json!({}))["follows"],
            json!([{ "member": "Alex Sample", "seat": "CA11" }])
        );
    }

    #[test]
    fn code_from_github_waits_for_the_card() {
        let app = app("add");
        let shown = card(&app, EDIT_MODEL, &model(), "ko").unwrap();
        assert_eq!(shown["title"], "GitHub 모델을 추가할까요?");
        assert_eq!(
            shown["rows"][0],
            json!({ "label": "저장소", "value": "https://github.com/a/b" })
        );
        assert_eq!(shown["rows"][3]["value"], "numpy==2.1.3");
        let before = app.quant().registry().models.len();
        assert!(call(&app, EDIT_MODEL, &model(), None).is_err());
        assert!(
            call(&app, EDIT_MODEL, &model(), Some(&json!("x")))
                .unwrap_err()
                .1
                .contains("changed after")
        );
        assert_eq!(app.quant().registry().models.len(), before);
        let r = call(&app, EDIT_MODEL, &model(), Some(&shown["stamp"])).unwrap();
        assert_eq!(r["result"]["id"], "a-b");

        let args = json!({ "action": "remove", "id": "a-b" });
        let shown = card(&app, EDIT_MODEL, &args, "ko").unwrap();
        call(&app, EDIT_MODEL, &args, Some(&shown["stamp"])).unwrap();
        assert_eq!(app.quant().registry().models.len(), before);
    }

    #[test]
    fn what_cannot_be_done_has_no_card() {
        let app = app("wrong");
        let mut bad = model();
        bad["commit"] = json!("main");
        assert_eq!(
            card(&app, EDIT_MODEL, &bad, "ko").unwrap_err().1,
            app.texts("ko").t("error.bad_commit", &[])
        );
        let built_in = app.quant().registry().models[0].id.clone();
        let args = json!({ "action": "remove", "id": built_in });
        assert!(
            card(&app, EDIT_MODEL, &args, "ko")
                .unwrap_err()
                .1
                .contains("built in")
        );
        let e = call(
            &app,
            EDIT_MODEL,
            &json!({ "action": "on", "id": "x", "repo": "y" }),
            None,
        )
        .unwrap_err();
        assert_eq!(e.1, "`on` does not take `repo`");
        let off = call(
            &app,
            EDIT_MODEL,
            &json!({ "action": "off", "id": built_in }),
            None,
        )
        .unwrap();
        assert_eq!(off["result"]["enabled"], false);
    }

    #[test]
    fn orders_wait_for_the_card() {
        let app = app("plan");
        let store = app.store();
        let none = card(&app, EDIT_ORDERS, &json!({ "action": "approve" }), "ko").unwrap_err();
        assert_eq!(none.1, app.texts("ko").t("error.no_orders", &[]));
        let mut acct = plan::Account::new("KRW");
        acct.set_budget(5_000_000.0).unwrap();
        let o = plan::Order {
            side: "buy".into(),
            ticker: "AAPL".into(),
            symbol: "AAPL".into(),
            name: "Apple Inc.".into(),
            amount: 1_250_000.0,
            ..Default::default()
        };
        store
            .save_account(&acct, store::Orders::Sheet(&[o]), "2026-12-29T00:00:00Z")
            .unwrap();
        let args = json!({ "action": "approve" });
        let shown = card(&app, EDIT_ORDERS, &args, "ko").unwrap();
        assert_eq!(
            shown["rows"][0],
            json!({ "label": "매수", "value": "AAPL Apple Inc. · ₩1,250,000" })
        );
        let shown_text = shown["rows"].to_string();
        assert!(
            shown_text.contains(r#"{"label":"한 종목 최대 비율 (%)","value":"25"}"#),
            "{shown_text}"
        );
        let r = call(&app, ORDERS, &json!({}), None).unwrap();
        let waiting = &r["result"]["waiting"][0];
        assert_eq!(r["result"]["currency"], "KRW");
        assert!(waiting["price_currency"].is_string() && waiting["currency"].is_null());
        assert!(
            call(&app, EDIT_ORDERS, &args, None)
                .unwrap_err()
                .1
                .contains("approval")
        );
        // The sheet was replaced after the card was shown.
        let other = plan::Order {
            ticker: "MSFT".into(),
            amount: 900_000.0,
            ..desk::waiting(&store, None).remove(0)
        };
        let many: Vec<plan::Order> = (0..45).map(|_| other.clone()).collect();
        store
            .save_account(&acct, store::Orders::Sheet(&many), "2026-12-29T00:00:01Z")
            .unwrap();
        assert!(call(&app, EDIT_ORDERS, &args, Some(&shown["stamp"])).is_err());
        assert_eq!(desk::waiting(&store, None).len(), 45);
        let rows = card(&app, EDIT_ORDERS, &args, "ko").unwrap()["rows"].clone();
        assert!(rows.as_array().unwrap().len() <= 12);
        assert_eq!(rows.to_string().matches("MSFT").count(), 45);
        store
            .save_account(
                &acct,
                store::Orders::Sheet(&many[..1]),
                "2026-12-29T00:00:02Z",
            )
            .unwrap();
        let r = call(&app, EDIT_ORDERS, &json!({ "action": "refuse" }), None).unwrap();
        assert_eq!(r["result"]["done"].as_array().unwrap().len(), 1);
        assert_eq!(store.account().unwrap().unwrap().cash, 5_000_000.0);
        assert!(call(&app, EDIT_ORDERS, &args, Some(&shown["stamp"])).is_err());
    }

    #[test]
    fn the_address_for_the_sec_stays_out_of_answers() {
        let app = app("address");
        app.call("contact_set", &json!({ "email": "me@example.com" }))
            .unwrap();
        let r = call(&app, INVESTOR, &json!({}), None).unwrap();
        assert!(!r.to_string().contains("example.com"), "{r}");
        assert_eq!(r["result"]["investors"][0]["person"], "Warren Buffett");
        let e = outside(
            &app.store(),
            &app.dir(),
            INVESTOR,
            &json!({ "name": "buffett" }),
        )
        .unwrap_err();
        assert_eq!(e.1, "error.not_read_yet");
    }

    #[test]
    fn reads_reports_and_portfolios() {
        let app = app("read");
        let r = call(&app, "stock_report", &json!({}), None).unwrap();
        assert_eq!(r["summary"], app.texts("ko").t("error.no_report", &[]));
        assert!(r["result"]["next"]["us"].is_string(), "{r}");
        assert!(outside(&app.store(), &app.dir(), REPORT, &json!({})).is_err());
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
            EDIT_WATCHLIST,
            &json!({ "action": "add", "ticker": "aapl" }),
            None,
        )
        .unwrap();
        assert_eq!(app.store().watchlist().len(), 1);
    }
}
