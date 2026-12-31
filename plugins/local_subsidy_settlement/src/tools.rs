//! What an assistant can do here: the same functions as the screen. What cannot be taken back shows a card first.
use crate::app::{self, Do, refusal};
use crate::store::{self, Book, date, gone, int, list};
use crate::xlsx::commas;
use crate::{bank, form, lines, project, report, review, sample, spend, undo};
use plugin_kit::rpc::{BAD_PARAMS, Fault, Out, Rpc, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, Tool, done, tell};
use plugin_kit::{App, Table, db, now_ms};

macro_rules! t {
    ($name:literal) => {
        concat!("local_subsidy_settlement_", $name)
    };
}

const FROM_EDITS: &[&str] = &[t!("edit_spending"), t!("sample")];

pub const DATA: &[Table] = &[
    Table { name: "projects", reads: &[t!("projects"), t!("review")], changes: &[t!("edit_project"), t!("edit_review"), t!("sample")], why: "" },
    Table { name: "categories", reads: &[t!("projects")], changes: &[t!("edit_project"), t!("edit_category")], why: "" },
    Table { name: "accounts", reads: &[t!("projects"), t!("bank_lines")], changes: &[t!("edit_project"), t!("edit_bank_line")], why: "" },
    Table { name: "lines", reads: &[t!("bank_lines")], changes: &[t!("edit_bank_line"), t!("suggest"), t!("sample")], why: "" },
    Table { name: "spendings", reads: &[t!("spendings")], changes: FROM_EDITS, why: "" },
    Table { name: "cancels", reads: &[t!("spendings")], changes: FROM_EDITS, why: "" },
    Table { name: "returns", reads: &[t!("returns")], changes: &[t!("edit_return")], why: "" },
    Table { name: "reasons", reads: &[t!("reasons")], changes: &[t!("edit_reason")], why: "" },
    Table { name: "forms", reads: &[t!("forms")], changes: &[t!("edit_form")], why: "" },
    Table { name: "bank_columns", reads: &[], changes: &[t!("edit_bank_line")], why: "Which column of a bank's file is which, remembered from the last import. `import` answers with the columns it used." },
    Table { name: "undo", reads: &[], changes: &[t!("edit_bank_line"), t!("edit_spending"), t!("edit_category"), t!("edit_return"), t!("edit_form")], why: "What a change replaced, for ten minutes, so that `undo` can put it back." },
];

// ---------- arguments ----------

fn day(what: &str) -> Value {
    json!({ "type": "string", "description": format!("{what}, YYYY-MM-DD") })
}

fn funds(what: &str) -> Value {
    json!({ "type": "array", "items": { "type": "integer", "minimum": 0 }, "minItems": 3, "maxItems": 3, "description": format!("{what}, in won: [province or metropolitan city, city/county/district, own share]") })
}

fn id(what: &str) -> Value {
    json!({ "type": "integer", "description": what })
}

fn word(what: &str) -> Value {
    json!({ "type": "string", "description": what })
}

fn flag(what: &str) -> Value {
    json!({ "type": "boolean", "description": what })
}

fn one_of(all: &[&str], what: &str) -> Value {
    json!({ "type": "string", "enum": all, "description": what })
}

fn rows(what: &str) -> Value {
    json!({ "type": "array", "items": { "type": "object", "properties": { "id": { "type": "integer" }, "rev": { "type": "integer" } }, "required": ["id", "rev"] }, "description": what })
}

fn project_id() -> Value {
    id("Id of the project, from the projects tool")
}

fn rev() -> Value {
    id("The `rev` it was read with")
}

fn offset() -> Value {
    json!({ "type": "integer", "minimum": 0, "description": "`next_offset` of the page before" })
}

fn token() -> Value {
    word("The `undo` text an earlier change answered with")
}

fn file(props: &mut Value, what: &str) {
    props["text"] = word(&format!("{what}, as text. Tables: one row a line, cells separated by tabs"));
    props["path"] = word("Instead of `text`: a file the app put into the plugin's data folder");
}

/// `text` or `path` as the screen would send a file.
fn file_of(a: &Value) -> Value {
    match a["path"].as_str() {
        Some(p) => json!({ "path": p, "name": p.rsplit(['/', '\\']).next() }),
        None => json!({ "text": a["text"].as_str().unwrap_or_default() }),
    }
}

/// An argument under the name a method knows it by.
fn with(a: &Value, names: &[(&str, &str)]) -> Value {
    let mut out = a.clone();
    if let Some(o) = out.as_object_mut() {
        o.remove("action");
        // All first: one name may be the old name of another.
        let taken: Vec<(&str, Option<Value>)> = names.iter().map(|(from, to)| (*to, o.remove(*from))).collect();
        for (to, v) in taken {
            if let Some(v) = v {
                o.insert(to.to_string(), v);
            }
        }
    }
    out
}

fn part_props() -> Value {
    json!({ "id": id("Of one that is there already"), "rev": rev(), "date": day("The day it was spent; the day of the bank line when left out"), "text": word("What it was for"), "party": word("Who was paid"),
        "pay": one_of(&["card", "transfer", "other"], "How"), "number": word("Number of the payment document"), "category": id("Id of the category"), "amount": funds("Amount"),
        "total": id("Instead of `amount`: the whole amount in won, divided by the budget rate of the category"), "denied": funds("Part the city did not accept"), "opinion": word("Its reason") })
}

// ---------- the tools ----------

