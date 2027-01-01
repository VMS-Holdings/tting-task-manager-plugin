//! The investors, House trades and budget screens: what they call, and the hourly look for new House reports.
use crate::app::{App, lock};
use crate::collect::{Http, cross, par_map};
use crate::house::{self, Filing};
use crate::plan::{self, Account, Order, Priced, Target, Terms};
use crate::sec::{self, KNOWN, Sec};
use crate::store::{Orders, Store, clean_ticker, guess_market};
use crate::vault::Texts;
use chrono::{DateTime, Duration as Days, NaiveDate, SecondsFormat, Utc};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

type Rpc = Result<Value, (i64, String)>;

const USER_ERROR: i64 = -32000;
const PRICES_MINUTES: i64 = 5;
const TRADES_SHOWN: usize = 5;
const NAMES_IN_NOTICE: usize = 3;
const MAY_BE_ABSENT: usize = 3;

pub const METHODS: [&str; 14] = [
    "investors",
    "investor",
    "investor_find",
    "contact_set",
    "congress",
    "congress_filing",
    "congress_follow",
    "plan_preview",
    "plan_draft",
    "plan_order",
    "account",
    "order_approve",
    "order_refuse",
    "account_reset",
];

#[derive(Default)]
struct Sweep {
    running: bool,
    tried: Option<DateTime<Utc>>,
    done: usize,
    total: usize,
    error: Option<String>,
}

pub struct Desk {
    http: Http,
    /// One change of the paper account at a time.
    account: Mutex<()>,
    pricing: Mutex<Pricing>,
    sweep: Mutex<Sweep>,
}

/// The look for new prices that runs beside the screen.
#[derive(Default)]
struct Pricing {
    running: bool,
    tried: Option<DateTime<Utc>>,
}

impl Desk {
    pub fn new() -> Self {
        Desk {
            http: Http::new(),
            account: Mutex::new(()),
            pricing: Mutex::new(Pricing::default()),
            sweep: Mutex::new(Sweep::default()),
        }
    }
}

fn user(e: impl Into<String>) -> (i64, String) {
    (USER_ERROR, e.into())
}

fn stamp(now: DateTime<Utc>) -> String {
    now.to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub fn us_today(now: DateTime<Utc>) -> NaiveDate {
    now.with_timezone(&chrono_tz::America::New_York)
        .date_naive()
}

fn text<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args[key].as_str().map(str::trim).filter(|s| !s.is_empty())
}

pub fn call(app: &Arc<App>, method: &str, args: &Value) -> Rpc {
    match method {
        "investors" => Ok(investors(&app.store())),
        "investor" => investor(app, text(args, "cik").unwrap_or_default()),
        "investor_find" => investor_find(app, text(args, "name").unwrap_or_default()),
        "contact_set" => contact_set(&app.store(), text(args, "email").unwrap_or_default()),
        "congress" => {
            let v = congress(app, args);
            // From now on the hourly look runs and tells about new reports.
            if app.store().get("house_opened").is_none() {
                app.store()
                    .put("house_opened", &json!(true))
                    .map_err(user)?;
            }
            Ok(v)
        }
        "congress_filing" => app
            .store()
            .filing(text(args, "id").unwrap_or_default())
            .map(|f| filing_view(&f, &app.store().follows(), usize::MAX))
            .ok_or(user("error.not_found")),
        "congress_follow" => congress_follow(&app.store(), args),
        "plan_preview" => plan_preview(app, args),
        "plan_draft" => plan_draft(app, args, false),
        "plan_order" => plan_order(app, args),
        "account" => account_shown(app),
        "order_approve" => order_decide(app, ids(args)?.as_deref(), true),
        "order_refuse" => order_decide(app, ids(args)?.as_deref(), false),
        "account_reset" => account_reset(app),
        _ => Err((-32601, format!("method not found: {method}"))),
    }
}

// Investors

fn contact(store: &Store) -> Option<String> {
    store.get("sec_contact")?.as_str().map(String::from)
}

fn contact_set(store: &Store, email: &str) -> Rpc {
    let value = if email.is_empty() {
        Value::Null
    } else {
        json!(sec::clean_email(email).ok_or(user("error.bad_email"))?)
    };
    store.put("sec_contact", &value).map_err(user)?;
    Ok(json!({ "contact": value }))
}

/// The well-known managers, then the ones the person looked up.
pub fn investors(store: &Store) -> Value {
    let kept: HashMap<String, sec::Manager> = store
        .investors()
        .into_iter()
        .map(|m| (m.cik.clone(), m))
        .collect();
    let quarter = |cik: &str| kept.get(cik).map(|m| m.now.period.clone());
    let mut list: Vec<Value> = KNOWN
        .iter()
        .map(
            |(id, cik, firm)| json!({ "id": id, "cik": cik, "name": firm, "period": quarter(cik) }),
        )
        .collect();
    let mut others: Vec<&sec::Manager> = kept
        .values()
        .filter(|m| !KNOWN.iter().any(|k| k.1 == m.cik))
        .collect();
    others.sort_by(|a, b| a.name.cmp(&b.name));
    list.extend(
        others
            .iter()
            .map(|m| json!({ "id": null, "cik": m.cik, "name": m.name, "period": m.now.period })),
    );
    json!({ "contact": contact(store), "investors": list })
}

