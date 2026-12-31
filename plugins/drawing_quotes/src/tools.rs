//! What an assistant can do here: the same data and actions as the screen. Prices are the person's to decide, so every change of one
//! shows a card with the unit price before and after.
use crate::app::{is_reading, running, work};
use crate::check::{self, obj, same};
use crate::lines::{self, METHODS, MODES, SCOPES};
use crate::num::{CURRENCIES, digits, int};
use crate::parts::{self, OUTCOMES, STATUSES};
use crate::{draft, files, history, import, read, rules, setup, similar};
use plugin_kit::rpc::{Fault, Out, Rpc, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, Tool, done, tell};
use plugin_kit::{App, Env, Table, db};
use std::collections::BTreeMap;
use std::sync::Arc;

const OVERVIEW: &str = "drawing_quotes_overview";
const PARTS: &str = "drawing_quotes_parts";
const EDIT_PART: &str = "drawing_quotes_edit_part";
const FILES: &str = "drawing_quotes_files";
const EDIT_FILE: &str = "drawing_quotes_edit_file";
const FINDINGS: &str = "drawing_quotes_findings";
const EDIT_FINDING: &str = "drawing_quotes_edit_finding";
const MATERIAL: &str = "drawing_quotes_materials_cost";
const EDIT_MATERIAL: &str = "drawing_quotes_edit_material_cost";
const OPERATIONS: &str = "drawing_quotes_operations";
const EDIT_OPERATION: &str = "drawing_quotes_edit_operation";
const PRICES: &str = "drawing_quotes_prices";
const EDIT_PRICE: &str = "drawing_quotes_edit_price";
const SIMILAR: &str = "drawing_quotes_similar";
const DRAFT: &str = "drawing_quotes_draft";
const USE_DRAFT: &str = "drawing_quotes_use_draft";
const SEARCHES: &str = "drawing_quotes_searches";
const EDIT_SEARCH: &str = "drawing_quotes_edit_search";
const ACTUALS: &str = "drawing_quotes_actuals";
const EDIT_ACTUAL: &str = "drawing_quotes_edit_actual";
const IMPORT: &str = "drawing_quotes_import";
const EDIT_IMPORT: &str = "drawing_quotes_edit_import";
const REVIEWS: &str = "drawing_quotes_reviews";
const EDIT_REVIEW: &str = "drawing_quotes_edit_review";
const RULES: &str = "drawing_quotes_rules";
const EDIT_RULE: &str = "drawing_quotes_edit_rule";
const TEMPLATES: &str = "drawing_quotes_templates";
const EDIT_TEMPLATE: &str = "drawing_quotes_edit_template";
const STOCK: &str = "drawing_quotes_stock_materials";
const EDIT_STOCK: &str = "drawing_quotes_edit_stock_material";
const SETTINGS: &str = "drawing_quotes_settings";
const EDIT_SETTINGS: &str = "drawing_quotes_edit_settings";
const SAMPLE: &str = "drawing_quotes_sample";
pub const CONFIRMED: &str = "drawing_quotes_confirmed_prices";
const PAGE: usize = 50;
const NAMED: usize = 5;

const fn table(name: &'static str, reads: &'static [&'static str], changes: &'static [&'static str]) -> Table {
    Table { name, reads, changes, why: "" }
}

/// Every table, and how the assistant gets at it.
pub const DATA: &[Table] = &[
    table("settings", &[SETTINGS], &[EDIT_SETTINGS]),
    table("materials", &[STOCK], &[EDIT_STOCK]),
    table("processes", &[TEMPLATES], &[EDIT_TEMPLATE]),
    table("parts", &[PARTS, ACTUALS, CONFIRMED], &[EDIT_PART, EDIT_ACTUAL, EDIT_PRICE]),
    table("files", &[FILES], &[EDIT_FILE]),
    Table { name: "pages", reads: &[FILES], changes: &[], why: "Pictures and texts of the pages, made from the file when a person uploads it." },
    table("findings", &[FINDINGS], &[EDIT_FINDING]),
    table("suggestions", &[PARTS], &[EDIT_PART]),
    table("material_lines", &[MATERIAL], &[EDIT_MATERIAL]),
    table("operations", &[OPERATIONS], &[EDIT_OPERATION]),
    table("price_lines", &[PRICES], &[EDIT_PRICE]),
    table("rules", &[RULES], &[EDIT_RULE]),
    table("reviews", &[REVIEWS], &[EDIT_REVIEW]),
    table("searches", &[SEARCHES], &[EDIT_SEARCH]),
    table("drafts", &[DRAFT], &[USE_DRAFT]),
    Table { name: "cost_undo", reads: &[], changes: &[USE_DRAFT], why: "The cost as it was before the last draft or copy. `undo` puts it back, and then the cost tools read it." },
];

pub const LEFT_OUT: &[(&str, &str)] = &[
    ("rev", "The screen asks it every two seconds to see whether something changed."),
    ("thumbs", "Small pictures for the list. The assistant reads the texts and findings of a drawing."),
    ("page.image", "The picture of a page for the screen. The files tool gives its texts, the findings tool what was found in it."),
    ("file.open", "The bytes of the original, for the screen to draw. The files tool gives the texts."),
    ("upload.take", "A file the person dropped on the window, which the app put into the plugin's folder."),
    ("upload.start", "Only a person picks or drops a file. A tool cannot open files outside the plugin's folder."),
    ("upload.data", "A piece of the file a person picked."),
    ("upload.page", "A copy of a page the screen makes of the file a person picked."),
    ("upload.finish", "The end of an upload a person began."),
    ("upload.cancel", "Stops an upload a person began."),
    ("read.skip", "Notes that the person chose to write the values themselves when the screen asked."),
    ("finding.text", "A preview while the person fills in a finding. The edit tool makes the same text."),
    ("line.keep", "A shortcut from a line. The assistant changes the template or the material with its own tool."),
    ("cost.preview", "Shows the amounts while the person types. The edit tools answer with the amounts."),
    ("price.preview", "Shows the prices while the person moves the slider. The card of the edit tool shows them before a change."),
    ("price.restore", "Takes back a removal right after the click on the screen. The assistant adds the line again."),
    ("actuals.read", "The assistant reads the note itself and saves the times it finds."),
    ("others.customers", "Suggests names from the customer management plugin while the person types. The assistant asks that plugin itself."),
    ("others.people", "Suggests names from the HR plugin while the person types. The assistant asks that plugin itself."),
    ("others.prices", "Suggests purchase prices from the inventory plugin while the person types. The assistant asks that plugin itself."),
];

fn integer(does: &str) -> Value {
    json!({ "type": "integer", "description": does })
}

fn text(does: &str) -> Value {
    json!({ "type": "string", "description": does })
}

fn yes(does: &str) -> Value {
    json!({ "type": "boolean", "description": does })
}

fn part_prop() -> Value {
    integer("Id of the part, from drawing_quotes_parts.")
}

fn rev_prop() -> Value {
    integer("The `rev` of what is changed, as last read. When it has changed since, nothing is done.")
}

fn offset_prop() -> Value {
    json!({ "type": "integer", "minimum": 0, "description": "How many to skip, to get the ones after them." })
}

fn only_part() -> Value {
    json!({ "part": part_prop() })
}

const fn reads(name: &'static str, does: &'static str, props: fn() -> Value, need: &'static [&'static str], covers: &'static [&'static str]) -> Tool {
    Tool { name, does, reads: true, props, need, covers }
}

fn criteria_prop() -> Value {
    json!({ "type": "object", "description": "What to compare: `s`, `m`, `l` (the three sides from small to large), `volume`, `area`, each {on, pct: 1 to 25, the allowed difference in %}. `material`: exact, family or ''. `process`: id of a template, null for the part's own. `process_any`, `no_exact`, `no_import`: true or false. `customer`: a name or ''. Without it: the sides within 5 %, the same material family and process." })
}

