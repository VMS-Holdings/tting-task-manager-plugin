//! What a person sets once: the currency, prices, what runs by itself, the shops, shipping and where products and inquiries come from.
//! Keys and passwords are only ever typed by a person in Shop.
use super::desk::{Desk, pick, way_name};
use super::{Act, Done, Edit, Plan, Say, amount, count, fee, one_of, or_null, tell, text};
use crate::app::App;
use crate::jobs::JOBS;
use crate::rpc::{Out, int, list, must, num, opt, s, yes};
use crate::{base, collect, fx, inquiries, pool, sell};
use serde_json::{Value, json};
use std::sync::Arc;

fn flag(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

fn some_of(of: &[&str], about: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string", "enum": of }, "maxItems": 50, "description": about })
}

/// Calls these methods in order, and says so.
fn calls(said: &'static str, list: Vec<(&'static str, Value)>) -> Out<Plan> {
    Plan::now(move |app| {
        let mut last = Value::Null;
        for (method, args) in list {
            last = app.call(method, &args)?;
        }
        Ok(Done::of(last, said))
    })
}

fn nothing_given(keys: &[&str]) -> crate::rpc::Fault {
    tell(format!("Nothing to change. Give at least one of: {}", keys.join(", ")))
}

fn given(args: &Value, keys: &[&str]) -> Out<()> {
    if keys.iter().any(|k| args.get(*k).is_some()) { Ok(()) } else { Err(nothing_given(keys)) }
}

/// Screens of the side menu, by part as the menu shows them.
pub const SCREENS: [&str; 22] = [
    "finds", "sources", "new", "bulk", "products", "stock", "suppliers", "listings", "orders", "buys", "invoices", "ways", "rules", "buyers", "same", "asks", "inlets",
    "channels", "fx", "pricing", "auto", "keep",
];

pub const SETTINGS: Edit = Edit {
    name: "edit_shop_settings",
    about: "Changes what the whole shop stands on: the currency, the rates, how prices are worked out and how long contacts stay. shop_setup shows the values of now.",
    acts: &[
        Act::new("currency", "Sets the currency every amount is kept in. Only before there are products or orders. Prices, shipping ways and shipping rules go back to the first ones.", &["currency"], &[]).asks(),
        Act::new("show_currencies", "Chooses the exchange rates shown at the top of the screen. Currencies of suppliers and shops always show.", &[], &["show", "hide"]),
        Act::new("read_rates", "Reads the exchange rates again now.", &[], &[]),
        Act::new("price_rule", "Changes how prices are worked out. What is left out stays. Prices in the shops do not change: edit_shop_listing does that.", &[], &["times", "floor", "unit"]),
        Act::new("keep_years", "Sets for how many years after the last order names and contacts of buyers stay. Older ones are erased and cannot be brought back.", &["years"], &[]).asks(),
        Act::new("favorites", "Sets the screens listed first in the side menu, in this order. An empty list takes them all off.", &[], &["screens"]),
    ],
    props: || {
        json!({
            "currency": one_of(&fx::CURRENCIES, "ISO 4217 code."), "show": some_of(&fx::CURRENCIES, "Currencies to show."), "hide": some_of(&fx::CURRENCIES, "Currencies not to show."),
            "times": amount("The cost is multiplied by this."), "floor": fee("The least profit of one piece, in the base currency."), "unit": amount("Prices are rounded up to a multiple of this, in the base currency."),
            "years": { "type": "integer", "minimum": 1, "maximum": 10, "description": "Years." }, "screens": some_of(&SCREENS, "Names of screens."),
        })
    },
    plan: settings,
};

