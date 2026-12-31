//! What the plugin is made of. `METHODS` is the whole list of what the screen can ask for.
use crate::cx::Cx;
use crate::{bills, edges, items, need, orders, owed, receipts, report, sample, start, stock, tools, undo, vendors};
use plugin_kit::rpc::{Out, Rpc, not_found, s};
use plugin_kit::serde_json::Value;
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Plugin, Table, Wants};
use std::sync::Arc;

pub struct This;

/// They only read.
const READS: &[&str] = &[
    "state", "rev", "widget", "orders.summary", "orders.list", "orders.calendar", "orders.get", "orders.prices", "orders.merge_plan", "catalog.get", "need.list",
    "need.info", "need.suggest", "need.forecast", "receipts.list", "receipts.get", "bills.summary", "bills.list", "bills.get", "bills.match", "owed.get", "vendors.list", "vendors.get",
    "items.list", "items.get", "report.get",
];

/// Each is one change in one transaction.
const WRITES: &[&str] = &[
    "orders.create", "orders.set", "orders.confirm", "orders.cancel", "orders.reopen", "orders.sent", "orders.ack", "orders.approve", "orders.reject", "orders.lock",
    "orders.copy", "orders.delete", "orders.merge", "lines.add", "lines.set", "lines.move", "lines.delete", "catalog.set", "catalog.add_all", "catalog.keep", "need.order", "rules.set",
    "rules.snooze", "receipts.set", "receipts.line", "receipts.complete", "receipts.close", "receipts.return", "bills.from_orders", "bills.create", "bills.set", "bills.line_add", "bills.line_set",
    "bills.line_delete", "bills.join", "bills.part", "bills.post", "bills.reopen", "bills.cancel", "bills.delete", "payments.add", "payments.set", "payments.delete", "vendors.save",
    "vendors.hide", "vendors.delete", "items.save", "items.hide", "items.delete", "prices.save", "prices.delete", "stock.use", "stock.count", "stock.set", "stock.delete", "note.add",
    "settings.set", "view.set", "undo", "sample.load", "sample.clear",
];

/// They need the app: its model, its files or another plugin.
const EDGES: &[&str] = &[
    "orders.mail", "orders.mail_ai", "file.take", "file.put", "file.save", "read.start", "read.table", "read.get", "read.list", "read.stop", "read.drop", "read.save", "inventory.items",
    "inventory.take", "people",
];

const fn joined<const N: usize>(parts: [&[&'static str]; 3]) -> [&'static str; N] {
    let mut out = [""; N];
    let (mut at, mut part) = (0, 0);
    while part < parts.len() {
        let mut i = 0;
        while i < parts[part].len() {
            out[at] = parts[part][i];
            at += 1;
            i += 1;
        }
        part += 1;
    }
    out
}
static METHODS: [&str; READS.len() + WRITES.len() + EDGES.len()] = joined([READS, WRITES, EDGES]);

/// A method of the storage, inside the transaction of whoever calls it.
pub fn run(cx: &Cx, method: &str, a: &Value) -> Rpc {
    let (group, name) = method.split_once('.').unwrap_or(("", method));
    match group {
        "orders" | "lines" | "catalog" => orders::call(cx, method, a),
        "need" | "rules" => need::call(cx, name, a),
        "receipts" => receipts::call(cx, name, a),
        "bills" | "payments" => bills::call(cx, method, a),
        "owed" => owed::call(cx, name, a),
        "vendors" | "prices" => vendors::call(cx, method, a),
        "items" => items::call(cx, name, a),
        "stock" => stock::call(cx, name, a),
        "report" => report::call(cx, name, a),
        "sample" => sample::call(cx, name, a),
        "" if name == "undo" => undo::take_back(cx, &s(a, "token")),
        _ => start::call(cx, method, a),
    }
}

/// Any method in a transaction of its own.
pub fn ask(app: &App, who: &'static str, method: &str, a: &Value) -> Rpc {
    let env = app.env();
    if WRITES.contains(&method) {
        app.write(|c| {
            let cx = Cx::new(c, &env, who);
            if !matches!(method, "view.set" | "settings.set" | "undo" | "sample.clear") {
                cx.fix_currency()?;
            }
            run(&cx, method, a)
        })
    } else if READS.contains(&method) {
        run(&Cx::new(&app.db()?, &env, who), method, a)
    } else if EDGES.contains(&method) {
        edges::call(app, who, method, a)
    } else {
        Err(not_found(method))
    }
}

impl Plugin for This {
    fn id(&self) -> &'static str {
        "purchase_management"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        &METHODS
    }

    fn call(&self, app: &App, method: &str, args: &Value) -> Rpc {
        ask(app, "me", method, args)
    }

    fn tools(&self) -> &'static [Tool] {
        tools::TOOLS
    }

    fn tool(&self, app: &App, name: &str, args: &Value) -> Rpc {
        tools::run(app, name, args)
    }

    fn edits(&self) -> &'static [Edit] {
        tools::EDITS
    }

    fn plan(&self, asked: &Asked) -> Out<Plan> {
        tools::plan(asked)
    }

    fn data(&self) -> &'static [Table] {
        tools::DATA
    }

    fn left_out(&self) -> &'static [(&'static str, &'static str)] {
        tools::LEFT_OUT
    }

    fn gives(&self) -> &'static [&'static str] {
        tools::GIVES
    }

    fn wants(&self) -> Wants {
        Wants { tick: true, ..Wants::default() }
    }

    fn started(&self, app: &Arc<App>) {
        edges::started(app);
    }

    fn heard(&self, app: &App, method: &str, _params: &Value) -> Rpc {
        if method == "tick" {
            start::tick(app)?;
        }
        Ok(Value::Null)
    }
}