fn squash(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The CIK of a known manager by its number, firm or person, in any of the app's languages.
pub fn known_cik(store: &Store, plugin: &Path, said: &str) -> Option<String> {
    let want = squash(said);
    if want.is_empty() {
        return None;
    }
    if let Some(cik) = sec::clean_cik(said) {
        return Some(cik);
    }
    let texts: Vec<Texts> = crate::app::LANGS
        .iter()
        .map(|l| Texts::load(plugin, l))
        .collect();
    let known = KNOWN.iter().find(|(id, _, firm)| {
        squash(firm).contains(&want)
            || texts
                .iter()
                .any(|t| squash(&t.t(&format!("investor.{id}"), &[])).contains(&want))
    });
    known.map(|k| k.1.to_string()).or_else(|| {
        store
            .investors()
            .into_iter()
            .find(|m| squash(&m.name).contains(&want))
            .map(|m| m.cik)
    })
}

pub fn investor(app: &Arc<App>, cik: &str) -> Rpc {
    let cik = sec::clean_cik(cik).ok_or(user("error.no_holdings"))?;
    let (store, now) = (app.store(), Utc::now());
    let kept = store.investor(&cik);
    let got = match contact(&store) {
        Some(email) => Sec {
            http: &app.desk.http,
            store: &store,
            email,
        }
        .manager(&cik, now),
        None => Err("error.need_contact".into()),
    };
    let (m, problem) = match (got, kept) {
        (Ok(m), _) => (m, None),
        (Err(e), Some(m)) => (m, Some(e)),
        (Err(e), None) => return Err(user(e)),
    };
    let mut v = sec::view(
        &m,
        &sec::listings(&app.desk.http, &store, &m),
        us_today(now),
    );
    v["problem"] = json!(problem);
    Ok(v)
}

/// What was read before, for an assistant outside the app.
pub fn kept_investor(store: &Store, cik: &str) -> Option<Value> {
    let m = store.investor(cik)?;
    let ids: Vec<String> = m
        .now
        .rows
        .iter()
        .chain(m.before.iter().flat_map(|q| &q.rows))
        .map(|r| r.cusip.clone())
        .collect();
    Some(sec::view(&m, &store.listings(&ids), us_today(Utc::now())))
}

pub fn investor_find(app: &Arc<App>, name: &str) -> Rpc {
    let store = app.store();
    if name.is_empty() {
        return Ok(json!({ "found": [] }));
    }
    let email = contact(&store).ok_or(user("error.need_contact"))?;
    let found = Sec {
        http: &app.desk.http,
        store: &store,
        email,
    }
    .find(name)
    .map_err(user)?;
    Ok(json!({ "found": found }))
}

// House trades

fn days_between(from: &str, to: &str) -> Option<i64> {
    let day = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
    Some((day(to)? - day(from)?).num_days())
}

pub fn filing_view(f: &Filing, follows: &[(String, String)], shown: usize) -> Value {
    let trades: Vec<Value> = f
        .trades
        .iter()
        .take(shown)
        .map(|t| {
            let mut v = json!(t);
            v["late"] = json!(days_between(&t.date, &f.filed));
            v
        })
        .collect();
    json!({
        "id": f.id, "member": f.member, "seat": f.seat, "filed": f.filed, "url": f.url(), "scanned": f.scanned,
        "buys": f.count("buy"), "sells": f.count("sell"), "count": f.trades.len(), "trades": trades,
        "followed": follows.iter().any(|(s, m)| *s == f.seat && *m == f.member),
    })
}

/// Reports of the last weeks, narrowed to a member, a stock or the followed members.
pub fn filings(store: &Store, args: &Value) -> Vec<Filing> {
    let days = args["days"]
        .as_i64()
        .unwrap_or(house::FIRST_DAYS)
        .clamp(1, 400);
    let since = (us_today(Utc::now()) - Days::days(days)).to_string();
    let follows = store.follows();
    let want = squash(text(args, "find").unwrap_or_default());
    let hit = |f: &Filing| {
        want.is_empty()
            || squash(&f.member).contains(&want)
            || squash(&f.seat).starts_with(&want)
            || f.tickers().iter().any(|t| squash(t) == want)
    };
    store
        .filings(&since)
        .into_iter()
        .filter(|f| {
            args["followed"] != true || follows.iter().any(|(s, m)| *s == f.seat && *m == f.member)
        })
        .filter(hit)
        .collect()
}

pub fn congress(app: &Arc<App>, args: &Value) -> Value {
    let now = Utc::now();
    if sweep_due(app, now) {
        look(app, now);
    }
    let store = app.store();
    let follows = store.follows();
    let list: Vec<Value> = filings(&store, args)
        .iter()
        .map(|f| filing_view(f, &follows, TRADES_SHOWN))
        .collect();
    let sweep = lock(&app.desk.sweep);
    json!({
        "filings": list, "checked_at": store.get("house").map(|h| h["checked_at"].clone()),
        "job": sweep.running.then(|| json!({ "done": sweep.done, "total": sweep.total })), "error": sweep.error,
        "follows": follows.iter().map(|(s, m)| json!({ "seat": s, "member": m })).collect::<Vec<_>>(),
        "alert": app.cfg_str("congress_alert", "all"),
    })
}

fn congress_follow(store: &Store, args: &Value) -> Rpc {
    let (seat, member) = text(args, "seat")
        .zip(text(args, "member"))
        .ok_or(user("error.not_found"))?;
    let on = args["on"].as_bool().unwrap_or(true);
    store.follow(seat, member, on).map_err(user)?;
    Ok(json!({ "seat": seat, "member": member, "on": on }))
}

fn sweep_due(app: &App, now: DateTime<Utc>) -> bool {
    let kept = app
        .store()
        .get("house")
        .and_then(|h| Some(h["checked_at"].as_str()?.to_string()));
    let kept = kept.and_then(|s| Some(DateTime::parse_from_rfc3339(&s).ok()?.with_timezone(&Utc)));
    let sweep = lock(&app.desk.sweep);
    // The first look is not kept waiting for a weekday.
    let first = kept.is_none() && sweep.tried.is_none_or(|t| now - t > Days::minutes(10));
    !sweep.running && (first || house::due(kept.max(sweep.tried), now))
}

/// Every minute from the app. Nothing is fetched until the person has opened the House trades once.
pub fn tick(app: &Arc<App>, now: DateTime<Utc>) {
    if opened(&app.store()) && app.cfg_str("congress_alert", "all") != "off" && sweep_due(app, now)
    {
        look(app, now);
    }
}

fn opened(store: &Store) -> bool {
    store.get("house_opened").is_some()
}

fn look(app: &Arc<App>, now: DateTime<Utc>) {
    {
        let mut s = lock(&app.desk.sweep);
        if s.running {
            return;
        }
        *s = Sweep {
            running: true,
            tried: Some(now),
            ..Sweep::default()
        };
    }
    let app = app.clone();
    let telling = opened(&app.store());
    thread::spawn(move || {
        let r = catch_unwind(AssertUnwindSafe(|| sweep(&app, now, telling)))
            .unwrap_or_else(|_| Err("error.crashed".into()));
        let mut s = lock(&app.desk.sweep);
        s.running = false;
        s.error = r.err();
    });
}

fn sweep(app: &Arc<App>, now: DateTime<Utc>, telling: bool) -> Result<(), String> {
    let (store, http) = (app.store(), &app.desk.http);
    let mut state = store.get("house").unwrap_or_else(|| json!({}));
    let last = state["checked_at"]
        .as_str()
        .map(|s| s[..10.min(s.len())].to_string());
    let since = (us_today(now) - Days::days(house::FIRST_DAYS)).to_string();
    let mut fresh: Vec<Filing> = Vec::new();
    let mut stamps = Map::new();
    for year in house::years(now) {
        let key = year.to_string();
        if let Some((list, modified)) = http.house_index(year, state["stamps"][&key].as_str())? {
            fresh.extend(
                list.into_iter()
                    .filter(|f| f.filed >= since && store.filing(&f.id).is_none()),
            );
            stamps.insert(key, json!(modified));
        }
    }
    lock(&app.desk.sweep).total = fresh.len();
    // Written down before the reading, so that a report is still told of when the app closes in the middle.
    let mut untold = strings(&state["untold"]);
    if let Some(last) = last.as_deref().filter(|_| telling) {
        // The Clerk may list a report a few days after its filing date.
        let from = NaiveDate::parse_from_str(last, "%Y-%m-%d")
            .map_or(last.to_string(), |d| (d - Days::days(5)).to_string());
        for f in fresh.iter().filter(|f| f.filed >= from) {
            if !untold.contains(&f.id) {
                untold.push(f.id.clone());
            }
        }
        state["untold"] = json!(untold);
        store.put("house", &state)?;
    }
    let done = AtomicUsize::new(0);
    let read = par_map(&fresh, 2, |f| {
        thread::sleep(Duration::from_millis(250));
        let r = http
            .house_report(f.clone())
            .and_then(|f| store.save_filing(&f).map(|_| f));
        lock(&app.desk.sweep).done = done.fetch_add(1, Ordering::Relaxed) + 1;
        r
    });
    let trouble = trouble(&read);
    // The index counts as read only when all of its reports were, so the missed ones are tried in the next hour.
    if trouble.is_none() {
        for (k, v) in stamps {
            state["stamps"][k] = v;
        }
    }
    let (news, unread): (Vec<_>, Vec<_>) = untold
        .into_iter()
        .map(|id| (store.filing(&id), id))
        .partition(|(f, _)| f.is_some());
    state["untold"] = json!(unread.iter().map(|x| &x.1).collect::<Vec<_>>());
    state["checked_at"] = json!(stamp(now));
    if last.is_none_or(|l| l < since) || state["from"].is_null() {
        state["from"] = json!(since);
    }
    store.put("house", &state)?;
    tell(
        app,
        &store,
        &news.iter().filter_map(|x| x.0.as_ref()).collect::<Vec<_>>(),
    );
    trouble.map_or(Ok(()), Err)
}

/// The first failure that makes a check a failed one. The index can list a report whose file is not there yet;
/// that one is tried again when the index changes. Many of them at once mean that the address is wrong.
fn trouble(read: &[Result<Filing, String>]) -> Option<String> {
    let absent = |e: &&String| *e == "HTTP 404";
    let failed: Vec<&String> = read.iter().filter_map(|r| r.as_ref().err()).collect();
    if failed.iter().filter(|e| absent(e)).count() > MAY_BE_ABSENT {
        return failed.first().map(|e| e.to_string());
    }
    failed.into_iter().find(|e| !absent(e)).cloned()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(String::from))
        .collect()
}

