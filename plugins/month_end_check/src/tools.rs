//! What an assistant can do here. Each tool runs the same work as the screen; what decides about money, signatures or deleting
//! shows a card, made by trying the work out and taking it back.
use crate::app::{Deed, This, look as see};
use crate::change::is_closed;
use crate::columns;
use crate::rows::{self, Get, Kind, Names, Row, load, table};
use crate::save::{self, weighs};
use crate::words::Say;
use crate::{close, import, link, sheet};
use plugin_kit::App;
use plugin_kit::rpc::{Fault, Out, Rpc, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, Tool, done, tell};

const ORG: &str = "Id of the organization, from month_overview. Without it, the one open on the screen.";
const MONTH: &str = "YYYY-MM. Without it, the one open on the screen.";

fn props(more: Value) -> Value {
    let mut out = json!({ "org": { "type": "integer", "description": ORG }, "month": { "type": "string", "description": MONTH } });
    for (k, v) in more.as_object().into_iter().flatten() {
        out[k] = v.clone();
    }
    out
}

pub const TOOLS: &[Tool] = &[
    Tool {
        name: "month_overview",
        does: "The month-end check of a cooperative: its organizations, the four comparisons of a month (shares, spending, signatures, books) with their sums and states, and how many items are open, waiting or kept with a \
               reason. Amounts are whole won. `org: 0` gives one line per organization.",
        reads: true,
        props: || props(json!({})),
        need: &[],
        covers: &["state"],
    },
    Tool {
        name: "month_issues",
        does: "The items a person has to look at in a month. Without `key`, the list. With `key`, both sides of one item, its candidates and its history. With `key` and `find`, other bank transactions it could be \
               paired with. With `group`, what already fits. A deposit under another name is not a missed payment: say that it is not linked yet.",
        reads: true,
        props: || {
            props(json!({ "key": { "type": "string", "description": "The key of an item, such as share-5" }, "find": { "type": "string", "description": "Payer, memo or amount" },
                "group": { "type": "string", "enum": ["shares", "spending", "signs", "book"], "description": "Gives the rows that fit in this comparison" } }))
        },
        need: &[],
        covers: &["issue", "matched", "tx.find"],
    },
    Tool {
        name: "month_rows",
        does: "Rows of the data of a month with their `rev`, pairs and corrected values, 200 at a time. Members and projects belong to no month. card_payments come by approval code with what each project got (allocations).",
        reads: true,
        props: || {
            props(json!({ "table": { "type": "string", "enum": crate::detail::TABS }, "find": { "type": "string", "description": "Name, number or amount" },
                "filter": { "type": "string", "enum": ["all", "issue", "unlinked", "normal", "pending", "check", "waiting", "review", "approved", "unsigned", "cancelled"], "description": "issue and unlinked for shares, bank and vouchers; the status for members and approvals; unsigned and cancelled for services" },
                "offset": { "type": "integer" } }))
        },
        need: &["table"],
        covers: &["rows"],
    },
    Tool {
        name: "month_figures",
        does: "The figures of a month for reports, with what other documents say. With `figure`, the rows that make it: their sum is the figure. `people` counts persons and `visits` counts services, so never subtract \
               one from the other. A closed month gives the figures it was closed with.",
        reads: true,
        props: || props(json!({ "figure": { "type": "string", "description": "The id of a figure" } })),
        need: &[],
        covers: &["figures", "evidence"],
    },
    Tool {
        name: "month_log",
        does: "What was done in a month, by the person, by an assistant or automatically, 50 lines at a time, and the files that were brought in.",
        reads: true,
        props: || props(json!({ "before": { "type": "integer", "description": "Lines older than this id" } })),
        need: &[],
        covers: &["log", "batches"],
    },
];

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, asks: false, covers }
}
const fn asking(name: &'static str, does: &'static str, needs: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, asks: true, covers }
}

/// The tool that changes each kind of row, and its table.
const KINDS: [(&str, &str); 11] = [
    ("month_edit_org", "orgs"),
    ("month_edit_member", "members"),
    ("month_edit_share", "share_entries"),
    ("month_edit_transaction", "bank_txs"),
    ("month_edit_voucher", "vouchers"),
    ("month_edit_approval", "approvals"),
    ("month_edit_card_payment", "card_payments"),
    ("month_edit_allocation", "allocations"),
    ("month_edit_project", "projects"),
    ("month_edit_service", "services"),
    ("month_edit_reported", "reported"),
];

const ADD: Act = act("add", "Adds rows, 1 to 100 at a time.", &["org", "month", "rows"], &["save"]);
const EDIT: Act = act("edit", "Changes texts and choices. Refused when a figure, a pair, a signature or the month of a row would change: use `correct` then.", &["org", "month", "rows", "reason"], &["save"]);
const CORRECT: Act = asking("correct", "Changes any column, also what moves a figure or a pair. The old values are kept.", &["org", "month", "rows", "reason"], &["save"]);
const CHECK: Act = act("check", "Says how many pairs deleting would take apart and whether something else uses the rows.", &["org", "month", "ids"], &["delete.check"]);
const DELETE: Act = asking("delete", "Deletes rows and their pairs for good. The history stays.", &["org", "month", "ids"], &["delete"]);
const ROWS: &[Act] = &[ADD, EDIT, CORRECT, CHECK, DELETE];

