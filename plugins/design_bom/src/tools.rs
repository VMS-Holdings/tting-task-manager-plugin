//! What an assistant can do here: the same work as the screen, by part number and in plain English. What locks, releases or removes
//! something shows a card first.
use crate::app::{Cx, route};
use crate::model::{self, id, lot_name, rows};
use crate::{ai, docs, sheet};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use plugin_kit::rpc::{Fault, Out, Rpc, USER_ERROR, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, from_str, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, Tool, done, tell};
use plugin_kit::{App, Env, db};

const OVERVIEW: &str = "design_bom_overview";
const FIND: &str = "design_bom_find";
const READ_ITEM: &str = "design_bom_read_item";
const COMPARE: &str = "design_bom_compare";
const SAVE_ITEM: &str = "design_bom_save_item";
const EDIT_BOM: &str = "design_bom_edit_bom";
const DRAWINGS: &str = "design_bom_edit_drawings";
const READ_CHANGE: &str = "design_bom_read_change";
const SAVE_CHANGE: &str = "design_bom_save_change";
const SAVE_LOT: &str = "design_bom_save_lot";
const SAVE_SUPPLIER: &str = "design_bom_save_supplier";
const SAVE_DELIVERY: &str = "design_bom_save_delivery";
const EXPORT: &str = "design_bom_export";

/// Lines of one card.
const NAMED: usize = 12;
/// What one part of an upload may hold.
const PART: usize = 1_000_000;
const SHOWN: i64 = 50;

const ITEM: &str = "Part number such as 100-00002, the customer's or maker's number, the exact name, or the id.";
const CHANGE: &str = "Number such as ECO-00003, or the id.";
const LOT: &str = "Number such as LOT-00002, or the id.";
const SUPPLIER: &str = "Name or id.";
const VERSION: &str = "A released version such as B. The newest one when left out.";
const DAY: &str = "YYYY-MM-DD.";
const SENDS: &str = "Nothing is sent: the user sends the files and the message, and this only keeps the record.";

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

/// A text the screen would cut off after `top` characters.
fn short(about: &str, top: usize) -> Value {
    json!({ "type": "string", "maxLength": top, "description": about })
}

fn any(about: &str) -> Value {
    json!({ "type": ["string", "integer"], "description": about })
}

fn amount(about: &str) -> Value {
    json!({ "type": ["string", "number"], "description": about })
}