/// The filing date from which every report is here.
pub fn covered_from(store: &Store) -> Option<String> {
    Some(store.get("house")?["from"].as_str()?.to_string())
}

fn tell(app: &App, store: &Store, news: &[&Filing]) {
    let follows = store.follows();
    let alert = app.cfg_str("congress_alert", "all");
    if alert == "off" {
        return;
    }
    let only_followed = alert == "followed";
    let news: Vec<&Filing> = news
        .iter()
        .copied()
        .filter(|f| !only_followed || follows.iter().any(|(s, m)| *s == f.seat && *m == f.member))
        .collect();
    if let Some((key, vars)) = notice(&news) {
        app.host.notify(key, vars, "info");
    }
}

/// One notice for everything new, however many reports came in.
fn notice(news: &[&Filing]) -> Option<(&'static str, Value)> {
    let some = |all: Vec<&str>| {
        let mut out = all
            .iter()
            .take(NAMES_IN_NOTICE)
            .copied()
            .collect::<Vec<_>>()
            .join(", ");
        if all.len() > NAMES_IN_NOTICE {
            out.push('…');
        }
        out
    };
    let (buys, sells) = news.iter().fold((0, 0), |(b, s), f| {
        (b + f.count("buy"), s + f.count("sell"))
    });
    match news {
        [] => None,
        [f] if f.trades.is_empty() => Some(("notify.house_unread", json!({ "member": f.member }))),
        [f] if f.tickers().is_empty() => Some((
            "notify.house_one",
            json!({ "member": f.member, "buys": buys, "sells": sells }),
        )),
        [f] => Some((
            "notify.house_one_stocks",
            json!({ "member": f.member, "buys": buys, "sells": sells, "tickers": some(f.tickers()) }),
        )),
        many => {
            let mut members: Vec<&str> = Vec::new();
            for f in many {
                if !members.contains(&f.member.as_str()) {
                    members.push(&f.member);
                }
            }
            Some((
                "notify.house_many",
                json!({ "count": many.len(), "members": some(members), "buys": buys, "sells": sells }),
            ))
        }
    }
}

