//! What the plugin is made of. `call` is the whole list of what the screen can ask for; the tools do the same through `Deed`.
use crate::change::{self, Change};
use crate::check::{GROUPS, Month};
use crate::close::{self, Seen};
use crate::link::{self, Pick};
use crate::rows::{Get, Row, load};
use crate::sheet::{self, Files};
use crate::words::Say;
use crate::{ai, columns, detail, figures, import, read, sample, save, tools};
use plugin_kit::rpc::{Out, Rpc, lock, not_found, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Asked, Edit, Plan, Tool, tell};
use plugin_kit::{App, Env, Plugin, Table, db};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct This {
    /// The organization (0: all) and the month the screen shows.
    last: Mutex<Option<(i64, String)>>,
    pub files: Arc<Files>,
}

pub fn orgs(c: &Connection) -> Out<Vec<Row>> {
    load(c, "orgs", "ORDER BY id", [])
}

impl This {
    fn month(&self, a: &Value) -> Out<String> {
        match s(a, "month") {
            m if m.is_empty() => Ok(lock(&self.last).as_ref().map_or_else(|| read::first_month(read::today()), |(_, m)| m.clone())),
            m if read::is_month(&m) => Ok(m),
            _ => Err(user("error.bad_month")),
        }
    }

    /// The organization that is meant, 0 for all, None when there is none yet.
    fn org(&self, orgs: &[Row], a: &Value) -> Option<i64> {
        let there = |id: &i64| *id == 0 || orgs.iter().any(|o| o.i("id") == *id);
        let last = || lock(&self.last).as_ref().map(|(org, _)| *org);
        match orgs {
            [] => None,
            [one] => Some(one.i("id")),
            _ => a["org"].as_i64().filter(there).or_else(|| last().filter(there)).or(Some(0)),
        }
    }

    /// One organization and the month, for everything that is about one.
    pub fn place(&self, c: &Connection, a: &Value) -> Out<(i64, String)> {
        let orgs = orgs(c)?;
        if a["org"].as_i64().is_some_and(|id| id != 0 && orgs.iter().all(|o| o.i("id") != id)) {
            return Err(user("error.gone"));
        }
        let org = self.org(&orgs, a).filter(|id| *id > 0).ok_or_else(|| user("error.choose_org"))?;
        Ok((org, self.month(a)?))
    }

    /// `keep`: the screen now shows this.
    pub fn state(&self, app: &App, c: &Connection, a: &Value, keep: bool) -> Rpc {
        let orgs = orgs(c)?;
        let (org, month) = (self.org(&orgs, a), self.month(a)?);
        if let Some(org) = org.filter(|_| keep) {
            *lock(&self.last) = Some((org, month.clone()));
        }
        let mut out = match org {
            Some(id) if id > 0 => close::overview(c, id, &month)?.0,
            _ => close::everyone(c, &orgs, &month)?,
        };
        if org.is_none() || org != Some(0) {
            out["table"] = Value::Null;
        }
        let tables = ["members", "share_entries", "bank_txs", "vouchers", "approvals", "card_payments", "projects", "allocations", "services", "reported", "months"];
        let any = tables.iter().map(|t| format!("EXISTS (SELECT 1 FROM {t})")).collect::<Vec<_>>().join(" OR ");
        let list: Vec<Value> = orgs.iter().map(|o| json!({ "id": o["id"], "rev": o["rev"], "name": o["name"], "owner": o["owner"], "sample": o["sample"] })).collect();
        for (k, v) in [
            ("rev", json!(db::rev(c)?)),
            ("today", json!(read::iso(read::today()))),
            ("month", json!(month)),
            ("orgs", json!(list)),
            ("org", json!(org)),
            ("empty", json!(db::count(c, &format!("SELECT NOT ({any})"), [])? == 1)),
            ("ai", json!(app.setting("ai") != false)),
            ("has_sample", json!(orgs.iter().any(|o| o.b("sample")))),
        ] {
            out[k] = v;
        }
        Ok(out)
    }

    fn read(&self, app: &App, method: &str, a: &Value) -> Rpc {
        let c = app.db()?;
        let env = app.env();
        let (org, month) = self.place(&c, a)?;
        look(&c, &env, org, &month, method, a)
    }
}