pub const TOOLS: &[Tool] = &[
    reads(OVERVIEW, "How many parts there are in each state, what is in the way of each part that still needs a price (the oldest 30), and which drawings are being read now.", || json!({}), &[], &["summary"]),
    reads(
        PARTS,
        "The parts to quote. With `part`: everything about one, its sizes in mm, suggestions from the drawing, files and quantities, with the `rev` a change needs. Without it: 50 at a time, the newest first. Past work is in drawing_quotes_actuals.",
        || json!({ "part": part_prop(), "q": text("Words in the number, name, customer or quote number."), "status": { "type": "string", "enum": STATUSES }, "customer": text("Exact name."), "offset": offset_prop() }),
        &[],
        &["state", "part"],
    ),
    reads(FILES, "The drawings of a part and how far each was read. With `file` and `page`: the texts written on that page (the first 10 pages have them).", || json!({ "part": part_prop(), "file": integer("Id of a file."), "page": integer("From 1.") }), &["part"], &[]),
    reads(
        FINDINGS,
        "What was found on the drawings of a part, 50 at a time: dimensions, tolerances, features, requirements. `by` says who found it. `proof` `check` and `image` are not certain. Values are as written on the drawing, in the part's `drawing_unit` when they have no unit.",
        || json!({ "part": part_prop(), "group": { "type": "string", "enum": ["setup", "needs", "features", "dims", "areas"] }, "offset": offset_prop() }),
        &["part"],
        &[],
    ),
    reads(MATERIAL, "The material lines of the cost of a part and what each comes to per quantity, with the steps between: weight, parts per bar or sheet. Amounts are in the smallest unit of the currency, `_e4` in 1/10000 of its usual unit, lengths in mm. `missing` says what is not filled in.", only_part, &["part"], &[]),
    reads(OPERATIONS, "The operations of the cost of a part and what each comes to per quantity. `_cs` is time in 1/100 s, `_bp` 1/100 %, `_e4` a rate per hour or a price in 1/10000 of the usual unit of the currency. Amounts are in its smallest unit.", only_part, &["part"], &[]),
    reads(PRICES, "What a part costs in all, the price lines, and total, unit price, profit, markup and margin per quantity. `_bp` is 1/100 %, `unit_e4` 1/10000 of the usual unit of the currency, other amounts its smallest unit.", only_part, &["part"], &[]),
    reads(SIMILAR, "Past work that is like a part, the most alike first, 20 at a time. `match_bp` 9943 is 99.43 %. `loose`: how many there are without the filters besides size.", || json!({ "part": part_prop(), "criteria": criteria_prop(), "offset": offset_prop() }), &["part"], &["similar"]),
    reads(
        DRAFT,
        "Makes a first cost for a part from past work and shows it without changing the cost: each line with what it is now, what it would be and where the value comes from. drawing_quotes_use_draft puts the chosen lines in. Margin and unit price are not part of it: the user decides them.",
        || json!({ "part": part_prop(), "base": integer("Id of the past part to take it from. Without it the best one is chosen."), "ai": yes("Let the plugin's own model choose. You can compare the past parts yourself instead.") }),
        &["part"],
        &["draft"],
    ),
    reads(SEARCHES, "The saved criteria for finding similar work.", || json!({}), &[], &[]),
    reads(
        ACTUALS,
        "Past work. With `part`: quoted and actual times of each operation in 1/100 s, what was learned, how the quote ended, what it cost. Without it: 50 at a time, the newest first.",
        || json!({ "part": part_prop(), "q": text("Words in the number, name, quote number or file name."), "outcome": { "type": "string", "enum": OUTCOMES }, "no_actual": yes("Only without actual times."), "archived": yes("What was archived instead, also parts that never got a price."), "offset": offset_prop() }),
        &[],
        &["job", "history"],
    ),
    reads(
        IMPORT,
        "Reads a table of old records and shows how its columns would be taken and its first rows. Nothing is saved.",
        || json!({ "text": text("The table with its heading: separated by tabs, commas or semicolons, up to 2,000 rows."), "columns": columns_prop(), "order": order_prop() }),
        &["text"],
        &["import.read", "import.check"],
    ),
    reads(REVIEWS, "The reviews of a part: rules it met and what its drawing leaves out, with the evidence, the answers to choose from and the answer given. With `review`: how other parts that met the same rule were answered.", || json!({ "part": part_prop(), "review": integer("Id of a review.") }), &[], &["review.past"]),
    reads(RULES, "The rules that say when a part needs a look, and how many open parts meet each. With `cases`: only how many would meet those.", || json!({ "cases": cases_prop() }), &[], &["rules", "rule.test"]),
    reads(TEMPLATES, "The process templates: yield, operations with their rates, and price lines a part gets with a process.", || json!({}), &[], &[]),
    reads(STOCK, "The list of materials with density in g/cm³ and price.", || json!({}), &[], &[]),
    reads(SETTINGS, "What a new part starts with: currency, drawing unit, quantities, allowance and kerf in mm, and whether a new drawing is read at once.", || json!({}), &[], &[]),
    reads(
        CONFIRMED,
        "Confirmed unit prices, the newest first, without the sample and what is archived. `unit_price` is text in the usual unit of the currency, `total` is in its smallest unit. No costs, profit or times.",
        || json!({ "q": text("Words that are all in the part number or name."), "customer": text("Exact name."), "limit": { "type": "integer", "minimum": 1, "maximum": 50 } }),
        &[],
        &[],
    ),
];

fn columns_prop() -> Value {
    json!({ "type": "array", "description": "One for each column of the table, in its order. The import tool answers with its own proposal.", "items": { "type": "object", "properties": {
        "field": { "type": ["string", "null"], "enum": ["number", "revision", "name", "customer", "quote_number", "date", "material", "x", "y", "z", "process", "setup", "run", "quantity", "unit_price", "note", null] },
        "unit": { "type": ["string", "null"], "enum": ["m", "h", "mm", "in", null] } }, "required": ["field"] } })
}

fn order_prop() -> Value {
    json!({ "type": ["string", "null"], "enum": ["dmy", "mdy", null], "description": "When a date such as 03/04/2026 can be read two ways." })
}

fn cases_prop() -> Value {
    json!({ "type": "array", "minItems": 1, "maxItems": 10, "description": "A part meets the rule when it meets one case. Each is {all: [conditions]}, 1 to 10 that all have to hold: {see, op, value, value2, unit, count}. `see`: length diameter radius angle; tol_length tol_diameter tol_radius tol_angle tol_gdt (the smaller side of the tolerance); fit hole thread countersink counterbore chamfer surface gdt datum weld bend; text (words separated by |), pattern (regular expression), finish (anodize plating heat paint passivate deburr, separated by |); file; dim_s dim_m dim_l volume area removal; quantity_min quantity_max; customer material. `op`: eq ne gt ge lt le between has none count_ge. `unit`: mm in deg or null.",
        "items": { "type": "object", "properties": { "all": { "type": "array", "items": { "type": "object" } } }, "required": ["all"] } })
}

fn e4() -> &'static str {
    "1/10000 of the usual unit of the currency: 60000 KRW is 600000000, 65 USD is 650000"
}

fn finding_props() -> Value {
    json!({
        "part": part_prop(), "id": integer("Of a finding."), "rev": rev_prop(), "ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "description": "Of findings." },
        "group": { "type": "string", "enum": ["setup", "needs", "features", "dims", "areas"] },
        "kind": text("setup: number revision name unit. needs: material finish spec general_tolerance note. features: hole thread countersink counterbore chamfer surface gdt datum weld bend. dims: dimension. areas: title_block notes detail section view."),
        "value": { "type": "object", "description": "By kind. dimension {form: length|diameter|radius|angle, value, unit: null|mm|in, tol, count, role: null|basic|critical|reference, mark: null|typ|stock}. hole {d, depth, through, tol, count}. thread {grade, pitch, depth, through, hand, count}. countersink {d, angle, count}. counterbore {d, depth, count}. chamfer {a, b, angle, count}. surface {grade, removal}. gdt {rows: [{symbol, tol, dia, datums, mods}]}. datum {letter}. bend {way: up|down, angle, r}. unit {unit}. finish {word}. Others {}. `tol` is null or {type: pm|sep|limit|max|min|fit, up, down, fit}." },
        "text": text("As written on the drawing. Without it the text is made from the value."),
    })
}

fn line_props(fields: &str) -> Value {
    json!({
        "part": part_prop(), "id": integer("Of a line."), "rev": rev_prop(),
        "name": text("Of the line."), "method": { "type": "string", "enum": METHODS }, "place": { "type": "string", "enum": ["inside", "outside"] },
        "material_id": integer("From drawing_quotes_stock_materials. The part's own without it."),
        "set": { "type": "object", "description": format!("The fields to change. {fields} `amounts`: {{\"<quantity>\": amount in the smallest unit of the currency, or null to use the computed one}}. A value of null empties a field.") },
        "clear": { "type": "array", "items": { "type": "string" }, "description": "Fields that go back to their computed value." },
        "to": { "type": "integer", "minimum": 0, "description": "The new place, from 0." },
        "removed": { "type": "object", "description": "What `delete` answered in `removed`." },
    })
}

fn price_props() -> Value {
    json!({
        "part": part_prop(), "id": integer("Of a price line."), "rev": rev_prop(),
        "name": text("Of the line."), "scope": { "type": "string", "enum": SCOPES, "description": "The part of the cost it is a share of." }, "mode": { "type": "string", "enum": MODES, "description": "markup: profit ÷ cost. margin: profit ÷ price." },
        "bp": { "type": "integer", "minimum": 0, "description": "In 1/100 %: 25 % is 2500. A margin goes to 9500, a markup to 100000." },
        "set": { "type": "object", "description": "name, scope, mode, bp, or own: {\"<quantity>\": bp or null}." },
        "how": { "type": "string", "enum": ["set", "up", "down"] }, "quantities": { "type": "array", "items": { "type": "integer" }, "description": "Of the part." },
        "own_too": yes("Also where the user wrote a rate of its own."),
        "quantity": integer("One of the part's quantities."), "e4": integer("The unit price in 1/10000 of the usual unit of the currency."),
        "digits": { "type": ["integer", "null"], "enum": [2, 3, 4, null], "description": "Decimals of the unit price. null: those of the currency." },
    })
}

fn currency_prop() -> Value {
    json!({ "type": "string", "enum": CURRENCIES.map(|(c, _)| c), "description": "Of the amounts. Without it they keep theirs, and the first ones get the default. Another one than they have empties them: then write the new ones." })
}