pub const TOOLS: &[Tool] = &[
    Tool {
        name: t!("projects"),
        does: "Lists the local subsidy projects. With `project`: its details, amounts granted, bank accounts with their balance, budget categories with what is spent and left, what is still to check, and counts.",
        reads: true,
        props: || json!({ "project": project_id() }),
        need: &[],
        covers: &["state"],
    },
    Tool {
        name: t!("bank_lines"),
        does: "Finds bank lines of a project, and spendings not paid from the bank yet (key e<id>). `kind` says what a line is, `none` is undecided; `guess` is a suggestion nobody took yet; `gap` is an amount missing between the balances before it; `left` is not in the books yet. 200 at a time.",
        reads: true,
        props: || json!({ "project": project_id(), "show": one_of(&["all", "todo", "unpaid", "cancel"], "todo: undecided, unpaid: only in the books, cancel: with a cancelled spending"), "account": id("Id of an account"), "category": id("Id of a category"),
            "from": day("First day"), "to": day("Last day"), "min": id("Smallest amount"), "max": id("Largest amount"), "q": word("Words in the memo, the name, the text or the note"), "only": json!({ "type": "array", "items": { "type": "string" }, "description": "Only these keys" }), "offset": offset() }),
        need: &["project"],
        covers: &["lines"],
    },
    Tool {
        name: t!("spendings"),
        does: "Finds spendings in the books, with amounts by fund, what was cancelled and what the city did not accept. 200 at a time. With `key`: one row with all its spendings and refunds. With `match_line`: which spendings an outgoing bank line may have paid, or which one an incoming line may be a refund of.",
        reads: true,
        props: || json!({ "project": project_id(), "show": one_of(&["all", "unpaid", "cancelled", "denied"], "unpaid: no bank line paid it yet"), "category": id("Id of a category"), "from": day("First day"), "to": day("Last day"), "q": word("Words in the text, the name, the number or the category"),
            "key": word("Key of a row of the bank lines tool"), "match_line": id("Id of a bank line"), "offset": offset() }),
        need: &["project"],
        covers: &["spendings", "detail", "matches", "unpaid"],
    },
    Tool {
        name: t!("review"),
        does: "Checks a project before its settlement: `bank` compares the balance with the settlement and explains the difference by groups, `funds` granted and spent by fund, `own` whether the own share was met, `categories` budget and spending, `returns` interest and income, `back` what to give back by two methods, `checks` what is still open. It does not say whether a cost is allowed.",
        reads: true,
        props: || json!({ "project": project_id() }),
        need: &["project"],
        covers: &["review"],
    },
    Tool {
        name: t!("returns"),
        does: "Reads interest, income and refunded VAT of a project, and how each is divided among the funds. `split` is null while somebody has to divide it.",
        reads: true,
        props: || json!({ "project": project_id() }),
        need: &["project"],
        covers: &[],
    },
    Tool {
        name: t!("reasons"),
        does: "Reads why money is left, by category and fund (1 province, 2 city, 3 own). `to_fill` marks a text with a gap the user has to fill.",
        reads: true,
        props: || json!({ "project": project_id() }),
        need: &["project"],
        covers: &[],
    },
    Tool {
        name: t!("forms"),
        does: "Lists the settlement forms the user added. With `form`: its sheets, columns and which data goes into each.",
        reads: true,
        props: || json!({ "form": id("Id of a form") }),
        need: &[],
        covers: &["form.get"],
    },
    Tool {
        name: t!("report"),
        does: "Shows the settlement report of a project as text tables. With `export`, makes an Excel file of the report or of the review instead.",
        reads: false,
        props: || json!({ "project": project_id(), "form": word("legal (default), funds, category, or own:<id> for a form the user added"), "offset": offset(), "export": one_of(&["report", "review"], "Make this Excel file"),
            "sheets": json!({ "type": "array", "items": { "type": "object" }, "description": "Instead of `form`: sheets as the forms tool gives them, to try a form without keeping it" }) }),
        need: &["project"],
        covers: &["report", "form.preview", "report.export"],
    },
    Tool {
        name: t!("read_grant"),
        does: "Reads a letter that grants a subsidy: name, period, amounts by fund and budget categories, each with the words it was read from. `lump` is an amount whose fund the letter does not say: ask the user. Keeps nothing; save with edit_project.",
        reads: true,
        props: || {
            let mut p = json!({ "project": id("Optional: a project to compare with"), "ai": flag("Also ask the model; false reads by fixed words only") });
            file(&mut p, "The letter");
            p
        },
        need: &[],
        covers: &["grant.read"],
    },
    Tool {
        name: t!("suggest"),
        does: "Asks the model. `lines`: puts suggestions on up to 40 undecided bank lines; nothing counts until it is taken with edit_bank_line. Call again with `after` = `next` for more. `reason`: drafts why money is left in one category and fund, without saving it.",
        reads: false,
        props: || json!({ "project": project_id(), "what": one_of(&["lines", "reason"], "What to suggest"), "after": id("`next` of the call before"), "category": id("For reason: id of the category"), "fund": id("For reason: 1 province, 2 city, 3 own share") }),
        need: &["project", "what"],
        covers: &["suggest", "reason.draft"],
    },
    Tool {
        name: t!("dates"),
        does: "Report deadlines of the projects between two days, the earliest first, up to 500. Sample projects are left out.",
        reads: true,
        props: || json!({ "from": day("First day"), "to": day("Last day") }),
        need: &["from", "to"],
        covers: &[],
    },
];

const UNDO: &str = "Takes back a change made in the last ten minutes, when nothing changed after it.";