/// Everything that only reads one month of one organization.
pub fn look(c: &Connection, env: &Env, org: i64, month: &str, method: &str, a: &Value) -> Rpc {
    let say = Say::of(env);
    match method {
        "matched" => {
            let group = s(a, "group");
            if !GROUPS.contains(&group.as_str()) {
                return Err(tell(format!("`group` must be one of: {}", GROUPS.join(", "))));
            }
            close::matched(c, org, month, &group)
        }
        "issue" => detail::issue(c, &say, &Seen::load(c, org, month)?, &s(a, "key")),
        "tx.find" => detail::find_tx(c, &Month::load(c, org, month)?, &s(a, "key"), &s(a, "find")),
        "rows" => detail::rows(c, &Month::load(c, org, month)?, a),
        "copy.members" => detail::members_csv(c, &say, &Month::load(c, org, month)?, a),
        "figures" => close::figures_of(c, org, month),
        "evidence" => figures::evidence(c, org, &Seen::load(c, org, month)?.view["figures"], &s(a, "figure")),
        "log" => close::history(c, org, month, None, a["before"].as_i64()),
        "batches" => close::batches(c, org),
        "delete.check" => save::delete_check(c, org, a),
        _ => Err(not_found(method)),
    }
}

/// One thing a person or an assistant does to the data of one organization.
pub struct Deed {
    pub env: Env,
    pub files: Arc<Files>,
    /// me or ai.
    pub by: &'static str,
    pub org: i64,
    pub month: String,
}

impl Deed {
    pub fn run(&self, c: &Connection, method: &str, a: &Value) -> Rpc {
        let ch = Change::new(c, &self.env, self.by, self.org, &self.month);
        let id = |k: &str| a[k].as_i64().ok_or_else(|| user("error.gone"));
        match method {
            "link" => link::link(ch, &s(a, "kind"), id("row")?, a["row_rev"].as_i64(), &Pick::all(&a["txs"]), a["set_normal"] == true),
            "unlink" => link::unlink(ch, id("link")?),
            "stray.add" => link::add_entry(ch, id("tx")?, id("member")?),
            "voucher.add" => link::add_voucher(ch, id("tx")?, &a["values"]),
            "decide" => save::decide(ch, a),
            "sign" => save::sign(ch, a),
            "save" => save::save(ch, a),
            "delete" => save::delete(ch, a),
            "org.delete" => save::delete_org(c, id("org")?).map(|()| json!({ "removed": 1 })),
            "close" => close::close(ch, &s(a, "reason")),
            "reopen" => close::reopen(ch, &s(a, "reason")),
            "undo" => change::undo(c, &self.env, a["token"].as_str().unwrap_or_default()),
            "import.check" => Ok(self.checked(c, a)?.json()),
            "import.save" => import::save(ch, self.checked(c, a)?, &s(a, "name")),
            "import.undo" => import::undo(ch, id("batch")?),
            "sample.load" => sample::add(c, &self.env, self.by),
            "sample.clear" => sample::clear(c),
            _ => Err(not_found(method)),
        }
    }

    pub fn checked(&self, c: &Connection, a: &Value) -> Out<import::Checked> {
        let sheets = self.files.get(a["token"].as_str().unwrap_or_default())?;
        import::check(c, Say::of(&self.env), &sheets, self.org, &self.month, a)
    }
}