/// The arguments of the tool of `KINDS[K]`.
fn kind_props<const K: usize>() -> Value {
    let (tool, name) = KINDS[K];
    let fields = rows::TABLES.iter().find(|t| t.name == name).map_or(&[][..], |t| t.fields);
    let mut columns = format!("Only the columns that change: {}.", fields.iter().map(|f| f.name).collect::<Vec<_>>().join(", "));
    for (kind, how) in [(Kind::Project, " `project` is an id or a name."), (Kind::Member, " `member` is a member number."), (Kind::Day, " Dates are YYYY-MM-DD."), (Kind::Minutes, " `minutes` is a number.")] {
        if fields.iter().any(|f| f.kind == kind) {
            columns += how;
        }
    }
    let mut out = json!({ "rows": { "type": "array", "items": { "type": "object", "properties": { "id": { "type": "integer", "description": "For a row that is there" },
            "rev": { "type": "integer", "description": "The rev you read, for a row that is there" }, "values": { "type": "object", "description": columns } }, "required": ["values"], "additionalProperties": false } },
        "reason": { "type": "string", "description": "Why the old value was wrong" }, "ids": { "type": "array", "items": { "type": "integer" } } });
    if matches!(tool, "month_edit_share" | "month_edit_voucher") {
        out["tx"] = json!({ "type": "integer", "description": "Id in bank_txs" });
        out["member"] = json!({ "type": "integer", "description": "Id in members" });
        out["values"] = json!({ "type": "object", "description": "Columns that differ from the draft made of the transaction: date, summary, debit, credit, amount, approval_no" });
    }
    props(out)
}

const fn kind<const K: usize>(does: &'static str, acts: &'static [Act]) -> Edit {
    Edit { name: KINDS[K].0, does, props: kind_props::<K>, acts }
}