fn settings(app: &Arc<App>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let c = app.db()?;
    match act {
        "currency" => {
            let to = must(args, "currency")?;
            if base::locked(&c)? {
                return Err(tell("The currency cannot change any more: there are products, orders or suppliers with amounts in it."));
            }
            let rows = vec![(say.t("fx.base"), vec![format!("{} → {to}", say.base)]), (say.t("card.note"), vec![say.t("card.currency_note")])];
            Plan::ask(say.t("card.currency"), rows, move |app| {
                let r = app.call("base.base_set", &json!({ "currency": to }))?;
                Ok(Done::new(if s(&r, "error").is_empty() { "Saved." } else { "Saved, but the rates could not be read." }, r))
            })
        }
        "show_currencies" => {
            given(args, &["show", "hide"])?;
            let (show, hide) = (list(args, "show"), list(args, "hide"));
            let needed = list(&app.call("base.meta", &json!({}))?["fx"], "needed");
            if let Some(x) = hide.iter().find(|x| needed.contains(x) || show.contains(x)) {
                return Err(tell(if show.contains(x) { format!("`{x}` is in both `show` and `hide`.") } else { format!("`{x}` belongs to a supplier or a shop, so it always shows.") }));
            }
            let each = |list: Vec<String>, on: bool| list.into_iter().map(move |cur| ("base.fx_use", json!({ "currency": cur, "on": on })));
            calls("Saved.", each(show, true).chain(each(hide, false)).collect())
        }
        "read_rates" => calls("Read again.", vec![("base.fx_read", json!({}))]),
        "price_rule" => {
            given(args, &["times", "floor", "unit"])?;
            let now = app.pricing(&c)?.json();
            let or = |k: &str| args[k].as_f64().unwrap_or(num(&now, k));
            let rule = json!({ "times": or("times"), "floor": or("floor"), "unit": or("unit") });
            Plan::now(move |app| {
                app.call("base.price_set", &rule)?;
                Ok(Done::new("Saved.", rule))
            })
        }
        "keep_years" => {
            let years = int(args, "years");
            let rows = vec![(say.t("nav.keep"), vec![say.with("card.years", "n", &years.to_string())]), (say.t("card.note"), vec![say.t("card.keep_note")])];
            Plan::ask(say.t("card.keep_years"), rows, move |app| Ok(Done::new("Saved.", app.call("base.keep_set", &json!({ "years": years }))?)))
        }
        _ => {
            given(args, &["screens"])?;
            calls("Saved.", vec![("base.fav_set", json!({ "ids": list(args, "screens") }))])
        }
    }
}

const JOB_IDS: [&str; 15] = {
    let mut ids = [""; 15];
    let mut n = 0;
    while n < 15 {
        ids[n] = JOBS[n].0;
        n += 1;
    }
    ids
};

pub const JOB: Edit = Edit {
    name: "edit_shop_job",
    about: "Changes the work that Shop does by itself: `runs_by_itself` of shop_setup. Once on, a job reads, changes and pauses things without asking anyone.",
    acts: &[
        Act::new("on", "Turns jobs on.", &["jobs"], &[]).asks(),
        Act::new("off", "Turns jobs off.", &["jobs"], &[]),
        Act::new("run", "Runs jobs once now.", &["jobs"], &[]).asks(),
    ],
    props: || json!({ "jobs": { "type": "array", "items": { "type": "string", "enum": JOB_IDS }, "minItems": 1, "maxItems": 15, "description": "The `id` of jobs, from shop_setup." } }),
    plan: job,
};

fn job(_: &Arc<App>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let jobs = list(args, "jobs");
    let rows = |note: &str| vec![(say.t("auto.work"), jobs.iter().map(|j| say.t(&format!("auto.name.{j}"))).collect()), (say.t("card.note"), vec![say.t(note)])];
    let set = |on: bool| jobs.iter().map(|j| ("base.job_on", json!({ "id": j, "on": on }))).collect::<Vec<_>>();
    match act {
        "on" => {
            let (rows, list) = (rows("card.job_on_note"), set(true));
            Plan::ask(say.t("card.job_on"), rows, move |app| {
                for (method, args) in &list {
                    app.call(method, args)?;
                }
                Ok(Done::new("On.", Value::Null))
            })
        }
        "off" => calls("Off.", set(false)),
        _ => {
            let rows = rows("card.job_run_note");
            Plan::ask(say.t("card.job_run"), rows, move |app| {
                let r = app.call("base.job_run", &json!({ "ids": jobs }))?;
                let said = if s(&r, "error").is_empty() { "Done." } else { "Not all of it worked." };
                Ok(Done::of(r, said))
            })
        }
    }
}