// Budget, order sheet and paper account

fn default_currency(lang: &str) -> &'static str {
    match lang {
        "ko" => "KRW",
        "ja" => "JPY",
        "zh-Hans" => "CNY",
        "es" | "fr" => "EUR",
        "pt-BR" => "BRL",
        _ => "USD",
    }
}

fn account_of(app: &App, store: &Store) -> Result<Account, (i64, String)> {
    let kept = store.account().map_err(user)?;
    Ok(kept.unwrap_or_else(|| Account::new(default_currency(&app.output_lang()))))
}

struct Prices {
    of: HashMap<String, Priced>,
    /// One US dollar in the account's currency.
    usd: f64,
    currency: String,
}

/// Today's price of each stock with the rate into the account's currency. `wanted`: ticker, and its Yahoo symbol when known.
fn prices(
    app: &App,
    wanted: &[(String, Option<String>)],
    currency: &str,
) -> Result<Prices, String> {
    let symbols_of = |t: &str, symbol: &Option<String>| match symbol {
        Some(s) => vec![s.clone()],
        None if guess_market(t) == "kr" => vec![format!("{t}.KS"), format!("{t}.KQ")],
        None => vec![t.to_string()],
    };
    let pair = |from: &str| format!("{from}{currency}=X");
    let mut ask: Vec<String> = wanted.iter().flat_map(|(t, s)| symbols_of(t, s)).collect();
    let back = |from: &str| format!("{currency}{from}=X");
    ask.extend(
        ["USD", "KRW"]
            .iter()
            .filter(|c| **c != currency)
            .flat_map(|c| [pair(c), back(c)]),
    );
    let got = app.desk.http.quotes(&ask).map_err(|_| "error.no_prices")?;
    let mut rates: HashMap<String, Option<f64>> =
        HashMap::from([(currency.to_string(), Some(1.0))]);
    for from in got.values().map(|q| q.currency.as_str()).chain(["USD"]) {
        if !rates.contains_key(from) {
            let price = |symbol: String| got.get(&symbol).map(|q| q.price);
            let known = cross(price(pair(from)), price(back(from)));
            rates.insert(
                from.to_string(),
                known.or_else(|| app.desk.http.rate(from, currency)),
            );
        }
    }
    let rate = |from: &str| rates.get(from).copied().flatten();
    let of = wanted
        .iter()
        .filter_map(|(t, s)| {
            let (symbol, quote) = symbols_of(t, s)
                .into_iter()
                .find_map(|s| Some((s.clone(), got.get(&s)?.clone())))?;
            let rate = rate(&quote.currency)?;
            (quote.price > 0.0).then_some((
                t.clone(),
                Priced {
                    symbol,
                    quote,
                    rate,
                },
            ))
        })
        .collect();
    Ok(Prices {
        of,
        usd: rate("USD").ok_or("error.no_prices")?,
        currency: currency.to_string(),
    })
}

fn held(acct: &Account) -> Vec<(String, Option<String>)> {
    acct.positions
        .iter()
        .map(|p| (p.ticker.clone(), Some(p.symbol.clone())))
        .collect()
}

fn is_old(acct: &Account, now: DateTime<Utc>) -> bool {
    let at = acct.priced_at.as_deref();
    !acct.positions.is_empty()
        && at
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .is_none_or(|t| (now - t.with_timezone(&Utc)).num_minutes() >= PRICES_MINUTES)
}

/// The account at today's prices.
pub fn account(app: &Arc<App>) -> Rpc {
    let store = app.store();
    let acct = account_of(app, &store)?;
    let now = Utc::now();
    if is_old(&acct, now)
        && let Ok(p) = prices(app, &held(&acct), &acct.currency)
    {
        let _one = lock(&app.desk.account);
        // It may have changed while the prices were read.
        let mut acct = account_of(app, &store)?;
        if acct.currency == p.currency {
            acct.reprice(&p.of, now);
            store
                .save_account(&acct, Orders::Keep, &stamp(now))
                .map_err(user)?;
        }
    }
    Ok(account_of(app, &store)?.view(&store))
}

/// The account as it was last priced. New prices are read beside it, and `pricing` says so while they are.
fn account_shown(app: &Arc<App>) -> Rpc {
    let store = app.store();
    // Before the account is read: else new prices that come in between are missed, and nobody asks again.
    let mut p = lock(&app.desk.pricing);
    let acct = account_of(app, &store)?;
    price_beside(app, &acct, &mut p);
    let mut v = acct.view(&store);
    v["pricing"] = json!(p.running);
    Ok(v)
}

fn price_beside(app: &Arc<App>, acct: &Account, p: &mut Pricing) {
    let now = Utc::now();
    let due = p.tried.is_none_or(|t| (now - t).num_seconds() >= 50);
    if !is_old(acct, now) || !due || p.running {
        return;
    }
    *p = Pricing {
        running: true,
        tried: Some(now),
    };
    let app = app.clone();
    thread::spawn(move || {
        let _ = catch_unwind(AssertUnwindSafe(|| account(&app)));
        lock(&app.desk.pricing).running = false;
    });
}