pub const EDITS: &[Edit] = &[
    kind::<0>(
        "The organizations whose months are checked. month_overview with `org: 0` lists them.",
        &[
            act("add", "Adds organizations.", &["rows"], &["save"]),
            act("edit", "Changes the name or who is in charge.", &["rows"], &["save"]),
            asking("delete", "Deletes the organization `org` with all its data and its history, for good.", &["org"], &["org.delete"]),
        ],
    ),
    kind::<1>("The members of the cooperative. Read them with month_rows.", ROWS),
    kind::<2>(
        "The share ledger: what members paid in, got back or carried over. Read it with month_rows.",
        &[ADD, EDIT, CORRECT, CHECK, DELETE, asking("add_from_deposit", "Puts a deposit into the ledger of a member and pairs the two.", &["org", "month", "tx", "member"], &["stray.add"])],
    ),
    kind::<3>("The transactions of the bank account. Read them with month_rows. A whole statement goes through month_import.", ROWS),
    kind::<4>(
        "The vouchers of the books. Read them with month_rows.",
        &[ADD, EDIT, CORRECT, CHECK, DELETE, asking("add_from_transaction", "Makes a voucher for a transaction and pairs the two.", &["org", "month", "tx", "values"], &["voucher.add"])],
    ),
    kind::<5>("The approval documents for spending. Read them with month_rows.", ROWS),
    kind::<6>("The card payments. Read them with month_rows. What each project got of one is changed with month_edit_allocation.", ROWS),
    kind::<7>("What each project got of a card payment, by approval code. month_rows gives it with `card_payments`.", ROWS),
    kind::<8>("The projects and their budgets. Read them with month_rows.", ROWS),
    kind::<9>(
        "The records of services given. Read them with month_rows.",
        &[
            ADD,
            EDIT,
            CORRECT,
            CHECK,
            DELETE,
            asking("signed", "Records that the signature of these services was seen.", &["org", "month", "ids"], &["sign"]),
            asking("cancelled", "Marks these services as cancelled, so that they are not counted.", &["org", "month", "ids"], &["sign"]),
        ],
    ),
    kind::<10>("The values other documents give for a figure. Read them with month_figures.", ROWS),
    Edit {
        name: "month_link",
        does: "Pairs rows of the ledger with the bank. Look at the item with month_issues first.",
        props: || {
            props(json!({ "kind": { "type": "string", "enum": ["share", "book"], "description": "share: a payment of a member with a deposit. book: a voucher with a transaction" },
                "row": { "type": "integer", "description": "Id of the row in share_entries or vouchers" }, "row_rev": { "type": "integer" },
                "txs": { "type": "array", "items": { "type": "object", "properties": { "id": { "type": "integer" }, "rev": { "type": "integer" }, "amount": { "type": "integer", "description": "Only a part of it" } },
                    "required": ["id", "rev"], "additionalProperties": false } },
                "set_normal": { "type": "boolean", "description": "Also sets a member that waits for its payment to normal" }, "link": { "type": "integer", "description": "Id of the pair" } }))
        },
        acts: &[
            asking("link", "Pairs one row with one or more transactions.", &["org", "month", "kind", "row", "row_rev", "txs", "set_normal"], &["link"]),
            act("unlink", "Takes a pair apart. It is not made again by itself. To change a pair, do this and then link.", &["org", "month", "link"], &["unlink"]),
        ],
    },
    Edit {
        name: "month_decide",
        does: "Settles items without changing the data they are about.",
        props: || {
            props(json!({ "keys": { "type": "array", "items": { "type": "string" }, "description": "Keys of items" }, "text": { "type": "string", "description": "What was asked, or the reason" },
                "person": { "type": "string", "description": "Who is asked" } }))
        },
        acts: &[
            act("wait", "Sets items aside until somebody answers. Nothing is sent.", &["org", "month", "keys", "text", "person"], &["decide"]),
            act("reason", "Keeps a difference with its reason in `text`. The difference stays.", &["org", "month", "keys", "text"], &["decide"]),
            act("reopen", "Makes settled items open again.", &["org", "month", "keys"], &["decide"]),
        ],
    },
    Edit {
        name: "month_import",
        does: "Brings in a table a person gave you, such as the rows of a bank statement. Preview it, show the person what it says, then save the same thing.",
        props: || {
            props(json!({ "text": { "type": "string", "description": "The table with its heads, with commas or tabs between the cells" }, "token": { "type": "string", "description": "From the preview" },
                "kind": { "type": "string", "enum": columns::SHAPES.iter().map(|s| s.kind).collect::<Vec<_>>() }, "header": { "type": "integer", "description": "The line of the heads, from 0" },
                "columns": { "type": "object", "description": "Field by column number from 0, such as {\"0\": \"date\"}. Without it the heads are read" },
                "day_first": { "type": "boolean", "description": "Whether 5/12 is the 5th of December" }, "fixes": { "type": "object", "description": "By line, then by field: the text to read in its place" },
                "over": { "type": "array", "items": { "type": "integer" }, "description": "Lines in state `changed` whose new values replace the old" }, "name": { "type": "string", "description": "What the history calls it" },
                "batch": { "type": "integer", "description": "Id of the file in month_log" } }))
        },
        acts: &[
            act("preview", "Reads the table and says which lines are new, already there, changed or not readable. Saves nothing.", &["org", "month", "text", "token", "kind", "header", "columns", "day_first", "fixes", "over"], &["import.check"]),
            asking("save", "Saves the new lines of a preview. Give what the preview gave in `use`.", &["org", "month", "token", "kind", "header", "columns", "day_first", "fixes", "over", "name"], &["import.save"]),
            asking("undo", "Takes out every row a file brought in, for good.", &["org", "month", "batch"], &["import.undo"]),
        ],
    },
    Edit {
        name: "month_close",
        does: "The month itself: the balance the books give at its end, closing it and opening it again. A closed month keeps its figures and its data cannot be changed.",
        props: || {
            props(json!({ "reason": { "type": "string", "description": "Why items are left, why the month is opened, or why the balance was wrong" },
                "book_balance": { "type": ["integer", "null"], "description": "Whole won. null when it is not known" }, "month_rev": { "type": "integer", "description": "From month_figures" } }))
        },
        acts: &[
            asking("close", "Closes the month. With items left, `reason` must say why.", &["org", "month", "reason"], &["close"]),
            asking("reopen", "Opens a closed month again. `reason` is needed.", &["org", "month", "reason"], &["reopen"]),
            asking("balance", "Sets the month-end balance of the books.", &["org", "month", "book_balance", "month_rev", "reason"], &["save"]),
        ],
    },
    Edit {
        name: "month_sample",
        does: "Example data: two made-up organizations beside the person's own.",
        props: || json!({}),
        acts: &[
            act("load", "Adds them.", &[], &["sample.load"]),
            asking("clear", "Deletes them with everything in them.", &[], &["sample.clear"]),
        ],
    },
];

/// The errors of the screen as something an assistant can act on.
pub fn english(f: Fault) -> Fault {
    let Some(key) = f.1.strip_prefix("error.") else { return f };
    let text = match key {
        "nothing" => "Something needed is missing or empty. Check the arguments against the description.",
        "closed" => "The month is closed. Ask the person whether to open it again with month_close, then retry.",
        "storage" => "The data could not be read or saved on this computer. Nothing was changed. Try again.",
        "gone" => "There is no such row or item any more, or its rev is an older one. Read it again and use what you find.",
        "linked_elsewhere" => "It is already fully paired. Take the other pair apart with `unlink` first, if the person wants that.",
        "too_much" => "That is more than what is left of the transaction or of the row. Give a smaller `amount`.",
        "used" => "Other rows use it, so it cannot be deleted. Change its status, or delete those rows first.",
        "duplicate" => "Another row has the same number or name. Find it with month_rows and change that one.",
        "bad_date" => "A date could not be read. Write YYYY-MM-DD.",
        "bad_amount" => "An amount could not be read. Give a whole number of won below 1,000,000,000,000, above 0 where money moves.",
        "bad_month" => "A month could not be read. Write YYYY-MM.",
        "too_long" => "A text is too long. Shorten it.",
        "need_name" => "A name is needed.",
        "need_no" => "A number is needed.",
        "need_reason" => "A reason is needed. Ask the person for it.",
        "no_data" => "A month without any data cannot be closed.",
        "batch_closed" => "The file brought rows into a month that is closed. That month has to be opened first.",
        "file_type" => "The table could not be read. Give it as text in `text`.",
        "file_big" => "The table is larger than 10 MB. Split it.",
        "file_rows" => "The table has more than 10,000 rows. Split it.",
        "file_empty" => "There is no table in it. It needs a line of heads and rows below.",
        "file_gone" => "The preview is older than 30 minutes. Preview the table again.",
        "choose_org" => "There are several organizations. Give `org`, an id from month_overview. If there is none yet, add one with month_edit_org.",
        _ => "It did not work. Nothing was changed.",
    };
    tell(text)
}