pub const EDITS: &[Edit] = &[
    Edit {
        name: t!("edit_project"),
        does: "Changes local subsidy projects. In `change`, what is left out stays.",
        props: || json!({ "project": project_id(), "rev": rev(), "name": word("Name of the project"), "region": word("Optional: the province, city or county that grants"), "year": id("Optional: fiscal year"), "start": day("Optional: first day; empty clears it"), "end": day("Optional: last day; empty clears it"),
            "org": word("Optional: the organisation that carries it out"), "escrow": flag("Optional: the subsidy is kept in an account of the city (escrow) beside the organisation's own"), "national": one_of(&["none", "yes", "unknown"], "Optional: is national money part of it"), "contract": one_of(&["subsidy", "consign"], "Optional: subsidy, or work entrusted by the city"),
            "grant": funds("Optional: amount granted"), "categories": json!({ "type": "array", "items": { "type": "object", "properties": { "name": { "type": "string" }, "budget": funds("Budget") }, "required": ["name", "budget"] }, "description": "Optional: budget categories" }) }),
        acts: &[
            Act { name: "add", does: "Makes a project.", needs: &["name", "region", "year", "start", "end", "org", "escrow", "national", "contract", "grant", "categories"], asks: false, covers: &["project.save"] },
            Act { name: "change", does: "Changes its details or the amounts granted.", needs: &["project", "rev", "name", "region", "year", "start", "end", "org", "escrow", "national", "contract", "grant"], asks: false, covers: &["project.save"] },
            Act { name: "delete", does: "Deletes a project with its bank lines, spendings and reasons for good.", needs: &["project"], asks: true, covers: &["project.delete"] },
        ],
    },
    Edit {
        name: t!("edit_category"),
        does: "Changes the budget categories of a project. The projects tool reads them.",
        props: || json!({ "project": project_id(), "category": id("Id of the category"), "rev": rev(), "name": word("Name, for `change` optional"), "budget": funds("Optional: budget"), "categories": json!({ "type": "array", "items": { "type": "integer" }, "description": "All category ids of the project in their new order" }),
            "move_to": id("Optional: id of the category its spendings go to; needed when it has any"), "token": token() }),
        acts: &[
            Act { name: "add", does: "Adds one.", needs: &["project", "name", "budget"], asks: false, covers: &[] },
            Act { name: "change", does: "Changes its name or budget.", needs: &["category", "rev", "name", "budget"], asks: false, covers: &[] },
            Act { name: "order", does: "Puts them in another order.", needs: &["project", "categories"], asks: false, covers: &[] },
            Act { name: "delete", does: "Removes one and moves its spendings.", needs: &["category", "rev", "move_to"], asks: false, covers: &["category.delete"] },
            Act { name: "undo", does: UNDO, needs: &["token"], asks: false, covers: &["undo"] },
        ],
    },
    Edit {
        name: t!("edit_bank_line"),
        does: "Changes bank lines and the balance of an account. Kinds for money in: grant, own, interest, refund, vat, income, move, unrelated. For money out: spend, interest (tax on it), giveback, move, unrelated. none is undecided.",
        props: || {
            let mut p = json!({ "project": project_id(), "account": id("Id of the account; for `add` and `import` optional, the organisation's own when left out"), "line": id("Id of the line"), "rev": rev(), "date": day("Day"), "memo": word("Optional: memo"), "party": word("Optional: the other side"),
                "note": word("Optional: note of the user"), "side": one_of(&["in", "out"], "Money in or out"), "amount": id("Amount in won"), "balance": json!({ "type": ["integer", "null"], "description": "Balance in won. For `add` optional; for `balance`, null uses the last line's" }), "sheet": word("Optional: name of the sheet"),
                "header": id("Optional: which row, counted from 0, holds the titles; -1 for none"), "roles": json!({ "type": "array", "items": one_of(&["", "date", "time", "memo", "party", "in", "out", "amount", "side", "balance"], "Role"), "description": "Optional: what each column is" }),
                "preview": flag("Optional: only say what would be added"), "rows": rows("Lines by id and rev; for `take` optional, all suggestions when left out"), "kind": word("What the lines are"), "spend": flag("Optional: also take suggestions of spendings, which puts them into the books"), "token": token() });
            file(&mut p, "Rows of a bank statement with their titles");
            p
        },
        acts: &[
            Act { name: "add", does: "Adds one line.", needs: &["project", "account", "date", "memo", "party", "side", "amount", "balance"], asks: false, covers: &["line.add"] },
            Act { name: "import", does: "Adds the lines of a statement, leaving out those that are there already. Give `text` or `path`.", needs: &["project", "account", "text", "path", "sheet", "header", "roles", "preview"], asks: false, covers: &["bank.read", "bank.save"] },
            Act { name: "change", does: "Changes the day, memo, name or note.", needs: &["line", "rev", "date", "memo", "party", "note"], asks: false, covers: &["line.save"] },
            Act { name: "kind", does: "Says what lines are. Spendings linked to a line that becomes something else stay as unpaid.", needs: &["rows", "kind"], asks: false, covers: &["lines.kind"] },
            Act { name: "take", does: "Takes suggestions.", needs: &["project", "rows", "spend"], asks: false, covers: &["lines.take"] },
            Act { name: "drop", does: "Throws suggestions away.", needs: &["rows"], asks: false, covers: &["lines.drop"] },
            Act { name: "balance", does: "Sets the balance of an account by hand; `date` is optional.", needs: &["account", "rev", "balance", "date"], asks: false, covers: &["account.balance"] },
            Act { name: "delete", does: "Removes lines. Their spendings stay as unpaid.", needs: &["rows"], asks: false, covers: &["lines.delete"] },
            Act { name: "undo", does: UNDO, needs: &["token"], asks: false, covers: &["undo"] },
        ],
    },
    Edit {
        name: t!("edit_spending"),
        does: "Changes the books: what was spent, from which funds, and how it goes with the bank. The parts of a bank line must add up to its amount.",
        props: || {
            let mut part = part_props();
            part["spending"] = id("For `refund`: id of the spending that was refunded");
            json!({ "project": project_id(), "line": id("Id of the bank line; for `save` optional, without it the spending is not paid yet"), "line_rev": id("The `rev` of that line, needed with `line`"), "parts": json!({ "type": "array", "items": { "type": "object", "properties": part }, "description": "For `save` text, party, pay, category and amount or total; for `refund` spending and amount. They replace what the line had. Keep the id and rev of those that stay" }),
                "rows": rows("Bank lines by id and rev"), "category": id("Id of the category"), "spendings": rows("Spendings by id and rev"), "spending": id("Id of the spending"), "spending_rev": id("The `rev` of the spending"), "rev": rev(), "cancel": id("Id of what was cancelled; for `cancel` optional, to change it"), "date": day("Day it was cancelled"),
                "amount": funds("Amount"), "opinion": word("Optional: what the city said"), "token": token() })
        },
        acts: &[
            Act { name: "save", does: "Puts a bank line into the books in one or more parts, or one spending without a line.", needs: &["project", "line", "line_rev", "parts"], asks: false, covers: &["spend.save", "split"] },
            Act { name: "category", does: "Puts whole outgoing lines under one category, divided by its budget rate.", needs: &["rows", "category"], asks: false, covers: &["lines.category"] },
            Act { name: "link", does: "Says which unpaid spendings a bank line paid, such as a card bill.", needs: &["line", "line_rev", "spendings"], asks: false, covers: &["spend.link"] },
            Act { name: "unlink", does: "Takes a spending off its bank line.", needs: &["spending", "rev"], asks: false, covers: &["spend.unlink"] },
            Act { name: "refund", does: "Says which spendings an incoming line refunded.", needs: &["line", "line_rev", "parts"], asks: false, covers: &["refund.save"] },
            Act { name: "cancel", does: "Notes a cancelled amount that has not come back to the bank yet. `rev` goes with `cancel`.", needs: &["spending", "spending_rev", "date", "amount", "cancel", "rev"], asks: false, covers: &["cancel.save"] },
            Act { name: "cancel_delete", does: "Removes a cancelled amount.", needs: &["cancel", "rev"], asks: false, covers: &["cancel.delete"] },
            Act { name: "deny", does: "Notes the part the city did not accept; zeros remove it.", needs: &["spending", "rev", "amount", "opinion"], asks: false, covers: &["deny.save"] },
            Act { name: "delete", does: "Removes a spending with what was cancelled of it.", needs: &["spending", "rev"], asks: false, covers: &["spend.delete"] },
            Act { name: "undo", does: UNDO, needs: &["token"], asks: false, covers: &["undo"] },
        ],
    },
    Edit {
        name: t!("edit_review"),
        does: "Changes how the money to give back is worked out.",
        props: || json!({ "project": project_id(), "rev": id("The `rev` of the project"), "method": one_of(&["", "simple", "ratio"], "Optional: simple is granted minus spent, ratio also keeps the planned share of own money, empty follows the suggestion"), "floor10": flag("Optional: leave out less than 10 won of interest"), "memo": word("Optional: note on a difference that is not explained") }),
        acts: &[Act { name: "set", does: "Changes what is given.", needs: &["project", "rev", "method", "floor10", "memo"], asks: false, covers: &["review.set"] }],
    },
    Edit {
        name: t!("edit_return"),
        does: "Changes interest, income and refunded VAT and how they are divided.",
        props: || json!({ "project": project_id(), "kind": one_of(&review::RETURNS, "Which"), "rev": id("Its `rev`, when it is there already"), "amount": json!({ "type": ["integer", "null"], "description": "Amount in won; null or left out uses the sum of the bank lines" }), "split": funds("Optional: how it is divided; by the share of each fund when left out"),
            "reason": word("Where it came from; needed for income"), "reinvested": flag("Optional, for income: it was spent on the project again with the city's consent"), "token": token() }),
        acts: &[
            Act { name: "save", does: "Sets one.", needs: &["project", "kind", "rev", "amount", "split", "reason", "reinvested"], asks: false, covers: &["return.save"] },
            Act { name: "delete", does: "Removes one.", needs: &["project", "kind", "rev"], asks: false, covers: &["return.delete"] },
            Act { name: "undo", does: UNDO, needs: &["token"], asks: false, covers: &["undo"] },
        ],
    },
    Edit {
        name: t!("edit_reason"),
        does: "Changes why money is left in a category.",
        props: || json!({ "category": id("Id of the category"), "fund": id("1 province, 2 city, 3 own share"), "text": word("The reason in Korean, only what the user said or confirmed; empty removes it"), "rev": id("The `rev` it was read with, 0 when there was none") }),
        acts: &[Act { name: "save", does: "Sets the reason of one category and fund.", needs: &["category", "fund", "text", "rev"], asks: false, covers: &["reason.save"] }],
    },
    Edit {
        name: t!("edit_form"),
        does: "Changes the settlement forms of the user's own city.",
        props: || {
            let mut p = json!({ "form": id("Id of the form"), "rev": rev(), "name": word("Name of the form"), "sheet": word("Optional: name of the sheet to read"), "at": id("Optional: which of its sheets, counted from 0"), "unit": one_of(&form::UNITS, "Optional: what one row stands for"),
                "maps": json!({ "type": "array", "items": { "type": "string" }, "description": format!("The data for each column in order, empty for none. spending: {}. category: {}. fund: {}", form::maps("spending").join(" "), form::maps("category").join(" "), form::maps("fund").join(" ")) }), "token": token() });
            file(&mut p, "The empty table of the form with its titles");
            p
        },
        acts: &[
            Act { name: "add", does: "Adds a form from its table and guesses the columns. Give `text` or `path`.", needs: &["name", "text", "path", "sheet"], asks: false, covers: &["form.read", "form.save"] },
            Act { name: "map", does: "Says which data goes into each column.", needs: &["form", "rev", "at", "unit", "maps"], asks: false, covers: &["form.save"] },
            Act { name: "rename", does: "Changes its name.", needs: &["form", "rev", "name"], asks: false, covers: &["form.save"] },
            Act { name: "delete", does: "Removes it.", needs: &["form", "rev"], asks: false, covers: &["form.delete"] },
            Act { name: "undo", does: UNDO, needs: &["token"], asks: false, covers: &["undo"] },
        ],
    },
    Edit {
        name: t!("sample"),
        does: "The made-up sample project.",
        props: || json!({}),
        acts: &[
            Act { name: "load", does: "Adds it, when it is not there.", needs: &[], asks: false, covers: &["sample.load"] },
            Act { name: "clear", does: "Deletes it with everything changed in it.", needs: &[], asks: true, covers: &["sample.clear"] },
        ],
    },
];