fn on(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

fn whole(about: &str) -> Value {
    json!({ "type": "integer", "description": about })
}

fn one_of(all: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": all, "description": about })
}

fn list(items: Value, about: &str) -> Value {
    json!({ "type": "array", "items": items, "description": about })
}

fn object(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn file() -> Value {
    let mut v = object(
        json!({ "name": text("File name with its ending."), "path": text("A file the app put into this plugin's data folder. No other folder can be read."),
            "content_base64": text("The content itself, for a small file."), "text": text("The content of a text file such as SVG or DXF.") }),
        &["name"],
    );
    v["description"] = json!("A file: `name` and one of `path`, `content_base64` or `text`. A path elsewhere on the computer cannot be read here: ask the user to attach the file, or give its content.");
    v
}

const CATEGORIES: [&str; 9] = ["product", "assembly", "made", "bought", "electric", "fastener", "raw", "other", "doc"];
const STATUSES: [&str; 4] = ["design", "proto", "prod", "old"];

pub const TOOLS: &[Tool] = &[
    Tool {
        name: OVERVIEW,
        does: "What needs attention: lots that run with an old version, suppliers who did not confirm (late first), changes waiting for approval, deliveries to send, versions that start within 7 days, and what happened last. `sample` marks made-up data.",
        reads: true,
        props: || json!({}),
        need: &[],
        covers: &["state"],
    },
    Tool {
        name: FIND,
        does: "Finds items (products, assemblies, parts, drawings), change orders, lots, suppliers, deliveries, or `confirmations`: which supplier confirmed which version of which item. `all` looks for `query` everywhere. With `ref` it gives one lot or one delivery in full, such as the parts inside a lot and their versions. With `item` and `supplier`, `confirmations` gives everything sent and answered between the two.",
        reads: true,
        props: || {
            json!({
                "what": one_of(&["all", "items", "changes", "lots", "suppliers", "deliveries", "confirmations"], "Where to look."),
                "query": text("Words in a number, a name or a label."), "ref": any("A lot (LOT-00002 or id) or the id of a delivery."),
                "kind": one_of(&["product", "assembly", "part", "doc", "eco", "mco", "dco"], "Of items or of change orders."),
                "status": one_of(&STATUSES, "Of items: design, prototype, production, scrapped."), "changed": on("Items with edits since their last release."),
                "state": one_of(&["draft", "open", "closed", "wait", "run", "done", "ready", "sent"], "Changes: draft, open (waiting for approval), closed. Lots: wait, run, done. Deliveries: ready (not sent), sent, done (all confirmed)."),
                "result": one_of(&["none", "approved", "rejected", "withdrawn"], "Of change orders."), "old_only": on("Lots that run with an old version."),
                "item": any(ITEM), "supplier": any(SUPPLIER), "need_only": on("Confirmations: only what still needs an answer."),
                "limit": whole("50 when left out."), "offset": whole("To read on after the first ones."),
            })
        },
        need: &["what"],
        covers: &["search", "items.list", "changes.list", "lots.list", "lots.get", "suppliers.list", "suppliers.board", "suppliers.pair", "deliveries.list", "deliveries.get"],
    },
    Tool {
        name: READ_ITEM,
        does: "One item: its fields, which version is in use now and from which day or lot the next one is, its drawings, and what may be done with it. `show` adds more. With `version` or `history_id` it is read as it was then.",
        reads: true,
        props: || {
            json!({
                "item": any(ITEM),
                "show": list(one_of(&["bom", "bom_total", "used_in", "lots", "history", "files"], ""), "`bom`: the parts on every level. `bom_total`: how many of each part at the lowest level. `used_in`: what holds it. `history`: every edit and release, with ids. `files`: the files of a drawing."),
                "version": any("A released version such as A."), "history_id": whole("A row of `history`."),
            })
        },
        need: &["item"],
        covers: &["items.get", "bom.tree", "bom.rollup", "items.used", "items.history", "docs.files"],
    },
    Tool {
        name: COMPARE,
        does: "Compares 2 to 5 versions, of one item or of different items: fields, drawings, and the BOM one level deep.",
        reads: true,
        props: || {
            let one = object(json!({ "item": any(ITEM), "version": any("A released version. The item as it is now when left out."), "history_id": whole("A row of the history instead.") }), &["item"]);
            json!({ "versions": list(one, "The older one first.") })
        },
        need: &["versions"],
        covers: &["compare"],
    },
    Tool {
        name: SAVE_ITEM,
        does: "Makes an item, edits its fields, copies it, or saves a design under a version name. Fields left out stay as they are. Status and released versions change only through a change order. A new category gives a new part number and works only before the first release.",
        reads: false,
        props: || {
            json!({
                "do": one_of(&["create", "edit", "copy", "save_version"], "`create` needs `name` and `category`, `save_version` needs `version`, the others `item`."),
                "item": any(ITEM), "name": short("Up to 120 characters.", 120), "category": one_of(&CATEGORIES, "Its kind, which gives the first digits of the part number. `doc` is a drawing."),
                "other_number": text("The customer's or maker's number, up to 25 characters."), "description": text("Any text."), "unit": one_of(&model::UNITS, "`ea` when left out."),
                "weight": amount("In kg."), "labels": list(json!({ "type": "string" }), "Replaces the labels."), "photo": file(), "remove_photo": on("Takes the photo off."),
                "version": any("For `save_version`: 1 to 999, or letters."), "memo": short("For `save_version`.", 500),
            })
        },
        need: &["do"],
        covers: &["items.save", "items.copy", "items.category", "items.label", "items.photo"],
    },
    Tool {
        name: EDIT_BOM,
        does: "Changes the BOM of a product or an assembly: `add`, `change` and `remove` single lines, or import a whole `table` pasted as text or a `file` (xlsx or csv). An import first matches each row with the items there are; when a row fits several items or has an error, nothing is done and the rows come back, so that you can answer in `rows`. An edit works on the draft: it counts for suppliers and lots only after a change order releases it.",
        reads: false,
        props: || {
            let line = json!({ "line": whole("`key` of the line in read_item."), "item": any(ITEM), "qty": amount("0 to 999999.9999."), "refs": short("Places such as R1, R2.", 500), "seq": any("Its number in the list."),
                "note": short("Any text.", 500), "version": any("Fixes the line to a released version. `newest` lets it follow again.") });
            json!({
                "item": any("The product or assembly. To import a new one, leave it out and give `new_item`."), "add": list(object(line.clone(), &["item", "qty"]), "New lines."),
                "change": list(object(line, &[]), "By `line`, or by `item` when it is there once."),
                "remove": list(any("`key` of the line, or the item when it is there once."), "Lines to take out."),
                "table": text("A table with a title row, parted by tabs, commas or |."), "file": file(), "sheet": text("Of a workbook with several sheets."),
                "columns": list(json!({ "type": ["string", "null"], "enum": ["number", "ext", "name", "qty", "refs", "seq", "note", "level", "rev", "unit", null] }), "What each column of the table is, when the titles do not say."),
                "mode": one_of(&["add", "replace"], "Import: add to the lines there are (when left out), or replace them all."),
                "rows": list(object(json!({ "line": whole("`line` of the row that came back."), "item": any(ITEM), "do": one_of(&["new", "skip", "skip_all"], "Make a new item, leave the row out, or leave it out with every row inside it."), "qty": amount("Corrected quantity.") }), &["line"]), "Answers for rows of an import."),
                "new_item": object(json!({ "name": text("Its name."), "category": one_of(&["product", "assembly"], "") }), &["name", "category"]),
            })
        },
        need: &[],
        covers: &["bom.sheet", "bom.match", "bom.import"],
    },
    Tool {
        name: DRAWINGS,
        does: "Drawings of an item. `add` makes drawings from files and links them, `link` and `unlink` existing ones, `pin` fixes the link to a version or lets it follow the newest. For one drawing: `new_file` puts a newer file on it, `restore` brings an older file back as the newest, `draws` says which item it shows, `still_right` says it fits the item's newest version unchanged.",
        reads: false,
        props: || {
            json!({
                "do": one_of(&["add", "link", "unlink", "pin", "new_file", "restore", "draws", "still_right"], "`add`, `link`, `unlink` and `pin` need `item`; all but `add` need `drawings`."),
                "item": any(ITEM), "drawings": list(any(ITEM), "Drawings, by number, name or id."),
                "files": list(object(json!({ "file": file(), "name": short("Title of the drawing.", 120), "other_number": text("Its own number, when it has one."), "version": any("The version it carries."), "memo": short("What is new in it.", 500) }), &["file"]), "For `add`."),
                "file": file(), "memo": short("For `new_file`: what changed.", 500), "version": any("For `pin`: a released version of the drawing, or `newest`."),
                "file_number": whole("For `restore`, from `files` of read_item."), "shows": any("For `draws` and `add`: the item it shows. `none` for no item."),
            })
        },
        need: &["do"],
        covers: &["docs.add", "docs.link", "docs.unlink", "docs.pin", "docs.draws", "docs.still", "docs.file", "docs.restore"],
    },
    Tool {
        name: READ_CHANGE,
        does: "One change order: the items in it with old and new version and status, from when it counts, the approvers and their answers, suppliers to tell, files, what the last check found, and its log.",
        reads: true,
        props: || json!({ "change": any(CHANGE) }),
        need: &["change"],
        covers: &["changes.get"],
    },
    Tool {
        name: SAVE_CHANGE,
        does: "Makes a draft change order (ECO design, MCO manufacturing, DCO document only), or edits one with `change`, then checks it and gives every error and warning. Only what is given changes. Drawings linked to its items come in by themselves. A draft locks and releases nothing: submit_change asks for approval.",
        reads: false,
        props: || {
            let line = object(json!({ "item": any(ITEM), "status": one_of(&STATUSES, "The status it gets. The same as now when left out."), "version": any("Only when the status goes up and the automatic version does not fit.") }), &["item"]);
            json!({
                "change": any(CHANGE), "kind": one_of(&["eco", "mco", "dco"], "`eco` when left out."), "name": short("Needed for a new one.", 120), "description": text("What changes and why."),
                "items": list(line, "Items to put in, or to give another status or version."), "remove_items": list(any(ITEM), "Items to take out."),
                "with_parents": on("Also puts in what directly holds `items`."), "with_children": on("Also puts in the parts directly inside `items`."),
                "effect": object(json!({ "start": text("First day of the new version, YYYY-MM-DD."), "end": text("Last day the old one may be used. The same day as `start` when left out."), "lot": any("First lot with the new version, a number, or `next` for the next one made."), "at_once": on("Neither day nor lot: it counts from the approval."), "override": on("DCO only: changes the days and lot of versions that have them already.") }), &[]),
                "approvers": list(json!({ "type": "string" }), "Names besides the user, who always approves. Replaces the list."), "mode": one_of(&["first", "majority", "all"], "Whose answer decides."),
                "suppliers": list(any(SUPPLIER), "Whom to tell after the approval. Replaces the list."), "add_files": list(file(), "Files to go with it."), "drop_files": list(any("Name or id of a file in it."), "Files to take off."),
            })
        },
        need: &[],
        covers: &["changes.save", "changes.check", "changes.around"],
    },
    Tool {
        name: SAVE_LOT,
        does: "Makes a production lot of a released item, or edits one with `lot`. A new lot takes the version that counts for its number and day, and fixes the versions and quantities of the parts inside. The version cannot be changed later, and `quantity` only before it starts.",
        reads: false,
        props: || {
            json!({
                "lot": any(LOT), "item": any(ITEM), "version": any("The one that counts for this lot when left out."), "quantity": whole("1 to 9999999."), "due": text(DAY), "labels": list(json!({ "type": "string" }), "Replaces the labels."),
                "note": short("Up to 500 characters.", 500), "state": one_of(&["wait", "run", "done"], "Not started, running, finished."), "with_parts": on("Whether the parts inside are part of the lot. True when left out."),
                "part_quantities": list(object(json!({ "item": any(ITEM), "version": any("Needed when the lot holds the part in more than one version."), "quantity": amount("How many to make. 0 leaves it out.") }), &["item", "quantity"]), "Where it is not the quantity times the BOM."),
            })
        },
        need: &[],
        covers: &["lots.make", "lots.save"],
    },
    Tool {
        name: SAVE_SUPPLIER,
        does: "Adds a supplier, or edits one with `supplier`. `ended` hides one the company no longer works with. `stopped_items` are items this supplier no longer makes, so nobody waits for an answer about them; `started_items` turns that back.",
        reads: false,
        props: || {
            json!({ "supplier": any(SUPPLIER), "name": short("Needed for a new one.", 120), "person": short("Contact.", 120), "mail": short("Mail address.", 120), "phone": short("Phone number.", 120), "note": short("Any text.", 2000), "ended": on("No longer works with the company."),
                "stopped_items": list(any(ITEM), "Items no longer made there."), "started_items": list(any(ITEM), "Items made there again.") })
        },
        need: &[],
        covers: &["suppliers.save", "suppliers.stop"],
    },
    Tool {
        name: SAVE_DELIVERY,
        does: "Keeps what goes to suppliers and what they answered. `prepare` a delivery or `edit` one that is not sent, `message` gives the words to send, `mark_sent` after the user sent it, `mark_opened` and `mark_confirmed` when the supplier said so, `take_back` a wrong mark. This never sends anything: the user sends the files and the message. Mark something confirmed only when the supplier clearly said it, not for a question or a promise.",
        reads: false,
        props: || {
            json!({
                "do": one_of(&["prepare", "edit", "message", "mark_sent", "mark_opened", "mark_confirmed", "take_back"], "`prepare` needs `supplier` and `items`, the others `delivery`."),
                "delivery": whole("The id, from find."), "supplier": any(SUPPLIER),
                "items": list(json!({ "anyOf": [any(ITEM), object(json!({ "item": any(ITEM), "version": any(VERSION) }), &["item"])] }), "What to send. For marks: which of the items in it, all when left out."),
                "reply_due": text("Until when they should answer, YYYY-MM-DD. In 7 days when left out."), "message": text("The words to send."), "change": any(CHANGE),
                "language": one_of(&plugin_kit::LANGS, "For `message`. The user's own when left out."), "day": text("When it was sent, opened or confirmed, YYYY-MM-DD. Today when left out."), "time": text("HH:MM, only when it is known."),
                "how": one_of(&["mail", "chat", "hand", "other"], "How it was sent."), "person": short("Who answered.", 120), "note": short("Their words.", 500),
                "mark": one_of(&["opened", "confirmed"], "For `take_back`. `confirmed` when left out."),
            })
        },
        need: &["do"],
        covers: &["deliveries.save", "deliveries.sent", "deliveries.ack", "deliveries.unack", "deliveries.words"],
    },
    Tool {
        name: EXPORT,
        does: "Makes a file in the user's Downloads folder: the BOM as .xlsx (`bom_tree` with levels, `bom_table` flat, `bom_total` each lowest part once), the `history` as .xlsx, the file of a `drawing`, a file attached to a change (`change_file`), or everything for a supplier as .zip (`delivery`).",
        reads: false,
        props: || {
            json!({ "what": one_of(&["bom_tree", "bom_table", "bom_total", "history", "drawing", "change_file", "delivery"], "What to make."), "item": any(ITEM), "version": any("BOM of a released version. The item as it is now when left out."),
                "file_number": whole("An older file of a drawing."), "change": any(CHANGE), "file": any("Name or id of the file in the change."), "delivery": whole("The id, from find.") })
        },
        need: &["what"],
        covers: &["export", "docs.take", "changes.take_file", "deliveries.pack"],
    },
];

const REVERT: &str = "design_bom_revert_item";
const SUBMIT: &str = "design_bom_submit_change";
const DECIDE: &str = "design_bom_decide_change";
const REOPEN: &str = "design_bom_reopen_change";
const EFFECT: &str = "design_bom_set_effectivity";
const DELETE: &str = "design_bom_delete";
const SAMPLES: &str = "design_bom_samples";

pub const EDITS: &[Edit] = &[
    Edit {
        name: REVERT,
        does: "Takes an item back to its last release.",
        props: || json!({ "item": any(ITEM) }),
        acts: &[Act { name: "revert", does: "Throws away every edit since the last release.", needs: &["item"], asks: true, covers: &["items.revert"] }],
    },
    Edit {
        name: SUBMIT,
        does: "Asks for the approval of a draft change order.",
        props: || json!({ "change": any(CHANGE) }),
        acts: &[Act { name: "submit", does: "Checks it once more and locks its items until it is decided. With an error, nothing is done.", needs: &["change"], asks: true, covers: &["changes.submit"] }],
    },
    Edit {
        name: DECIDE,
        does: "Writes down an answer to a change order that waits for approval: the user's own, or with `approver` what another person said.",
        props: || {
            json!({ "change": any(CHANGE), "approver": text("Another approver who answered. Leave it out for the user's own answer."), "memo": short("May be left out.", 500), "day": text("When the other approver answered, YYYY-MM-DD. May be left out.") })
        },
        acts: &[
            Act { name: "approve", does: "Approves. When that decides it, all versions are released at once and cannot be taken back.", needs: &["change", "approver", "memo", "day"], asks: true, covers: &["changes.decide"] },
            Act { name: "reject", does: "Rejects. When that decides it, nothing is released and the items can be edited again.", needs: &["change", "approver", "memo", "day"], asks: true, covers: &["changes.decide"] },
        ],
    },
    Edit {
        name: REOPEN,
        does: "Takes back a change order that is waiting for approval or was rejected.",
        props: || json!({ "change": any(CHANGE) }),
        acts: &[
            Act { name: "reopen", does: "Makes it a draft again to edit it. The answers so far are cleared.", needs: &["change"], asks: true, covers: &["changes.reopen"] },
            Act { name: "withdraw", does: "Closes it for good without releasing anything.", needs: &["change"], asks: true, covers: &["changes.withdraw"] },
        ],
    },
    Edit {
        name: EFFECT,
        does: "From when the last released version of an item is used. This needs no change order.",
        props: || {
            json!({ "item": any(ITEM), "start": text("First day of this version, YYYY-MM-DD. May be left out."), "end": text("Last day the one before may be used. The same day as `start` when left out."), "lot": any("First lot with this version, such as 12 or LOT-00012, or `next`. May be left out.") })
        },
        acts: &[
            Act { name: "set", does: "Sets the days, the first lot, or both. What is left out is removed.", needs: &["item", "start", "end", "lot"], asks: true, covers: &["effect.set"] },
            Act { name: "clear", does: "Removes both: the version counts from the day it was released.", needs: &["item"], asks: true, covers: &["effect.set"] },
        ],
    },
    Edit {
        name: DELETE,
        does: "Removes something for good.",
        props: || json!({ "item": any(ITEM), "change": any(CHANGE), "lot": any(LOT), "supplier": any(SUPPLIER), "delivery": whole("The id, from find.") }),
        acts: &[
            Act { name: "item", does: "An item that was never released and that nothing holds.", needs: &["item"], asks: true, covers: &["items.delete"] },
            Act { name: "change", does: "A draft change order. Its items stay.", needs: &["change"], asks: true, covers: &["changes.delete"] },
            Act { name: "lot", does: "A lot.", needs: &["lot"], asks: true, covers: &["lots.delete"] },
            Act { name: "supplier", does: "A supplier to whom nothing was sent. Set `ended` in save_supplier for others.", needs: &["supplier"], asks: true, covers: &["suppliers.delete"] },
            Act { name: "delivery", does: "A delivery that was not sent.", needs: &["delivery"], asks: true, covers: &["deliveries.delete"] },
        ],
    },
    Edit {
        name: SAMPLES,
        does: "The made-up example data.",
        props: || json!({}),
        acts: &[
            Act { name: "load", does: "Adds a made-up product with parts, drawings, changes, lots and suppliers to look around.", needs: &[], asks: false, covers: &["sample.load"] },
            Act { name: "clear", does: "Removes it. What the user's own data uses stays.", needs: &[], asks: true, covers: &["sample.clear"] },
        ],
    },
];

pub const LEFT_OUT: &[(&str, &str)] = &[
    ("rev", "Only tells the screen that something changed."),
    ("prefs.set", "The user's own name and notices, set on the screen."),
    ("upload.part", "Carries the pieces of a file the person drops on the screen. Tools take files as an argument."),
    ("files.data", "Shows a picture on the screen. design_bom_export gives the file."),
    ("items.revert_look", "What the screen shows before it asks. The card of design_bom_revert_item shows the same."),
    ("bom.can_add", "Greys out rows in the picker of the screen. Adding a line checks the same."),
    ("changes.plan", "Works out a change order while it is typed. design_bom_save_change saves a draft and gives the same."),
    ("lots.plan", "Works out a lot while it is typed. design_bom_save_lot uses it for what is left out."),
    ("ai.change", "The assistant reads the text itself and uses design_bom_save_change."),
    ("ai.reply", "The assistant reads the answer itself and uses design_bom_save_delivery."),
    ("ai.sheet", "The assistant matches the rows itself in design_bom_edit_bom."),
    ("ai.title", "The assistant reads the title block itself and uses design_bom_edit_drawings."),
    ("ai.words", "The assistant writes the text itself from design_bom_compare or design_bom_read_change."),
    ("ask.stock", "Suggestions while typing. The assistant can ask the Inventory plugin itself."),
    ("ask.people", "Suggestions while typing. The assistant can ask the HR records plugin itself."),
    ("share.dates", "Only for other plugins, such as a calendar. design_bom_overview and design_bom_find give the same days."),
];

// ---------- arguments nobody would use ----------

type Uses = (&'static str, &'static str, &'static [&'static str], &'static [&'static str]);

/// What each thing a tool can do needs, and what else it reads. Anything else given would be dropped without a word.
const USES: &[Uses] = &[
    (FIND, "all", &["query"], &[]),
    (FIND, "items", &[], &["query", "kind", "status", "changed", "limit", "offset"]),
    (FIND, "changes", &[], &["query", "kind", "state", "result", "limit", "offset"]),
    (FIND, "lots", &[], &["ref", "query", "state", "old_only", "item", "limit", "offset"]),
    (FIND, "suppliers", &[], &["query", "limit", "offset"]),
    (FIND, "deliveries", &[], &["ref", "state", "supplier", "limit", "offset"]),
    (FIND, "confirmations", &[], &["item", "supplier", "need_only", "limit", "offset"]),
    (SAVE_ITEM, "create", &["name", "category"], &["other_number", "description", "unit", "weight", "labels", "photo"]),
    (SAVE_ITEM, "edit", &["item"], &["name", "category", "other_number", "description", "unit", "weight", "labels", "photo", "remove_photo"]),
    (SAVE_ITEM, "copy", &["item"], &["name", "other_number", "description", "unit", "weight", "labels"]),
    (SAVE_ITEM, "save_version", &["item", "version"], &["memo"]),
    (DRAWINGS, "add", &["item", "files"], &["shows"]),
    (DRAWINGS, "link", &["item", "drawings"], &[]),
    (DRAWINGS, "unlink", &["item", "drawings"], &[]),
    (DRAWINGS, "pin", &["item", "drawings", "version"], &[]),
    (DRAWINGS, "new_file", &["drawings", "file"], &["memo"]),
    (DRAWINGS, "restore", &["drawings", "file_number"], &[]),
    (DRAWINGS, "draws", &["drawings", "shows"], &[]),
    (DRAWINGS, "still_right", &["drawings"], &[]),
    (SAVE_DELIVERY, "prepare", &["supplier", "items"], &["reply_due", "message", "change"]),
    (SAVE_DELIVERY, "edit", &["delivery"], &["supplier", "items", "reply_due", "message", "change"]),
    (SAVE_DELIVERY, "message", &["delivery"], &["language"]),
    (SAVE_DELIVERY, "mark_sent", &["delivery"], &["day", "how"]),
    (SAVE_DELIVERY, "mark_opened", &["delivery"], &["items", "day", "time", "person", "note"]),
    (SAVE_DELIVERY, "mark_confirmed", &["delivery"], &["items", "day", "time", "person", "note"]),
    (SAVE_DELIVERY, "take_back", &["delivery"], &["items", "mark"]),
    (EXPORT, "bom_tree", &["item"], &["version"]),
    (EXPORT, "bom_table", &["item"], &["version"]),
    (EXPORT, "bom_total", &["item"], &["version"]),
    (EXPORT, "history", &["item"], &[]),
    (EXPORT, "drawing", &["item"], &["file_number"]),
    (EXPORT, "change_file", &["change", "file"], &[]),
    (EXPORT, "delivery", &["delivery"], &[]),
];