fn rule_props() -> Value {
    json!({
        "id": integer("Of a rule."), "rev": rev_prop(), "name": text("Up to 80 letters."), "about": text("Up to 300 letters, or empty."), "cases": cases_prop(),
        "answers": { "type": "array", "minItems": 1, "maxItems": 6, "description": "What a person can choose: {key: a short word of its own, kind, text, process?, place?}. `kind`: named (only the text), no_quote, assign (text: who), process (process: id of a template), add_line (text: name of the operation, place: inside or outside).", "items": { "type": "object" } },
        "assignee": text("Who looks at it. Empty for nobody."), "on": yes("Is it used?"),
    })
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, asks: false, covers }
}

const fn asks(name: &'static str, does: &'static str, needs: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, asks: true, covers }
}

/// One for each kind of thing that is changed.
pub const EDITS: &[Edit] = &[
    Edit {
        name: EDIT_PART,
        does: "Changes the parts to quote. A confirmed part has to be reopened first with drawing_quotes_edit_price.",
        props: || json!({
            "part": part_prop(), "rev": rev_prop(), "from": integer("Id of a past part."), "process": integer("Id of a process template."),
            "how": { "type": "string", "enum": ["replace", "keep"], "description": "replace: the operations and price lines of the template take the place of those there are. keep: only the process changes." },
            "set": { "type": "object", "description": "Any of number, revision, name, customer, quote_number, assignee, note, status (new active hold no_quote), material (name) or material_id, finishes (list of texts), x y z (mm), volume (mm³) or removal_bp (1/100 % cut away), area (mm²), unit and drawing_unit (mm or in), quantities (1 to 8 whole numbers), yield_bp (100 to 10000), currency (KRW JPY CNY USD EUR BRL; the prices in the cost are emptied), outcome (unknown won lost). null empties a size." },
            "field": { "type": "string", "enum": ["number", "revision", "name", "material", "x", "y", "z"] },
        }),
        acts: &[
            act("add", "Adds an empty part. `change` fills it.", &[], &["part.add"]),
            act("change", "Changes fields. Not when quantities or currency would take a margin, a unit price or another value the user wrote along.", &["part", "rev", "set"], &["part.change"]),
            asks("change_over", "The same, also when such a value goes.", &["part", "rev", "set"], &[]),
            act("set_process", "Gives the part a process template. Not when `replace` would change the margins or values the user wrote.", &["part", "rev", "process", "how"], &["part.process"]),
            asks("set_process_over", "The same, also over those.", &["part", "rev", "process", "how"], &[]),
            act("accept_suggestion", "Takes a value the drawing suggests.", &["part", "field"], &["part.suggestion"]),
            act("reject_suggestion", "Turns down a value the drawing suggests.", &["part", "field"], &[]),
            act("copy_from_history", "Makes a new part with the cost of a past one, without its prices.", &["from"], &["part.from_history"]),
            act("archive", "Takes a part out of the list. It stays among past work.", &["part"], &["part.archive"]),
            act("restore", "Puts an archived part back.", &["part"], &[]),
            asks("delete", "Removes an archived part for good, with its drawings and cost.", &["part"], &["part.delete"]),
        ],
    },
    Edit {
        name: EDIT_FILE,
        does: "The drawings of a part. Only the user can add one, on the screen.",
        props: || json!({ "file": integer("Id of a file, from drawing_quotes_files."), "again": yes("Read pages again that were read before.") }),
        acts: &[
            asks("read", "Reads a drawing with AI: pictures and texts of its first 10 pages leave the computer. It goes on after the answer; drawing_quotes_files says how far it is.", &["file", "again"], &["read.start"]),
            act("stop", "Stops reading. What was read stays.", &["file"], &["read.stop"]),
            act("set_main", "Makes it the drawing shown first.", &["file"], &["file.main"]),
            asks("delete", "Removes a drawing and what was found on it.", &["file"], &["file.delete"]),
        ],
    },
    Edit {
        name: EDIT_FINDING,
        does: "What was found on the drawings of a part. The reviews are looked at again after each change.",
        props: finding_props,
        acts: &[
            act("add", "Adds something that was missed, without a place on the drawing. `text` may be left out.", &["part", "group", "kind", "value", "text"], &["finding.add"]),
            act("change", "Corrects one.", &["id", "rev", "kind", "value", "text"], &["finding.change"]),
            act("delete", "Removes wrong ones. Reading the drawing again does not bring them back.", &["ids"], &["finding.delete"]),
            act("restore", "Brings back what was removed.", &["ids"], &["finding.restore"]),
        ],
    },
    Edit {
        name: EDIT_MATERIAL,
        does: "The material lines of the cost of a part.",
        props: || line_props(&format!("name, note, method. block: x y z allowance (mm) density (g/cm³) price_e4 per (kg or cm3). bar: bar_length grip part_length kerf facing (mm) bar_e4. sheet: sheet_l sheet_w part_l part_w gap (mm) sheet_e4. direct: piece_e4. `_e4` is {}.", e4())),
        acts: &[
            act("add", "Adds a line. `change` fills it.", &["part", "method", "material_id"], &["material_line.add"]),
            act("change", "Changes a line.", &["id", "rev", "set", "clear"], &["material_line.change"]),
            act("delete", "Removes a line. The answer holds what `restore` needs.", &["id"], &["material_line.delete"]),
            act("restore", "Puts a removed line back.", &["removed"], &["material_line.restore"]),
        ],
    },
    Edit {
        name: EDIT_OPERATION,
        does: "The operations of the cost of a part. Do not make up times or rates: use what the user says, a template or past work.",
        props: || line_props(&format!("name, note, place, setup_unit and run_unit (h m s, only how the time is shown). inside: setup_cs run_cs (1/100 s, run is for one piece) setup_rate_e4 run_rate_e4 labor_rate_e4 (per hour) efficiency_bp attended_bp (1/100 %) crew. outside: min_e4 piece_e4 area_rate_e4 (per cm²). `_e4` is {}.", e4())),
        acts: &[
            act("add", "Adds an operation. Rates come from the process template when it has one of that name.", &["part", "name", "place"], &["operation.add"]),
            act("change", "Changes an operation.", &["id", "rev", "set", "clear"], &["operation.change"]),
            act("move", "Moves an operation.", &["id", "to"], &["operation.move"]),
            act("delete", "Removes an operation. The answer holds what `restore` needs.", &["id"], &["operation.delete"]),
            act("restore", "Puts a removed operation back.", &["removed"], &["operation.restore"]),
        ],
    },
    Edit {
        name: EDIT_PRICE,
        does: "The prices of a part. The user decides margins and prices: change only what they asked for and never propose a number of your own.",
        props: price_props,
        acts: &[
            asks("set_margin", "Sets the margin over the whole cost for every quantity.", &["part", "bp"], &["price.margin"]),
            asks("add_line", "Adds a price line.", &["part", "name", "scope", "mode", "bp"], &["price.add"]),
            asks("change_line", "Changes a price line.", &["id", "rev", "set"], &["price.change"]),
            asks("delete_line", "Removes a price line. The one over the whole cost stays.", &["id"], &["price.delete"]),
            asks("set_rates", "Sets, raises or lowers the rates of some quantities in all lines.", &["part", "how", "bp", "quantities", "own_too"], &["price.rates"]),
            asks("set_unit_price", "Writes a unit price. The price lines are not used for that quantity.", &["part", "quantity", "e4"], &["price.unit"]),
            asks("clear_unit_price", "Goes back to the unit price the lines give.", &["part", "quantity"], &[]),
            asks("set_decimals", "Changes the decimals of the unit prices.", &["part", "digits"], &["price.decimals"]),
            asks("confirm", "Confirms the prices. The part is locked and becomes past work.", &["part", "rev"], &["price.confirm"]),
            asks("reopen", "Opens a confirmed part again.", &["part"], &["price.reopen"]),
        ],
    },
    Edit {
        name: USE_DRAFT,
        does: "Puts a first cost into a part, or takes it back.",
        props: || json!({ "part": part_prop(), "stamp": text("Of the draft, from drawing_quotes_draft."), "keys": { "type": "array", "items": { "type": "string" }, "minItems": 1, "description": "The `key` of each line to put in." }, "from": integer("Id of a past part.") }),
        acts: &[
            act("apply", "Puts the chosen lines of a draft in. Not for lines with `own`: true.", &["part", "stamp", "keys"], &["draft.use"]),
            asks("apply_over", "The same, also over values the user wrote.", &["part", "stamp", "keys"], &[]),
            act("copy_cost", "Takes material, process and cost lines of a past part in place of what is there, when the user wrote no value of their own in it.", &["part", "from"], &[]),
            asks("copy_cost_over", "The same, also over values the user wrote.", &["part", "from"], &["cost.copy"]),
            act("undo", "Puts the cost back as it was before the last draft, copy or change of process. Not when that changes margins, unit prices or values the user wrote since.", &["part"], &["cost.undo"]),
            asks("undo_over", "The same, also over those.", &["part"], &[]),
        ],
    },
    Edit {
        name: EDIT_SEARCH,
        does: "The saved criteria for finding similar work.",
        props: || json!({ "id": integer("Of saved criteria."), "name": text("Up to 80 letters."), "criteria": criteria_prop() }),
        acts: &[
            act("add", "Saves criteria under a name.", &["name", "criteria"], &["search.add"]),
            act("change", "Changes the name or the criteria.", &["id", "name", "criteria"], &["search.change"]),
            asks("delete", "Removes saved criteria.", &["id"], &["search.delete"]),
        ],
    },
    Edit {
        name: EDIT_ACTUAL,
        does: "How long the work really took, what was learned and how the quote ended. Also of a confirmed part.",
        props: || json!({
            "part": part_prop(), "rev": rev_prop(), "caution": text("What to watch next time, up to 4,000 letters. It takes the place of what is there."), "outcome": { "type": "string", "enum": OUTCOMES },
            "lines": { "type": "array", "description": "Operations that change, with the actual times in 1/100 s; run is for one piece, null for not known.", "items": { "type": "object", "properties": { "id": { "type": "integer" }, "setup_cs": { "type": ["integer", "null"] }, "run_cs": { "type": ["integer", "null"] } }, "required": ["id", "setup_cs", "run_cs"] } },
        }),
        acts: &[
            act("set", "Saves what is given and leaves the rest.", &["part", "rev", "lines", "caution", "outcome"], &["actuals.save"]),
            act("clear", "Empties all actual times of a part.", &["part", "rev"], &[]),
        ],
    },
    Edit {
        name: EDIT_IMPORT,
        does: "Old records as past work.",
        props: || json!({ "text": text("The same table drawing_quotes_import was given."), "columns": columns_prop(), "order": order_prop(), "batch": text("From the answer of `add`.") }),
        acts: &[
            asks("add", "Adds the rows as past work.", &["text", "columns", "order"], &["import.add"]),
            asks("undo", "Removes the past work one `add` brought, with what was changed in it since.", &["batch"], &["import.undo"]),
        ],
    },
    Edit {
        name: EDIT_REVIEW,
        does: "Answers the reviews of a part.",
        props: || json!({ "id": integer("Of a review, from drawing_quotes_reviews."), "rev": rev_prop(), "key": text("Of one of its answers."), "name": text("Who looks at it. Empty for nobody.") }),
        acts: &[
            act("resolve", "Chooses an answer. It may add an operation, set the process or mark the part as not quoted. Not when the process would change the margins.", &["id", "rev", "key"], &["review.answer"]),
            asks("resolve_over", "The same, also when the margins change.", &["id", "rev", "key"], &[]),
            act("cancel", "Takes an answer back, with what it did.", &["id"], &["review.cancel"]),
            act("assign", "Says who looks at it.", &["id", "name"], &["review.assign"]),
        ],
    },
    Edit {
        name: EDIT_RULE,
        does: "The rules that say when a part needs a look. All open parts are looked at again after a change.",
        props: rule_props,
        acts: &[
            act("add", "Adds a rule.", &["name", "about", "cases", "answers", "assignee"], &["rule.save"]),
            act("change", "Changes what is given of a rule.", &["id", "rev", "name", "about", "cases", "answers", "assignee"], &[]),
            act("on", "Uses a rule again.", &["id"], &["rule.on"]),
            act("off", "Stops using a rule.", &["id"], &[]),
            asks("delete", "Removes a rule and its open reviews.", &["id"], &["rule.delete"]),
        ],
    },
    Edit {
        name: EDIT_TEMPLATE,
        does: "The process templates. Parts that already have one do not change.",
        props: || json!({
            "id": integer("Of a template."), "rev": rev_prop(), "name": text("Up to 200 letters."), "yield_bp": { "type": "integer", "minimum": 100, "maximum": 10000, "description": "In 1/100 %." },
            "operations": { "type": "array", "items": { "type": "object" }, "description": format!("All of them: {{name, place: inside or outside, setup_unit, run_unit, and the fields of an operation}}. `_e4` is {}.", e4()) },
            "prices": { "type": "array", "items": { "type": "object" }, "description": "All price lines: {name, scope, mode, bp}. The user decides the rates." },
            "currency": currency_prop(),
        }),
        acts: &[
            act("add", "Adds a template. Its price lines have to be at 0 %.", &["name", "yield_bp", "operations", "prices", "currency"], &["process.save"]),
            asks("add_with_prices", "Adds a template with margins or markups the user gave.", &["name", "yield_bp", "operations", "prices", "currency"], &[]),
            act("change", "Changes what is given of a template, except its price lines.", &["id", "rev", "name", "yield_bp", "operations", "prices", "currency"], &[]),
            asks("change_with_prices", "The same, with price lines the user gave.", &["id", "rev", "name", "yield_bp", "operations", "prices", "currency"], &[]),
            asks("delete", "Removes a template. Parts keep their lines.", &["id"], &["process.delete"]),
        ],
    },
    Edit {
        name: EDIT_STOCK,
        does: "The list of materials. Parts keep the name of a material that is removed.",
        props: || json!({ "id": integer("Of a material."), "rev": rev_prop(), "name": text("Up to 200 letters."), "family": text("Such as aluminium. Similar work is looked for in the same family."), "density": { "type": ["number", "null"], "description": "g/cm³" }, "price_e4": { "type": ["integer", "null"], "description": e4() }, "per": { "type": "string", "enum": ["kg", "cm3"] }, "currency": currency_prop() }),
        acts: &[
            act("add", "Adds a material.", &["name", "family", "density", "price_e4", "per", "currency"], &["stock.save"]),
            act("change", "Changes what is given of a material.", &["id", "rev", "name", "family", "density", "price_e4", "per", "currency"], &[]),
            asks("delete", "Removes a material.", &["id"], &["stock.delete"]),
        ],
    },
    Edit {
        name: EDIT_SETTINGS,
        does: "What a new part starts with. Parts there are do not change.",
        props: || json!({ "set": { "type": "object", "description": "Any of currency (KRW JPY CNY USD EUR BRL), drawing_unit (mm in), quantities, allowance and kerf (mm), read_at_once (only false)." } }),
        acts: &[
            act("change", "Changes settings.", &["set"], &[]),
            asks("read_at_once", "Lets every new drawing be read by AI as soon as it is uploaded: its pages then leave the computer without a question.", &[], &["defaults.save"]),
        ],
    },
    Edit {
        name: SAMPLE,
        does: "A made-up part with a drawing, and made-up past work to look around with.",
        props: || json!({}),
        acts: &[act("load", "Adds the sample.", &[], &["sample.load"]), asks("clear", "Removes the sample. The user's own parts stay.", &[], &["sample.clear"])],
    },
];