// ---------- what went wrong, for an assistant ----------

/// A message of the screen in English. An assistant has to know what to do next, so it is told that as well.
fn english(key: &str, vars: &Value) -> String {
    let n = |k: &str| commas(vars[k].as_i64().unwrap_or(0));
    match key {
        "error.no_project" => "There is no such project. Read the projects tool.".into(),
        "error.name" => "`name` must have 1 to 120 characters.".into(),
        "error.same_name" => "A category of this name is there already.".into(),
        "error.year" => "`year` must be from 2000 to 2100.".into(),
        "error.date" => "Days must be real and written YYYY-MM-DD.".into(),
        "error.period" => "`end` must not be before `start`.".into(),
        "error.amount" => "Amounts are whole won from 0 to 999,999,999,999.".into(),
        "error.no_amount" => "The amount must be at least 1 won.".into(),
        "error.too_long" => format!("The text is too long: at most {} characters.", n("max")),
        "error.wrong_side" => "This kind does not fit the way the money went. Money in and money out have different kinds.".into(),
        "error.no_category" => "Give ids of categories of this project; the projects tool lists them.".into(),
        "error.category_used" => format!("{} spendings use this category. Give `move_to`, the id of another category.", n("n")),
        "error.sum_line" => format!("The parts must add up to the amount of the bank line; they are {} won off.", n("amount")),
        "error.over_line" => format!("This is {} won more than the bank line.", n("amount")),
        "error.over_spending" => format!("This is {} won more than is left of the spending in one of its funds.", n("amount")),
        "error.sum_split" => format!("`split` must add up to the amount; it is {} won off.", n("amount")),
        "error.escrow_own" => "Interest of the escrow account goes only to the two public funds; the third part must be 0.".into(),
        "error.need_reason" => "Income needs a `reason`: ask the user where it came from.".into(),
        "error.escrow_lines" => "The escrow account still has bank lines. Remove them before turning `escrow` off.".into(),
        "error.no_rate" => "The category has no budget and the project no grant, so it cannot be divided. Give the amount of each fund.".into(),
        "error.nothing" => "There is nothing to work with: give the text, the file or the rows.".into(),
        "error.too_big" => "The file is over 10 MB.".into(),
        "error.too_many" => "There are more than 20,000 rows.".into(),
        "error.locked_file" => "The file has a password. Ask the user to remove it or to paste the table.".into(),
        "error.unknown_file" => "This file cannot be read. It must be an Excel or CSV file in the plugin's data folder, or give `text`.".into(),
        "error.no_table" => "No table with a row of titles was found.".into(),
        "error.need_columns" => "The columns are not clear. Give `roles`: at least date and an amount, or in and out.".into(),
        "error.undo_gone" => "It cannot be taken back any more: ten minutes have passed or it was taken back already.".into(),
        "error.undo_changed" => "It cannot be taken back: something changed after it.".into(),
        "return.negative" => "The amount is below 0, so it cannot be divided. Look at the bank lines of this kind.".into(),
        "return.no_grant" => "The project has no amounts granted, so there is no share to divide by. Give `split`, or set `grant` first.".into(),
        "error.storage" => "It could not be saved on this computer. Try again.".into(),
        _ => "It did not work. Nothing was changed; try again.".into(),
    }
}