pub const CHANNEL: Edit = Edit {
    name: "edit_shop_channel",
    about: "Changes the shops things are sold in. A Shopify store needs a key, so the user adds it and changes its key in Shop.",
    acts: &[
        Act::new("add", "Adds a shop that works with files.", &["kind", "name"], &["seller", "fee", "unpaid", "currency"]),
        Act::new("update", "Changes a shop here. What is left out stays.", &["shop"], &["name", "seller", "fee", "unpaid", "currency"]),
        Act::new("on", "Turns a shop on. Its orders are read and its listings paused by the jobs that are on.", &["shop"], &[]).asks(),
        Act::new("off", "Turns a shop off. Nothing is sent to it or read from it.", &["shop"], &[]),
        Act::new("remove", "Disconnects a shop and erases its key. Products in the shop and past orders stay.", &["shop"], &[]).asks(),
    ],
    props: || {
        json!({
            "shop": text("Name of a shop, from shop_setup."), "kind": one_of(&["naver", "coupang", "sheet"], "naver: SmartStore, coupang: Coupang, sheet: any other shop."), "name": text("Name."),
            "seller": text("The seller's id in the shop. Empty: none."), "fee": { "type": "number", "minimum": 0, "maximum": 90, "description": "What the shop takes of a sale, in percent. Default for a new one: 6 for naver, 11 for coupang, 0 for sheet." },
            "unpaid": flag("Also takes orders that are not paid yet."), "currency": one_of(&fx::CURRENCIES, "Only for `sheet`; naver and coupang are in KRW. Default: the base currency."),
        })
    },
    plan: channel,
};

fn named_twice(what: &str, name: &str, others: impl Iterator<Item = String>) -> Out<()> {
    let want = name.trim().to_lowercase();
    if others.map(|n| n.to_lowercase()).any(|n| n == want) { Err(tell(format!("There is a {what} called `{name}` already."))) } else { Ok(()) }
}

fn channel(app: &Arc<App>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let d = Desk::open(app)?;
    let old = opt(args, "shop").map(|x| d.shop(&x).cloned()).transpose()?;
    let kind = old.as_ref().map_or_else(|| s(args, "kind"), |x| x.kind.clone());
    if args.get("currency").is_some() && kind != "sheet" {
        return Err(tell("`currency` is only for a shop of the kind `sheet`."));
    }
    if let Some(name) = opt(args, "name") {
        named_twice("shop", &name, d.shops.iter().filter(|x| Some(&x.id) != old.as_ref().map(|o| &o.id)).map(|x| x.name.clone()))?;
    }
    let Some(old) = old else {
        let save = json!({ "kind": kind, "name": args["name"], "seller": args["seller"], "currency": args["currency"], "fee": args["fee"], "values": { "unpaid": yes(args, "unpaid") } });
        return calls("Added.", vec![("base.channel_save", save)]);
    };
    let id = old.id.clone();
    let about = |note: &str| vec![(say.t("card.shop"), vec![old.name.clone()]), (say.t("card.note"), vec![say.t(note)])];
    match act {
        "update" => {
            given(args, &["name", "seller", "fee", "unpaid", "currency"])?;
            let args = args.clone();
            Plan::now(move |app| {
                base::channel_edit(app, &id, &args)?;
                Ok(Done::new("Saved.", Value::Null))
            })
        }
        "on" => Plan::ask(say.t("card.shop_on"), about("card.shop_on_note"), move |app| Ok(Done::new("On.", app.call("base.channel_on", &json!({ "id": id, "on": true }))?))),
        "off" => calls("Off.", vec![("base.channel_on", json!({ "id": id, "on": false }))]),
        _ => {
            base::channel_free(&d.c, &id)?;
            Plan::ask(say.t("card.shop_remove"), about("channels.remove_text"), move |app| Ok(Done::new("Disconnected.", app.call("base.channel_remove", &json!({ "id": id }))?)))
        }
    }
}