/// An error in English for the assistant.
fn plain(env: &Env, e: Fault) -> Fault {
    if e.1.starts_with("error.") { tell(format!("{} Nothing was changed. ({})", env.texts.t("en", &e.1, &[]), e.1)) } else { e }
}

/// `{conflict}` and `{gone}` are no success for the assistant.
fn went(answer: Value) -> Rpc {
    if !answer["conflict"].is_null() {
        return Err(tell(format!("It has changed since you read it, so nothing was done. It holds now: {}. Read it again and use the new `rev`.", answer["conflict"])));
    }
    if answer["gone"] == true { Err(tell("It is no longer there. Nothing was changed.")) } else { Ok(answer) }
}

fn pick(v: &Value, keys: &[&str]) -> Value {
    Value::Object(keys.iter().map(|k| (k.to_string(), v[*k].clone())).collect())
}

fn material_view(p: &Value) -> Value {
    json!({ "part": p["id"], "rev": p["rev"], "currency": p["currency"], "quantities": p["quantities"], "make": p["cost"]["make"], "materials": p["cost"]["materials"], "sum": p["cost"]["sums"]["material"] })
}

fn operation_view(p: &Value) -> Value {
    json!({ "part": p["id"], "rev": p["rev"], "currency": p["currency"], "quantities": p["quantities"], "make": p["cost"]["make"], "yield_bp": p["yield_bp"], "operations": p["cost"]["operations"], "inside": p["cost"]["sums"]["inside"], "outside": p["cost"]["sums"]["outside"], "last_time": p["cost"]["last"] })
}

fn price_view(p: &Value) -> Value {
    json!({ "part": p["id"], "rev": p["rev"], "currency": p["currency"], "quantities": p["quantities"], "confirmed_at": p["confirmed_at"], "decimals": p["decimals"], "lines_without_a_value": p["cost"]["missing"], "cost": p["cost"]["sums"], "lines": p["cost"]["lines"], "price": p["cost"]["price"] })
}

fn part_view(p: &Value) -> Value {
    let mut v = p.clone();
    if let Some(o) = v.as_object_mut() {
        for k in ["findings", "reviews", "cost", "files"] {
            o.remove(k);
        }
    }
    let open = |r: &&Value| r["state"] == "open";
    v["files"] = p["files"].as_array().into_iter().flatten().map(|f| pick(f, &["id", "name", "pages", "state"])).collect();
    v["found"] = json!(p["findings"].as_array().map_or(0, Vec::len));
    v["open_reviews"] = json!(p["reviews"].as_array().into_iter().flatten().filter(open).count());
    v
}