// ---------- reading ----------
pub fn look(this: &This, app: &App, name: &str, a: &Value) -> Rpc {
    let c = app.db()?;
    let env = app.env();
    if name == "month_overview" {
        let mut v = this.state(app, &c, a, false)?;
        v.as_object_mut().map(|m| m.remove("issues"));
        let n = |k: &str| v["counts"][k].as_i64().unwrap_or(0);
        return done(format!("{}: {} open, {} waiting, {} kept with a reason.", v["month"].as_str().unwrap_or_default(), n("open"), n("waiting"), n("reason")), v);
    }
    let (org, month) = this.place(&c, a)?;
    let see = |method: &str| see(&c, &env, org, &month, method, a);
    match name {
        "month_issues" => {
            if !s(a, "group").is_empty() {
                return done("What fits in this comparison.", see("matched")?);
            }
            if s(a, "key").is_empty() {
                let (mut v, _) = close::overview(&c, org, &month)?;
                let n = v["counts"]["open"].as_i64().unwrap_or(0);
                v.as_object_mut().map(|m| m.remove("strip"));
                return done(format!("{month}: {n} open items."), v);
            }
            if a["find"].is_string() { done("Rows it could be paired with.", see("tx.find")?) } else { done("One item with both sides.", see("issue")?) }
        }
        "month_rows" => {
            let mut v = see("rows")?;
            // What is written about a person comes only with the item it is needed for.
            for r in v["rows"].as_array_mut().into_iter().flatten().filter(|_| a["table"] == "services") {
                r["has_journal"] = json!(r["journal"] != "");
                r.as_object_mut().map(|m| m.remove("journal"));
                if let Some(all) = r["corrections"].as_array_mut() {
                    all.retain(|x| x["field"] != "journal");
                }
            }
            done(format!("{} rows in all, from {}.", v["total"], v["offset"]), v)
        }
        "month_figures" => {
            if s(a, "figure").is_empty() { done(format!("The figures of {month}."), see("figures")?) } else { done("The rows of this figure and their sum.", see("evidence")?) }
        }
        _ => {
            let mut v = see("log")?;
            v["batches"] = see("batches")?["rows"].take();
            done(format!("What was done in {month}."), v)
        }
    }
}

// ---------- changing ----------
/// Does the work and takes it all back, for what it would answer.
fn attempt(c: &Connection, work: impl FnOnce() -> Rpc) -> Rpc {
    c.execute_batch("SAVEPOINT attempt")?;
    let out = work();
    c.execute_batch("ROLLBACK TO attempt; RELEASE attempt")?;
    out
}

/// Whether the work would make or loosen a pair: a name, a number or a memo can do that too.
fn parts(c: &Connection, org: i64, work: impl FnOnce() -> Rpc) -> Out<bool> {
    let pairs = || plugin_kit::db::all(c, "SELECT kind, row, tx, amount FROM links WHERE org = ?1 AND undone = 0 ORDER BY kind, row, tx", [org], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)));
    let before = pairs()?;
    let mut after = None;
    attempt(c, || {
        let out = work()?;
        after = Some(pairs()?);
        Ok(out)
    })?;
    Ok(after.is_some_and(|a| a != before))
}

type Lines = Vec<(String, String)>;

struct Card<'a> {
    c: &'a Connection,
    say: Say<'a>,
    deed: &'a Deed,
    names: Names,
    rows: Lines,
    /// Everything the work touches, as it is now.
    touched: Vec<Value>,
}

