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
const MODEL: &str = "edit_stock_model";
const RUN: &str = "stock_run";
const PLAN: &str = "stock_plan";
const INVESTOR: &str = "stock_investor";
const CONGRESS: &str = "stock_congress";
const FOLLOW: &str = "stock_congress_follow";
const TRADES: usize = 100;
/// Of each report when nothing was searched for: a single one can list thousands of trades.
const TRADES_EACH: usize = 8;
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
}

const ACTS: [Act; 11] = [
    Act {
        tool: MODEL,
        name: "on",
        does: "Lets a model trade on paper again.",
        needs: &["id"],
        may: &[],
        ask: false,
    },
    Act {
        tool: MODEL,
        name: "off",
        does: "Rests a model. Its record stays.",
        needs: &["id"],
        may: &[],
        ask: false,
    },
    Act {
        tool: MODEL,
        name: "add",
        does: "Adds a model from a GitHub repository. Its code runs on the user's computer: only a repository the user named.",
        needs: &["repo", "commit", "entry"],
        may: &["deps", "description"],
        ask: true,
    },
    Act {
        tool: MODEL,
        name: "remove",
        does: "Removes a model that came from GitHub. A built-in one can only be turned off.",
        needs: &["id"],
        may: &[],
        ask: true,
    },
    Act {
        tool: PLAN,
        name: "account",
        does: "The paper account: cash, positions with their return, the orders that wait for the user and the last decided ones.",
        needs: &[],
        may: &[],
        ask: false,
    },
    Act {
        tool: PLAN,
        name: "preview",
        does: "Splits a budget over an investor's largest holdings, or evenly over the watchlist, and changes nothing.",
        needs: &["from"],
        may: SPLIT,
        ask: false,
    },
    Act {
        tool: PLAN,
        name: "draft",
        does: "Writes that split as an order sheet. It replaces the sheet that waits. Nothing is bought yet, and a budget or limit it changes stays only once an order of it is approved.",
        needs: &["from"],
        may: SPLIT,
        ask: false,
    },
    Act {
        tool: PLAN,
        name: "order",
        does: "Adds one order to the sheet. Without `amount` a sale sells all of it. An order over a limit is not written, and `stop` says how much would fit.",
        needs: &["side", "ticker"],
        may: &["amount"],
        ask: false,
    },
    Act {
        tool: PLAN,
        name: "refuse",
        does: "Drops waiting orders: `ids`, or all of them.",
        needs: &[],
        may: &["ids"],
        ask: false,
    },
    Act {
        tool: PLAN,
        name: "approve",
        does: "Writes waiting orders into the paper account at today's prices: `ids`, or all of them.",
        needs: &[],
        may: &["ids"],
        ask: true,
    },
    Act {
        tool: PLAN,
        name: "reset",
        does: "Empties the paper account and its history.",
        needs: &[],
        may: &[],
        ask: true,
    },
];

const SPLIT: &[&str] = &[
    "investor", "top", "budget", "currency", "cash_pct", "max_pct",
];