pub fn explain(f: Fault) -> Fault {
    if let Some(v) = refusal(&f) {
        return tell(if v["conflict"].is_object() {
            format!("It was changed after you read it, so nothing was done. Look at what it is now, and call again with its `rev`: {}", v["conflict"]["now"])
        } else if v["refused"].is_object() {
            let field = v["refused"]["field"].as_str().map_or(String::new(), |x| format!(" (at `{x}`)"));
            format!("Nothing was done. {}{field}", english(&s(&v["refused"], "key"), &v["refused"]["vars"]))
        } else {
            "It is not there any more, so nothing was done. Read the list again for the ids there are.".into()
        });
    }
    if f.0 == BAD_PARAMS {
        return tell(format!("Nothing was done: {}", f.1));
    }
    if f.1.starts_with("error.") || f.1.starts_with("return.") { tell(english(&f.1, &Value::Null)) } else { f }
}

// ---------- reading ----------

pub fn run(app: &App, name: &str, a: &Value) -> Rpc {
    read(app, name.strip_prefix("local_subsidy_settlement_").unwrap_or(name), a).map_err(explain)
}

fn paged(mut v: Value, rows: &str, a: &Value) -> Value {
    let end = a["offset"].as_u64().unwrap_or(0).saturating_add(list(&v, rows).len() as u64);
    v["next_offset"] = if v["more"] == true { json!(end) } else { Value::Null };
    if let Some(o) = v.as_object_mut() {
        o.remove("more");
    }
    v
}