pub const WAY: Edit = Edit {
    name: "edit_shop_way",
    about: "Changes the ways of shipping. Amounts are in the base currency.",
    acts: &[
        Act::new("add", "Adds a way.", &["name", "sender"], &["courier", "fee", "free_from", "far_fee", "days", "combine"]),
        Act::new("update", "Changes a way. What is left out stays.", &["way"], &["name", "sender", "courier", "fee", "free_from", "far_fee", "days", "combine"]),
        Act::new("remove", "Removes a way no rule uses. Orders that have it keep it.", &["way"], &[]).asks(),
    ],
    props: || {
        json!({
            "way": text("Name of a shipping way, from shop_setup."), "name": text("Name."), "sender": one_of(&["supplier", "ours"], "supplier: the supplier sends to the buyer. ours: our warehouse sends."),
            "courier": text("Name of the courier. `self`: brought by ourselves. Empty: the supplier decides."), "fee": fee("What the buyer pays."),
            "free_from": or_null(fee("Free from this order amount. null: never free.")), "far_fee": or_null(fee("Added for far places. null: not sent there.")),
            "days": { "type": "integer", "minimum": 0, "maximum": 60, "description": "Days until it is sent. 0: the same day. Default for a new one: 1." }, "combine": flag("Orders of one buyer go in one parcel."),
        })
    },
    plan: way,
};

fn way(app: &Arc<App>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let d = Desk::open(app)?;
    let old = opt(args, "way").map(|x| d.way(&x).cloned()).transpose()?;
    if let Some(name) = opt(args, "name") {
        named_twice("shipping way", &name, d.ways.iter().filter(|w| Some(&w.1.id) != old.as_ref().map(|o| &o.id)).map(|w| w.0.clone()))?;
    }
    if let ("remove", Some(w)) = (act, &old) {
        sell::way_free(&d.c, &w.id)?;
        let id = w.id.clone();
        let rows = vec![(say.t("sell.way"), vec![way_name(|k| say.t(k), w)]), (say.t("card.note"), vec![say.t("ways.remove_text")])];
        return Plan::ask(say.t("card.way_remove"), rows, move |app| Ok(Done::new("Removed.", app.call("sell.way_remove", &json!({ "id": id }))?)));
    }
    if old.is_some() {
        given(args, &["name", "sender", "courier", "fee", "free_from", "far_fee", "days", "combine"])?;
    }
    let w = old.as_ref();
    let or = |k: &str, was: Value| args.get(k).cloned().unwrap_or(was);
    let save = json!({
        "id": w.map(|w| &w.id), "name": or("name", json!(w.map(|w| way_name(|k| app.t(k, &[]), w)))), "sender": or("sender", json!(w.map(|w| &w.sender))),
        "carrier": or("courier", json!(w.map(|w| &w.carrier))), "fee": or("fee", json!(w.map(|w| w.fee))), "free": or("free_from", json!(w.and_then(|w| w.free))),
        "far": or("far_fee", json!(w.and_then(|w| w.far))), "days": or("days", json!(w.map_or(1, |w| w.days))), "pack": or("combine", json!(w.is_some_and(|w| w.pack))),
    });
    calls("Saved.", vec![("sell.way_save", save)])
}