/// What the answer of a change shows of the part, by the tool.
fn view(tool: &str, answer: &Value) -> Value {
    let p = &answer["part"];
    if !p.is_object() {
        return answer.clone();
    }
    let mut out = match tool {
        EDIT_MATERIAL => material_view(p),
        EDIT_OPERATION => operation_view(p),
        EDIT_PRICE => price_view(p),
        EDIT_FILE => json!({ "part": p["id"], "rev": p["rev"], "files": p["files"] }),
        EDIT_FINDING => json!({ "part": p["id"], "rev": p["rev"], "found": p["findings"].as_array().map_or(0, Vec::len), "reviews": p["reviews"] }),
        EDIT_REVIEW => json!({ "part": p["id"], "rev": p["rev"], "status": p["status"], "reviews": p["reviews"] }),
        EDIT_ACTUAL => json!({ "part": p["id"], "rev": p["rev"], "caution": p["caution"], "outcome": p["outcome"], "operations": p["cost"]["operations"].as_array().into_iter().flatten().map(|o| pick(o, &["id", "name", "actual_setup_cs", "actual_run_cs"])).collect::<Vec<_>>() }),
        USE_DRAFT => json!({ "part": p["id"], "rev": p["rev"], "materials": p["cost"]["materials"], "operations": p["cost"]["operations"], "cost": p["cost"]["sums"] }),
        _ => part_view(p),
    };
    for k in ["id", "removed", "clamped"] {
        if !answer[k].is_null() {
            out[k] = answer[k].clone();
        }
    }
    out
}

fn whole(c: &Connection, args: &Value) -> Rpc {
    let id = int(&args["part"]).ok_or_else(|| tell(format!("`part` must be an id from {PARTS}.")))?;
    let v = parts::full(c, id)?;
    if v["gone"] == true { Err(tell(format!("No part {id}. {PARTS} gives the ids there are."))) } else { Ok(v["part"].clone()) }
}

pub fn run(app: &App, name: &str, args: &Value) -> Rpc {
    setup::ready(app)?;
    reading(app, name, args).map_err(|e| plain(&app.env(), e))
}

fn page(all: &[Value], args: &Value) -> (Vec<Value>, bool) {
    let offset = usize::try_from(int(&args["offset"]).unwrap_or(0)).unwrap_or(0);
    (all.iter().skip(offset).take(PAGE).cloned().collect(), all.len() > offset.saturating_add(PAGE))
}

fn reading(app: &App, name: &str, args: &Value) -> Rpc {
    let c = app.db()?;
    let env = app.env();
    match name {
        OVERVIEW => {
            let s = parts::summary(&c)?;
            done(format!("{} parts need a price.", s["open"]), json!({ "counts": parts::counts(&c)?, "waiting": s["items"], "all_made_up": s["sample"] != 0, "files_being_read": read::reading() }))
        }
        PARTS if !args["part"].is_null() => {
            let p = whole(&c, args)?;
            done(format!("Part {} {}.", s(&p, "number"), s(&p, "name")), part_view(&p))
        }
        PARTS => {
            let mut asked = args.clone();
            asked["limit"] = json!(PAGE);
            let (rows, total, more) = parts::list(&c, &asked)?;
            done(format!("{} of {total} parts.", rows.len()), json!({ "total": total, "parts": rows, "more": more }))
        }
        FILES => {
            let p = whole(&c, args)?;
            let Some(file) = int(&args["file"]) else { return done("The drawings of the part.", json!({ "files": p["files"] })) };
            if !p["files"].as_array().into_iter().flatten().any(|f| f["id"] == file) {
                return Err(tell(format!("The part has no file {file}.")));
            }
            let n = int(&args["page"]).unwrap_or(1);
            let texts: Vec<String> = files::texts(&c, file, n)?.into_iter().map(|t| t.s).collect();
            done(format!("{} texts on page {n}.", texts.len()), json!({ "file": file, "page": n, "texts": texts }))
        }
        FINDINGS => {
            let all = whole(&c, args)?["findings"].as_array().cloned().unwrap_or_default();
            let all: Vec<Value> = all.into_iter().filter(|f| args["group"].is_null() || f["group"] == args["group"]).collect();
            let (rows, more) = page(&all, args);
            done(format!("{} of {} findings.", rows.len(), all.len()), json!({ "total": all.len(), "findings": rows, "more": more }))
        }
        MATERIAL => done("The material of the part.", material_view(&whole(&c, args)?)),
        OPERATIONS => done("The operations of the part.", operation_view(&whole(&c, args)?)),
        PRICES => done("Cost and prices of the part.", price_view(&whole(&c, args)?)),
        SIMILAR => {
            whole(&c, args)?;
            let v = similar::search(&c, args)?;
            done(format!("{} past parts are like it.", v["total"]), v)
        }
        DRAFT => {
            whole(&c, args)?;
            let v = draft::make(app, args)?;
            match v["off"].as_str() {
                Some("size") => Err(tell("The part needs its three sizes first. Nothing was made.")),
                Some(_) => Err(tell("The part needs a process first. Nothing was made.")),
                None => done("A first cost. It is not in the part yet.", v["draft"].clone()),
            }
        }
        SEARCHES => done("Saved criteria.", json!({ "searches": similar::searches(&c)? })),
        ACTUALS if !args["part"].is_null() => {
            whole(&c, args)?;
            done("Past work.", history::job(&c, check::id(args, "part")?)?["job"].clone())
        }
        ACTUALS => {
            let v = history::list(&c, args)?;
            done(format!("{} past parts.", v["total"]), v)
        }
        IMPORT => {
            let mut asked = args.clone();
            if args["columns"].is_null() {
                asked["columns"] = import::read(app, args)?["columns"].clone();
            }
            let mut v = import::check(app, &asked)?;
            v["columns"] = asked["columns"].clone();
            done(format!("{} rows can be added.", v["add"]), v)
        }
        REVIEWS if !args["review"].is_null() => done("How it was answered before.", rules::past(&c, &env, &json!({ "id": args["review"] }))?),
        REVIEWS => done("The reviews of the part.", json!({ "reviews": whole(&c, args)?["reviews"] })),
        RULES if !args["cases"].is_null() => {
            let v = rules::test(&c, &env, args)?;
            if v["bad"].is_null() { done(format!("{} open parts would meet it.", v["hits"]), v) } else { Err(tell(format!("The cases are not right: {}.", v["bad"]))) }
        }
        RULES => done("The rules.", rules::list(&c, &env, args)?),
        TEMPLATES => done("The process templates.", json!({ "templates": setup::processes(&c)?.iter().map(setup::Process::json).collect::<Vec<_>>() })),
        STOCK => done("The materials.", json!({ "materials": setup::stocks(&c)?.iter().map(setup::Stock::json).collect::<Vec<_>>() })),
        SETTINGS => done("The settings.", setup::defaults(&c)?),
        CONFIRMED => confirmed(&c, args),
        _ => Err(tell(format!("unknown tool: {name}"))),
    }
}

/// 1/10000 of a unit as text, without zeros at the end.
fn unit_text(e4: i64) -> String {
    let (whole, rest) = (e4 / 10_000, e4 % 10_000);
    if rest == 0 { whole.to_string() } else { format!("{whole}.{rest:04}").trim_end_matches('0').to_string() }
}

/// For the assistant and for other plugins.
fn confirmed(c: &Connection, args: &Value) -> Rpc {
    if let Some(k) = args.as_object().into_iter().flatten().map(|(k, _)| k).find(|k| !["q", "customer", "limit"].contains(&k.as_str())) {
        return Err(tell(format!("{CONFIRMED} takes `q`, `customer` and `limit`, not `{k}`")));
    }
    let limit = if args["limit"].is_null() { 20 } else { int(&args["limit"]).filter(|n| (1..=50).contains(n)).ok_or_else(|| tell("`limit` must be 1 to 50."))? } as usize;
    let words: Vec<String> = check::text_of(&args["q"], 200)?.to_lowercase().split_whitespace().map(String::from).collect();
    let customer = check::text_of(&args["customer"], 120)?;
    let ids = db::all(c, "SELECT id, number, name, customer FROM parts WHERE confirmed_at IS NOT NULL AND sample = 0 AND archived_at IS NULL ORDER BY confirmed_at DESC, id DESC", [], |r| {
        Ok((r.get::<_, i64>(0)?, format!("{} {}", r.get::<_, String>(1)?, r.get::<_, String>(2)?).to_lowercase(), r.get::<_, String>(3)?))
    })?;
    let fits: Vec<i64> = ids.into_iter().filter(|(_, text, of)| words.iter().all(|w| text.contains(w.as_str())) && (customer.is_empty() || same(of, &customer))).map(|(id, ..)| id).collect();
    let items = fits.iter().take(limit).map(|id| {
        let p = parts::must(c, *id)?;
        let k = &p.confirmed;
        let prices: Vec<Value> = k["quantities"].as_array().into_iter().flatten().enumerate().map(|(i, q)| json!({ "qty": q, "unit_price": k["unit_e4"][i].as_i64().map(unit_text), "total": k["price"][i] })).collect();
        Ok(json!({ "id": p.id, "number": p.number, "revision": p.revision, "name": p.name, "customer": Some(&p.customer).filter(|n| !n.is_empty()), "quote_number": p.quote_number,
            "confirmed": parts::day_of(c, p.at())?, "currency": p.currency, "prices": prices }))
    }).collect::<Out<Vec<_>>>()?;
    done(format!("{} confirmed parts.", fits.len()), json!({ "total": fits.len(), "items": items }))
}