const fn t(name: &'static str, reads: &'static [&'static str], changes: &'static [&'static str]) -> Table {
    Table { name, reads, changes, why: "" }
}
const ROWS: &[&str] = &["month_rows", "month_issues"];

impl Plugin for This {
    fn id(&self) -> &'static str {
        "month_end_check"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        &[
            "state", "rev", "widget", "matched", "issue", "tx.find", "rows", "figures", "evidence", "log", "batches", "copy.members", "link", "unlink", "stray.add",
            "voucher.add", "decide", "sign", "save", "delete.check", "delete", "org.delete", "close", "reopen", "undo", "sample.load", "sample.clear", "import.read",
            "import.map", "import.check", "import.save", "import.undo", "ai.issue", "ai.report",
        ]
    }

    fn call(&self, app: &App, method: &str, a: &Value) -> Rpc {
        match method {
            "state" => self.state(app, &app.db()?, a, true),
            "rev" => Ok(json!({ "rev": db::rev(&app.db()?)? })),
            "widget" => {
                let c = app.db()?;
                let month = if a["month"].is_null() { read::first_month(read::today()) } else { self.month(a)? };
                close::widget(&c, &orgs(&c)?, &month)
            }
            "matched" | "issue" | "tx.find" | "rows" | "figures" | "evidence" | "log" | "batches" | "copy.members" | "delete.check" => self.read(app, method, a),
            "import.read" => {
                let (token, sheets) = self.files.put(sheet::read(&app.env().data, a)?);
                let list: Vec<Value> = sheets.iter().map(|s| json!({ "name": s.name, "rows": s.rows.len() })).collect();
                Ok(json!({ "token": token, "sheets": list, "sheet": 0 }))
            }
            "import.map" => columns::map(app, &self.files.get(a["token"].as_str().unwrap_or_default())?, a),
            "ai.issue" | "ai.report" => {
                let (org, month) = self.place(&app.db()?, a)?;
                if method == "ai.issue" { ai::issue(app, org, &month, &s(a, "key")) } else { ai::report(app, org, &month) }
            }
            _ if self.methods().contains(&method) => app.write(|c| {
                // These are about no organization yet, or about one they name themselves.
                let free = matches!(method, "sample.load" | "sample.clear" | "org.delete" | "undo") || (method == "save" && a["table"] == "orgs");
                let (org, month) = if free { (0, self.month(a)?) } else { self.place(c, a)? };
                Deed { env: app.env(), files: self.files.clone(), by: "me", org, month }.run(c, method, a)
            }).inspect(|out| {
                if method == "sample.load" {
                    *lock(&self.last) = Some((out["org"].as_i64().unwrap_or(0), out["month"].as_str().unwrap_or_default().to_string()));
                }
            }),
            _ => Err(not_found(method)),
        }
    }

    fn tools(&self) -> &'static [Tool] {
        tools::TOOLS
    }

    fn tool(&self, app: &App, name: &str, a: &Value) -> Rpc {
        tools::look(self, app, name, a).map_err(tools::english)
    }

    fn edits(&self) -> &'static [Edit] {
        tools::EDITS
    }

    fn plan(&self, asked: &Asked) -> Out<Plan> {
        tools::plan(self, asked).map_err(tools::english)
    }

    fn left_out(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("rev", "A counter the open screen looks at to draw again. It says nothing about the data."),
            ("widget", "The same counts as month_overview, for the card on the desktop."),
            ("undo", "Takes back what the person did a moment ago, by a token only their own screen has. The assistant changes the row back with its own tools."),
            ("copy.members", "Makes a file for the person to download. month_rows gives the same members."),
            ("import.read", "Reads a file the person chose. month_import takes the table as text."),
            ("import.map", "Guesses the columns for the window of the person. month_import does it with its preview."),
            ("ai.issue", "Asks the model for an opinion. The assistant forms its own from month_issues."),
            ("ai.report", "Asks the model for a text. The assistant writes its own from month_figures."),
        ]
    }

    fn data(&self) -> &'static [Table] {
        const DATA: &[Table] = &[
            t("orgs", &["month_overview"], &["month_edit_org", "month_sample"]),
            t("months", &["month_overview", "month_figures"], &["month_close", "month_sample"]),
            t("members", ROWS, &["month_edit_member", "month_import", "month_sample"]),
            t("share_entries", ROWS, &["month_edit_share", "month_import", "month_sample"]),
            t("bank_txs", ROWS, &["month_edit_transaction", "month_import", "month_sample"]),
            t("vouchers", ROWS, &["month_edit_voucher", "month_import", "month_sample"]),
            t("approvals", ROWS, &["month_edit_approval", "month_import", "month_sample"]),
            t("card_payments", ROWS, &["month_edit_card_payment", "month_import", "month_sample"]),
            t("projects", ROWS, &["month_edit_project", "month_import", "month_sample"]),
            t("allocations", ROWS, &["month_edit_allocation", "month_import", "month_sample"]),
            t("services", ROWS, &["month_edit_service", "month_import", "month_sample"]),
            t("reported", &["month_figures"], &["month_edit_reported", "month_sample"]),
            t("links", ROWS, &["month_link"]),
            t("corrections", ROWS, &[
                "month_edit_member", "month_edit_share", "month_edit_transaction", "month_edit_voucher", "month_edit_approval", "month_edit_card_payment", "month_edit_allocation", "month_edit_project",
                "month_edit_service", "month_edit_reported", "month_close",
            ]),
            t("decisions", &["month_issues"], &["month_decide"]),
            t("batches", &["month_log"], &["month_import"]),
            Table { name: "log", reads: &["month_log"], changes: &[], why: "Every change adds its own line. Nobody writes or deletes one." },
            Table { name: "undos", reads: &[], changes: &[], why: "The rows as they were before the last few changes, for the undo button right after one." },
            Table { name: "answers", reads: &[], changes: &[], why: "The last suggestions of the model, so that it is not asked twice about the same thing." },
            Table { name: "settings", reads: &[], changes: &[], why: "The language, the settings and a counter of changes, and the highest numbers deleted rows had, so that none is used again." },
        ];
        DATA
    }
}