pub const RULE: Edit = Edit {
    name: "edit_shop_rule",
    about: "Changes the rules that choose the shipping way of a new order. The first rule that fits, from the top, is used. The last one (`term` empty) takes every order that is left: only its `way` can change.",
    acts: &[
        Act::new("add", "Adds a rule at the top.", &["term", "value", "way"], &[]),
        Act::new("update", "Changes a rule. What is left out stays.", &["rule"], &["term", "value", "way"]),
        Act::new("move", "Puts a rule at another place.", &["rule", "position"], &[]),
        Act::new("on", "Turns a rule on.", &["rule"], &[]),
        Act::new("off", "Turns a rule off.", &["rule"], &[]),
        Act::new("remove", "Removes a rule.", &["rule"], &[]).asks(),
        Act::new("apply", "Chooses the way again for the orders that are not shipped yet.", &[], &[]),
    ],
    props: || {
        json!({
            "rule": text("The `id` of a rule, from shop_setup."), "way": text("Name of a shipping way, from shop_setup."), "position": count(1, "1 is the top."),
            "term": one_of(&["stock", "send", "place", "channel", "amount"], "What is compared. stock: our warehouse has it. send: how the supplier ships. place: where it goes. channel: the shop. amount: the order amount."),
            "value": text("stock: `y` or `n`. send: `direct` or `ours`. place: `home` or `far`. channel: the name of a shop. amount: the least amount in the base currency, as digits."),
        })
    },
    plan: rule,
};

fn rule(app: &Arc<App>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    if act == "apply" {
        return Plan::now(|app| {
            let r = app.call("sell.rules_apply", &json!({}))?;
            let said = format!("{} orders have another way now.", int(&r, "n"));
            Ok(Done::of(r, said))
        });
    }
    let d = Desk::open(app)?;
    let all = sell::rules(&d.c)?;
    let at = match opt(args, "rule") {
        None => None,
        Some(id) => Some(all.iter().position(|r| r.id == id).ok_or_else(|| tell(format!("No rule `{id}`. Take the `id` from shop_setup.")))?),
    };
    let old = at.map(|n| &all[n]);
    let last = old.is_some_and(|r| r.term.is_empty());
    if last && (act != "update" || args.get("term").is_some() || args.get("value").is_some()) {
        return Err(tell("This rule takes every order that is left. Only its `way` can change."));
    }
    let id = old.map(|r| r.id.clone());
    match act {
        "add" | "update" => {
            if old.is_some() {
                given(args, &["term", "value", "way"])?;
            }
            let term = opt(args, "term").or(old.map(|r| r.term.clone())).unwrap_or_default();
            if args.get("term").is_some() && args.get("value").is_none() && old.is_some_and(|r| r.term != term) {
                return Err(tell("Another `term` needs its `value`."));
            }
            let value = match opt(args, "value") {
                None => old.map(|r| r.value.clone()).unwrap_or_default(),
                Some(v) => {
                    let fits = |of: &[&str]| if of.contains(&v.as_str()) { Ok(v.clone()) } else { Err(tell(format!("`value` of `{term}` must be one of: {}", of.join(", ")))) };
                    match term.as_str() {
                        "stock" => fits(&["y", "n"])?,
                        "send" => fits(&["direct", "ours"])?,
                        "place" => fits(&["home", "far"])?,
                        "channel" => d.shop(&v)?.id.clone(),
                        _ => v.parse::<f64>().ok().filter(|n| *n > 0.0 && n.is_finite()).map(|n| n.to_string()).ok_or_else(|| tell("`value` of `amount` must be a number above 0, such as 100000."))?,
                    }
                }
            };
            let way = opt(args, "way").map(|w| d.way(&w).map(|w| w.id.clone())).transpose()?.or(old.map(|r| r.way_id.clone()));
            calls("Saved.", vec![("sell.rule_save", json!({ "id": id, "term": term, "value": value, "way_id": way }))])
        }
        "move" => {
            let (from, to) = (at.unwrap_or(0) as i64 + 1, int(args, "position").min(all.len() as i64 - 1));
            let step = json!({ "id": id, "by": (to - from).signum() });
            calls("Moved.", (0..(to - from).abs()).map(|_| ("sell.rule_move", step.clone())).collect())
        }
        "remove" => {
            let r = old.ok_or_else(|| tell("`remove` needs `rule`"))?;
            let value = match (r.term.as_str(), r.value.as_str()) {
                ("channel", id) => d.shop_name(id),
                ("amount", v) => say.with("rules.from_amount", "price", &say.money(v.parse().unwrap_or(0.0))),
                ("send", v) => say.t(&format!("suppliers.sends.{v}")),
                ("place", "far") => say.t("orders.far"),
                (term, v) => say.t(&format!("rules.{term}.{v}")),
            };
            let way = d.ways.iter().find(|w| w.1.id == r.way_id).map(|w| way_name(|k| say.t(k), &w.1)).unwrap_or_default();
            let rows = vec![(say.t(&format!("rules.terms.{}", r.term)), vec![value]), (say.t("sell.way"), vec![way])];
            Plan::ask(say.t("card.rule_remove"), rows, move |app| Ok(Done::new("Removed.", app.call("sell.rule_remove", &json!({ "id": id }))?)))
        }
        _ => calls(if act == "on" { "On." } else { "Off." }, vec![("sell.rule_on", json!({ "id": id, "on": act == "on" }))]),
    }
}