/// The method of the screen that does the work of an action, and what to give it.
fn request(tool: &str, action: &str, args: &Value) -> Option<(&'static str, Value)> {
    let mut to = args.clone();
    if let Some(o) = to.as_object_mut() {
        o.remove("action");
    }
    let mut set = |pairs: &[(&str, Value)]| {
        for (k, v) in pairs {
            to[*k] = v.clone();
        }
    };
    let method = match (tool, action) {
        (EDIT_PART, "add") => "part.add",
        (EDIT_PART, "copy_from_history") => {
            set(&[("id", args["from"].clone())]);
            "part.from_history"
        }
        (EDIT_PART, _) => {
            set(&[("id", args["part"].clone())]);
            match action {
                "change" | "change_over" => "part.change",
                "set_process" | "set_process_over" => "part.process",
                "accept_suggestion" | "reject_suggestion" => {
                    set(&[("state", json!(if action == "accept_suggestion" { "accepted" } else { "rejected" }))]);
                    "part.suggestion"
                }
                "archive" | "restore" => {
                    set(&[("on", json!(action == "archive"))]);
                    "part.archive"
                }
                _ => "part.delete",
            }
        }
        (EDIT_FILE, _) => {
            set(&[("id", args["file"].clone())]);
            if action == "delete" { "file.delete" } else { "file.main" }
        }
        (EDIT_FINDING, "add") => "finding.add",
        (EDIT_FINDING, "change") => "finding.change",
        (EDIT_FINDING, "delete") => "finding.delete",
        (EDIT_FINDING, _) => "finding.restore",
        (EDIT_MATERIAL, "add") => "material_line.add",
        (EDIT_MATERIAL, "change") => "material_line.change",
        (EDIT_MATERIAL, "delete") => "material_line.delete",
        (EDIT_MATERIAL, _) => "material_line.restore",
        (EDIT_OPERATION, "add") => "operation.add",
        (EDIT_OPERATION, "change") => "operation.change",
        (EDIT_OPERATION, "move") => "operation.move",
        (EDIT_OPERATION, "delete") => "operation.delete",
        (EDIT_OPERATION, _) => "operation.restore",
        (EDIT_PRICE, "set_margin") => "price.margin",
        (EDIT_PRICE, "add_line") => "price.add",
        (EDIT_PRICE, "change_line") => "price.change",
        (EDIT_PRICE, "delete_line") => "price.delete",
        (EDIT_PRICE, "set_rates") => "price.rates",
        (EDIT_PRICE, "set_unit_price") => "price.unit",
        (EDIT_PRICE, "clear_unit_price") => {
            set(&[("e4", Value::Null)]);
            "price.unit"
        }
        (EDIT_PRICE, "set_decimals") => "price.decimals",
        (EDIT_PRICE, "confirm") => "price.confirm",
        (EDIT_PRICE, _) => "price.reopen",
        (USE_DRAFT, "apply" | "apply_over") => "draft.use",
        (USE_DRAFT, "copy_cost" | "copy_cost_over") => "cost.copy",
        (USE_DRAFT, _) => "cost.undo",
        (EDIT_SEARCH, "add") => "search.add",
        (EDIT_SEARCH, "change") => "search.change",
        (EDIT_SEARCH, _) => "search.delete",
        (EDIT_ACTUAL, _) => "actuals.save",
        (EDIT_REVIEW, "resolve" | "resolve_over") => "review.answer",
        (EDIT_REVIEW, "cancel") => "review.cancel",
        (EDIT_REVIEW, _) => "review.assign",
        (EDIT_RULE, "add" | "change") => "rule.save",
        (EDIT_RULE, "on" | "off") => {
            set(&[("on", json!(action == "on"))]);
            "rule.on"
        }
        (EDIT_RULE, _) => "rule.delete",
        (EDIT_TEMPLATE, "delete") => "process.delete",
        (EDIT_TEMPLATE, _) => "process.save",
        (EDIT_STOCK, "delete") => "stock.delete",
        (EDIT_STOCK, _) => "stock.save",
        (EDIT_SETTINGS, "read_at_once") => return Some(("defaults.save", json!({ "read_at_once": true }))),
        (EDIT_SETTINGS, _) => return Some(("defaults.save", args["set"].clone())),
        (SAMPLE, "load") => "sample.load",
        (SAMPLE, _) => "sample.clear",
        _ => return None,
    };
    Some((method, to))
}

type Rows = Vec<(String, String)>;

/// The work of an action, as the screen does it.
fn doing(tool: &'static str, env: Env, method: &'static str, args: Value) -> impl FnOnce(&Connection) -> Rpc + 'static {
    move |c| {
        let mut unused = vec![];
        let answer = work(c, &env, method, &args, &mut unused).and_then(went).map_err(|e| plain(&env, e))?;
        if !unused.is_empty() && let Ok(app) = running() {
            // Waits for the end of this transaction, then sees that nothing refers to the folders.
            std::thread::spawn(move || files::sweep(&app).map_err(|e| eprintln!("files: {}", e.1)));
        }
        if answer["changed"] == true {
            return Err(tell("The cost has changed since the draft was made, so nothing was put in. Make the draft again."));
        }
        done("Done.", view(tool, &answer))
    }
}

/// What an action would do now.
pub fn plan(a: &Asked) -> Out<Plan> {
    let env = a.app.env();
    setup::seed(a.db, &env)?;
    planned(a, &env).map_err(|e| plain(&env, e))
}

fn planned(a: &Asked, env: &Env) -> Out<Plan> {
    let tool = EDITS.iter().find(|e| e.name == a.tool).map(|e| e.name).ok_or_else(|| tell("unknown tool"))?;
    match (tool, a.action) {
        (EDIT_FILE, "read" | "stop") => return reading_plan(a),
        (EDIT_IMPORT, _) => return import_plan(a),
        _ => {}
    }
    let (method, mut args) = request(tool, a.action, a.args).ok_or_else(|| tell("unknown action"))?;
    fill(a, tool, &mut args)?;
    refuse(a, tool, &args)?;
    let asks = EDITS.iter().find(|e| e.name == tool).and_then(|e| e.acts.iter().find(|x| x.name == a.action)).is_some_and(|x| x.asks);
    if !asks {
        return Ok(Plan::quiet(doing(tool, env.clone(), method, args)));
    }
    let (title, rows, touches) = card(a, env, tool, method, &args)?;
    Ok(Plan::card(title, rows, &touches, doing(tool, env.clone(), method, args)))
}

/// What `change` leaves out stays as it is.
fn fill(a: &Asked, tool: &str, args: &mut Value) -> Out<()> {
    let id = int(&args["id"]);
    let old = match (tool, a.action) {
        (EDIT_RULE, "change") => rules::list(a.db, &a.app.env(), &json!({}))?["rules"].as_array().into_iter().flatten().find(|r| r["id"].as_i64() == id).cloned(),
        (EDIT_TEMPLATE, "change" | "change_with_prices") => id.map(|id| setup::process(a.db, id)).transpose()?.flatten().map(|p| p.json()),
        (EDIT_STOCK, "change") => id.map(|id| setup::stock(a.db, id)).transpose()?.flatten().map(|p| p.json()),
        (EDIT_RULE, "add") => {
            args["on"] = json!(true);
            return Ok(());
        }
        (EDIT_ACTUAL, "clear") => {
            let part = check::id(args, "part")?;
            args["lines"] = lines::operations(a.db, part)?.iter().map(|l| json!({ "id": l.id, "setup_cs": null, "run_cs": null })).collect();
            return Ok(());
        }
        _ => return Ok(()),
    };
    let old = old.ok_or_else(|| tell("It is no longer there. Nothing was changed."))?;
    for (k, v) in old.as_object().into_iter().flatten() {
        if args.get(k).is_none() {
            args[k] = v.clone();
        }
    }
    Ok(())
}

/// Actions that must not go on without a card.
fn refuse(a: &Asked, tool: &str, args: &Value) -> Out<()> {
    match (tool, a.action) {
        (EDIT_SETTINGS, "change") if obj(args)?.get("read_at_once").is_some_and(|v| v != false) => Err(tell("Only `read_at_once` turns that on, since drawings then leave the computer. Nothing was changed.")),
        (USE_DRAFT, "apply") => {
            let over = draft::covers_own(a.db, args)?;
            if over.is_empty() { Ok(()) } else { Err(tell(format!("The user wrote values of their own in {}. Leave those lines out, or use `apply_over`, which asks them. Nothing was changed.", names(&over)))) }
        }
        (EDIT_TEMPLATE, "add" | "change") => {
            let old = int(&args["id"]).map(|id| setup::process(a.db, id)).transpose()?.flatten();
            let same = old.map_or_else(|| rates_of(&args["prices"]).iter().all(|r| r.2 == 0), |p| rates_of(&json!(p.prices)) == rates_of(&args["prices"]));
            if same { Ok(()) } else { Err(tell(format!("The user decides margins and markups. Use `{}_with_prices`, which asks them. Nothing was changed.", a.action))) }
        }
        _ => {
            let Some(over) = OVER.iter().find(|(t, action, _)| *t == tool && *action == a.action).map(|(.., over)| over) else { return Ok(()) };
            // Only these fields reach what the person decided.
            if tool == EDIT_PART && a.action == "change" && args["set"]["quantities"].is_null() && args["set"]["currency"].is_null() {
                return Ok(());
            }
            let e = effect(a, tool, args)?;
            if !e.decided && e.lost.is_empty() {
                return Ok(());
            }
            let what = [e.decided.then(|| "margins or unit prices".to_string()), (!e.lost.is_empty()).then(|| format!("values the user wrote in {}", e.lost.join(", ")))].into_iter().flatten().collect::<Vec<_>>().join(" and ");
            Err(tell(format!("This would change {what}, which the user decides. Use `{over}`, which asks them. Nothing was changed.")))
        }
    }
}