fn as_text(cells: &Value) -> String {
    let cell = |c: &Value| match c {
        Value::Null => String::new(),
        Value::String(t) => t.replace(['\t', '\n', '\r'], " "),
        n => n.as_i64().map_or(n.to_string(), commas),
    };
    cells.as_array().map_or(String::new(), |x| x.iter().map(cell).collect::<Vec<_>>().join("\t"))
}

/// A report with its tables as text: one line a row, cells separated by tabs.
fn report_text(v: &Value, offset: u64) -> Value {
    let mut next = None;
    let tables: Vec<Value> = list(v, "tables")
        .iter()
        .map(|t| {
            let head = list(t, "head").iter().map(|r| as_text(&json!(r.as_array().into_iter().flatten().map(|h| h["t"].clone()).collect::<Vec<_>>())));
            let rows = list(t, "rows");
            if t["more"] == true {
                next = Some(offset.saturating_add(rows.len() as u64));
            }
            let text: Vec<String> = head.chain(rows.iter().map(|r| as_text(&r["cells"]))).collect();
            json!({ "title": t["title"], "unit": t["unit"], "to_fill_by_hand": t["blank"], "text": text.join("\n") })
        })
        .collect();
    json!({ "title": v["title"], "budget_differs_from_grant": v["mismatch"], "no_spendings": v["empty"], "tables": tables, "next_offset": next })
}

fn read(app: &App, name: &str, a: &Value) -> Rpc {
    let env = app.env();
    match name {
        "projects" => {
            let c = app.db()?;
            let asked = a["project"].as_i64();
            if let Some(id) = asked {
                store::project(&c, id)?;
            }
            let mut v = project::state(&c, &env, a)?;
            let n = list(&v, "projects").len();
            if asked.is_none() {
                return done(format!("{n} projects"), json!({ "projects": v["projects"], "opened_last": v["project"]["id"], "today": v["today"] }));
            }
            for k in ["projects", "forms", "rev"] {
                v[k].take();
                v.as_object_mut().and_then(|o| o.remove(k));
            }
            done(format!("Project {}", s(&v["project"], "name")), v)
        }
        "bank_lines" => {
            let c = app.db()?;
            let mut v = paged(lines::read(&c, &env, a)?, "rows", a);
            v["accounts"] = json!(project::accounts(&Book::load(&c, int(a, "project")?)?));
            done(format!("{} of {} lines", list(&v, "rows").len(), v["total"]), v)
        }
        "spendings" => {
            if a["match_line"].is_i64() {
                let v = app::run(app, "matches", &json!({ "project": a["project"], "line": a["match_line"] }))?;
                return done(format!("{} suggestions", list(&v, "items").len()), v);
            }
            let c = app.db()?;
            if a["key"].is_string() {
                return done("One row", lines::detail(&c, &env, a)?);
            }
            let v = spend::find(&c, a)?;
            done(format!("{} of {} spendings", list(&v, "spendings").len(), v["total"]), v)
        }
        "review" => {
            let v = review::read(&app.db()?, &env, a)?;
            let diff = v["bank"]["diff"].as_i64().map_or("cannot be compared with the bank yet".into(), |d| format!("bank and settlement differ by {} won", commas(d)));
            let left = v["back"]["left"].as_i64().map_or("to give back: not certain yet".into(), |d| format!("to give back: {} won", commas(d)));
            done(format!("{diff}; {left}; {} things to check", list(&v, "checks").len()), v)
        }
        "returns" => {
            let v = review::read(&app.db()?, &env, a)?;
            done("Interest, income and VAT", json!({ "returns": v["returns"], "own_part": v["back"]["own_part"] }))
        }
        "reasons" => {
            let v = review::all_reasons(&app.db()?, int(a, "project")?)?;
            done(format!("{} rows with money left or a reason", list(&v, "reasons").len()), v)
        }
        "forms" => {
            let c = app.db()?;
            if a["form"].is_i64() {
                return done("One form", form::get(&c, &env, &json!({ "id": a["form"] }))?);
            }
            let all = db::all(&c, "SELECT id, rev, name FROM forms ORDER BY id", [], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "rev": r.get::<_, i64>(1)?, "name": r.get::<_, String>(2)? })))?;
            done(format!("{} forms", all.len()), json!({ "forms": all }))
        }
        "report" => {
            let c = app.db()?;
            if let Some(what) = a["export"].as_str() {
                let v = report::export(&c, &env, &json!({ "project": a["project"], "what": what, "form": a["form"] }))?;
                return Ok(json!({ "summary": format!("Made {}", s(&v, "name")), "result": { "name": v["name"] }, "files": [v["file"]] }));
            }
            let v = if a["sheets"].is_array() { report::preview(&c, &env, a)? } else { report::read(&c, &env, a)? };
            done(s(&v, "title"), report_text(&v, a["offset"].as_u64().unwrap_or(0)))
        }
        "read_grant" => {
            let mut v = app::run(app, "grant.read", &json!({ "project": a["project"], "file": file_of(a), "ai": a["ai"].as_bool().unwrap_or(true) }))?;
            if let Some(o) = v.as_object_mut() {
                o.remove("text");
                o.remove("ok");
            }
            done(format!("Read {} fields and {} categories. Show them to the user before saving.", list(&v, "fields").len(), list(&v, "categories").len()), v)
        }
        "suggest" => match a["what"].as_str() {
            Some("lines") => {
                let v = app::run(app, "suggest", a)?;
                done(format!("{} of {} lines have a suggestion, {} failed, {} are left", v["got"], v["asked"], v["failed"], v["left"]), v)
            }
            Some("reason") => {
                let v = app::run(app, "reason.draft", a)?;
                if v["failed"] == true {
                    return Err(tell("The model gave no usable draft. Try again, or ask the user for the reason."));
                }
                done("A draft. Ask the user to fill the gaps marked [확인: …], then save it with edit_reason.", json!({ "text": v["text"] }))
            }
            _ => Err(tell("`what` must be lines or reason")),
        },
        "dates" => dates(&app.db()?, a),
        _ => Err(tell(format!("unknown tool: {name}"))),
    }
}

