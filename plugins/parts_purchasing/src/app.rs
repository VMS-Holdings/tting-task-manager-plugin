//! What the plugin is made of. `call` is the whole list of what the screen can ask for.
use crate::{acts, answers, books, outside, tools};
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::serde_json::Value;
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Plugin, Table};

pub struct This;

const METHODS: &[&str] = &[
    "asked.mark",
    "cases.close",
    "cases.open",
    "columns.save",
    "compare",
    "compare.hide",
    "deliveries.confirm",
    "deliveries.count",
    "deliveries.delete",
    "deliveries.get",
    "deliveries.list",
    "deliveries.save",
    "deliveries.unconfirm",
    "export",
    "files.add",
    "files.delete",
    "files.kind",
    "files.open",
    "frame",
    "home",
    "import.check",
    "import.read",
    "import.run",
    "inventory.suggest",
    "letter",
    "orders.answer",
    "orders.approve",
    "orders.cancel",
    "orders.delete",
    "orders.elsewhere",
    "orders.finish",
    "orders.from_quotes",
    "orders.get",
    "orders.list",
    "orders.plan",
    "orders.revise",
    "orders.save",
    "orders.send",
    "orders.send_check",
    "orders.take",
    "part.delete",
    "part.get",
    "part.save",
    "places.delete",
    "places.save",
    "prefs.save",
    "prices",
    "progress.add",
    "progress.edit",
    "quote.get",
    "quote.save",
    "quotes.copy",
    "quotes.delete",
    "quotes.finish",
    "quotes.get",
    "quotes.list",
    "quotes.save",
    "quotes.send",
    "rates.fetch",
    "rates.set",
    "read",
    "recommend",
    "requests.approve",
    "requests.copy",
    "requests.delete",
    "requests.fill",
    "requests.get",
    "requests.list",
    "requests.return",
    "requests.save",
    "requests.submit",
    "requests.unapprove",
    "requests.withdraw",
    "rev",
    "sample.clear",
    "sample.count",
    "sample.load",
    "ships.delete",
    "ships.save",
    "stock.count",
    "stock.history",
    "stock.list",
    "stock.needs",
    "stock.set",
    "stock.use",
    "suppliers.delete",
    "suppliers.get",
    "suppliers.list",
    "suppliers.rate",
    "suppliers.save",
    "suppliers.unrate",
    "totals",
    "undo",
    "upload",
];

impl Plugin for This {
    fn id(&self) -> &'static str {
        "parts_purchasing"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        METHODS
    }

    fn call(&self, app: &App, method: &str, args: &Value) -> Rpc {
        if outside::METHODS.contains(&method) {
            outside::call(app, method, args)
        } else if books::READS.contains(&method) {
            books::run(&app.env(), &app.db()?, method, args)
        } else {
            app.write(|c| books::run(&app.env(), c, method, args))
        }
    }

    fn tools(&self) -> &'static [Tool] {
        tools::TOOLS
    }

    fn tool(&self, app: &App, name: &str, args: &Value) -> Rpc {
        answers::run(app, name, args)
    }

    fn edits(&self) -> &'static [Edit] {
        tools::EDITS
    }

    fn plan(&self, asked: &Asked) -> Out<Plan> {
        acts::plan(asked)
    }

    fn left_out(&self) -> &'static [(&'static str, &'static str)] {
        tools::LEFT_OUT
    }

    fn data(&self) -> &'static [Table] {
        tools::DATA
    }

    fn gives(&self) -> &'static [&'static str] {
        tools::GIVES
    }
}