/// For the widget: `rev` tells it when the new prices are there.
pub fn refresh_prices(app: &Arc<App>) {
    let mut p = lock(&app.desk.pricing);
    if let Ok(Some(acct)) = app.store().account() {
        price_beside(app, &acct, &mut p);
    }
}

struct Draft {
    /// The account with the terms asked for.
    acct: Account,
    /// The terms to go back to.
    was: Terms,
    split: plan::Split,
    usd: f64,
    from: String,
    /// Holdings that could not be matched to a US ticker.
    unlisted: usize,
}

fn number(
    args: &Value,
    key: &str,
    or: f64,
    low: f64,
    high: f64,
    error: &str,
) -> Result<f64, (i64, String)> {
    let v = if args[key].is_null() {
        or
    } else {
        args[key].as_f64().unwrap_or(f64::NAN)
    };
    if (low..=high).contains(&v) {
        Ok(v)
    } else {
        Err(user(error))
    }
}

/// The split of a budget over what an investor holds or over the watchlist.
fn draft(app: &Arc<App>, args: &Value) -> Result<Draft, (i64, String)> {
    let store = app.store();
    let mut acct = account_of(app, &store)?;
    let was = acct.before.take().unwrap_or_else(|| acct.terms());
    if let Some(c) = text(args, "currency").filter(|c| *c != acct.currency) {
        if !plan::CURRENCIES.contains(&c) {
            return Err(user("error.bad_budget"));
        }
        if !acct.positions.is_empty() || store.traded() {
            return Err(user("error.currency_in_use"));
        }
        // Nothing was bought yet, so the budget is simply said again in the new currency.
        acct = Account {
            cash_pct: acct.cash_pct,
            max_pct: acct.max_pct,
            ..Account::new(c)
        };
    }
    let step = plan::unit(&acct.currency);
    let budget = number(args, "budget", acct.budget, step, 1e13, "error.bad_budget")?;
    acct.cash_pct = number(
        args,
        "cash_pct",
        acct.cash_pct,
        0.0,
        90.0,
        "error.bad_limits",
    )?;
    acct.max_pct = number(
        args,
        "max_pct",
        acct.max_pct,
        1.0,
        100.0,
        "error.bad_limits",
    )?;
    acct.set_budget(budget).map_err(user)?;

    let (targets, from, unlisted) = if text(args, "from") == Some("watchlist") {
        let list = store.watchlist();
        let all = list.iter().filter_map(|w| {
            let ticker = w["ticker"].as_str()?.to_string();
            Some(Target {
                name: w["name"].as_str().unwrap_or(&ticker).to_string(),
                ticker,
                weight: 1.0,
            })
        });
        (all.collect::<Vec<_>>(), String::new(), 0)
    } else {
        let v = investor(app, text(args, "cik").unwrap_or_default())?;
        let top = number(args, "top", 5.0, 1.0, 30.0, "error.bad_limits")? as usize;
        let rows: Vec<&Value> = v["holdings"]
            .as_array()
            .into_iter()
            .flatten()
            .take(top)
            .collect();
        let all: Vec<Target> = rows
            .iter()
            .filter_map(|h| {
                let ticker = h["ticker"].as_str()?.to_string();
                Some(Target {
                    ticker,
                    name: h["name"].as_str().unwrap_or_default().to_string(),
                    weight: h["weight"].as_f64()?,
                })
            })
            .collect();
        let known = KNOWN
            .iter()
            .find(|k| v["cik"] == k.1)
            .map(|k| k.2.to_string());
        let missing = rows.len() - all.len();
        (
            all,
            known.unwrap_or_else(|| v["name"].as_str().unwrap_or_default().to_string()),
            missing,
        )
    };
    if targets.is_empty() {
        return Err(user("error.no_targets"));
    }
    let mut wanted = held(&acct);
    wanted.extend(
        targets
            .iter()
            .filter(|t| acct.held(&t.ticker).is_none())
            .map(|t| (t.ticker.clone(), symbol_of(&store, &t.ticker))),
    );
    let p = prices(app, &wanted, &acct.currency).map_err(user)?;
    acct.reprice(&p.of, Utc::now());
    let split = plan::split(&acct, &targets, &p.of, p.usd);
    Ok(Draft {
        acct,
        was,
        split,
        usd: p.usd,
        from,
        unlisted,
    })
}

/// The Yahoo symbol a report used for a Korean stock, which tells KOSPI from KOSDAQ.
fn symbol_of(store: &Store, ticker: &str) -> Option<String> {
    if guess_market(ticker) != "kr" {
        return None;
    }
    store
        .find_stock(ticker)
        .and_then(|(s, _)| s["yf"].as_str().map(String::from))
}

pub fn plan_preview(app: &Arc<App>, args: &Value) -> Rpc {
    let d = draft(app, args)?;
    let total = d.acct.total();
    let mut rows: Vec<Value> = d
        .split
        .rows
        .iter()
        .map(|(t, at, amount, capped)| {
            json!({
                "ticker": t.ticker, "name": t.name, "source_weight": t.weight, "amount": amount, "capped": capped,
                "weight": amount / total * 100.0, "price": at.quote.price, "currency": at.quote.currency,
                "shares": amount / (at.quote.price * at.rate), "held": d.acct.held(&t.ticker).map_or(0.0, |p| p.value()),
            })
        })
        .collect();
    rows.extend(d.split.kept(&d.acct).map(|p| {
        json!({
            "ticker": p.ticker, "name": p.name, "amount": p.value(), "weight": p.value() / total * 100.0,
            "shares": p.shares, "held": p.value(), "kept": true,
        })
    }));
    let orders = plan::orders(&d.acct, &d.split, &d.from, d.usd).len();
    Ok(json!({
        "from": d.from, "currency": d.acct.currency, "budget": d.acct.budget, "total": total, "cash": d.split.cash(&d.acct),
        "cash_pct": d.acct.cash_pct, "max_pct": d.acct.max_pct, "cap": d.acct.cap(), "rows": rows,
        "min_order": plan::min_order(d.usd), "unpriced": d.split.unpriced(), "unlisted": d.unlisted,
        "orders": orders, "idle": (orders == 0).then(|| d.split.idle()),
    }))
}