fn extra(a: &Value, what: &str, known: &dyn Fn(&str) -> bool) -> Out<()> {
    let left = a.as_object().into_iter().flatten().find(|(k, v)| given(v) && !known(k));
    left.map_or(Ok(()), |(k, _)| Err(tell(format!("`{k}` is not used by {what}. Nothing was done. Leave it out, or do what you mean by it in a call of its own."))))
}

/// Stops a call that would do less than it says.
fn usable(t: &Tool, a: &Value) -> Out<()> {
    if let Some(why) = ai::misfit(a, &object((t.props)(), t.need), "arguments", true) {
        return Err(tell(format!("{why}. Nothing was done.")));
    }
    let what = if a["do"].is_string() { s(a, "do") } else { s(a, "what") };
    if let Some((_, _, needs, more)) = USES.iter().find(|u| u.0 == t.name && u.1 == what) {
        if let Some(k) = needs.iter().find(|k| !given(&a[**k]) || a[**k].as_array().is_some_and(Vec::is_empty)) {
            return Err(tell(format!("`{what}` needs `{k}`. Nothing was done.")));
        }
        extra(a, &format!("`{what}`"), &|k| ["do", "what"].contains(&k) || needs.contains(&k) || more.contains(&k))?;
    }
    let both = |x: &str, y: &str| given(&a[x]) && given(&a[y]);
    let clash = [("table", "file"), ("version", "history_id"), ("photo", "remove_photo"), ("item", "new_item")].into_iter().find(|(x, y)| both(x, y));
    clash.map_or(Ok(()), |(x, y)| Err(tell(format!("Give `{x}` or `{y}`, not both. Nothing was done."))))
}

// ---------- what the words of the assistant mean ----------

/// Errors of the screen are keys of texts; an assistant gets the English text.
fn plainly(env: &Env, e: Fault) -> Fault {
    let (key, vars) = e.1.split_once('|').unwrap_or((&e.1, "{}"));
    if !key.starts_with("error.") {
        return e;
    }
    Fault(USER_ERROR, format!("{} Nothing was done.", in_english(env, key, &from_str(vars).unwrap_or(Value::Null))))
}

fn in_english(env: &Env, key: &str, vars: &Value) -> String {
    in_words(env, "en", key, vars)
}

/// Statuses come as a word of the user's language, and are said again in `lang`.
fn in_words(env: &Env, lang: &str, key: &str, vars: &Value) -> String {
    let said = |k: &str, v: &Value| {
        let text = v.as_str().map_or_else(|| v.to_string(), String::from);
        let code = STATUSES.iter().map(|c| format!("status.{c}")).find(|c| k == "status" && env.texts.t(&env.lang, c, &[]) == text);
        code.map_or(text, |c| env.texts.t(lang, &c, &[]))
    };
    let vars: Vec<(&str, String)> = vars.as_object().into_iter().flatten().map(|(k, v)| (k.as_str(), said(k, v))).collect();
    env.texts.t(lang, key, &vars)
}

fn given(v: &Value) -> bool {
    !v.is_null() && v.as_str() != Some("")
}