/// A source or an inquiry source by its id or name.
fn row<'a>(what: &str, name: &str, all: &'a [Value]) -> Out<&'a Value> {
    pick(what, name, all, |x| x["id"].as_str().unwrap_or_default(), |x| vec![s(x, "name")])
}

pub const SOURCE: Edit = Edit {
    name: "edit_shop_source",
    about: "Changes the places where products are collected. The Domeggook key is typed by the user in Shop: without one a `domeggook` source cannot be added.",
    acts: &[
        Act::new("add", "Adds a source. `page` needs `urls` and `supplier`, `file` needs `supplier`, `domeggook` needs `words`.", &["kind", "name"], &["supplier", "every", "urls", "words", "price_from", "price_to", "stock_from"]),
        Act::new("update", "Changes a source. What is left out stays; `urls` takes the place of all of them.", &["source"], &["name", "supplier", "every", "urls", "words", "price_from", "price_to", "stock_from"]),
        Act::new("on", "Turns a source on. It is read at its time.", &["source"], &[]),
        Act::new("off", "Turns a source off.", &["source"], &[]),
        Act::new("remove", "Removes a source. Products collected from it stay.", &["source"], &[]).asks(),
    ],
    props: || {
        json!({
            "source": text("Name of a source, from shop_setup."), "kind": one_of(&["page", "domeggook", "file"], "page: pages of products. domeggook: a search in Domeggook. file: a list the user adds in Shop."), "name": text("Name."),
            "supplier": text("Name of a supplier, from shop_setup."), "every": one_of(&["hour", "06:00", "07:00", "hand"], "When it is read. hand: only when someone runs it. Not for `file`. Default: 07:00."),
            "urls": { "type": "array", "items": { "type": "string", "pattern": "^https?://" }, "minItems": 1, "maxItems": 200, "description": "For `page`: addresses of product pages." }, "words": text("For `domeggook`: the words to search."),
            "price_from": or_null(fee("For `domeggook`: the lowest price. null: any.")), "price_to": or_null(fee("For `domeggook`: the highest price. null: any.")), "stock_from": or_null(count(0, "For `domeggook`: the least stock. null: any.")),
        })
    },
    plan: source,
};