/// `suggested`: the assistant wrote it, so its budget and limits stay only when the person approves an order of it.
/// A split without orders writes nothing, so what waits is not lost for it.
pub fn plan_draft(app: &Arc<App>, args: &Value, suggested: bool) -> Rpc {
    let _one = lock(&app.desk.account);
    let mut d = draft(app, args)?;
    let mut sheet = plan::orders(&d.acct, &d.split, &d.from, d.usd);
    let store = app.store();
    let mut v = if sheet.is_empty() {
        let mut v = account_of(app, &store)?.view(&store);
        v["idle"] = json!(d.split.idle());
        v
    } else {
        sheet.iter_mut().for_each(|o| o.suggested = suggested);
        if suggested && d.was != d.acct.terms() {
            d.acct.before = Some(d.was.clone());
        }
        store
            .save_account(&d.acct, Orders::Sheet(&sheet), &stamp(Utc::now()))
            .map_err(user)?;
        d.acct.view(&store)
    };
    v["unpriced"] = json!(d.split.unpriced());
    v["unlisted"] = json!(d.unlisted);
    Ok(v)
}

/// One order written by hand. An order over a limit is not written; the answer says which limit and how much would fit.
pub fn plan_order(app: &Arc<App>, args: &Value) -> Rpc {
    let _one = lock(&app.desk.account);
    let (store, now) = (app.store(), Utc::now());
    let ticker = clean_ticker(text(args, "ticker").unwrap_or_default()).map_err(user)?;
    let mut acct = account_of(app, &store)?;
    let mut wanted = held(&acct);
    if acct.held(&ticker).is_none() {
        wanted.push((ticker.clone(), symbol_of(&store, &ticker)));
    }
    let p = prices(app, &wanted, &acct.currency).map_err(user)?;
    acct.reprice(&p.of, now);
    let at = p.of.get(&ticker).ok_or(user("error.no_price"))?;
    let each = at.quote.price * at.rate;
    let sell = text(args, "side") == Some("sell");
    let all = acct.held(&ticker).map_or(0.0, |x| x.shares);
    let amount = match (sell, args["amount"].is_null()) {
        (true, true) => all * each,
        _ => number(
            args,
            "amount",
            f64::NAN,
            plan::min_order(p.usd),
            1e13,
            "error.bad_amount",
        )?,
    };
    let name = acct.held(&ticker).map(|x| x.name.clone()).or_else(|| {
        store.find_stock(&ticker)?.0["name"]
            .as_str()
            .map(String::from)
    });
    let shares = amount / each;
    let o = Order {
        side: if sell { "sell" } else { "buy" }.into(),
        ticker,
        symbol: at.symbol.clone(),
        name: name.unwrap_or_else(|| at.quote.name.clone()),
        currency: at.quote.currency.clone(),
        amount,
        amount_currency: acct.currency.clone(),
        shares: if sell && (shares / all - 1.0).abs() < 1e-3 {
            all
        } else {
            shares
        },
        price: at.quote.price,
        ..Order::default()
    };
    if let Err(stop) = acct.check(&o) {
        return Ok(json!({ "stop": stop.json(), "account": acct.view(&store) }));
    }
    store
        .save_account(&acct, Orders::Add(&o), &stamp(now))
        .map_err(user)?;
    Ok(json!({ "stop": null, "account": acct.view(&store) }))
}

/// `None`: every waiting order. A list with nothing usable in it is an error and never means all of them.
pub fn ids(args: &Value) -> Result<Option<Vec<i64>>, (i64, String)> {
    let whole = |v: &Value| {
        v.as_i64()
            .or_else(|| v.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64))
    };
    match &args["ids"] {
        Value::Null => Ok(None),
        Value::Array(list) if !list.is_empty() => {
            let ids: Option<Vec<i64>> = list.iter().map(whole).collect();
            ids.map(Some).ok_or(user("error.no_orders"))
        }
        _ => Err(user("error.no_orders")),
    }
}

/// Waiting orders by id, or all of them. Sales come first: their cash pays for the buys.
pub fn waiting(store: &Store, ids: Option<&[i64]>) -> Vec<Order> {
    let mut list: Vec<Order> = store
        .orders("waiting", 200)
        .into_iter()
        .map(|x| x.0)
        .collect();
    list.retain(|o| ids.is_none_or(|ids| ids.contains(&o.id)));
    list.sort_by_key(|o| o.side != "sell");
    list
}