fn names(all: &[Value]) -> String {
    all.iter().map(|l| s(l, "name")).collect::<Vec<_>>().join(", ")
}

/// Actions that stop when they reach what the person decided, and the one that asks for it.
const OVER: [(&str, &str, &str); 5] = [
    (EDIT_PART, "change", "change_over"),
    (EDIT_PART, "set_process", "set_process_over"),
    (USE_DRAFT, "copy_cost", "copy_cost_over"),
    (USE_DRAFT, "undo", "undo_over"),
    (EDIT_REVIEW, "resolve", "resolve_over"),
];

/// Scope, mode and rate of each price line.
fn rates_of(prices: &Value) -> Vec<(String, String, i64)> {
    prices.as_array().into_iter().flatten().map(|p| (s(p, "scope"), s(p, "mode"), int(&p["bp"]).unwrap_or(-1))).collect()
}

/// What the person decided about a part.
struct Decided {
    prices: Value,
    /// Values written in the cost, each with the name of its line.
    values: BTreeMap<String, (String, Value)>,
}

fn decided(c: &Connection, part: i64) -> Out<Decided> {
    let p = parts::must(c, part)?;
    let rates: Vec<Value> = lines::price_lines(c, part)?.iter().map(|l| json!([l.scope, l.mode, l.bp, l.own, l.fixed])).collect();
    let mut values = BTreeMap::new();
    for l in lines::materials(c, part)?.into_iter().chain(lines::operations(c, part)?) {
        let typed = |k: &str| l.source["kind"] == "person" && (k.ends_with("_cs") || k.ends_with("_e4"));
        let own = l.own.iter().map(|(k, o)| (k.clone(), o["v"].clone()));
        let first = l.base.iter().filter(|(k, _)| typed(k) && !l.own.contains_key(*k)).map(|(k, v)| (k.clone(), v.clone()));
        let amounts = l.amounts.iter().map(|(q, v)| (format!("#{q}"), v.clone()));
        for (k, v) in own.chain(first).chain(amounts) {
            values.insert(format!("{} {} {k}", l.op.is_some(), l.id), (l.name.clone(), v));
        }
    }
    Ok(Decided { prices: json!([rates, p.unit_prices, p.decimals]), values })
}

/// What an action would do to a part. Nothing is kept.
struct Effect {
    part: parts::Part,
    before: Value,
    after: Value,
    /// Do margins, markups or written unit prices change?
    decided: bool,
    /// Lines that would lose a value the person wrote.
    lost: Vec<String>,
}

fn effect(a: &Asked, tool: &str, args: &Value) -> Out<Effect> {
    let id = if tool == EDIT_REVIEW {
        db::one(a.db, "SELECT part_id FROM reviews WHERE id = ?1", [int(&args["id"])], |r| r.get(0))?.ok_or_else(|| tell("It is no longer there. Nothing was changed."))?
    } else {
        int(&args["part"]).or_else(|| int(&args["id"])).ok_or_else(|| tell(format!("`part` must be an id from {PARTS}.")))?
    };
    let part = parts::load(a.db, id)?.ok_or_else(|| tell(format!("No part {id}. {PARTS} gives the ids there are.")))?;
    let (method, _) = request(tool, a.action, a.args).ok_or_else(|| tell("unknown action"))?;
    let (was, before) = (decided(a.db, id)?, parts::full(a.db, id)?["part"].clone());
    let (now, after) = trial(a.db, || {
        work(a.db, &a.app.env(), method, args, &mut vec![]).and_then(went)?;
        Ok((decided(a.db, id)?, parts::full(a.db, id)?["part"].clone()))
    })?;
    let mut lost: Vec<String> = was.values.iter().filter(|(k, v)| now.values.get(*k).map(|n| &n.1) != Some(&v.1)).map(|(_, (name, _))| name.clone()).collect();
    lost.dedup();
    Ok(Effect { part, before, after, decided: was.prices != now.prices, lost })
}

fn called(a: &Asked, p: &parts::Part) -> String {
    let text = [&p.number, &p.revision, &p.name].into_iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(" ");
    if text.is_empty() { a.t("card.unnamed", &[]) } else { text }
}

fn short(a: &Asked, all: Vec<String>) -> String {
    let n = all.len();
    let mut lines: Vec<String> = all.into_iter().take(NAMED).collect();
    if n > NAMED {
        lines.push(a.t("card.more", &[("n", (n - NAMED).to_string())]));
    }
    lines.join("\n")
}

/// Title, rows, and everything the work would touch.
fn card(a: &Asked, env: &Env, tool: &str, method: &str, args: &Value) -> Out<(String, Rows, String)> {
    let row = |k: &str, v: String| (a.t(&format!("card.{k}"), &[]), v);
    if tool == EDIT_PRICE {
        return price_card(a, env, method, args);
    }
    if OVER.iter().any(|(t, _, over)| *t == tool && *over == a.action) {
        let e = effect(a, tool, args)?;
        let mut rows = vec![row("part", called(a, &e.part))];
        if tool == USE_DRAFT && let Some(from) = int(&args["from"]) {
            rows.push(row("from", called(a, &parts::must(a.db, from)?)));
        }
        if tool == EDIT_PART && a.action == "set_process_over" {
            rows.push(row("process", format!("{} → {}", dash(&s(&e.before, "process")), dash(&s(&e.after, "process")))));
        }
        if !e.lost.is_empty() {
            rows.push(row("over", short(a, e.lost)));
        }
        rows.extend(price_rows(a, &e.before, &e.after));
        let touches = format!("{} {args} {rows:?}", e.part.rev);
        return Ok((a.t(&format!("card.{}", if a.action == "copy_cost_over" { "copy_over" } else { a.action }), &[]), rows, touches));
    }
    let id = int(&args["id"]).or_else(|| int(&args["part"])).unwrap_or(0);
    let gone = || tell("It is no longer there. Nothing was changed.");
    Ok(match (tool, a.action) {
        (EDIT_PART, _) => {
            let p = parts::load(a.db, id)?.ok_or_else(gone)?;
            if p.archived_at.is_none() {
                return Err(tell("Only an archived part can be removed for good. Archive it first."));
            }
            let n = files::folders(a.db, id)?.len();
            (a.t("card.delete_part", &[]), vec![row("part", called(a, &p)), row("files", n.to_string())], format!("{} {n}", p.rev))
        }
        (EDIT_FILE, _) => {
            let (name, part) = file_of(a, id)?;
            let n = db::count(a.db, "SELECT count(*) FROM findings WHERE file_id = ?1 AND deleted = 0", [id])?;
            (a.t("card.delete_file", &[]), vec![row("part", called(a, &part)), row("file", name), row("found", n.to_string())], format!("{} {n}", part.rev))
        }
        (USE_DRAFT, "apply_over") => {
            let p = parts::open(a.db, id)?;
            let over = draft::covers_own(a.db, args)?;
            let time = |v: &Value| v.as_i64().map_or("—".to_string(), |cs| minutes(a, cs));
            let changes: Vec<String> = over.iter().map(|l| {
                let both = |v: &Value| format!("{} + {}", time(&v["setup_cs"]), time(&v["run_cs"]));
                if l["to"]["setup_cs"].is_null() && l["to"]["run_cs"].is_null() { s(l, "name") } else { format!("{}: {} → {}", s(l, "name"), both(&l["now"]), both(&merged(&l["now"], &l["to"]))) }
            }).collect();
            let n = args["keys"].as_array().map_or(0, Vec::len);
            (a.t("card.draft_over", &[]), vec![row("part", called(a, &p)), row("lines", n.to_string()), row("over", if changes.is_empty() { "0".into() } else { short(a, changes) })], format!("{} {args}", p.rev))
        }
        (EDIT_SEARCH, _) => {
            let found = similar::searches(a.db)?.into_iter().find(|x| x["id"] == id).ok_or_else(gone)?;
            (a.t("card.delete_search", &[]), vec![row("name", s(&found, "name"))], found.to_string())
        }
        (EDIT_RULE, _) => {
            let all = rules::list(a.db, env, &json!({}))?;
            let found = all["rules"].as_array().into_iter().flatten().find(|x| x["id"] == id).ok_or_else(gone)?;
            let hits = all["hits"][id.to_string()].as_i64().unwrap_or(0);
            (a.t("card.delete_rule", &[]), vec![row("name", s(found, "name")), row("hits", hits.to_string())], format!("{found} {hits}"))
        }
        (EDIT_TEMPLATE, "add_with_prices" | "change_with_prices") => {
            let old = int(&args["id"]).map(|id| setup::process(a.db, id)).transpose()?.flatten();
            let now = trial(a.db, || {
                let v = work(a.db, env, method, args, &mut vec![]).and_then(went)?;
                setup::process(a.db, check::id(&v, "id")?)?.ok_or_else(gone)
            })?;
            let shown = |p: &setup::Process| dash(&p.prices.iter().map(|l| rate_text(a, l, &[l["bp"].clone()])).collect::<Vec<_>>().join(", "));
            let was = old.as_ref().map_or("—".into(), shown);
            (a.t(&format!("card.template_{}", if old.is_some() { "change" } else { "add" }), &[]), vec![row("name", now.name.clone()), row("rates", format!("{was} → {}", shown(&now)))], format!("{:?} {args}", old.map(|p| p.rev)))
        }
        (EDIT_TEMPLATE, _) => {
            let p = setup::process(a.db, id)?.ok_or_else(gone)?;
            (a.t("card.delete_process", &[]), vec![row("name", p.name.clone()), row("operations", short(a, p.operations.iter().map(|o| s(o, "name")).collect()))], p.rev.to_string())
        }
        (EDIT_STOCK, _) => {
            let p = setup::stock(a.db, id)?.ok_or_else(gone)?;
            (a.t("card.delete_material", &[]), vec![row("name", p.name)], p.rev.to_string())
        }
        (EDIT_SETTINGS, _) => (a.t("card.read_at_once", &[]), vec![row("sends", a.t("card.sends_all", &[])), row("read_new", format!("{} → {}", a.t("card.off", &[]), a.t("card.on", &[])))], setup::defaults(a.db)?.to_string()),
        (SAMPLE, _) => {
            let n = parts::samples(a.db)?;
            if n == 0 {
                return Err(tell("There is no sample to remove."));
            }
            (a.t("card.clear_sample", &[]), vec![row("count", n.to_string()), row("note", a.t("card.sample_changed", &[]))], n.to_string())
        }
        _ => return Err(tell("unknown action")),
    })
}