impl Card<'_> {
    fn add(&mut self, label: &str, value: String) {
        let label = self.say.t(&format!("card.{label}"), &[]);
        self.rows.push((label, value));
    }

    /// The first ten of a list, and how many more.
    fn list(&mut self, label: &str, all: Vec<String>) {
        let more = all.len().saturating_sub(10);
        for v in all.into_iter().take(10) {
            self.add(label, v);
        }
        if more > 0 {
            self.add(label, self.say.t("card.more", &[("n", self.say.n(more as i64))]));
        }
    }

    fn row(&mut self, table: &str, id: i64) -> Out<Row> {
        let r = rows::own(self.c, table, self.deed.org, id)?;
        self.touched.push(json!([table, r]));
        Ok(r)
    }

    fn text(&self, table: &str, r: &Row) -> String {
        let amount = r.oi("amount").map(|n| self.say.won(n));
        [Some(self.names.label(table, r)), amount, Some(r.s("date").to_string())].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
    }

    fn before_after(&self, before: String, after: String) -> String {
        self.say.t("card.before_after", &[("before", before), ("after", after)])
    }

    fn value(&self, table: &str, field: &str, v: &Value) -> String {
        let kind = rows::table(table).ok().and_then(|t| t.field(field)).map(|f| f.kind);
        let text = self.names.shown(table, field, v);
        match kind {
            _ if text.is_empty() => self.say.t("unit.empty", &[]),
            Some(Kind::Won(_) | Kind::WonOrNone(_)) => v.as_i64().map_or(text, |n| self.say.won(n)),
            Some(Kind::Number) => v.as_i64().map_or(text, |n| self.say.n(n)),
            Some(Kind::One(_)) => self.say.t(&format!("value.{text}"), &[]),
            Some(Kind::Flag) if field == "needs_sign" => self.say.t(&format!("fixed.{text}"), &[]),
            Some(Kind::Flag) => self.say.t(&format!("value.{text}"), &[]),
            _ => text,
        }
    }
}

fn plain(deed: Deed, method: &'static str, args: Value, said: &'static str) -> Plan {
    Plan::quiet(move |c| {
        let out = deed.run(c, method, &args).map_err(english)?;
        settled(&out)?;
        done(said, out)
    })
}

/// A save that found another value, or a deposit that is taken, changed nothing: for an assistant that is an error.
fn settled(out: &Value) -> Out<()> {
    if !out["conflict"].is_null() {
        return Err(tell(format!("The row is no longer what you read, so nothing was saved. It is now: {}", out["conflict"]["now"])));
    }
    if !out["taken"].is_null() {
        return Err(tell(format!("The transaction is already paired with {} {}. Nothing was changed.", out["taken"]["no"].as_str().unwrap_or_default(), out["taken"]["name"].as_str().unwrap_or_default())));
    }
    Ok(())
}

pub fn plan(this: &This, q: &Asked) -> Out<Plan> {
    let env = q.app.env();
    let mut args = q.args.clone();
    let mut to = (q.tool, q.action);
    if let Some((_, table)) = KINDS.iter().find(|(tool, _)| *tool == q.tool) {
        args["table"] = json!(table);
        to.0 = "rows";
    } else if to == ("month_close", "balance") {
        args["table"] = json!("months");
        args["rows"] = json!([{ "rev": args["month_rev"], "values": { "book_balance": args["book_balance"] } }]);
        to = ("rows", "correct");
    }
    let a = &args;
    // The first organization is made when there is none, and the examples belong to none.
    let free = q.tool == "month_sample" || a["table"] == "orgs";
    let (org, month) = if free { (a["org"].as_i64().unwrap_or(0), crate::read::first_month(crate::read::today())) } else { this.place(q.db, a)? };
    let deed = |org: i64, month: &str| Deed { env: env.clone(), files: this.files.clone(), by: "ai", org, month: month.into() };
    let mine = deed(org, &month);
    let args = args.clone();
    let quiet = |method, args, said| Ok(plain(deed(org, &month), method, args, said));
    match to {
        ("month_link", "unlink") => return quiet("unlink", args, "The pair is apart."),
        ("month_decide", "wait") => return quiet("decide", with(args, "state", "waiting"), "The items wait for an answer. Nothing was sent."),
        ("month_decide", "reason") => return quiet("decide", with(args, "state", "reason"), "The reason is kept. The difference stays."),
        ("month_decide", "reopen") => return quiet("decide", with(args, "state", "open"), "The items are open again."),
        ("rows", "add") => {
            if a["rows"].as_array().into_iter().flatten().any(|r| !r["id"].is_null()) {
                return Err(tell("`add` is for new rows, without an id. Use `edit` or `correct` for rows that are there."));
            }
            return quiet("save", args, "The rows are added.");
        }
        ("rows", "edit") => {
            held(q.db, org, a)?;
            let weighty = changes(q.db, org, &month, a)?.iter().any(|(_, _, field, ..)| weighs(&s(a, "table"), field));
            if weighty || parts(q.db, org, || mine.run(q.db, "save", a))? {
                return Err(tell("This changes a figure, a pair, a signature or the month a row counts in. Use `correct`, so that the person can approve it. Nothing was saved."));
            }
            return quiet("save", args, "The rows are changed.");
        }
        ("rows", "check") => {
            let mine = mine;
            return Ok(Plan::quiet(move |c| done("What deleting would do.", see(c, &mine.env, mine.org, &mine.month, "delete.check", &args).map_err(english)?)));
        }
        ("month_import", "preview") => return preview(this, q, mine),
        ("month_sample", "load") => return quiet("sample.load", args, "The example data is there."),
        _ => {}
    }

    let mut card = Card { c: q.db, say: Say { env: &env, lang: q.lang }, deed: &mine, names: Names::load(q.db, org)?, rows: vec![], touched: vec![json!([org, month])] };
    let (title, method, args, said) = fill(&mut card, q.db, to, args)?;
    let title = card.say.t(&format!("card.{title}"), &[]);
    let (rows, touched) = (card.rows, Value::Array(card.touched).to_string());
    Ok(Plan::card(title, rows, &touched, move |c| {
        let out = mine.run(c, method, &args).map_err(english)?;
        settled(&out)?;
        done(said, out)
    }))
}