fn source(app: &Arc<App>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let d = Desk::open(app)?;
    let all = collect::source_rows(&d.c)?;
    let old = opt(args, "source").map(|x| row("source", &x, &all)).transpose()?;
    let id = old.map(|r| s(r, "id"));
    if act == "remove" {
        let rows = vec![(say.t("nav.sources"), vec![old.map(|r| s(r, "name")).unwrap_or_default()]), (say.t("card.note"), vec![say.t("sources.remove_text")])];
        return Plan::ask(say.t("card.source_remove"), rows, move |app| Ok(Done::new("Removed.", app.call("collect.source_remove", &json!({ "id": id }))?)));
    }
    if ["on", "off"].contains(&act) {
        return calls(if act == "on" { "On." } else { "Off." }, vec![("collect.source_on", json!({ "id": id, "on": act == "on" }))]);
    }
    let kind = old.map_or_else(|| s(args, "kind"), |r| s(r, "kind"));
    let own: &[&str] = match kind.as_str() {
        "page" => &["urls"],
        "domeggook" => &["words", "price_from", "price_to", "stock_from"],
        _ => &[],
    };
    if let Some(k) = ["urls", "words", "price_from", "price_to", "stock_from"].iter().find(|k| args.get(**k).is_some() && !own.contains(k)) {
        return Err(tell(format!("A source of the kind `{kind}` does not take `{k}`.")));
    }
    if kind == "file" && args.get("every").is_some() {
        return Err(tell("A `file` source is read when the user adds a file, so it takes no `every`."));
    }
    if let Some(name) = opt(args, "name") {
        named_twice("source", &name, all.iter().filter(|r| Some(s(r, "id")) != id).map(|r| s(r, "name")))?;
    }
    match old {
        Some(_) => given(args, &["name", "supplier", "every", "urls", "words", "price_from", "price_to", "stock_from"])?,
        None if kind == "page" => args.get("urls").map(drop).ok_or_else(|| tell("A `page` source needs `urls`."))?,
        None if kind == "domeggook" => opt(args, "words").map(drop).ok_or_else(|| tell("A `domeggook` source needs `words`."))?,
        None => {}
    }
    let supplier = match opt(args, "supplier") {
        Some(name) => Some(d.supplier(&name)?.id.clone()),
        None => old.and_then(|r| opt(r, "supplier_id")).or_else(|| all.iter().filter(|r| kind == "domeggook" && r["kind"] == "domeggook").find_map(|r| opt(r, "supplier_id"))),
    };
    if kind == "domeggook" && supplier.as_ref().is_none_or(|v| pool::supplier_key(app, v).is_none()) {
        return Err(tell("There is no Domeggook key yet. The user adds the first Domeggook source in Shop, Collect, and types the key there."));
    }
    let supplier = supplier.ok_or_else(|| tell(format!("A `{kind}` source needs a `supplier`.")))?;
    let mut config = old.map_or_else(|| json!({}), |r| r["config"].clone());
    for k in own {
        if let Some(v) = args.get(*k) {
            config[*k] = v.clone();
        }
    }
    let save = json!({ "id": id, "name": opt(args, "name").or(old.map(|r| s(r, "name"))), "kind": kind, "every": opt(args, "every").or(old.map(|r| s(r, "every"))).unwrap_or("07:00".into()), "config": config, "supplier_id": supplier });
    calls("Saved.", vec![("collect.source_save", save)])
}

pub const INLET: Edit = Edit {
    name: "edit_shop_inlet",
    about: "Changes the places inquiries come from: `inquiry_sources` of shop_setup. Email, Channel Talk and Freshdesk need a key or a password, so the user connects them in Shop.",
    acts: &[
        Act::new("add", "Adds a place whose inquiries come as a file or as text, such as a seller center.", &["name", "url"], &["mall"]).asks(),
        Act::new("update", "Changes a place. `mall` is only for one of the kind `file`.", &["source"], &["name", "mall"]),
        Act::new("address", "Changes the address where the user answers. Only for one of the kind `file`.", &["source", "url"], &[]).asks(),
        Act::new("on", "Turns a place on. New inquiries are read from it.", &["source"], &[]),
        Act::new("off", "Turns a place off.", &["source"], &[]),
        Act::new("remove", "Disconnects a place and erases its key. Inquiries that came from it stay.", &["source"], &[]).asks(),
    ],
    props: || {
        json!({
            "source": text("Name of an inquiry source, from shop_setup."), "name": text("Name."), "url": { "type": "string", "pattern": "^https://", "description": "Address where the user answers, such as the inquiry page of the seller center." },
            "mall": one_of(&["auto", "naver", "coupang"], "Whose file it is. auto: found from the file."),
        })
    },
    plan: inlet,
};