fn tool(name: &str, about: &str, read_only: bool, props: Value, need: &[&str]) -> Value {
    json!({ "name": name, "description": about, "annotations": { "readOnlyHint": read_only },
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
    let mut v = tool(
        name,
        &format!("{about}\n{}", lines.join("\n")),
        false,
        props,
        &["action"],
    );
    let ask: Vec<&str> = mine.iter().filter(|a| a.ask).map(|a| a.name).collect();
    v["ask"] = json!(ask);
    v
}

fn text_of(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn edit_model() -> Value {
    acts(
        MODEL,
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

fn edit_plan() -> Value {
    let number = |about: &str| json!({ "type": "number", "description": about });
    acts(
        PLAN,
        "The user's budget and paper account: how much of each stock to buy, an order sheet, and what was bought on paper. No order ever reaches a broker, and no stock is bought or sold in the account before the user approves it. To split a budget, always call `preview` or `draft` and show those amounts: never work them out yourself. The account has limits (`cash_pct`, `max_pct`) that the user set; keep them, and when a stock is cut to fit, say so. Every amount is in the account's `currency`; only `price` is in `price_currency`.",
        json!({
            "from": { "type": "string", "enum": ["investor", "watchlist"] },
            "investor": text_of("Whose holdings to follow: a person, a firm or a CIK, as for stock_investor"),
            "top": number("How many of the largest holdings (default 5, at most 30)"),
            "budget": number("All the money put in, in the account's currency. The budget so far when omitted."),
            "currency": { "type": "string", "enum": plan::CURRENCIES, "description": "Only before the first trade of the account" },
            "cash_pct": number("Percent of the account kept as cash. Changes the user's limit: leave it out unless the user said this number."),
            "max_pct": number("Most percent of the account in one stock. Changes the user's limit: leave it out unless the user said this number."),
            "side": { "type": "string", "enum": ["buy", "sell"] },
            "ticker": text_of("005930 or AAPL"),
            "amount": number("In the account's currency"),
            "ids": { "type": "array", "items": { "type": "integer" }, "description": "Order ids from `waiting`" },
        }),
    )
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
        tool(
            INVESTOR,
            "What a well-known investor or a large US manager holds, from its quarterly 13F report to the SEC: weight of each stock, and what was bought, sold or left since the quarter before. Without `name`, the managers that can be opened. The report is of the end of a quarter and up to 45 days late, lists only US long positions, and is filed by the firm, not by the person. Say the `period` when you answer.",
            true,
            json!({ "name": text_of("A person, a firm or a CIK: Warren Buffett, Berkshire, 1067983") }),
            &[],
        ),
        tool(
            CONGRESS,
            "Stock trades that members of the US House reported in the last weeks, newest first: who, what, when, bought or sold, and the amount as the range the law asks for. Reports come up to 45 days after the trade (`late`: days). Senators are not here. `reports` has how many trades each one lists; a `scanned` one has no readable text, only its `url`. Without `find`, `trades` has a few of each report.",
            true,
            json!({
                "find": text_of("A member's name, a seat such as CA11, or a ticker"),
                "followed": { "type": "boolean", "description": "Only the members the user follows" },
                "days": { "type": "integer", "minimum": 1, "maximum": 400, "description": "Filed within so many days (default 45). Older reports than `covers_from` are not here." },
            }),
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
        all.push(tool(
            FOLLOW,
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
        all.push(edit_plan());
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
    let filings = desk::filings(store, args);
    let follows = store.follows();
    let want = args["find"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_ascii_uppercase()
        .replace('.', "-");
    let by_stock = filings.iter().any(|f| {
        f.trades
            .iter()
            .any(|t| t.ticker.as_deref() == Some(want.as_str()))
    });
    let each = if want.is_empty() {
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
    trades.truncate(TRADES);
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
        json!({ "reports": reports, "trades": trades, "covers_from": from }),
    )
}

/// What needs only the plugin's file. `None` for the tools that need the app.
pub fn read(store: &Store, plugin: &Path, name: &str, args: &Value) -> Option<Rpc> {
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
        "stock_report" => Some(report(store, args)),
        "stock_lookup" => Some(lookup(store, args)),
        "stock_watchlist" => Some(watchlist(store, args)),
        "stock_paper" => Some(paper(store, args)),
        _ => None,
    }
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
    if act.tool == PLAN {
        let store = app.store();
        let acct = store.account();
        if act.name == "reset" {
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
fn left_out(v: &Value) -> String {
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

fn run_plan(app: &Arc<App>, name: &str, args: &Value) -> Rpc {
    let mut args = args.clone();
    if args["from"] == "investor" {
        let who = args["investor"].as_str().unwrap_or_default().to_string();
        args["cik"] = json!(find_cik(app, &who)?);
    }
    let held = |v: &Value| {
        let money = |k: &str| {
            plan::money(
                v[k].as_f64().unwrap_or(0.0).round(),
                v["currency"].as_str().unwrap_or("USD"),
            )
        };
        let count = |k: &str| v[k].as_array().map_or(0, Vec::len);
        format!(
            "Paper account {} · cash {} · {} stocks · {} orders wait for the user",
            money("total"),
            money("cash"),
            count("positions"),
            count("waiting")
        )
    };
    let count = |v: &Value, k: &str| v[k].as_array().map_or(0, Vec::len);
    match name {
        "account" => {
            let v = price_currency(app.call("account", &json!({}))?);
            answer(held(&v), v)
        }
        "preview" => {
            let v = price_currency(app.call("plan_preview", &args)?);
            answer(
                format!(
                    "{} stocks, {} orders if drafted. Nothing was written.{}",
                    count(&v, "rows"),
                    v["orders"],
                    left_out(&v)
                ),
                v,
            )
        }
        "draft" => {
            let v = price_currency(desk::plan_draft(app, &args, true)?);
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
            answer(said + &left_out(&v), v)
        }
        "order" => {
            let v = price_currency(app.call("plan_order", &args)?);
            let said = if v["stop"].is_null() {
                "Added to the sheet. Nothing is bought or sold until the user approves."
            } else {
                "Not written: it breaks a limit. `why`: max is the most one stock may take, cash is the cash that may be spent, shares is more than is held. `limit` is the amount that would fit."
            };
            answer(said, v)
        }
        "reset" => {
            let v = price_currency(app.call("account_reset", &json!({}))?);
            answer("The paper account is empty.", v)
        }
        decided => {
            let approve = decided == "approve";
            let v = price_currency(app.call(
                "order_decide",
                &json!({ "ids": args["ids"], "approve": approve }),
            )?);
            let word = if approve {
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

fn run(app: &Arc<App>, name: &str, args: &Value, stamp: Option<&Value>) -> Rpc {
    if name == FOLLOW {
        let r = app.call("congress_follow", args)?;
        let said = if r["on"] == true {
            "Followed."
        } else {
            "No longer followed."
        };
        return answer(said, r);
    }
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
    let mut args = args.clone();
    if act.tool == PLAN && act.name == "approve" {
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
    if act.tool == PLAN {
        return run_plan(app, act.name, args);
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
    let r = look(app, name, args)
        .or_else(|| read(&app.store(), &app.dir(), name, args))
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

    /// Every button of the screen, and the tool and action that does it.
    const COVERED: [(&str, &str); 22] = [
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
        ("investors", "stock_investor"),
        ("investor", "stock_investor"),
        ("investor_find", "stock_investor"),
        ("congress", "stock_congress"),
        ("congress_filing", "stock_congress"),
        ("congress_follow", "stock_congress_follow"),
        ("plan_preview", "stock_plan preview"),
        ("plan_draft", "stock_plan draft"),
        ("plan_order", "stock_plan order"),
        ("account", "stock_plan account"),
        ("order_decide", "stock_plan approve"),
        ("account_reset", "stock_plan reset"),
    ];

    /// Buttons no tool presses, and why.
    const LEFT_OUT: [(&str, &str); 1] = [(
        "contact_set",
        "the person's own e-mail address goes to the SEC, so only the person types it",
    )];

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
        let mut named: Vec<&str> = COVERED.iter().chain(&LEFT_OUT).map(|x| x.0).collect();
        let mut all = [&METHODS[..], &desk::METHODS[..]].concat();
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
            app.texts("ko").t("error.bad_commit", &[])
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
    fn orders_wait_for_the_card() {
        let app = app("plan");
        let store = app.store();
        let none = card(&app, PLAN, &json!({ "action": "approve" }), "ko").unwrap_err();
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
        let shown = card(&app, PLAN, &args, "ko").unwrap();
        assert_eq!(
            shown["rows"][0],
            json!({ "label": "매수", "value": "AAPL Apple Inc. · ₩1,250,000" })
        );
        let shown_text = shown["rows"].to_string();
        assert!(
            shown_text.contains(r#"{"label":"한 종목 최대 비율 (%)","value":"25"}"#),
            "{shown_text}"
        );
        let r = call(&app, PLAN, &json!({ "action": "account" }), None).unwrap();
        let waiting = &r["result"]["waiting"][0];
        assert_eq!(r["result"]["currency"], "KRW");
        assert!(waiting["price_currency"].is_string() && waiting["currency"].is_null());
        assert!(
            call(&app, PLAN, &args, None)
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
        assert!(call(&app, PLAN, &args, Some(&shown["stamp"])).is_err());
        assert_eq!(desk::waiting(&store, None).len(), 45);
        let rows = card(&app, PLAN, &args, "ko").unwrap()["rows"].clone();
        assert!(rows.as_array().unwrap().len() <= 12);
        assert_eq!(rows.to_string().matches("MSFT").count(), 45);
        store
            .save_account(
                &acct,
                store::Orders::Sheet(&many[..1]),
                "2026-12-29T00:00:02Z",
            )
            .unwrap();
        let r = call(&app, PLAN, &json!({ "action": "refuse" }), None).unwrap();
        assert_eq!(r["result"]["done"].as_array().unwrap().len(), 1);
        assert_eq!(store.account().unwrap().unwrap().cash, 5_000_000.0);
        assert!(call(&app, PLAN, &args, Some(&shown["stamp"])).is_err());
    }

    #[test]
    fn the_address_for_the_sec_stays_out_of_answers() {
        let app = app("address");
        app.call("contact_set", &json!({ "email": "me@example.com" }))
            .unwrap();
        let r = call(&app, INVESTOR, &json!({}), None).unwrap();
        assert!(!r.to_string().contains("example.com"), "{r}");
        assert_eq!(r["result"]["investors"][0]["person"], "Warren Buffett");
        let e = read(
            &app.store(),
            &app.dir(),
            INVESTOR,
            &json!({ "name": "buffett" }),
        )
        .unwrap()
        .unwrap_err();
        assert_eq!(e.1, "error.not_read_yet");
    }

    #[test]
    fn reads_reports_and_portfolios() {
        let app = app("read");
        let r = call(&app, "stock_report", &json!({}), None).unwrap();
        assert_eq!(r["summary"], app.texts("ko").t("error.no_report", &[]));
        assert!(r["result"]["next"]["us"].is_string(), "{r}");
        assert!(
            read(&app.store(), &app.dir(), "stock_report", &json!({}))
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