fn with(mut a: Value, k: &str, v: &str) -> Value {
    a[k] = json!(v);
    a
}

/// The card of an action that asks: its title, the method that does it, and what to say after.
fn fill(card: &mut Card, c: &Connection, to: (&str, &str), mut a: Value) -> Out<(&'static str, &'static str, Value, &'static str)> {
    let (org, month) = (card.deed.org, card.deed.month.clone());
    let id = |a: &Value, k: &str| a[k].as_i64().ok_or_else(|| tell(format!("`{k}` is needed")));
    let found = match to {
        ("month_link", "link") => {
            let share = a["kind"] == "share";
            let (table, method) = (if share { "share_entries" } else { "vouchers" }, "link");
            let r = card.row(table, id(&a, "row")?)?;
            let before = if share { link::month_diff(c, org, r.s("month"))? } else { link::rest(c, "book", "row", &r)? };
            let after = attempt(c, || card.deed.run(c, method, &a))?;
            settled(&after)?;
            card.add(if share { "entry" } else { "voucher_row" }, card.text(table, &r));
            for t in a["txs"].as_array().into_iter().flatten() {
                let t = card.row("bank_txs", t["id"].as_i64().unwrap_or(0))?;
                card.add("tx", [card.text("bank_txs", &t), t.s("memo").to_string()].join(", "));
            }
            card.add("diff", card.before_after(card.say.won(before), card.say.won(after["diff"].as_i64().unwrap_or(0))));
            if share && a["set_normal"] == true {
                let m = card.row("members", r.i("member"))?;
                if m.s("status") == "pending" {
                    card.add("status", card.before_after(card.say.t("value.pending", &[]), card.say.t("value.normal", &[])));
                }
            }
            (if share { "link" } else { "pair" }, method, a, "They are paired.")
        }
        ("rows", "add_from_deposit") => {
            let (t, m) = (card.row("bank_txs", id(&a, "tx")?)?, card.row("members", id(&a, "member")?)?);
            let before = link::month_diff(c, org, &crate::read::month_of(t.s("date")))?;
            let after = attempt(c, || card.deed.run(c, "stray.add", &a))?;
            card.add("entry", card.names.label("members", &m));
            card.add("tx", card.text("bank_txs", &t));
            card.add("diff", card.before_after(card.say.won(before), card.say.won(after["diff"].as_i64().unwrap_or(0))));
            ("stray", "stray.add", a, "The payment is in the ledger and paired.")
        }
        ("rows", "add_from_transaction") => {
            let t = card.row("bank_txs", id(&a, "tx")?)?;
            attempt(c, || card.deed.run(c, "voucher.add", &a))?;
            let mut v = link::draft(&card.say, &t, link::rest(c, "book", "tx", &t)?);
            v.extend(save::fields("vouchers", &a["values"])?);
            card.add("tx", card.text("bank_txs", &t));
            card.add("voucher_row", card.text("vouchers", &v));
            let sides = [v.s("debit"), v.s("credit")].join(" / ");
            card.rows.push((format!("{} / {}", card.say.t("field.debit", &[]), card.say.t("field.credit", &[])), sides));
            ("voucher", "voucher.add", a, "The voucher is made and paired.")
        }
        ("rows", to @ ("signed" | "cancelled")) => {
            a["to"] = json!(to);
            attempt(c, || card.deed.run(c, "sign", &a))?;
            let mut all = vec![];
            for id in save::ids(&a)? {
                let r = card.row("services", id)?;
                all.push(format!("{}, {}", r.s("user_no"), r.s("date")));
            }
            card.add("count", card.say.t("unit.times", &[("n", card.say.n(all.len() as i64))]));
            card.list("rows", all);
            if to == "signed" { ("signed", "sign", a, "The signatures are recorded.") } else { ("cancelled", "sign", a, "The services are marked as cancelled.") }
        }
        ("rows", "correct") => {
            held(c, org, &a)?;
            let table = s(&a, "table");
            let out = attempt(c, || card.deed.run(c, "save", &a))?;
            settled(&out)?;
            let mut all = vec![];
            for (r, label, field, was, now) in changes(c, org, &month, &a)? {
                card.touched.push(json!([table, r]));
                let field_name = card.say.t(&format!("field.{}", columns::label(&table, &field)), &[]);
                let vars = [("row", label), ("field", field_name), ("was", card.value(&table, &field, &was)), ("now", card.value(&table, &field, &now))];
                all.push(card.say.t("card.change", &vars));
            }
            if all.is_empty() {
                return Err(tell("The rows already have these values. Nothing was changed."));
            }
            card.add("table", card.say.t(&format!("table.{table}"), &[]));
            card.list("changes", all);
            if !s(&a, "reason").is_empty() {
                card.add("reason", s(&a, "reason"));
            }
            ("save", "save", a, "The rows are corrected. The old values are kept.")
        }
        ("month_import", "save") => {
            let check = card.deed.checked(c, &a)?;
            let (added, over) = (check.news(), check.changes().count());
            if added + over == 0 {
                return Err(tell("There is no new line in it. Nothing was saved."));
            }
            card.touched.push(check.json());
            card.add("table", card.say.t(&format!("table.{}", if check.kind == "card_payments" { "card_only" } else { check.kind }), &[]));
            card.add("count", card.say.t("unit.rows", &[("n", card.say.n(added as i64))]));
            for (m, n) in check.months() {
                card.rows.push((card.say.month(&m), card.say.t("unit.rows", &[("n", card.say.n(n as i64))])));
            }
            if over > 0 {
                card.add("changes", card.say.t("unit.rows", &[("n", card.say.n(over as i64))]));
            }
            ("import", "import.save", a, "The lines are saved.")
        }
        ("rows", "delete") if a["table"] == "orgs" => {
            let o = rows::own(c, "orgs", org, id(&a, "org")?)?;
            everything(card, &o)?;
            ("org_delete", "org.delete", a, "The organization is deleted.")
        }
        ("rows", "delete") => {
            let table = s(&a, "table");
            attempt(c, || card.deed.run(c, "delete", &a))?;
            let links = save::delete_check(c, org, &a)?["links"].as_i64().unwrap_or(0);
            let mut all = vec![];
            for id in save::ids(&a)? {
                let r = card.row(&table, id)?;
                all.push(card.text(&table, &r));
            }
            card.touched.push(json!(links));
            card.add("table", card.say.t(&format!("table.{table}"), &[]));
            card.list("rows", all);
            card.add("links", card.say.n(links));
            card.rows.push((String::new(), card.say.t("card.forever_row", &[])));
            ("delete", "delete", a, "The rows are deleted.")
        }
        ("month_import", _) => {
            attempt(c, || card.deed.run(c, "import.undo", &a))?;
            let (b, links) = import::link_count(c, org, id(&a, "batch")?)?;
            let kind = b.s("kind").to_string();
            let revs = plugin_kit::db::all(c, &format!("SELECT id, rev FROM {} WHERE batch = ?1 ORDER BY id", table(&kind)?.name), [b.i("id")], |r| Ok(json!([r.get::<_, i64>(0)?, r.get::<_, i64>(1)?])))?;
            card.add("table", format!("{}, {}", card.say.t(&format!("table.{kind}"), &[]), b.s("file")));
            card.add("count", card.say.t("unit.rows", &[("n", card.say.n(revs.len() as i64))]));
            card.add("links", card.say.n(links as i64));
            card.touched.push(json!([b, links, revs]));
            card.rows.push((String::new(), card.say.t("card.forever_row", &[])));
            ("import_undo", "import.undo", a, "The rows of the file are taken out.")
        }
        ("month_close", "close") => {
            attempt(c, || card.deed.run(c, "close", &a))?;
            let seen = close::Seen::load(c, org, &month)?;
            let (open, waiting) = seen.left();
            card.org(org)?;
            card.add("month", card.say.month(&month));
            let figures = seen.figures();
            let one = |f: &Value| {
                let id = f["id"].as_str().unwrap_or_default();
                let name = card.say.t(&format!("figure.{}", id.split('.').next().unwrap_or_default()), &[("project", f["project"].as_str().unwrap_or_default().into())]);
                format!("{name} {}", card.say.figure(f["unit"].as_str().unwrap_or_default(), f["value"].as_i64()))
            };
            let some: Vec<String> = figures.iter().filter(|f| matches!(f["id"].as_str(), Some("shares_in" | "shares_fit" | "card_paid" | "shared" | "visits" | "signed" | "balance"))).map(one).collect();
            card.list("figures", some);
            card.add("open", card.say.t("unit.times", &[("n", card.say.n(open + waiting))]));
            if !s(&a, "reason").is_empty() {
                card.add("reason", s(&a, "reason"));
            }
            card.touched.push(seen.view.clone());
            ("close", "close", a, "The month is closed.")
        }
        ("month_close", _) => {
            attempt(c, || card.deed.run(c, "reopen", &a))?;
            card.org(org)?;
            card.add("month", card.say.month(&month));
            card.add("reason", s(&a, "reason"));
            card.touched.push(json!(is_closed(c, org, &month)?));
            ("reopen", "reopen", a, "The month is open again.")
        }
        ("month_sample", _) => {
            let all = load(c, "orgs", "WHERE sample = 1 ORDER BY id", [])?;
            if all.is_empty() {
                return Err(tell("There is no example data. Nothing was deleted."));
            }
            for o in &all {
                everything(card, o)?;
            }
            ("clear_sample", "sample.clear", a, "The example data is deleted.")
        }
        _ => return Err(tell(format!("unknown action: {}", to.1))),
    };
    Ok(found)
}