pub fn order_decide(app: &Arc<App>, ids: Option<&[i64]>, approve: bool) -> Rpc {
    let _one = lock(&app.desk.account);
    let (store, now) = (app.store(), Utc::now());
    let mut list = waiting(&store, ids);
    if list.is_empty() {
        return Err(user("error.no_orders"));
    }
    let mut acct = account_of(app, &store)?;
    let (mut done, mut stopped) = (Vec::new(), Vec::new());
    if !approve {
        let mut left = waiting(&store, None);
        left.retain(|o| !list.iter().any(|x| x.id == o.id));
        if !left.iter().any(|o| o.suggested) {
            let currency = acct.currency.clone();
            acct.restore();
            // Orders added to the draft by hand are in a currency that the account no longer has.
            if acct.currency != currency {
                list.extend(left);
            }
        }
        for o in &list {
            store
                .save_account(&acct, Orders::Decide(o, "refused"), &stamp(now))
                .map_err(user)?;
            done.push(json!(o));
        }
        return Ok(json!({ "done": done, "stopped": stopped, "account": acct.view(&store) }));
    }
    let mut wanted = held(&acct);
    let have: HashSet<String> = wanted.iter().map(|w| w.0.clone()).collect();
    wanted.extend(
        list.iter()
            .filter(|o| !have.contains(&o.ticker))
            .map(|o| (o.ticker.clone(), Some(o.symbol.clone()))),
    );
    let p = prices(app, &wanted, &acct.currency).map_err(user)?;
    acct.reprice(&p.of, now);
    for mut o in list {
        let mut stop =
            |why: Value| stopped.push(json!({ "id": o.id, "ticker": o.ticker, "stop": why }));
        let Some(at) = p.of.get(&o.ticker) else {
            stop(json!({ "why": "price", "limit": 0 }));
            continue;
        };
        if let Err(s) = acct.check(&o) {
            stop(s.json());
            continue;
        }
        let mut next = acct.clone();
        next.fill(&mut o, at);
        store
            .save_account(&next, Orders::Decide(&o, "done"), &stamp(now))
            .map_err(user)?;
        acct = next;
        done.push(json!(o));
    }
    Ok(json!({ "done": done, "stopped": stopped, "account": acct.view(&store) }))
}