fn word(v: &Value) -> String {
    match v {
        Value::String(t) => t.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn several(what: &str, word: &str, all: &[String]) -> Fault {
    tell(format!("`{word}` fits several {what}: {}. Nothing was done. Call again with the number of the right one.", all.join("; ")))
}

fn title(b: &Value) -> String {
    format!("{} {}", s(b, "number"), s(b, "name"))
}

fn item(cx: &Cx, v: &Value) -> Out<i64> {
    let w = word(v);
    if w.is_empty() {
        return Err(tell("`item` is missing."));
    }
    let known = |id: i64| Ok(db::count(cx.c, "SELECT count(*) FROM items WHERE id = ?1", [id])? > 0) as Out<bool>;
    if let Some(id) = v.as_i64()
        && known(id)?
    {
        return Ok(id);
    }
    let hits = model::find(cx, &w)?;
    match hits[..] {
        [id] => return Ok(id),
        [] => {}
        _ => {
            let all = hits.iter().take(10).map(|id| Ok(format!("{} (id {id})", title(&model::brief(cx, *id)?)))).collect::<Out<Vec<_>>>()?;
            return Err(several("items", &w, &all));
        }
    }
    if let Some(id) = v.as_str().and_then(|t| t.trim().parse::<i64>().ok())
        && known(id)?
    {
        return Ok(id);
    }
    let near: Vec<String> = ai::like(cx, &w, 8)?.into_iter().map(|(id, number, name)| format!("{number} {name} (id {id})")).collect();
    let near = if near.is_empty() { format!("{FIND} lists the items there are.") } else { format!("Did you mean one of these? {}", near.join("; ")) };
    Err(tell(format!("No item is `{w}`. Nothing was done. {near}")))
}

fn items(cx: &Cx, v: &Value) -> Out<Vec<i64>> {
    v.as_array().into_iter().flatten().map(|v| item(cx, v)).collect()
}

/// `ECO-3` and `eco 00003` are the same change.
fn change(cx: &Cx, v: &Value) -> Out<i64> {
    let w = word(v).to_uppercase();
    let number = w.split_once(['-', ' ']).and_then(|(k, n)| Some(format!("{k}-{:05}", n.trim().parse::<u64>().ok()?))).unwrap_or_else(|| w.clone());
    let own = v.as_i64().or_else(|| w.parse().ok());
    let found = db::one(cx.c, "SELECT id FROM changes WHERE number = ?1 OR id = ?2", (&number, own), |r| r.get(0))?;
    found.ok_or_else(|| tell(if w.is_empty() { "`change` is missing.".to_string() } else { format!("No change order is `{w}`. Nothing was done. {FIND} lists them.") }))
}

fn lot_said(cx: &Cx, v: &Value) -> Out<Option<i64>> {
    let w = word(v).to_lowercase();
    if w.is_empty() {
        return Ok(None);
    }
    if w == "next" {
        return Ok(Some(model::next_lot(cx)?));
    }
    // One hyphen belongs to `LOT-00005`. Any other is a minus, and no number of a lot.
    let n = w.strip_prefix("lot").map_or(w.as_str(), |n| n.strip_prefix(['-', ' ', '#']).unwrap_or(n));
    let n = Some(n).filter(|n| n.bytes().all(|b| b.is_ascii_digit())).and_then(|n| n.parse::<i64>().ok()).filter(|n| *n > 0);
    n.map(Some).ok_or_else(|| tell(format!("`{w}` is no lot number. Nothing was done.")))
}

fn lot(cx: &Cx, v: &Value) -> Out<i64> {
    let sql = if v.is_i64() { "SELECT id FROM lots WHERE id = ?1" } else { "SELECT id FROM lots WHERE n = ?1" };
    let n = v.as_i64().map_or_else(|| lot_said(cx, v), |n| Ok(Some(n)))?;
    db::one(cx.c, sql, [n], |r| r.get(0))?.ok_or_else(|| tell(format!("No lot is `{}`. Nothing was done. {FIND} lists them.", word(v))))
}

fn supplier(cx: &Cx, v: &Value) -> Out<i64> {
    let w = word(v);
    let own = v.as_i64().or_else(|| w.parse().ok());
    let all: Vec<(i64, String)> = db::all(cx.c, "SELECT id, name FROM suppliers ORDER BY ended, id", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let low = w.to_lowercase();
    let same: Vec<&(i64, String)> = all.iter().filter(|(_, n)| n.trim().to_lowercase() == low).collect();
    let show = |hits: &[&(i64, String)]| hits.iter().take(10).map(|(id, n)| format!("{n} (id {id})")).collect::<Vec<_>>();
    match same[..] {
        [one] => return Ok(one.0),
        [] => {}
        _ => return Err(several("suppliers", &w, &show(&same))),
    }
    if let Some((id, _)) = all.iter().find(|(id, _)| Some(*id) == own) {
        return Ok(*id);
    }
    let near: Vec<&(i64, String)> = all.iter().filter(|(_, n)| !low.is_empty() && n.to_lowercase().contains(&low)).collect();
    let near = if near.is_empty() { format!("{SAVE_SUPPLIER} adds one.") } else { format!("Did you mean: {}", show(&near).join("; ")) };
    Err(tell(format!("No supplier is `{w}`. Nothing was done. {near}")))
}

fn delivery(cx: &Cx, v: &Value) -> Out<i64> {
    let own = v.as_i64().or_else(|| word(v).parse().ok());
    db::one(cx.c, "SELECT id FROM deliveries WHERE id = ?1", [own], |r| r.get(0))?.ok_or_else(|| tell(format!("No delivery is `{}`. Nothing was done. {FIND} lists them with their ids.", word(v))))
}

/// The newest release of an item with this version.
fn release(cx: &Cx, item: i64, version: &str) -> Out<i64> {
    let rev = model::rev_typed(version);
    let found = db::one(cx.c, "SELECT id FROM releases WHERE item = ?1 AND rev = ?2 ORDER BY id DESC LIMIT 1", (item, &rev), |r| r.get(0))?;
    found.ok_or_else(|| {
        let sql = "SELECT rev FROM releases WHERE item = ?1 GROUP BY rev ORDER BY max(id)";
        let all: Vec<String> = db::all(cx.c, sql, [item], |r| r.get(0)).unwrap_or_default();
        tell(format!("This item has no released version `{rev}`. It has: {}. Nothing was done.", if all.is_empty() { "none".into() } else { all.join(", ") }))
    })
}

/// `null` follows the newest version.
fn pinned(cx: &Cx, item: i64, v: &Value) -> Rpc {
    let w = word(v);
    if w.is_empty() || w.eq_ignore_ascii_case("newest") { Ok(Value::Null) } else { Ok(json!(release(cx, item, &w)?)) }
}

/// The row of the history that `version` or `history_id` names. None: the item as it is now.
fn moment(cx: &Cx, item: i64, a: &Value) -> Out<Option<i64>> {
    if given(&a["history_id"]) && given(&a["version"]) {
        return Err(tell("Give `version` or `history_id`, not both."));
    }
    if let Some(hist) = a["history_id"].as_i64() {
        return Ok(Some(hist));
    }
    let rev = model::rev_typed(&word(&a["version"]));
    if rev.is_empty() {
        return Ok(None);
    }
    let sql = "SELECT id FROM history WHERE item = ?1 AND rev = ?2 AND kind IN ('release', 'label') ORDER BY kind = 'release' DESC, id DESC LIMIT 1";
    let found: Option<i64> = db::one(cx.c, sql, (item, &rev), |r| r.get(0))?;
    // Says which versions there are.
    found.map_or_else(|| release(cx, item, &rev).map(|_| None), |h| Ok(Some(h)))
}

fn upload(cx: &Cx, f: &Value) -> Rpc {
    let name = s(f, "name");
    if given(&f["path"]) {
        return Ok(json!({ "path": f["path"], "name": name }));
    }
    let bytes = match (f["content_base64"].as_str(), f["text"].as_str()) {
        (Some(b), _) => STANDARD.decode(b.split_whitespace().collect::<String>()).map_err(|_| tell("`content_base64` is not base64. Nothing was done."))?,
        (_, Some(t)) => t.as_bytes().to_vec(),
        _ => return Err(tell("A file needs `path`, `content_base64` or `text`. Nothing was done.")),
    };
    if bytes.is_empty() {
        return Err(tell("The file is empty. Nothing was done."));
    }
    let token: String = plugin_kit::unique().chars().filter(char::is_ascii_hexdigit).collect();
    for (n, part) in bytes.chunks(PART).enumerate() {
        docs::part(&cx.env, &json!({ "token": token, "n": n, "base64": STANDARD.encode(part) }))?;
    }
    Ok(json!({ "token": token, "name": name }))
}

/// The arguments that were given, under the names the screen uses.
fn renamed(a: &Value, names: &[(&str, &str)]) -> Value {
    Value::Object(names.iter().filter(|(k, _)| !a[*k].is_null()).map(|(k, to)| (to.to_string(), a[*k].clone())).collect::<Map<_, _>>())
}

fn with(mut a: Value, more: Value) -> Value {
    if let (Some(a), Some(more)) = (a.as_object_mut(), more.as_object()) {
        a.extend(more.clone());
    }
    a
}

/// The answer of a screen's method. One that did not save is an error here.
fn did(cx: &Cx, method: &str, a: Value) -> Rpc {
    let out = route(cx, method, &a)?;
    if out["conflict"].is_object() { Err(tell("It changed meanwhile, so nothing was done. Read it again.")) } else { Ok(out) }
}

fn checks_said(env: &Env, checks: &Value) -> Vec<String> {
    let said = |c: &Value| format!("{}: {}", s(c, "level"), in_english(env, &s(c, "key"), &c["vars"]));
    checks.as_array().into_iter().flatten().map(said).collect()
}

// ---------- tools that run at once ----------

pub fn run(app: &App, name: &str, a: &Value) -> Rpc {
    let t = TOOLS.iter().find(|t| t.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    usable(t, a)?;
    let reads = t.reads;
    let out = if reads {
        read(&Cx::new(app, &app.db()?, "ai"), name, a)
    } else {
        app.write(|c| {
            let out = save(&Cx::new(app, c, "ai"), name, a)?;
            db::bump(c)?;
            Ok(out)
        })
    };
    out.map_err(|e| plainly(&app.env(), e))
}

fn read(cx: &Cx, name: &str, a: &Value) -> Rpc {
    match name {
        OVERVIEW => {
            let state = route(cx, "state", &json!({}))?;
            let n = |k: &str| state["home"][k].as_array().map_or(0, Vec::len);
            let said = format!("{} lots with an old version, {} suppliers' answers, {} changes to approve, {} deliveries to send.", n("lots"), n("pairs"), n("approvals"), n("ready"));
            done(said, json!({ "today": state["today"], "counts": state["counts"], "next_lot": state["next_lot"], "sample": state["sample"], "attention": state["home"] }))
        }
        FIND => find(cx, a),
        READ_ITEM => read_item(cx, a),
        COMPARE => {
            let one = |r: &Value| {
                let me = item(cx, &r["item"])?;
                Ok(json!({ "item": me, "hist": moment(cx, me, r)? }))
            };
            let refs = rows(a, "versions").iter().map(one).collect::<Out<Vec<_>>>()?;
            if !(2..=5).contains(&refs.len()) {
                return Err(tell("`versions` must hold 2 to 5 versions."));
            }
            let mut out = route(cx, "compare", &json!({ "refs": refs }))?;
            let mut n = 0;
            for part in ["fields", "docs", "bom"] {
                let differs = |r: &&Value| r["state"] != "same";
                let kept: Vec<Value> = rows(&out, part).iter().filter(differs).cloned().collect();
                n += kept.len();
                out[part] = json!(kept);
            }
            done(format!("{n} differences. What is the same is left out."), out)
        }
        READ_CHANGE => {
            let out = route(cx, "changes.get", &json!({ "id": change(cx, &a["change"])? }))?;
            let said = checks_said(&cx.env, &out["checks"]);
            done(format!("{} {}: {}, {} items.", s(&out, "number"), s(&out, "name"), s(&out, "state"), rows(&out, "lines").len()), with(out, json!({ "checks_said": said })))
        }
        _ => Err(tell(format!("unknown tool: {name}"))),
    }
}

fn find(cx: &Cx, a: &Value) -> Rpc {
    let what = s(a, "what");
    let mut ask = renamed(a, &[("query", "q"), ("kind", "kind"), ("status", "status"), ("changed", "changed"), ("state", "state"), ("result", "result"), ("old_only", "old"), ("need_only", "need"), ("offset", "offset")]);
    ask["limit"] = json!(a["limit"].as_i64().unwrap_or(SHOWN).clamp(1, 300));
    if given(&a["item"]) {
        ask["item"] = json!(item(cx, &a["item"])?);
    }
    if given(&a["supplier"]) {
        ask["supplier"] = json!(supplier(cx, &a["supplier"])?);
    }
    let one = given(&a["ref"]);
    for (k, all) in [
        ("state", match what.as_str() { "changes" => &["draft", "open", "closed"][..], "lots" => &["wait", "run", "done"], _ => &["ready", "sent", "done"] }),
        ("kind", if what == "items" { &["product", "assembly", "part", "doc"][..] } else { &["eco", "mco", "dco"] }),
    ] {
        if given(&a[k]) && !all.contains(&s(a, k).as_str()) {
            return Err(tell(format!("`{k}` of {what} is one of {}.", all.join(", "))));
        }
    }
    let method = match what.as_str() {
        "all" => {
            let out = route(cx, "search", &json!({ "q": s(a, "query") }))?;
            return done("The first of each kind that fit.", out);
        }
        "lots" if one => return done("The lot with the parts inside.", route(cx, "lots.get", &json!({ "id": lot(cx, &a["ref"])? }))?),
        "deliveries" if one => return done(SENDS, route(cx, "deliveries.get", &json!({ "id": delivery(cx, &a["ref"])? }))?),
        "confirmations" if !ask["item"].is_null() && !ask["supplier"].is_null() => return done("Everything sent and answered. The answers are what the user wrote down.", route(cx, "suppliers.pair", &ask)?),
        "items" => "items.list",
        "changes" => "changes.list",
        "lots" => "lots.list",
        "suppliers" => "suppliers.list",
        "deliveries" => "deliveries.list",
        "confirmations" => "suppliers.board",
        _ => return Err(tell("`what` must be all, items, changes, lots, suppliers, deliveries or confirmations.")),
    };
    let mut out = route(cx, method, &ask)?;
    let q = s(a, "query").to_lowercase();
    if what == "suppliers" && !q.is_empty() {
        let fits = |r: &&Value| ["name", "person", "mail", "phone", "note"].iter().any(|k| s(r, k).to_lowercase().contains(&q));
        out["rows"] = rows(&out, "rows").iter().filter(fits).cloned().collect();
    }
    if what == "confirmations"
        && let Some(id) = ask["supplier"].as_i64()
    {
        let mut kept = rows(&out, "rows").to_vec();
        kept.iter_mut().for_each(|r| r["pairs"] = rows(r, "pairs").iter().filter(|p| p["supplier"] == id).cloned().collect());
        kept.retain(|r| rows(r, "pairs").iter().any(|p| p["state"] != "none"));
        out["rows"] = json!(kept);
    }
    if out["total"].is_null() {
        let all = rows(&out, "rows").to_vec();
        out["total"] = json!(all.len());
        out["rows"] = all.into_iter().skip(a["offset"].as_u64().unwrap_or(0) as usize).take(ask["limit"].as_u64().unwrap_or(50) as usize).collect();
    }
    let n = rows(&out, "rows").len();
    let total = out["total"].as_i64().unwrap_or(n as i64);
    done(if total > n as i64 { format!("{n} of {total} {what}. Use `offset` for more.") } else { format!("{n} {what}.") }, out)
}

fn read_item(cx: &Cx, a: &Value) -> Rpc {
    let me = item(cx, &a["item"])?;
    let at = json!({ "id": me, "hist": moment(cx, me, a)? });
    let mut out = json!({ "item": route(cx, "items.get", &at)? });
    let has_bom = ["product", "assembly"].contains(&s(&out["item"], "kind").as_str());
    for show in rows(a, "show").iter().filter_map(Value::as_str) {
        let (method, args) = match show {
            "bom" if has_bom => ("bom.tree", at.clone()),
            "bom_total" if has_bom => ("bom.rollup", at.clone()),
            "bom" | "bom_total" => continue,
            "used_in" => ("items.used", at.clone()),
            "lots" => ("lots.list", json!({ "item": me, "limit": SHOWN })),
            "history" => ("items.history", at.clone()),
            "files" => ("docs.files", json!({ "doc": me })),
            _ => return Err(tell("`show` can hold bom, bom_total, used_in, lots, history and files.")),
        };
        out[show] = route(cx, method, &args)?;
    }
    let old = if out["item"]["old"].is_object() { " This is an old version and cannot be edited." } else { "" };
    done(format!("{}.{old}", title(&out["item"])), out)
}

fn save(cx: &Cx, name: &str, a: &Value) -> Rpc {
    match name {
        SAVE_ITEM => save_item(cx, a),
        EDIT_BOM => edit_bom(cx, a),
        DRAWINGS => drawings(cx, a),
        SAVE_CHANGE => save_change(cx, a),
        SAVE_LOT => save_lot(cx, a),
        SAVE_SUPPLIER => save_supplier(cx, a),
        SAVE_DELIVERY => save_delivery(cx, a),
        EXPORT => export(cx, a),
        _ => Err(tell(format!("unknown tool: {name}"))),
    }
}

fn save_item(cx: &Cx, a: &Value) -> Rpc {
    let fields = renamed(a, &[("name", "name"), ("other_number", "ext"), ("description", "descr"), ("unit", "unit"), ("weight", "weight"), ("labels", "labels")]);
    let photo = |me: i64| -> Out<bool> {
        if a["remove_photo"] == true || a["photo"].is_object() {
            let up = if a["photo"].is_object() { upload(cx, &a["photo"])? } else { Value::Null };
            did(cx, "items.photo", json!({ "id": me, "upload": up }))?;
            return Ok(true);
        }
        Ok(false)
    };
    let said = match s(a, "do").as_str() {
        "create" => {
            let made = did(cx, "items.save", with(fields, json!({ "category": a["category"] })))?;
            photo(id(&made, "id")?)?;
            (id(&made, "id")?, "Made")
        }
        "edit" => {
            let me = item(cx, &a["item"])?;
            let now = model::item(cx, me)?;
            let moved = given(&a["category"]) && a["category"] != now.category.as_str();
            if moved {
                did(cx, "items.category", json!({ "id": me, "category": a["category"] }))?;
            }
            let some = fields.as_object().is_some_and(|f| !f.is_empty());
            if some {
                did(cx, "items.save", with(fields, json!({ "id": me })))?;
            }
            if !(photo(me)? || some || moved) {
                return Err(tell("Nothing to change was given."));
            }
            (me, "Saved")
        }
        "copy" => {
            let suffix = cx.t("copy_suffix", &[]);
            let suffix = if suffix == "copy_suffix" { " (copy)".into() } else { suffix };
            let made = did(cx, "items.copy", json!({ "id": item(cx, &a["item"])?, "suffix": suffix }))?;
            let me = id(&made, "id")?;
            if fields.as_object().is_some_and(|f| !f.is_empty()) {
                did(cx, "items.save", with(fields, json!({ "id": me })))?;
            }
            (me, "Copied to")
        }
        "save_version" => {
            let me = item(cx, &a["item"])?;
            did(cx, "items.label", json!({ "id": me, "rev": word(&a["version"]), "memo": s(a, "memo") }))?;
            (me, "Saved as a version, not released:")
        }
        _ => return Err(tell("`do` must be create, edit, copy or save_version.")),
    };
    let b = model::brief(cx, said.0)?;
    done(format!("{} {}.", said.1, title(&b)), json!({ "item": b }))
}

/// The line that is meant, by its key or by an item that is there once.
fn line_of(cx: &Cx, lines: &[Value], v: &Value, by_key: bool) -> Out<usize> {
    if let Some(n) = v.as_i64().filter(|_| by_key).and_then(|k| lines.iter().position(|l| l["key"] == k)) {
        return Ok(n);
    }
    let me = item(cx, v)?;
    let hits: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| l["item"] == me).map(|(n, _)| n).collect();
    match hits[..] {
        [n] => Ok(n),
        [] => Err(tell(format!("{} is not in this BOM. Nothing was done.", title(&model::brief(cx, me)?)))),
        _ => {
            let all: Vec<String> = hits.iter().map(|n| format!("line {} (qty {}, refs `{}`, seq `{}`)", lines[*n]["key"], s(&lines[*n], "qty"), s(&lines[*n], "refs"), s(&lines[*n], "seq"))).collect();
            Err(tell(format!("This item is in the BOM several times: {}. Nothing was done. Call again with the `line`.", all.join("; "))))
        }
    }
}

fn edit_bom(cx: &Cx, a: &Value) -> Rpc {
    if given(&a["table"]) || a["file"].is_object() {
        extra(a, "an import", &|k| !["add", "change", "remove"].contains(&k))?;
        return import(cx, a);
    }
    extra(a, "a call without `table` or `file`", &|k| ["item", "add", "change", "remove"].contains(&k))?;
    let me = item(cx, &a["item"])?;
    let own = |r: &Value| json!({ "key": r["key"], "item": r["item"]["id"], "qty": r["qty"], "seq": r["seq"], "refs": r["refs"], "note": r["note"], "pin": r["pin"] });
    let tree = route(cx, "bom.tree", &json!({ "id": me, "depth": 1 }))?;
    let mut lines: Vec<Value> = rows(&tree, "rows").iter().filter(|r| r["level"] == 1).map(own).collect();
    let twice = rows(a, "change").iter().any(|r| given(&r["line"]) && given(&r["item"]));
    if twice {
        return Err(tell("Name a line by `line` or by `item`, not both. An item cannot be exchanged: remove the line and add another. Nothing was done."));
    }
    let gone = rows(a, "remove").iter().map(|v| line_of(cx, &lines, v, true)).collect::<Out<Vec<_>>>()?;
    let write = |line: &mut Value, r: &Value| -> Out<()> {
        for k in ["qty", "refs", "seq", "note"] {
            if !r[k].is_null() {
                line[k] = json!(word(&r[k]));
            }
        }
        if given(&r["version"]) {
            line["pin"] = pinned(cx, id(line, "item")?, &r["version"])?;
        }
        Ok(())
    };
    for r in rows(a, "change") {
        let n = if r["line"].is_null() { line_of(cx, &lines, &r["item"], false)? } else { line_of(cx, &lines, &r["line"], true)? };
        write(&mut lines[n], r)?;
    }
    let mut n = 0;
    lines.retain(|_| {
        n += 1;
        !gone.contains(&(n - 1))
    });
    let mut last = lines.iter().filter_map(|l| s(l, "seq").parse::<i64>().ok()).max().unwrap_or(0);
    for r in rows(a, "add") {
        last += 1;
        let mut line = json!({ "item": item(cx, &r["item"])?, "qty": "", "seq": last.to_string(), "refs": "", "note": "", "pin": null });
        write(&mut line, r)?;
        lines.push(line);
    }
    let (added, changed, removed) = (rows(a, "add").len(), rows(a, "change").len(), gone.len());
    if added + changed + removed == 0 {
        return Err(tell("Give `add`, `change`, `remove`, or a `table` or `file` to import."));
    }
    did(cx, "items.save", json!({ "id": me, "bom": lines }))?;
    done(format!("{added} lines added, {changed} changed, {removed} removed."), route(cx, "bom.tree", &json!({ "id": me }))?)
}

fn import(cx: &Cx, a: &Value) -> Rpc {
    let grid = if a["file"].is_object() {
        let (name, bytes) = docs::upload_bytes(&cx.env, &upload(cx, &a["file"])?)?;
        sheet::read(&name, &bytes, a["sheet"].as_str())?
    } else {
        sheet::pasted(&s(a, "table"))
    };
    let (header, mut columns) = sheet::columns(&grid.rows);
    let mut columns: Vec<Value> = columns.drain(..).map(|c| json!(c)).collect();
    if let Some(own) = a["columns"].as_array() {
        columns = own.clone();
    }
    let me = if given(&a["item"]) { Some(item(cx, &a["item"])?) } else { None };
    if me.is_none() && !a["new_item"].is_object() {
        return Err(tell("Give the `item` whose BOM this is, or `new_item`."));
    }
    let ask = json!({ "id": me, "rows": grid.rows, "header": header, "columns": columns });
    let found = route(cx, "bom.match", &ask)?;
    let mut all = rows(&found, "rows").to_vec();
    // Under a row that is left out, or whose BOM stays as it is, nothing goes in.
    let level = |r: &Value| r["level"].as_u64().unwrap_or(1);
    let inside = |all: &[Value], at: usize| at + 1..all[at + 1..].iter().position(|r| level(r) <= level(&all[at])).map_or(all.len(), |n| at + 1 + n);
    for r in rows(a, "rows").iter().filter(|r| r["do"] == "skip_all") {
        if let Some(at) = all.iter().position(|m| m["line"] == r["line"]) {
            let under = inside(&all, at);
            all[at]["act"] = json!("skip");
            all[under].iter_mut().for_each(|m| m["act"] = json!("skip"));
        }
    }
    for r in rows(a, "rows").iter().filter(|r| r["do"] != "skip_all") {
        let row = all.iter_mut().find(|m| m["line"] == r["line"]).ok_or_else(|| tell(format!("There is no row {}. Nothing was done.", r["line"])))?;
        if given(&r["qty"]) {
            row["qty"] = json!(model::number_arg(&r["qty"], &cx.env.lang));
            if row["problem"] == "qty" && model::qty(&s(row, "qty")).is_some() {
                row["problem"] = Value::Null;
            }
        }
        if given(&r["item"]) {
            row["item"] = model::brief(cx, item(cx, &r["item"])?)?;
            row["act"] = json!("link");
        } else if given(&r["do"]) {
            row["act"] = r["do"].clone();
        }
    }
    let open: Vec<&Value> = all.iter().filter(|r| r["act"] == "choose" || (r["act"] != "skip" && !r["problem"].is_null())).collect();
    if !open.is_empty() || all.is_empty() {
        let said = if all.is_empty() { "No rows were found.".to_string() } else { format!("Nothing was imported: {} rows need an answer in `rows`.", open.len()) };
        return done(said, json!({ "imported": false, "columns": columns, "first_rows": grid.rows.iter().take(5).collect::<Vec<_>>(), "sheets": grid.sheets, "open": open, "rows": all.len() }));
    }
    for at in 0..all.len() {
        let lost: Vec<&Value> = all[inside(&all, at)].iter().filter(|r| r["act"] != "skip").collect();
        if all[at]["act"] == "skip" && level(&all[at]) > 0 && !lost.is_empty() {
            let said = format!("Nothing was imported: row {} is left out, and {} rows inside it would be left out with it. Answer it with `skip_all` when that is right, or give it an item.", all[at]["line"], lost.len());
            return done(said, json!({ "imported": false, "left_out": all[at], "inside": lost }));
        }
    }
    let made = did(cx, "bom.import", json!({ "id": me, "parent": a["new_item"], "mode": if a["mode"] == "replace" { "replace" } else { "add" }, "rows": all }))?;
    let more = if grid.more { " The table is longer than one import can be: the rest was not read." } else { "" };
    let n = |k: &str| made[k].as_u64().unwrap_or(0);
    let left = if n("left") > 0 { format!(" {} rows were not put in, because what they are inside of is left out or keeps its BOM.", n("left")) } else { String::new() };
    let kept: Vec<String> = rows(&made, "kept").iter().map(word).collect();
    let kept = if kept.is_empty() { String::new() } else { format!(" These were released before and keep the BOM they have: {}.", kept.join(", ")) };
    let tree = route(cx, "bom.tree", &json!({ "id": made["id"] }))?;
    done(format!("{} rows put in, {} items made.{left}{kept}{more}", n("put"), n("made")), with(made, json!({ "imported": true, "bom": tree["rows"] })))
}

fn drawings(cx: &Cx, a: &Value) -> Rpc {
    let what = s(a, "do");
    let shows = |fallback: Value| if a["shows"].is_null() { Ok(fallback) } else if a["shows"] == "none" { Ok(Value::Null) } else { item(cx, &a["shows"]).map(|i| json!(i)) };
    if what == "add" {
        let me = item(cx, &a["item"])?;
        let draws = shows(json!(me))?;
        let one = |f: &Value| Ok(with(renamed(f, &[("name", "name"), ("other_number", "number"), ("version", "rev")]), json!({ "upload": upload(cx, &f["file"])?, "draws": draws, "memo": s(f, "memo") })));
        let list = rows(a, "files").iter().map(one).collect::<Out<Vec<_>>>()?;
        if list.is_empty() {
            return Err(tell("`files` is missing. Nothing was done."));
        }
        let made = did(cx, "docs.add", json!({ "item": me, "rows": list }))?;
        let new = rows(&made, "ids").iter().filter_map(Value::as_i64).map(|d| model::brief(cx, d)).collect::<Out<Vec<_>>>()?;
        return done(format!("{} drawings added.", new.len()), json!({ "drawings": new }));
    }
    let docs = items(cx, &a["drawings"])?;
    let Some(first) = docs.first().copied() else { return Err(tell("`drawings` is missing. Nothing was done.")) };
    match what.as_str() {
        "link" => drop(did(cx, "docs.link", json!({ "item": item(cx, &a["item"])?, "docs": docs }))?),
        "unlink" | "pin" => {
            let me = item(cx, &a["item"])?;
            for doc in &docs {
                let link: Option<i64> = db::one(cx.c, "SELECT id FROM links WHERE item = ?1 AND doc = ?2", (me, doc), |r| r.get(0))?;
                let link = link.ok_or_else(|| tell(format!("Drawing {doc} is not linked to this item. Nothing was done.")))?;
                if what == "pin" {
                    did(cx, "docs.pin", json!({ "link": link, "pin": pinned(cx, *doc, &a["version"])? }))?;
                } else {
                    did(cx, "docs.unlink", json!({ "link": link }))?;
                }
            }
        }
        "draws" => {
            if a["shows"].is_null() {
                return Err(tell("`shows` is missing. Nothing was done."));
            }
            for doc in &docs {
                did(cx, "docs.draws", json!({ "doc": doc, "draws": shows(Value::Null)? }))?;
            }
        }
        "still_right" => {
            for doc in &docs {
                did(cx, "docs.still", json!({ "doc": doc }))?;
            }
        }
        "new_file" | "restore" if docs.len() > 1 => return Err(tell("One drawing at a time. Nothing was done.")),
        "new_file" => {
            let out = did(cx, "docs.file", json!({ "doc": first, "upload": upload(cx, &a["file"])?, "memo": s(a, "memo") }))?;
            return done(if out["same"] == true { "This is the file it has already." } else { "The new file is the current one now. Older ones stay." }, out);
        }
        "restore" => {
            let out = did(cx, "docs.restore", json!({ "doc": first, "n": a["file_number"] }))?;
            return done(if out["same"] == true { "This is the file it has already." } else { "The older file is the current one again." }, out);
        }
        _ => return Err(tell("`do` must be add, link, unlink, pin, new_file, restore, draws or still_right.")),
    }
    done("Saved.", json!({ "drawings": docs.iter().map(|d| model::brief(cx, *d)).collect::<Out<Vec<_>>>()? }))
}

/// `by_date`, `by_lot` and what goes with them, over what the change has now.
fn effect_said(cx: &Cx, e: &Value, now: &Value) -> Rpc {
    if e["at_once"] == true && ["start", "end", "lot"].iter().any(|k| given(&e[*k])) {
        return Err(tell("`at_once` goes without days and lot. Nothing was done."));
    }
    let mut eff = if now.is_object() { now.clone() } else { json!({ "by_date": false, "start": null, "end": null, "by_lot": false, "lot": null, "override": false }) };
    if e["at_once"] == true {
        eff = with(eff, json!({ "by_date": false, "start": null, "end": null, "by_lot": false, "lot": null }));
    }
    if given(&e["start"]) || given(&e["end"]) {
        let start = if given(&e["start"]) { e["start"].clone() } else { eff["start"].clone() };
        let end = if given(&e["end"]) { e["end"].clone() } else { start.clone() };
        eff = with(eff, json!({ "by_date": true, "start": start, "end": end }));
    }
    if e["lot"] == "next" {
        eff = with(eff, json!({ "by_lot": true, "lot": null }));
    } else if let Some(n) = lot_said(cx, &e["lot"])? {
        eff = with(eff, json!({ "by_lot": true, "lot": n }));
    }
    if e["override"].is_boolean() {
        eff["override"] = e["override"].clone();
    }
    Ok(eff)
}

fn save_change(cx: &Cx, a: &Value) -> Rpc {
    let now = if given(&a["change"]) { route(cx, "changes.get", &json!({ "id": change(cx, &a["change"])? }))? } else { Value::Null };
    if now["state"].is_string() && now["state"] != "draft" {
        return Err(tell(format!("{} is not a draft. {REOPEN} makes one of it when it waits or was rejected. Nothing was done.", s(&now, "number"))));
    }
    let mut ask = renamed(a, &[("kind", "kind"), ("name", "name"), ("description", "descr"), ("mode", "mode"), ("approvers", "approvers")]);
    if now.is_null() {
        if !given(&a["name"]) {
            return Err(tell("A new change order needs a `name`. Nothing was done."));
        }
        ask = with(json!({ "kind": "eco", "descr": "", "mode": "first", "lines": [], "approvers": [], "suppliers": [] }), ask);
    } else {
        ask["id"] = now["id"].clone();
    }
    let gone = items(cx, &a["remove_items"])?;
    let there = |me: i64| rows(&now, "lines").iter().any(|l| l["item"]["id"] == me);
    if let Some(me) = gone.iter().find(|me| !there(**me)) {
        return Err(tell(format!("{} is not in this change. Nothing was done.", title(&model::brief(cx, *me)?))));
    }
    if rows(a, "items").is_empty() && (a["with_parents"] == true || a["with_children"] == true) {
        return Err(tell("`with_parents` and `with_children` go with `items`. Nothing was done."));
    }
    let mut wanted: Vec<(i64, Value)> = vec![];
    for r in rows(a, "items") {
        let me = item(cx, &r["item"])?;
        for (flag, way) in [("with_parents", "up"), ("with_children", "down")] {
            if a[flag] == true {
                let near = route(cx, "changes.around", &json!({ "item": me, "way": way }))?;
                wanted.extend(rows(&near, "items").iter().filter_map(|b| Some((b["id"].as_i64()?, json!({})))));
            }
        }
        wanted.insert(0, (me, r.clone()));
    }
    if !wanted.is_empty() || !gone.is_empty() {
        // Drawings that came along by themselves are not stored, so they go on following their item.
        let sql = "SELECT item, auto, next_status, CASE own_rev WHEN 1 THEN next_rev END FROM change_lines WHERE change = ?1 ORDER BY pos";
        let mut lines: Vec<Value> = db::all(cx.c, sql, [now["id"].as_i64()], |r| {
            Ok(json!({ "item": r.get::<_, i64>(0)?, "auto": r.get::<_, bool>(1)?, "next_status": r.get::<_, String>(2)?, "next_rev": r.get::<_, Option<String>>(3)? }))
        })?;
        lines.retain(|l| !gone.iter().any(|g| l["item"] == *g));
        let along = |me: i64| rows(&now, "lines").iter().any(|l| l["auto"] == true && l["item"]["id"] == me);
        for (me, r) in wanted {
            let at = lines.iter().position(|l| l["item"] == me);
            let line = match at {
                Some(n) => &mut lines[n],
                None => {
                    lines.push(json!({ "item": me, "auto": along(me), "next_status": model::item(cx, me)?.status }));
                    lines.last_mut().ok_or_else(|| tell("nothing to change"))?
                }
            };
            if given(&r["status"]) {
                if line["next_status"] != r["status"]
                    && let Some(l) = line.as_object_mut()
                {
                    l.remove("next_rev");
                }
                line["next_status"] = r["status"].clone();
            }
            if given(&r["version"]) {
                line["next_rev"] = json!(model::rev_typed(&word(&r["version"])));
            }
        }
        ask["lines"] = json!(lines);
    }
    if a["effect"].is_object() {
        ask["eff"] = effect_said(cx, &a["effect"], &now["eff"])?;
    }
    if a["suppliers"].is_array() {
        ask["suppliers"] = json!(rows(a, "suppliers").iter().map(|v| supplier(cx, v)).collect::<Out<Vec<_>>>()?);
    }
    if a["add_files"].is_array() {
        ask["add_files"] = json!(rows(a, "add_files").iter().map(|f| upload(cx, f)).collect::<Out<Vec<_>>>()?);
    }
    if a["drop_files"].is_array() {
        ask["drop_files"] = json!(rows(a, "drop_files").iter().map(|f| file_in(&now, f)).collect::<Out<Vec<_>>>()?);
    }
    let saved = did(cx, "changes.save", ask.clone())?;
    let me = id(&saved, "id")?;
    taken(cx, a, &ask, &saved, &gone)?;
    let checked = route(cx, "changes.check", &json!({ "id": me }))?;
    let out = route(cx, "changes.get", &json!({ "id": me }))?;
    let said = checks_said(&cx.env, &checked["checks"]);
    let errors = rows(&checked, "checks").iter().filter(|c| c["level"] == "error").count();
    let next = if errors == 0 { format!("{SUBMIT} asks for the approval.") } else { format!("{errors} errors must be corrected before the approval.") };
    done(format!("{} is saved as a draft. {next}", s(&out, "number")), with(out, json!({ "checks_said": said })))
}

/// The screen's method keeps what fits and drops the rest, for the screen shows what came out. Here that is an error.
fn taken(cx: &Cx, a: &Value, ask: &Value, saved: &Value, gone: &[i64]) -> Out<()> {
    let line = |me: i64| rows(saved, "lines").iter().find(|l| l["item"]["id"] == me);
    for r in rows(a, "items") {
        let me = item(cx, &r["item"])?;
        let l = line(me).ok_or_else(|| tell("An item was not taken into the change. Nothing was done."))?;
        if given(&r["status"]) && l["next_status"] != r["status"] {
            let why = if saved["kind"] == "dco" { "a document change keeps every status".to_string() } else { format!("it is `{}` now, and a status never goes back", s(l, "now_status")) };
            return Err(tell(format!("{} cannot get the status `{}`: {why}. Nothing was done.", title(&l["item"]), s(r, "status"))));
        }
        let rev = model::rev_typed(&word(&r["version"]));
        if given(&r["version"]) && l["next_rev"] != rev.as_str() {
            return Err(tell(format!("{} gets version {} and not `{rev}`: a version can be chosen only when the status goes up. Nothing was done.", title(&l["item"]), s(l, "next_rev"))));
        }
        if given(&r["version"]) && !model::rev_fits(&s(l, "next_status"), &rev) {
            return Err(tell(format!("`{rev}` is no version for the status `{}`: a prototype has 1 to 999, production has letters without I, O, Q, S, X and Z. Nothing was done.", s(l, "next_status"))));
        }
    }
    if let Some(l) = gone.iter().find_map(|me| line(*me)) {
        return Err(tell(format!("{} comes along with an item it is linked to. Unlink it, or take that item out. Nothing was done.", title(&l["item"]))));
    }
    for (k, v) in ask["eff"].as_object().into_iter().flatten() {
        if saved["eff"][k] != *v {
            return Err(tell(format!("`{k}` of `effect` was not taken: {v}. Nothing was done.")));
        }
    }
    Ok(())
}

fn file_in(change: &Value, v: &Value) -> Rpc {
    let hit = rows(change, "files").iter().find(|f| f["id"] == *v || (v.is_string() && f["name"] == *v));
    hit.map(|f| f["id"].clone()).ok_or_else(|| tell(format!("The change has no file `{}`. Nothing was done.", word(v))))
}

/// The part of a lot that is meant, as `item:release`: one lot can hold an item in two versions.
fn part_of(cx: &Cx, planned: &Value, r: &Value) -> Out<String> {
    let part = item(cx, &r["item"])?;
    let name = title(&model::brief(cx, part)?);
    let all: Vec<&Value> = rows(planned, "rows").iter().filter(|p| p["item"]["id"] == part).collect();
    if all.is_empty() {
        return Err(tell(format!("{name} is not inside this item. Nothing was done.")));
    }
    let rev = model::rev_typed(&word(&r["version"]));
    let hits: Vec<&&Value> = all.iter().filter(|p| rev.is_empty() || p["rev"] == rev.as_str()).collect();
    match hits[..] {
        [one] if one["rel"].is_null() => Err(tell(format!("{name} has no released version, so it is not part of the lot. Nothing was done."))),
        [one] => Ok(format!("{part}:{}", one["rel"])),
        _ => {
            let revs: Vec<String> = all.iter().map(|p| s(p, "rev")).collect();
            Err(tell(format!("This lot holds {name} in version {}. Nothing was done. Say which one with `version`.", revs.join(" and "))))
        }
    }
}

fn save_lot(cx: &Cx, a: &Value) -> Rpc {
    if given(&a["lot"]) {
        let me = lot(cx, &a["lot"])?;
        let now = route(cx, "lots.get", &json!({ "id": me }))?;
        if ["item", "version", "with_parts", "part_quantities"].iter().any(|k| given(&a[*k])) {
            return Err(tell("The item, version and parts of a lot cannot be changed. Make a new lot and let the user delete this one. Nothing was done."));
        }
        if !["due", "labels", "note", "state", "quantity"].iter().any(|k| !a[*k].is_null()) {
            return Err(tell("Nothing to change was given."));
        }
        let kept = json!({ "id": me, "due": now["due"], "labels": now["labels"], "note": now["note"], "state": now["state"] });
        let ask = with(kept, renamed(a, &[("due", "due"), ("labels", "labels"), ("note", "note"), ("state", "state"), ("quantity", "qty")]));
        did(cx, "lots.save", ask)?;
        return done(format!("{} is saved.", s(&now, "number")), route(cx, "lots.get", &json!({ "id": me }))?);
    }
    let me = item(cx, &a["item"])?;
    let (Some(qty), true) = (a["quantity"].as_i64(), given(&a["due"])) else { return Err(tell("A new lot needs `quantity` and `due`. Nothing was done.")) };
    let children = a["with_parts"] != false;
    if !children && !rows(a, "part_quantities").is_empty() {
        return Err(tell("`part_quantities` go with the parts, and `with_parts` is false. Nothing was done."));
    }
    let mut plan = json!({ "item": me, "qty": qty, "children": children, "set": {} });
    if given(&a["version"]) {
        plan["rel"] = json!(release(cx, me, &word(&a["version"]))?);
    }
    let planned = route(cx, "lots.plan", &plan)?;
    let (mut set, mut off) = (Map::new(), vec![]);
    for r in rows(a, "part_quantities") {
        let key = part_of(cx, &planned, r)?;
        let n = model::number_arg(&r["quantity"], &cx.env.lang);
        let Some(amount) = model::qty(&n) else { return Err(tell(format!("`{n}` is no quantity. Nothing was done."))) };
        if set.contains_key(&key) || off.contains(&key) {
            return Err(tell("`part_quantities` names a part twice. Nothing was done."));
        }
        if amount == 0 {
            off.push(key);
        } else {
            set.insert(key, json!(n));
        }
    }
    let ask = json!({ "item": me, "rel": planned["rel"], "qty": qty, "due": a["due"], "labels": a["labels"], "note": s(a, "note"), "children": children, "set": set, "off": off });
    let made = did(cx, "lots.make", ask)?;
    if given(&a["state"]) && a["state"] != "wait" {
        did(cx, "lots.save", json!({ "id": made["id"], "due": a["due"], "labels": a["labels"].as_array().cloned().unwrap_or_default(), "note": s(a, "note"), "state": a["state"] }))?;
    }
    let hint = if planned["hint"].is_object() { format!(" {}", in_english(&cx.env, &s(&planned["hint"], "key"), &planned["hint"]["vars"])) } else { String::new() };
    done(format!("{} is made with version {}.{hint}", s(&made, "number"), s(&planned, "rev")), route(cx, "lots.get", &json!({ "id": made["id"] }))?)
}

fn save_supplier(cx: &Cx, a: &Value) -> Rpc {
    let mut ask = renamed(a, &[("name", "name"), ("person", "person"), ("mail", "mail"), ("phone", "phone"), ("note", "note"), ("ended", "ended")]);
    let some = ask.as_object().is_some_and(|f| !f.is_empty());
    if !some && rows(a, "stopped_items").is_empty() && rows(a, "started_items").is_empty() {
        return Err(tell("Nothing to save was given."));
    }
    let me = if given(&a["supplier"]) {
        let me = supplier(cx, &a["supplier"])?;
        let all = route(cx, "suppliers.list", &json!({}))?;
        let now = rows(&all, "rows").iter().find(|r| r["id"] == me).cloned().unwrap_or(Value::Null);
        ask = with(renamed(&now, &[("name", "name"), ("person", "person"), ("mail", "mail"), ("phone", "phone"), ("note", "note"), ("ended", "ended")]), ask);
        ask["id"] = json!(me);
        me
    } else {
        id(&did(cx, "suppliers.save", ask.clone())?, "id")?
    };
    if some && given(&a["supplier"]) {
        did(cx, "suppliers.save", ask)?;
    }
    for (list, on) in [("stopped_items", true), ("started_items", false)] {
        for i in items(cx, &a[list])? {
            did(cx, "suppliers.stop", json!({ "supplier": me, "item": i, "on": on }))?;
        }
    }
    let all = route(cx, "suppliers.list", &json!({}))?;
    done("Saved.", json!({ "supplier": rows(&all, "rows").iter().find(|r| r["id"] == me) }))
}

/// Items of a delivery with the release to send: the named version, else the last one.
fn to_send(cx: &Cx, v: &Value) -> Out<Vec<Value>> {
    let one = |r: &Value| {
        let me = item(cx, if r.is_object() { &r["item"] } else { r })?;
        let rel = if given(&r["version"]) { json!(release(cx, me, &word(&r["version"]))?) } else { Value::Null };
        Ok(with(json!({ "item": me }), if rel.is_null() { json!({}) } else { json!({ "rel": rel }) }))
    };
    v.as_array().into_iter().flatten().map(one).collect()
}

fn save_delivery(cx: &Cx, a: &Value) -> Rpc {
    let what = s(a, "do");
    let me = if what == "prepare" { 0 } else { delivery(cx, &a["delivery"])? };
    let now = if me == 0 { Value::Null } else { route(cx, "deliveries.get", &json!({ "id": me }))? };
    // The lines of the items that were named, or all. Another version than the one in it is another drawing.
    let lines = || -> Out<Vec<Value>> {
        let all = rows(&now, "lines");
        if rows(a, "items").is_empty() {
            return Ok(all.iter().map(|l| l["id"].clone()).collect());
        }
        let one = |r: &Value| {
            let me = item(cx, if r.is_object() { &r["item"] } else { r })?;
            let Some(l) = all.iter().find(|l| l["item"]["id"] == me) else {
                return Err(tell(format!("{} is not in this delivery. Nothing was done.", title(&model::brief(cx, me)?))));
            };
            let rev = model::rev_typed(&word(&r["version"]));
            if !rev.is_empty() && l["rev"] != rev.as_str() {
                return Err(tell(format!("This delivery holds {} in version {}, not {rev}. Nothing was done. Ask the user which version the supplier means.", title(&l["item"]), s(l, "rev"))));
            }
            Ok(l["id"].clone())
        };
        rows(a, "items").iter().map(one).collect()
    };
    let mut said = String::from("Saved.");
    if what == "edit" && !["supplier", "items", "reply_due", "message", "change"].iter().any(|k| !a[*k].is_null()) {
        return Err(tell("Nothing to change was given."));
    }
    let me = match what.as_str() {
        "prepare" | "edit" => {
            let mut ask = renamed(a, &[("reply_due", "reply_due"), ("message", "message")]);
            if given(&a["change"]) {
                ask["change"] = json!(change(cx, &a["change"])?);
            }
            if me == 0 {
                ask["supplier"] = json!(supplier(cx, &a["supplier"])?);
                ask["items"] = json!(to_send(cx, &a["items"])?);
                if ask["reply_due"].is_null() {
                    ask["reply_due"] = json!(model::plus(&cx.today, 7));
                }
            } else {
                let kept: Vec<Value> = rows(&now, "lines").iter().map(|l| json!({ "item": l["item"]["id"], "rel": l["rel"] })).collect();
                let before = json!({ "id": me, "supplier": now["supplier"]["id"], "items": kept, "reply_due": now["reply_due"], "message": now["message"], "change": now["change"]["id"] });
                ask = with(before, ask);
                if a["items"].is_array() {
                    ask["items"] = json!(to_send(cx, &a["items"])?);
                }
                if given(&a["supplier"]) {
                    ask["supplier"] = json!(supplier(cx, &a["supplier"])?);
                }
            }
            id(&did(cx, "deliveries.save", ask)?, "id")?
        }
        "message" => {
            let lang = if given(&a["language"]) { a["language"].clone() } else { json!(cx.env.lang) };
            return done(SENDS, route(cx, "deliveries.words", &json!({ "id": me, "lang": lang }))?);
        }
        "mark_sent" => {
            let ask = json!({ "id": me, "day": if given(&a["day"]) { s(a, "day") } else { cx.today.clone() }, "how": if given(&a["how"]) { s(a, "how") } else { "other".into() } });
            did(cx, "deliveries.sent", ask)?;
            said = format!("Written down as sent, {} times in all.", rows(&now, "sends").len() + 1);
            me
        }
        "mark_opened" | "mark_confirmed" => {
            if rows(&now, "sends").is_empty() {
                return Err(tell("This delivery is not marked as sent yet. Nothing was done."));
            }
            let kind = what.trim_start_matches("mark_");
            let day = if given(&a["day"]) { s(a, "day") } else { cx.today.clone() };
            let time = if given(&a["time"]) { a["time"].clone() } else { Value::Null };
            let list: Vec<Value> = lines()?.into_iter().map(|l| json!({ "line": l, "kind": kind, "day": day, "time": time, "person": s(a, "person"), "note": s(a, "note") })).collect();
            let named = list.len() as u64;
            let out = did(cx, "deliveries.ack", json!({ "rows": list }))?;
            let n = out["n"].as_u64().unwrap_or(0);
            if n == 0 {
                return Err(tell(format!("All {named} items are marked as {kind} already, so nothing was written down. `take_back` removes a wrong mark.")));
            }
            let skipped = out["skipped"].as_u64().unwrap_or(named - n);
            said = format!("{n} items marked as {kind}.{}", if skipped > 0 { format!(" {skipped} were marked before and stay as they are.") } else { String::new() });
            me
        }
        "take_back" => {
            let kind = if a["mark"] == "opened" { "opened" } else { "confirmed" };
            let marked = |l: &&Value| rows(&now, "lines").iter().any(|r| r["id"] == **l && r[kind].is_object());
            let list: Vec<Value> = lines()?.iter().filter(marked).cloned().collect();
            if list.is_empty() {
                return Err(tell(format!("Nothing in it is marked as {kind}.")));
            }
            said = format!("{} marks taken back.", list.len());
            for line in list {
                did(cx, "deliveries.unack", json!({ "line": line, "kind": kind }))?;
            }
            me
        }
        _ => return Err(tell("`do` must be prepare, edit, message, mark_sent, mark_opened, mark_confirmed or take_back.")),
    };
    done(format!("{said} {SENDS}"), route(cx, "deliveries.get", &json!({ "id": me }))?)
}

fn export(cx: &Cx, a: &Value) -> Rpc {
    let what = s(a, "what");
    let made = match what.as_str() {
        "bom_tree" | "bom_table" | "bom_total" | "history" => {
            let me = item(cx, &a["item"])?;
            let what = match what.as_str() {
                "bom_tree" => "tree",
                "bom_table" => "flat",
                "bom_total" => "rollup",
                _ => "history",
            };
            route(cx, "export", &json!({ "what": what, "id": me, "hist": moment(cx, me, a)? }))?
        }
        "drawing" => route(cx, "docs.take", &json!({ "doc": item(cx, &a["item"])?, "n": a["file_number"] }))?,
        "change_file" => {
            let now = route(cx, "changes.get", &json!({ "id": change(cx, &a["change"])? }))?;
            route(cx, "changes.take_file", &json!({ "file": file_in(&now, &a["file"])? }))?
        }
        "delivery" => route(cx, "deliveries.pack", &json!({ "id": delivery(cx, &a["delivery"])? }))?,
        _ => return Err(tell("`what` must be bom_tree, bom_table, bom_total, history, drawing, change_file or delivery.")),
    };
    let names: Vec<&str> = rows(&made, "files").iter().filter_map(Value::as_str).map(|f| f.rsplit('/').next().unwrap_or(f)).collect();
    let paths: Vec<String> = rows(&made, "files").iter().filter_map(Value::as_str).map(|f| cx.env.data.join(f).display().to_string()).collect();
    Ok(json!({ "summary": format!("Made for the Downloads folder: {}.", names.join(", ")), "files": made["files"], "result": { "names": names, "paths": paths } }))
}

// ---------- cards ----------

type Rows = Vec<(String, String)>;

/// The words of a card, in the language the person reads it in.
struct Card<'a> {
    a: &'a Asked<'a>,
    rows: Rows,
}

impl Card<'_> {
    fn t(&self, key: &str) -> String {
        self.a.t(key, &[])
    }

    fn put(&mut self, key: &str, value: impl Into<String>) {
        let value = value.into();
        if !value.trim().is_empty() {
            self.rows.push((self.t(key), value));
        }
    }

    /// Up to a dozen lines, and how many more there are.
    fn list(&mut self, key: &str, mut all: Vec<String>) {
        if all.len() > NAMED {
            let more = self.a.t("card.more", &[("n", (all.len() - NAMED).to_string())]);
            all.truncate(NAMED);
            all.push(more);
        }
        self.put(key, all.join("\n"));
    }

    fn effect(&self, e: &Value) -> String {
        let mut out = vec![];
        if given(&e["start"]) {
            out.push(self.a.t("card.effect_from", &[("day", s(e, "start"))]));
        }
        if given(&e["end"]) {
            out.push(self.a.t("card.effect_until", &[("day", s(e, "end"))]));
        }
        match e["lot"].as_i64() {
            Some(n) => out.push(self.a.t("card.effect_lot", &[("lot", lot_name(n))])),
            None if e["by_lot"] == true => out.push(self.t("card.effect_next_lot")),
            None => {}
        }
        if out.is_empty() { self.t("card.effect_none") } else { out.join("\n") }
    }

    /// `100-00002 브라켓: A → B (시작품 → 양산)`, every line, for a release is of all of them.
    fn versions(&self, change: &Value) -> String {
        let rev = |r: String| if r.is_empty() { "-".to_string() } else { r };
        let one = |l: &Value| {
            let status = |k: &str| self.t(&format!("status.{}", s(l, k)));
            let (was, next) = (status("now_status"), status("next_status"));
            let status = if was == next { next } else { format!("{was} → {next}") };
            format!("{}: {} → {} ({status})", title(&l["item"]), rev(s(l, "now_rev")), rev(s(l, "next_rev")))
        };
        rows(change, "lines").iter().map(one).collect::<Vec<_>>().join("\n")
    }

    fn change(&mut self, now: &Value) {
        self.put("card.number", format!("{} {}", s(now, "number"), s(now, "name")));
    }

    fn diffs(&self, all: &[Value]) -> Vec<String> {
        let one = |d: &Value| {
            let field = s(d, "field");
            let coded = |v: &Value| match (field.as_str(), v.as_str()) {
                (_, None) => "-".to_string(),
                ("status" | "category" | "unit", Some(t)) => self.t(&format!("{field}.{t}")),
                (_, Some(t)) => t.to_string(),
            };
            let label = field.split_once(':').map_or_else(|| self.t(&format!("field.{field}")), |(_, rest)| rest.to_string());
            format!("{label}: {} → {}", coded(&d["old"]), coded(&d["new"]))
        };
        all.iter().map(one).collect()
    }

    fn plan(self, title: &str, touches: Vec<String>, work: impl FnOnce(&Connection) -> Rpc + 'static) -> Out<Plan> {
        Ok(Plan::card(self.t(title), self.rows, &touches, work))
    }
}

/// The work of a card or of an action without one, in its transaction.
fn work(a: &Asked, method: &'static str, args: Value, said: String) -> impl FnOnce(&Connection) -> Rpc + 'static {
    let env = a.app.env();
    let today = model::today();
    move |c| {
        let kept = env.clone();
        let cx = Cx { c, env, today, at: plugin_kit::now_ms(), by: "ai", sample: false };
        let run = || {
            let out = did(&cx, method, args)?;
            // The answer to an approval that found errors holds nothing but them.
            if out["checks"].is_array() && out["id"].is_null() && method != "changes.check" {
                return Err(tell(format!("Nothing was done, because the check found errors. {}", checks_said(&cx.env, &out["checks"]).join(" "))));
            }
            db::bump(c)?;
            done(said, out)
        };
        run().map_err(|e| plainly(&kept, e))
    }
}

/// The items of a change as they are now: their edits do not touch the change itself.
fn items_of(cx: &Cx, change: i64) -> Out<String> {
    let sql = "SELECT l.item, i.v FROM change_lines l JOIN items i ON i.id = l.item WHERE l.change = ?1 ORDER BY l.item";
    Ok(format!("{:?}", db::all(cx.c, sql, [change], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?))
}

/// The check writes down what it found, so on a card it is tried and undone.
fn checked(cx: &Cx, change: i64) -> Rpc {
    cx.c.execute_batch("SAVEPOINT look")?;
    let out = route(cx, "changes.check", &json!({ "id": change }));
    cx.c.execute_batch("ROLLBACK TO look; RELEASE look")?;
    out
}

pub fn plan(a: &Asked) -> Out<Plan> {
    let cx = Cx::new(a.app, a.db, "ai");
    let edit = EDITS.iter().find(|e| e.name == a.tool).ok_or_else(|| tell(format!("unknown tool: {}", a.tool)))?;
    let needs = edit.acts.iter().find(|x| x.name == a.action).map_or(&[][..], |x| x.needs);
    extra(a.args, &format!("`{}`", a.action), &|k| k == "action" || needs.contains(&k))?;
    let props = with((edit.props)(), json!({ "action": { "type": "string" } }));
    if let Some(why) = ai::misfit(a.args, &object(props, &[]), "arguments", true) {
        return Err(tell(format!("{why}. Nothing was done.")));
    }
    let made = match a.tool {
        REVERT => revert(&cx, a),
        SUBMIT => submit(&cx, a),
        DECIDE => decide(&cx, a),
        REOPEN => reopen(&cx, a),
        EFFECT => effectivity(&cx, a),
        DELETE => delete(&cx, a),
        SAMPLES => samples(&cx, a),
        _ => Err(tell(format!("unknown tool: {}", a.tool))),
    };
    made.map_err(|e| plainly(&cx.env, e))
}

fn revert(cx: &Cx, a: &Asked) -> Out<Plan> {
    let me = item(cx, &a.args["item"])?;
    let now = route(cx, "items.get", &json!({ "id": me }))?;
    if now["can"]["edit"].is_object() {
        return Err(Fault(USER_ERROR, format!("error.{}|{}", s(&now["can"]["edit"], "key"), now["can"]["edit"]["vars"])));
    }
    if now["last"].is_null() {
        return Err(Fault(USER_ERROR, "error.no_release".into()));
    }
    if now["changed"] != true {
        return Err(tell(format!("{} has no edits since its last release.", title(&now))));
    }
    let look = route(cx, "items.revert_look", &json!({ "id": me }))?;
    let mut card = Card { a, rows: vec![] };
    card.put("card.item", title(&now));
    let diffs = card.diffs(rows(&look, "diffs"));
    card.list("card.thrown", diffs);
    card.list("card.lost", rows(&look, "lost").iter().map(word).collect());
    card.plan("card.revert_item", vec![now["v"].to_string(), look.to_string()], work(a, "items.revert", json!({ "id": me }), format!("{} is back at its last release.", title(&now))))
}

fn people(now: &Value) -> Vec<String> {
    rows(now, "approvers").iter().map(|p| s(p, "name")).collect()
}

fn submit(cx: &Cx, a: &Asked) -> Out<Plan> {
    let me = change(cx, &a.args["change"])?;
    let now = route(cx, "changes.get", &json!({ "id": me }))?;
    if now["state"] != "draft" {
        return Err(tell(format!("{} is not a draft. Nothing was done.", s(&now, "number"))));
    }
    let found = checked(cx, me)?;
    if rows(&found, "checks").iter().any(|c| c["level"] == "error") {
        return Err(tell(format!("The approval cannot be asked for yet. {}", checks_said(&cx.env, &found["checks"]).join(" "))));
    }
    let mut card = Card { a, rows: vec![] };
    card.change(&now);
    card.put("card.versions", card.versions(&now));
    card.put("card.effect", card.effect(&now["eff"]));
    card.list("card.approvers", people(&now));
    let said = |c: &Value| in_words(&cx.env, a.lang, &s(c, "key"), &c["vars"]);
    card.list("card.warnings", rows(&found, "checks").iter().map(said).collect());
    card.put("card.note", card.t("card.locks"));
    let touches = vec![now.to_string(), items_of(cx, me)?, found["checks"].to_string()];
    card.plan("card.submit_change", touches, work(a, "changes.submit", json!({ "id": me }), format!("{} waits for approval. Its items are locked.", s(&now, "number"))))
}

fn waiting(now: &Value) -> Out<()> {
    if now["state"] == "open" && now["result"] == "none" { Ok(()) } else { Err(tell(format!("{} does not wait for approval. Nothing was done.", s(now, "number")))) }
}

fn decide(cx: &Cx, a: &Asked) -> Out<Plan> {
    let me = change(cx, &a.args["change"])?;
    let now = route(cx, "changes.get", &json!({ "id": me }))?;
    waiting(&now)?;
    let yes = a.action == "approve";
    let name = s(a.args, "approver");
    let all = rows(&now, "approvers");
    let who = all.iter().find(|p| if name.is_empty() { p["me"] == true } else { s(p, "name") == name });
    model::past_day(cx, a.args)?;
    let who = who.ok_or_else(|| tell(format!("`{name}` is no approver of this change. They are: {}. Nothing was done.", people(&now).join(", "))))?;
    if who["decision"].is_string() {
        return Err(tell(format!("{} has answered already. Nothing was done.", s(who, "name"))));
    }
    let said = |d: &str| all.iter().filter(|p| p["decision"] == d).count() as i64;
    let (n, need) = (all.len() as i64, now["need"].as_i64().unwrap_or(1));
    let decided = now["mode"] == "first" || if yes { said("yes") + 1 >= need } else { said("no") + 1 > n - need };
    let mut card = Card { a, rows: vec![] };
    card.change(&now);
    card.put("card.who", if who["me"] == true { s(who, "name") } else { a.t("card.for_other", &[("name", s(who, "name"))]) });
    card.put(if yes { "card.versions" } else { "card.not_released" }, card.versions(&now));
    if yes {
        card.put("card.effect", card.effect(&now["eff"]));
        card.list("card.suppliers", rows(&now, "suppliers").iter().map(|x| s(x, "name")).collect());
    }
    card.put("card.memo", s(a.args, "memo"));
    card.put("card.day", s(a.args, "day"));
    let note = match (decided, yes) {
        (false, _) => "card.not_yet",
        (true, true) => "card.forever",
        (true, false) => "card.rejected",
    };
    card.put("card.note", card.t(note));
    let mut args = json!({ "id": me, "decision": if yes { "yes" } else { "no" }, "memo": s(a.args, "memo") });
    if who["me"] != true {
        args["name"] = who["name"].clone();
    }
    if given(&a.args["day"]) {
        args["day"] = a.args["day"].clone();
    }
    let done = match (decided, yes) {
        (false, _) => format!("The answer is written down. {} still waits for others.", s(&now, "number")),
        (true, true) => format!("{} is approved and its versions are released. {SENDS}", s(&now, "number")),
        (true, false) => format!("{} is rejected. Nothing was released.", s(&now, "number")),
    };
    let touches = vec![now.to_string(), items_of(cx, me)?];
    card.plan(if yes { "card.approve" } else { "card.reject" }, touches, work(a, "changes.decide", args, done))
}

fn reopen(cx: &Cx, a: &Asked) -> Out<Plan> {
    let me = change(cx, &a.args["change"])?;
    let now = route(cx, "changes.get", &json!({ "id": me }))?;
    if now["state"] != "open" {
        return Err(tell(format!("{} is neither waiting nor rejected. Nothing was done.", s(&now, "number"))));
    }
    let mut card = Card { a, rows: vec![] };
    card.change(&now);
    card.put("card.versions", card.versions(&now));
    let answered = rows(&now, "approvers").iter().filter(|p| p["decision"].is_string());
    let answers: Vec<String> = answered.map(|p| format!("{}: {}", s(p, "name"), a.t(if p["decision"] == "yes" { "eco.approved" } else { "eco.rejected" }, &[]))).collect();
    let back = a.action == "reopen";
    if back {
        card.list("card.lost", answers);
    }
    card.put("card.note", card.t(if back { "card.answers_lost" } else { "card.no_reopen" }));
    let (title, method, said) = if back { ("card.reopen", "changes.reopen", "is a draft again") } else { ("card.withdraw", "changes.withdraw", "is withdrawn. Nothing was released") };
    card.plan(title, vec![now.to_string()], work(a, method, json!({ "id": me }), format!("{} {said}.", s(&now, "number"))))
}

fn effectivity(cx: &Cx, a: &Asked) -> Out<Plan> {
    let me = item(cx, &a.args["item"])?;
    let now = model::item(cx, me)?;
    let rel = now.rel.ok_or_else(|| Fault(USER_ERROR, "error.no_release".into()))?;
    let sql = "SELECT rev, starts, ends, lot FROM releases WHERE id = ?1";
    let read = db::one(cx.c, sql, [rel], |r| Ok((r.get::<_, String>(0)?, json!({ "start": r.get::<_, Option<String>>(1)?, "end": r.get::<_, Option<String>>(2)?, "lot": r.get::<_, Option<i64>>(3)? }))))?;
    let (rev, old) = read.ok_or_else(|| Fault(USER_ERROR, "error.gone".into()))?;
    let new = if a.action == "clear" {
        json!({ "start": null, "end": null, "lot": null })
    } else {
        let start = model::day_arg(a.args, "start")?;
        let end = model::day_arg(a.args, "end")?.or_else(|| start.clone());
        if start.is_none() && end.is_some() {
            return Err(Fault(USER_ERROR, "error.dates_both".into()));
        }
        if start > end {
            return Err(Fault(USER_ERROR, "error.dates_order".into()));
        }
        json!({ "start": start, "end": end, "lot": lot_said(cx, &a.args["lot"])? })
    };
    if a.action == "set" && new.as_object().is_some_and(|n| n.values().all(Value::is_null)) {
        return Err(tell("Give `start` or `lot`. `clear` removes both. Nothing was done."));
    }
    if new == old {
        return Err(tell("It is like this already. Nothing was done."));
    }
    let mut card = Card { a, rows: vec![] };
    card.put("card.item", format!("{} · {rev}", now.title()));
    card.put("card.from", card.effect(&old));
    card.put("card.to", card.effect(&new));
    let touches = vec![now.v.to_string(), rel.to_string(), old.to_string(), new.to_string()];
    card.plan("card.set_effectivity", touches, work(a, "effect.set", with(new, json!({ "item": me })), format!("Saved for {} version {rev}.", now.title())))
}

fn delete(cx: &Cx, a: &Asked) -> Out<Plan> {
    let mut card = Card { a, rows: vec![] };
    let key = format!("card.delete_{}", a.action);
    let (method, me, what, touches) = match a.action {
        "item" => {
            let me = item(cx, &a.args["item"])?;
            let now = route(cx, "items.get", &json!({ "id": me }))?;
            let why = &now["can"]["delete"];
            if why.is_object() {
                return Err(Fault(USER_ERROR, format!("error.{}|{}", s(why, "key"), why["vars"])));
            }
            card.put("card.item", title(&now));
            for (label, n) in [("card.bom_lines", &now["bom_count"]), ("card.drawings", &now["doc_count"])] {
                card.put(label, if *n == 0 { String::new() } else { n.to_string() });
            }
            ("items.delete", me, title(&now), now.to_string())
        }
        "change" => {
            let me = change(cx, &a.args["change"])?;
            let now = route(cx, "changes.get", &json!({ "id": me }))?;
            if now["state"] != "draft" {
                return Err(Fault(USER_ERROR, "error.not_draft".into()));
            }
            card.change(&now);
            card.list("card.which", rows(&now, "lines").iter().map(|l| title(&l["item"])).collect());
            ("changes.delete", me, s(&now, "number"), now.to_string())
        }
        "lot" => {
            let me = lot(cx, &a.args["lot"])?;
            let now = route(cx, "lots.get", &json!({ "id": me }))?;
            card.put("card.number", s(&now, "number"));
            card.put("card.item", format!("{} · {}", title(&now["item"]), s(&now, "rev")));
            card.put("card.quantity", now["qty"].to_string());
            card.put("card.state", card.t(&format!("lotstate.{}", s(&now, "state"))));
            ("lots.delete", me, s(&now, "number"), now.to_string())
        }
        "supplier" => {
            let me = supplier(cx, &a.args["supplier"])?;
            let all = route(cx, "suppliers.list", &json!({}))?;
            let now = rows(&all, "rows").iter().find(|r| r["id"] == me).cloned().unwrap_or(Value::Null);
            if now["sent"].as_i64().unwrap_or(0) > 0 {
                return Err(Fault(USER_ERROR, "error.supplier_used".into()));
            }
            card.put("card.name", s(&now, "name"));
            card.put("card.who", s(&now, "person"));
            ("suppliers.delete", me, s(&now, "name"), now.to_string())
        }
        _ => {
            let me = delivery(cx, &a.args["delivery"])?;
            let now = route(cx, "deliveries.get", &json!({ "id": me }))?;
            if !rows(&now, "sends").is_empty() {
                return Err(Fault(USER_ERROR, "error.sent_already".into()));
            }
            card.put("card.name", s(&now["supplier"], "name"));
            card.list("card.which", rows(&now, "lines").iter().map(|l| format!("{} · {}", title(&l["item"]), s(l, "rev"))).collect());
            ("deliveries.delete", me, format!("The delivery to {}", s(&now["supplier"], "name")), now.to_string())
        }
    };
    card.put("card.note", card.t("card.forever"));
    card.plan(&key, vec![touches], work(a, method, json!({ "id": me }), format!("{what} is deleted.")))
}

fn samples(cx: &Cx, a: &Asked) -> Out<Plan> {
    if a.action == "load" {
        return Ok(Plan::quiet(work(a, "sample.load", json!({}), "The example data is there. All of it is made up.".into())));
    }
    let mut card = Card { a, rows: vec![] };
    let mut counts = vec![];
    for (table, key) in [("items", "nav.items"), ("changes", "nav.changes"), ("lots", "nav.lots"), ("suppliers", "nav.suppliers")] {
        let n = db::count(cx.c, &format!("SELECT count(*) FROM {table} WHERE sample = 1"), [])?;
        card.put(key, if n == 0 { String::new() } else { n.to_string() });
        counts.push(n.to_string());
    }
    if counts.iter().all(|n| n == "0") {
        return Err(tell("There is no example data."));
    }
    card.put("card.note", card.t("sample.clear_body"));
    card.plan("card.clear_sample", counts, work(a, "sample.clear", json!({}), "The example data is removed.".into()))
}