impl Card<'_> {
    fn org(&mut self, org: i64) -> Out<()> {
        let o = rows::own(self.c, "orgs", org, org)?;
        self.add("org", o.s("name").to_string());
        Ok(())
    }
}

/// An organization that would go, and how much is in it.
fn everything(card: &mut Card, o: &Row) -> Out<()> {
    let id = o.i("id");
    let mut sum = 0;
    for t in rows::TABLES.iter().filter(|t| t.name != "orgs") {
        let (n, revs) = plugin_kit::db::one(card.c, &format!("SELECT count(*), coalesce(sum(rev), 0) FROM {} WHERE org = ?1", t.name), [id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?.unwrap_or_default();
        card.touched.push(json!([t.name, n, revs]));
        sum += n;
    }
    card.touched.push(json!(o));
    card.add("org", o.s("name").to_string());
    card.add("count", card.say.t("unit.rows", &[("n", card.say.n(sum))]));
    if !card.rows.iter().any(|(label, _)| label.is_empty()) {
        card.rows.push((String::new(), card.say.t("card.forever", &[])));
    }
    Ok(())
}

/// Rows that are there must come with the rev the assistant read.
fn held(c: &Connection, org: i64, a: &Value) -> Out<()> {
    let table = s(a, "table");
    for r in a["rows"].as_array().into_iter().flatten() {
        if table != "months" && r["id"].is_null() {
            return Err(tell("Each row needs its `id`. Use `add` for new rows."));
        }
        if r["rev"].is_null() {
            let now = match r["id"].as_i64() {
                Some(id) => rows::own(c, rows::table(&table)?.name, if table == "orgs" { id } else { org }, id).map_or(Value::Null, |r| r["rev"].clone()),
                None => json!("month_rev of month_figures"),
            };
            return Err(tell(format!("Each row needs the `rev` you read, so that nobody's change is lost. Now it is {now}. Read the row first.")));
        }
    }
    Ok(())
}

type Changed = (Row, String, String, Value, Value);

/// Every column a save would change: the row, what it is called, the column, its value before and after.
fn changes(c: &Connection, org: i64, month: &str, a: &Value) -> Out<Vec<Changed>> {
    let t = table(&s(a, "table"))?;
    let names = Names::load(c, org)?;
    let mut out = vec![];
    for r in a["rows"].as_array().into_iter().flatten() {
        let was = match r["id"].as_i64() {
            Some(id) => rows::own(c, t.name, if t.name == "orgs" { id } else { org }, id)?,
            None => load(c, "months", "WHERE org = ?1 AND month = ?2", (org, month))?.pop().unwrap_or_else(|| rows::row(json!({ "month": month, "book_balance": null }))),
        };
        let mut patch = save::fields(t.name, &r["values"])?;
        if t.name == "vouchers" && let Some(dir) = save::side(Some(&was), &patch) {
            patch.insert("dir".into(), json!(dir));
        }
        for (field, mut now) in patch {
            let old = was.get(&field).cloned().unwrap_or(Value::Null);
            // A member comes as its number and a project as its name.
            if field == "member" {
                let id = names.members.iter().find(|(_, (no, _))| now == *no.as_str()).map(|(id, _)| *id);
                now = json!(id.or_else(|| r["values"]["member"].as_i64()));
            } else if field == "project" && let Some((id, _)) = names.projects.iter().find(|(_, name)| now == *name.as_str()) {
                now = json!(id);
            }
            if old != now {
                out.push((was.clone(), names.label(t.name, &was), field, old, now));
            }
        }
    }
    Ok(out)
}

/// Reads the table, finds its columns by the heads, and checks each line.
fn preview(this: &This, q: &Asked, deed: Deed) -> Out<Plan> {
    let mut a = q.args.clone();
    let token = match a["text"].as_str() {
        Some(_) => this.files.put(sheet::read(&q.app.env().data, &json!({ "text": a["text"] }))?).0,
        None => s(&a, "token"),
    };
    let sheets = this.files.get(&token)?;
    a["ai"] = json!(false);
    let map = columns::map(q.app, &sheets, &a)?;
    let mut chosen = Map::new();
    if let Some(given) = a["columns"].as_object() {
        chosen.extend(given.clone());
    } else {
        for c in map["columns"].as_array().into_iter().flatten().filter(|c| c["field"] != "" && c["field"] != "skip") {
            chosen.insert(c["at"].to_string(), c["field"].clone());
        }
    }
    let mut using = json!({ "token": token, "kind": map["kind"], "header": map["header"], "columns": chosen });
    for k in ["day_first", "fixes", "over"] {
        if !a[k].is_null() {
            using[k] = a[k].clone();
        }
    }
    Ok(Plan::quiet(move |c| {
        let mut out = deed.run(c, "import.check", &using).map_err(english)?;
        out["use"] = using;
        out["heads"] = map["columns"].clone();
        out["day_first"] = map["day_first"].clone();
        done(format!("{} new, {} already there, {} not readable. Nothing is saved yet.", out["new"], out["same"], out["unread"]), out)
    }))
}