fn merged(now: &Value, to: &Value) -> Value {
    let mut out = now.as_object().cloned().unwrap_or_default();
    out.extend(to.as_object().cloned().unwrap_or_default());
    Value::Object(out)
}

fn minutes(a: &Asked, cs: i64) -> String {
    let m = format!("{:.2}", cs as f64 / 6000.0);
    a.t("card.minutes", &[("n", m.trim_end_matches('0').trim_end_matches('.').to_string())])
}

fn file_of(a: &Asked, file: i64) -> Out<(String, parts::Part)> {
    let found = db::one(a.db, "SELECT name, part_id FROM files WHERE id = ?1", [file], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    let (name, part) = found.ok_or_else(|| tell(format!("No file {file}. {FILES} gives the ids there are.")))?;
    Ok((name, parts::must(a.db, part)?))
}

/// Does the work, looks, and takes it back.
fn trial<T>(c: &Connection, look: impl FnOnce() -> Out<T>) -> Out<T> {
    c.execute_batch("SAVEPOINT trial")?;
    let out = look();
    c.execute_batch("ROLLBACK TO trial; RELEASE trial")?;
    out
}

fn grouped(n: i64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// A unit price as a person reads it.
fn money(currency: &str, e4: i64) -> String {
    let sign = match currency {
        "KRW" => "₩",
        "JPY" => "¥",
        "CNY" => "CN¥",
        "EUR" => "€",
        "BRL" => "R$",
        _ => "$",
    };
    let least = digits(currency) as usize;
    let mut rest = format!("{:04}", e4 % 10_000);
    while rest.len() > least && rest.ends_with('0') {
        rest.pop();
    }
    format!("{sign}{}{}{rest}", grouped(e4 / 10_000), if rest.is_empty() { "" } else { "." })
}

fn percent(bp: &Value) -> String {
    bp.as_i64().map_or("—".into(), |bp| format!("{:.2}%", bp as f64 / 100.0))
}

fn dash(text: &str) -> String {
    if text.is_empty() { "—".into() } else { text.into() }
}

/// A price line with its rate, or the rate of each quantity when they differ.
fn rate_text(a: &Asked, line: &Value, rates: &[Value]) -> String {
    let same = rates.windows(2).all(|w| w[0] == w[1]);
    let rate = rates.iter().take(if same { 1 } else { rates.len() }).map(percent).collect::<Vec<_>>().join(" / ");
    a.t(if line["mode"] == "margin" { "card.rate_margin" } else { "card.rate_markup" }, &[("name", s(line, "name")), ("rate", rate)])
}

/// Unit price and margin of every quantity before and after, and the price lines when they change.
fn price_rows(a: &Asked, before: &Value, after: &Value) -> Rows {
    let quantities = |p: &Value| p["quantities"].as_array().into_iter().flatten().filter_map(int).collect::<Vec<_>>();
    let show = |p: &Value, q: i64| {
        let i = quantities(p).iter().position(|x| *x == q)?;
        let price = &p["cost"]["price"];
        Some(a.t("card.price_line", &[("price", money(&s(p, "currency"), price["unit_e4"][i].as_i64().unwrap_or(0))), ("margin", percent(&price["margin_bp"][i]))]))
    };
    let mut all = quantities(before);
    all.extend(quantities(after));
    all.sort_unstable();
    all.dedup();
    let arrow = |was: String, now: String| if was == now { now } else { format!("{was} → {now}") };
    let mut rows: Rows = all.into_iter().map(|q| {
        let (was, now) = (show(before, q).unwrap_or("—".into()), show(after, q).unwrap_or_else(|| a.t("card.gone", &[])));
        (a.t("card.quantity", &[("n", grouped(q))]), arrow(was, now))
    }).collect();
    let rates = |p: &Value| {
        let bps = |l: &Value| l["rates"].as_array().into_iter().flatten().map(|r| r["bp"].clone()).collect::<Vec<_>>();
        dash(&p["cost"]["lines"].as_array().into_iter().flatten().map(|l| rate_text(a, l, &bps(l))).collect::<Vec<_>>().join(", "))
    };
    let (was, now) = (rates(before), rates(after));
    if was != now {
        rows.push((a.t("card.rates", &[]), arrow(was, now)));
    }
    rows
}

fn price_card(a: &Asked, env: &Env, method: &str, args: &Value) -> Out<(String, Rows, String)> {
    let part = match int(&args["part"]) {
        Some(part) => part,
        None => lines::price_line(a.db, check::id(args, "id")?)?.ok_or_else(|| tell("It is no longer there. Nothing was changed."))?.part,
    };
    let p = parts::must(a.db, part)?;
    let before = parts::full(a.db, part)?["part"].clone();
    let after = trial(a.db, || work(a.db, env, method, args, &mut vec![]).and_then(went))?["part"].clone();
    let mut rows = vec![(a.t("card.part", &[]), called(a, &p))];
    if method == "price.confirm" {
        for (k, n) in [("open_reviews", rules::open_count(a.db, part)?), ("missing", before["cost"]["missing"].as_i64().unwrap_or(0))] {
            if n > 0 {
                rows.push((a.t(&format!("card.{k}"), &[]), n.to_string()));
            }
        }
    }
    rows.extend(price_rows(a, &before, &after));
    let title = a.t(&format!("card.price_{}", a.action), &[]);
    let touches = format!("{} {args} {rows:?}", p.rev);
    Ok((title, rows, touches))
}

/// For work with transactions of its own. That of the tool has changed nothing yet, so it ends here and a new one takes its place.
fn apart(c: &Connection, work: impl FnOnce(&Arc<App>) -> Rpc) -> Rpc {
    let app = running()?;
    c.execute_batch("COMMIT")?;
    let out = work(&app);
    c.execute_batch("BEGIN IMMEDIATE")?;
    out.map_err(|e| plain(&app.env(), e))
}

fn reading_plan(a: &Asked) -> Out<Plan> {
    let file = check::id(a.args, "file")?;
    let (name, part) = file_of(a, file)?;
    if a.action == "stop" {
        return Ok(Plan::quiet(move |c| {
            apart(c, |app| read::stop(app, file))?;
            done("Reading stops. What was read stays.", json!({ "file": file }))
        }));
    }
    let part = part.open()?;
    if is_reading(&json!(file)) {
        return Err(tell("This drawing is being read already."));
    }
    let again = a.args["again"] == true;
    let rows = vec![(a.t("card.part", &[]), called(a, &part)), (a.t("card.file", &[]), name), (a.t("card.sends", &[]), a.t("card.sends_pages", &[]))];
    Ok(Plan::card(a.t("card.read", &[]), rows, &(file, again), move |c| {
        apart(c, |app| read::start(app, &json!({ "file": file, "again": again })))?;
        done(format!("Reading has begun. {FILES} says how far it is."), json!({ "file": file }))
    }))
}

fn import_plan(a: &Asked) -> Out<Plan> {
    let args = a.args.clone();
    if a.action == "undo" {
        let batch = s(&args, "batch");
        let n = db::count(a.db, "SELECT count(*) FROM parts WHERE batch = ?1 AND batch <> '' AND source = 'import'", [&batch])?;
        if n == 0 {
            return Err(tell("No past work of that `batch` is left. Nothing was removed."));
        }
        let revs = db::count(a.db, "SELECT sum(rev) FROM parts WHERE batch = ?1", [&batch])?;
        let rows = vec![(a.t("card.import_parts", &[]), n.to_string())];
        return Ok(Plan::card(a.t("card.import_undo", &[]), rows, &(batch, n, revs), move |c| {
            let v = apart(c, |app| import::undo(app, &args))?;
            done(format!("{} parts removed.", v["n"]), v)
        }));
    }
    let v = import::check(a.app, &args)?;
    let count = |k: &str| (a.t(&format!("card.import_{k}"), &[]), v[k].to_string());
    let rows = vec![count("add"), count("skip"), count("bad"), count("unusable")];
    let touches = format!("{args} {v}");
    Ok(Plan::card(a.t("card.import", &[]), rows, &touches, move |c| {
        let v = apart(c, |app| import::add(app, &args))?;
        done(format!("{} rows added.", v["added"]), v)
    }))
}