fn account_reset(app: &Arc<App>) -> Rpc {
    let _one = lock(&app.desk.account);
    let store = app.store();
    // One that cannot be read starts over as well.
    let mut old = account_of(app, &store)
        .unwrap_or_else(|_| Account::new(default_currency(&app.output_lang())));
    old.restore();
    let acct = Account {
        cash_pct: old.cash_pct,
        max_pct: old.max_pct,
        ..Account::new(&old.currency)
    };
    store
        .save_account(&acct, Orders::Clear, &stamp(Utc::now()))
        .map_err(user)?;
    Ok(acct.view(&store))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::Quote;
    use crate::house::Trade;

    fn app(name: &str) -> Arc<App> {
        let data = std::env::temp_dir().join(format!("sqi-desk-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        App::test(Path::new(env!("CARGO_MANIFEST_DIR")), &data)
    }

    fn filing(id: &str, member: &str, tickers: &[&str]) -> Filing {
        let trades = tickers
            .iter()
            .map(|t| Trade {
                ticker: Some(t.to_string()),
                side: "buy".into(),
                date: "2026-11-20".into(),
                ..Trade::default()
            })
            .collect();
        Filing {
            id: id.into(),
            year: 2026,
            filed: us_today(Utc::now()).to_string(),
            member: member.into(),
            seat: "CA99".into(),
            trades,
            ..Filing::default()
        }
    }

    #[test]
    fn finds_an_investor_in_any_language() {
        let app = app("who");
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        for said in [
            "워런 버핏",
            "버핏",
            "warren buffett",
            "berkshire",
            "1067983",
            "バフェット",
        ] {
            assert_eq!(
                known_cik(&app.store(), dir, said).as_deref(),
                Some("1067983"),
                "{said}"
            );
        }
        assert_eq!(known_cik(&app.store(), dir, "nobody at all"), None);
    }

    #[test]
    fn holdings_need_an_address_for_the_sec() {
        let app = app("mail");
        assert_eq!(
            call(&app, "investor", &json!({ "cik": "1067983" }))
                .unwrap_err()
                .1,
            "error.need_contact"
        );
        assert_eq!(
            call(&app, "contact_set", &json!({ "email": "nope" }))
                .unwrap_err()
                .1,
            "error.bad_email"
        );
        call(&app, "contact_set", &json!({ "email": "me@example.com" })).unwrap();
        assert_eq!(investors(&app.store())["contact"], "me@example.com");
        call(&app, "contact_set", &json!({ "email": "" })).unwrap();
        assert!(investors(&app.store())["contact"].is_null());
    }

    #[test]
    fn reports_are_searched_and_followed() {
        let app = app("house");
        let store = app.store();
        store
            .save_filing(&filing("1", "Alex Sample", &["AAPL", "MSFT"]))
            .unwrap();
        store
            .save_filing(&filing("2", "Blair Other", &["NVDA"]))
            .unwrap();
        let find = |args: Value| {
            filings(&store, &args)
                .iter()
                .map(|f| f.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(find(json!({})), ["2", "1"]);
        assert_eq!(find(json!({ "find": "aapl" })), ["1"]);
        assert_eq!(find(json!({ "find": "other" })), ["2"]);
        call(
            &app,
            "congress_follow",
            &json!({ "seat": "CA99", "member": "Alex Sample" }),
        )
        .unwrap();
        assert_eq!(find(json!({ "followed": true })), ["1"]);
        assert_eq!(
            filing_view(&store.filing("1").unwrap(), &store.follows(), 1)["trades"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        call(
            &app,
            "congress_follow",
            &json!({ "seat": "CA99", "member": "Alex Sample", "on": false }),
        )
        .unwrap();
        assert!(find(json!({ "followed": true })).is_empty());
    }

    #[test]
    fn one_notice_for_all_new_reports() {
        let (a, b) = (
            filing("1", "Alex Sample", &["A", "B", "C", "D"]),
            filing("2", "Blair Other", &[]),
        );
        assert_eq!(notice(&[]), None);
        let (key, vars) = notice(&[&a]).unwrap();
        assert_eq!(
            (key, &vars["tickers"], &vars["buys"]),
            ("notify.house_one_stocks", &json!("A, B, C…"), &json!(4))
        );
        assert_eq!(notice(&[&b]).unwrap().0, "notify.house_unread");
        let (key, vars) = notice(&[&a, &b, &a]).unwrap();
        assert_eq!(
            (key, &vars["count"], &vars["members"]),
            (
                "notify.house_many",
                &json!(3),
                &json!("Alex Sample, Blair Other")
            )
        );
    }

    #[test]
    fn a_refused_draft_of_the_assistant_leaves_the_account_as_it_was() {
        let app = app("refused");
        let store = app.store();
        let mut acct = Account::new("USD");
        acct.set_budget(1000.0).unwrap();
        let before = acct.clone();
        acct.before = Some(acct.terms());
        acct.set_budget(50_000.0).unwrap();
        (acct.cash_pct, acct.max_pct) = (0.0, 100.0);
        let o = Order {
            side: "buy".into(),
            ticker: "A".into(),
            amount: 200.0,
            ..Order::default()
        };
        let drafted = Order {
            suggested: true,
            ..o.clone()
        };
        let now = "2026-12-29T00:00:00Z";
        let sheet = [drafted.clone(), drafted];
        store
            .save_account(&acct, Orders::Sheet(&sheet), now)
            .unwrap();
        store.save_account(&acct, Orders::Add(&o), now).unwrap();
        let ids: Vec<i64> = waiting(&store, None).iter().map(|o| o.id).collect();
        order_decide(&app, Some(&ids[..1]), false).unwrap();
        assert_eq!(store.account().unwrap().unwrap().budget, 50_000.0);
        // The order added by hand still waits, and the draft is gone.
        order_decide(&app, Some(&ids[1..2]), false).unwrap();
        assert_eq!(store.account().unwrap().unwrap(), before);
        assert_eq!(waiting(&store, None).len(), 1);

        let mut won = Account::new("KRW");
        won.before = Some(before.terms());
        won.set_budget(100_000.0).unwrap();
        store
            .save_account(&won, Orders::Sheet(&sheet[..1]), now)
            .unwrap();
        store.save_account(&won, Orders::Add(&o), now).unwrap();
        let first = waiting(&store, None)[0].id;
        order_decide(&app, Some(&[first]), false).unwrap();
        assert_eq!(store.account().unwrap().unwrap(), before);
        assert!(waiting(&store, None).is_empty());
    }

    #[test]
    fn a_report_that_is_not_there_yet_does_not_fail_the_check() {
        let bad = |e: &str| Err::<Filing, String>(e.into());
        let read = || Ok(filing("1", "Alex Sample", &[]));
        assert_eq!(trouble(&[read(), bad("HTTP 404")]), None);
        assert_eq!(
            trouble(&[bad("HTTP 404"), bad("HTTP 503"), read()]).as_deref(),
            Some("HTTP 503")
        );
        let gone: Vec<_> = (0..=MAY_BE_ABSENT).map(|_| bad("HTTP 404")).collect();
        assert_eq!(trouble(&gone).as_deref(), Some("HTTP 404"));
    }

    #[test]
    fn prices_that_come_while_the_account_is_asked_for_are_shown() {
        let app = app("between");
        let budget = |v: f64| {
            let mut acct = Account::new("USD");
            acct.set_budget(v).unwrap();
            let now = stamp(Utc::now());
            app.store().save_account(&acct, Orders::Keep, &now).unwrap();
        };
        budget(100.0);
        let being_read = lock(&app.desk.pricing);
        let asks = app.clone();
        let shown = thread::spawn(move || account_shown(&asks).unwrap());
        thread::sleep(std::time::Duration::from_millis(300));
        budget(200.0);
        drop(being_read);
        assert_eq!(shown.join().unwrap()["total"], 200.0);
    }

    #[test]
    fn a_decided_order_and_the_account_are_written_together() {
        let app = app("orders");
        let store = app.store();
        let mut acct = Account::new("USD");
        acct.set_budget(1000.0).unwrap();
        let o = Order {
            side: "buy".into(),
            ticker: "A".into(),
            symbol: "A".into(),
            name: "A".into(),
            amount: 200.0,
            ..Order::default()
        };
        store
            .save_account(
                &acct,
                Orders::Sheet(&[o.clone(), o]),
                "2026-12-29T00:00:00Z",
            )
            .unwrap();
        let mut first = waiting(&store, None).remove(0);
        let at = Priced {
            symbol: "A".into(),
            quote: Quote {
                name: "A".into(),
                price: 10.0,
                currency: "USD".into(),
            },
            rate: 1.0,
        };
        acct.fill(&mut first, &at);
        store
            .save_account(
                &acct,
                Orders::Decide(&first, "done"),
                "2026-12-29T00:00:01Z",
            )
            .unwrap();
        assert!(
            store
                .save_account(&Account::new("USD"), Orders::Decide(&first, "done"), "x")
                .is_err()
        );
        assert_eq!(store.account().unwrap().unwrap(), acct);
        let v = acct.view(&store);
        assert_eq!(
            (
                v["waiting"].as_array().unwrap().len(),
                v["history"][0]["status"].as_str()
            ),
            (1, Some("done"))
        );
        for bad in [json!([]), json!(["x"]), json!([1.5]), json!(1)] {
            let e = call(&app, "order_refuse", &json!({ "ids": bad }));
            assert_eq!(e.unwrap_err().1, "error.no_orders");
        }
        assert_eq!(waiting(&store, None).len(), 1);
        order_decide(&app, None, false).unwrap();
        assert_eq!(
            order_decide(&app, None, true).unwrap_err().1,
            "error.no_orders"
        );
        assert_eq!(store.account().unwrap().unwrap().cash, 800.0);
        assert!(store.traded());
        store.put("paper_account", &json!({ "cash": 1 })).unwrap();
        assert_eq!(
            call(&app, "account", &json!({})).unwrap_err().1,
            "error.bad_account"
        );
        call(&app, "account_reset", &json!({})).unwrap();
        assert_eq!(
            (
                store.account().unwrap().unwrap().budget,
                store.orders("decided", 9).len()
            ),
            (0.0, 0)
        );
    }
}