fn dates(c: &Connection, a: &Value) -> Rpc {
    let (from, to) = (date(a, "from")?, date(a, "to")?);
    let mut all: Vec<(String, i64, String)> = store::projects(c)?
        .into_iter()
        .filter(|p| !p.sample)
        .filter_map(|p| Some((project::due(&p)?.to_string(), p.id, p.name)))
        .filter(|x| x.0 >= from && x.0 <= to)
        .collect();
    all.sort();
    let dates: Vec<Value> = all.iter().take(500).map(|(on, id, name)| json!({ "id": format!("report_due:{id}"), "kind": "report_due", "date": on, "title": name })).collect();
    done(format!("{} report deadlines", all.len()), json!({ "dates": dates, "more": all.len() > dates.len() }))
}

// ---------- changing ----------

/// Everything of a project a card speaks for, so that a change after it stops the deletion.
fn print_of(c: &Connection, id: i64) -> Out<Vec<i64>> {
    let mut out = vec![id, store::project(c, id)?.rev];
    for from in [
        "accounts WHERE project = ?1",
        "categories WHERE project = ?1",
        "spendings WHERE project = ?1",
        "returns WHERE project = ?1",
        "lines WHERE account IN (SELECT id FROM accounts WHERE project = ?1)",
        "cancels WHERE spending IN (SELECT id FROM spendings WHERE project = ?1)",
        "reasons WHERE category IN (SELECT id FROM categories WHERE project = ?1)",
    ] {
        let [n, revs, last] = db::one(c, &format!("SELECT count(*), coalesce(sum(rev), 0), coalesce(max(rowid), 0) FROM {from}"), [id], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?]))?.unwrap_or([0; 3]);
        out.extend([n, revs, last]);
    }
    Ok(out)
}

fn card(a: &Asked, title: &str, ids: &[i64], note: &str, work: impl FnOnce(&Connection) -> Rpc + 'static) -> Out<Plan> {
    let (mut rows, mut touches) = (vec![], vec![]);
    for id in ids {
        let [n, spent, reasons] = project::size(a.db, *id)?;
        rows.push((a.t("card.project", &[]), store::project(a.db, *id)?.name));
        rows.extend([("card.lines", n), ("card.spendings", spent), ("card.reasons", reasons)].map(|(k, n)| (a.t(k, &[]), n.to_string())));
        touches.push(print_of(a.db, *id)?);
    }
    rows.push((a.t("card.note", &[]), format!("{} {}", a.t("card.no_undo", &[]), if note.is_empty() { String::new() } else { a.t(note, &[]) }).trim().to_string()));
    Ok(Plan::card(a.t(title, &[]), rows, &touches, move |c| work(c).map_err(explain)))
}

pub fn plan(a: &Asked) -> Out<Plan> {
    let (tool, action) = (a.tool.strip_prefix("local_subsidy_settlement_").unwrap_or(a.tool).to_string(), a.action.to_string());
    match (tool.as_str(), action.as_str()) {
        ("edit_project", "delete") => {
            let id = int(a.args, "project").map_err(explain)?;
            return card(a, "card.delete_project", &[id], "", move |c| {
                project::wipe(c, id)?;
                done("The project is deleted.", json!({ "deleted": id }))
            })
            .map_err(explain);
        }
        ("sample", "clear") => {
            let ids = sample::all(a.db)?;
            if ids.is_empty() {
                return Err(tell("There is no sample project."));
            }
            let env = a.app.env();
            return card(a, "card.clear_sample", &ids, "card.sample_note", move |c| done("The sample project is deleted.", sample::clear(c, &env, &Value::Null)?)).map_err(explain);
        }
        _ => {}
    }
    let (env, args) = (a.app.env(), a.args.clone());
    Ok(Plan::quiet(move |c| {
        let v = change(c, &env, &tool, &action, &args).map_err(explain)?;
        done(said(&action, &v), v)
    }))
}

fn said(action: &str, v: &Value) -> String {
    let what = match action {
        "undo" => return "It is as it was before.".into(),
        "import" if v["new"].is_i64() => format!("Would add {} lines; {} are there already, {} cannot be read. Nothing was added.", v["new"], v["same"], v["bad_n"]),
        "import" => format!("Added {} lines; {} were there already, {} could not be read.", v["added"], v["same"], v["bad"]),
        "kind" | "take" | "drop" | "category" => format!("{} lines changed.", v["n"]),
        "delete" | "cancel_delete" => "Deleted.".into(),
        "load" => "The sample project is there.".into(),
        _ => "Saved.".into(),
    };
    if v["undo"].is_string() { format!("{what} It can be taken back for ten minutes with action `undo` and `token` = the `undo` text.") } else { what }
}