fn inlet(app: &Arc<App>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let all = inquiries::inlet_rows(&app.db()?)?;
    let old = opt(args, "source").map(|x| row("inquiry source", &x, &all)).transpose()?;
    let id = old.map(|r| s(r, "id"));
    if let Some(name) = opt(args, "name") {
        named_twice("inquiry source", &name, all.iter().filter(|r| Some(s(r, "id")) != id).map(|r| s(r, "name")))?;
    }
    let mall = opt(args, "mall").map(|m| if m == "auto" { String::new() } else { m });
    // The user signs in at this address, and an inquiry may have named it: a person looks at it first.
    let address = |name: String| vec![(say.t("card.inlet"), vec![name]), (say.t("inlets.field.url"), vec![s(args, "url")])];
    let Some(old) = old else {
        let save = json!({ "kind": "file", "name": args["name"], "values": { "url": args["url"], "mall": mall } });
        return Plan::ask(say.t("card.inlet_url"), address(s(args, "name")), move |app| Ok(Done::new("Added.", app.call("inquiries.inlet_save", &save)?)));
    };
    match act {
        "update" => {
            given(args, &["name", "mall"])?;
            if old["kind"] != "file" && mall.is_some() {
                return Err(tell("`mall` is only for a source of the kind `file`."));
            }
            let (id, name) = (s(old, "id"), opt(args, "name"));
            Plan::now(move |app| {
                inquiries::inlet_edit(&app.db()?, &id, name.as_deref(), None, mall.as_deref())?;
                Ok(Done::new("Saved.", Value::Null))
            })
        }
        "address" => {
            if old["kind"] != "file" {
                return Err(tell("`url` is only for a source of the kind `file`."));
            }
            let (id, url) = (s(old, "id"), s(args, "url"));
            Plan::ask(say.t("card.inlet_url"), address(s(old, "name")), move |app| {
                inquiries::inlet_edit(&app.db()?, &id, None, Some(&url), None)?;
                Ok(Done::new("Saved.", Value::Null))
            })
        }
        "remove" => {
            let rows = vec![(say.t("card.inlet"), vec![s(old, "name")]), (say.t("card.note"), vec![say.t("inlets.remove_text")])];
            Plan::ask(say.t("card.inlet_remove"), rows, move |app| Ok(Done::new("Disconnected.", app.call("inquiries.inlet_remove", &json!({ "id": id }))?)))
        }
        _ => calls(if act == "on" { "On." } else { "Off." }, vec![("inquiries.inlet_on", json!({ "id": id, "on": act == "on" }))]),
    }
}

/// What shop_setup tells besides the rows of the screens.
pub fn more(d: &Desk, m: &Value) -> Value {
    let rules: Vec<Value> = m["rules"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(n, r)| {
            let value = if r["term"] == "channel" { json!(d.shop_name(&s(r, "value"))) } else { r["value"].clone() };
            let way = d.ways.iter().find(|w| r["way_id"] == json!(w.1.id)).map(|w| w.0.clone());
            json!({ "id": r["id"], "position": n + 1, "term": r["term"], "value": value, "way": way, "on": r["on"], "orders_30_days": r["hits"] })
        })
        .collect();
    let shown: Vec<&String> = m["fx"]["use"].as_object().into_iter().flatten().filter(|x| *x.1 == true).map(|x| x.0).collect();
    let favorites = if m["fav"].is_array() { m["fav"].clone() } else { json!(["orders", "buys", "asks"]) };
    json!({ "rules": rules, "shown": shown, "favorites": favorites })
}