fn change(c: &Connection, env: &plugin_kit::Env, tool: &str, action: &str, a: &Value) -> Rpc {
    if action == "undo" {
        return undo::undo(c, &s(a, "token"), now_ms());
    }
    let (run, args): (Do, Value) = match (tool, action) {
        ("edit_project", "add") => {
            let mut fields = with(a, &[]);
            let categories = fields["categories"].take();
            (project::save, json!({ "fields": present(&fields, &["categories"]), "categories": categories }))
        }
        ("edit_project", "change") => (project::save, json!({ "id": int(a, "project")?, "rev": a["rev"], "fields": present(a, &["action", "project", "rev", "categories"]) })),
        ("edit_category", "delete") => (project::delete_category, with(a, &[("category", "id")])),
        ("edit_category", _) => return project::edit_category(c, env, action, a),
        ("edit_bank_line", "add") => (bank::add, a.clone()),
        ("edit_bank_line", "import") => {
            let mut args = with(a, &[]);
            args["file"] = file_of(a);
            (if a["preview"] == true { bank::read } else { bank::save }, args)
        }
        ("edit_bank_line", "change") => (lines::save, with(a, &[("line", "id")])),
        ("edit_bank_line", "kind") => (lines::kind, a.clone()),
        ("edit_bank_line", "take") => (lines::take, a.clone()),
        ("edit_bank_line", "drop") => (lines::drop, a.clone()),
        ("edit_bank_line", "delete") => (lines::delete, a.clone()),
        ("edit_bank_line", "balance") => {
            // Left out is not the same as null here: null throws away what was typed.
            if a.get("balance").is_none() {
                return Err(store::bad("balance"));
            }
            (bank::set_balance, with(a, &[("account", "id")]))
        }
        ("edit_spending", "save") => {
            let mut args = a.clone();
            for part in args["parts"].as_array_mut().into_iter().flatten().filter(|p| p["amount"].is_null() && p["total"].is_i64()) {
                let split = project::split(c, env, &json!({ "project": a["project"], "category": part["category"], "amount": part["total"], "by": "budget" }))?;
                if split["amount"].is_null() {
                    return Err(store::refuse_at("total", split["why"].as_str().unwrap_or("error.no_rate"), json!({})));
                }
                part["amount"] = split["amount"].clone();
            }
            (spend::save, args)
        }
        ("edit_spending", "category") => (lines::category, a.clone()),
        ("edit_spending", "link") => (spend::link, a.clone()),
        ("edit_spending", "unlink") => (spend::unlink, with(a, &[("spending", "id")])),
        ("edit_spending", "refund") => (spend::refund, a.clone()),
        ("edit_spending", "cancel") => (spend::cancel, with(a, &[("cancel", "id")])),
        ("edit_spending", "cancel_delete") => (spend::delete_cancel, with(a, &[("cancel", "id")])),
        ("edit_spending", "deny") => (spend::deny, a.clone()),
        ("edit_spending", "delete") => (spend::delete, with(a, &[("spending", "id")])),
        ("edit_review", "set") => (review::set, a.clone()),
        ("edit_return", "save") => (review::save_return, a.clone()),
        ("edit_return", "delete") => (review::delete_return, a.clone()),
        ("edit_reason", "save") => (review::save_reason, a.clone()),
        ("edit_form", "add") => {
            let mut args = with(a, &[]);
            args["file"] = file_of(a);
            let sheet = form::read(env, &args)?.sheet.json();
            let mut v = form::save(c, env, &json!({ "name": a["name"], "sheets": [sheet] }))?;
            v["columns"] = sheet["columns"].clone();
            v["unit"] = sheet["unit"].clone();
            return Ok(v);
        }
        ("edit_form", "map" | "rename") => {
            let old = form::load(c, int(a, "form")?)?;
            let mut sheets: Vec<Value> = old.sheets.iter().map(form::Sheet::json).collect();
            if action == "map" {
                let sheet = sheets.get_mut(a["at"].as_u64().unwrap_or(0) as usize).ok_or_else(gone)?;
                let maps = list(a, "maps");
                if let Some(u) = a["unit"].as_str() {
                    sheet["unit"] = json!(u);
                }
                let known = form::maps(sheet["unit"].as_str().unwrap_or_default());
                let columns = sheet["columns"].as_array_mut().ok_or_else(gone)?;
                if maps.len() != columns.len() {
                    return Err(tell(format!("`maps` must have one entry for each of the {} columns. Nothing was done.", columns.len())));
                }
                if let Some(m) = maps.iter().find(|m| *m != "" && !m.as_str().is_some_and(|m| known.contains(&m))) {
                    return Err(tell(format!("{m} does not go into a form of this unit. It must be empty or one of: {}. Nothing was done.", known.join(", "))));
                }
                for (column, m) in columns.iter_mut().zip(maps) {
                    column["map"] = m.clone();
                }
            }
            let title = if action == "rename" { a["name"].clone() } else { json!(old.name) };
            (form::save, json!({ "id": old.id, "rev": a["rev"], "name": title, "sheets": sheets }))
        }
        ("edit_form", "delete") => (form::delete, with(a, &[("form", "id")])),
        ("sample", "load") => (sample::load, Value::Null),
        _ => return Err(tell(format!("unknown action: {action}"))),
    };
    run(c, env, &args)
}

/// The arguments that were given, without some.
fn present(a: &Value, without: &[&str]) -> Value {
    let kept: Map<String, Value> = a.as_object().into_iter().flatten().filter(|(k, v)| !v.is_null() && !without.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
    Value::Object(kept)
}
