//! What the assistant can do: one tool that reads and one that changes for each kind of thing. `act.rs` does the work.
use plugin_kit::Table;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Act, Edit, Tool};

pub use crate::act::{plan, run};

pub const FIND: &str = "voyage_estimate_find";
pub const EDIT: &str = "voyage_estimate_edit";
pub const OPTIONS: &str = "voyage_estimate_options";
pub const EDIT_OPTION: &str = "voyage_estimate_edit_option";
pub const VESSELS: &str = "voyage_estimate_vessels";
pub const EDIT_VESSEL: &str = "voyage_estimate_edit_vessel";
pub const VOYAGES: &str = "voyage_estimate_voyages";
pub const EDIT_VOYAGE: &str = "voyage_estimate_edit_voyage";
pub const OFFHIRES: &str = "voyage_estimate_offhires";
pub const EDIT_OFFHIRE: &str = "voyage_estimate_edit_offhire";
pub const MILESTONES: &str = "voyage_estimate_milestones";
pub const EDIT_MILESTONE: &str = "voyage_estimate_edit_milestone";
pub const PORTS: &str = "voyage_estimate_ports";
pub const EDIT_PORT: &str = "voyage_estimate_edit_port";
pub const DISTANCES: &str = "voyage_estimate_distances";
pub const EDIT_DISTANCE: &str = "voyage_estimate_edit_distance";
pub const ANALYZE: &str = "voyage_estimate_analyze";
pub const COMPARE: &str = "voyage_estimate_compare";
pub const READ_TEXT: &str = "voyage_estimate_read_text";
pub const EXPORT: &str = "voyage_estimate_export";
pub const SETTINGS: &str = "voyage_estimate_settings";
pub const EDIT_SETTINGS: &str = "voyage_estimate_edit_settings";
pub const SAMPLE: &str = "voyage_estimate_sample";
pub const TRASH: &str = "voyage_estimate_trash";
pub const EMPTY_TRASH: &str = "voyage_estimate_empty_trash";
pub const DATES: &str = "voyage_estimate_dates";

pub const DATA: &[Table] = &[
    Table { name: "settings", reads: &[SETTINGS], changes: &[EDIT_SETTINGS], why: "" },
    Table { name: "estimates", reads: &[FIND], changes: &[EDIT, SAMPLE, EMPTY_TRASH], why: "" },
    Table { name: "options", reads: &[OPTIONS], changes: &[EDIT_OPTION], why: "" },
    Table { name: "voyages", reads: &[VOYAGES, DATES], changes: &[EDIT_VOYAGE], why: "" },
    Table { name: "offhires", reads: &[OFFHIRES], changes: &[EDIT_OFFHIRE], why: "" },
    Table { name: "milestones", reads: &[MILESTONES], changes: &[EDIT_MILESTONE], why: "" },
    Table { name: "edits", reads: &[], changes: &[EDIT_OPTION, EDIT_VOYAGE], why: "The steps that undo and redo walk. They are of no use to read." },
    Table { name: "vessels", reads: &[VESSELS], changes: &[EDIT_VESSEL], why: "" },
    Table { name: "ports", reads: &[PORTS], changes: &[EDIT_PORT], why: "" },
    Table { name: "hidden_ports", reads: &[PORTS], changes: &[EDIT_PORT], why: "" },
    Table { name: "distances", reads: &[DISTANCES], changes: &[EDIT_DISTANCE], why: "" },
];

pub const LEFT_OUT: &[(&str, &str)] = &[
    ("rev", "The screen asks it to know when to draw again."),
    ("doc.reset", "Cancel of a window on the screen: it takes back all its steps at once. `undo` takes back one at a time."),
    ("options.get", "The same answer as `doc.get`, for the screen's tabs."),
    ("compare.keep", "Which options the compare tab shows. It is a place on the screen, not data."),
    ("compare.write", "The assistant writes about the figures of the comparison itself."),
    ("voyages.why", "The assistant writes the reason itself and saves it with `reason`."),
    ("voyages.seen", "Closes a band on the screen that the person has read."),
    ("widget", "A part of the list of voyages, for the small view of the app."),
    ("map.sea", "The drawing of the map."),
    ("map.route", "The drawing of a route. voyage_estimate_distances gives its miles."),
    ("fx", "Fills the rate cell from a public service when the person presses for it. The assistant sets `rates/<currency>/rate` to a rate the user names."),
    ("read.apply", "voyage_estimate_read_text only proposes. What the user accepts is saved with the edit tools."),
];

fn id(of: &str) -> Value {
    json!({ "type": "integer", "description": of })
}

fn words(of: &str) -> Value {
    json!({ "type": "string", "description": of })
}

fn pick(of: &[&str], does: &str) -> Value {
    json!({ "type": "string", "enum": of, "description": does })
}

fn some(of: &str) -> Value {
    json!({ "type": "object", "description": of })
}

fn page(mut props: Value) -> Value {
    props["limit"] = json!({ "type": "integer", "minimum": 1, "maximum": 100, "description": "Rows to give. 20 without it." });
    props["offset"] = json!({ "type": "integer", "minimum": 0, "description": "Rows to skip, when `more` was true." });
    props
}

fn list_of_text(of: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "description": of })
}

const CELLS: &str = "Paths are those of the sheet from the reading tool, with row ids: `start` (local time of the first port, 2027-01-07T08:00), `hire`, `hire_comm`, `set`, `margin_sea`, `margin_port`, `cargo/<id>/qty|rate|total|address|broker|tax|account|name|load|discharge`, `cargo/<id>/out/rate` (relet), `legs/<id>/type|port|miles|zone_miles|weather|set|speed|rate|idle|work|dem|des`, `legs/<id>/charge/one`, `prices/<fuel>`, `comms/amount`, `hold`, `lock` ({what: profit or daily, value} or null), `rates/<currency>/rate`, `vessel/...`, `tc/...`, `loadable/...`, `stock/...`, `note`. An amount is a number, or {v, cur} in another currency. Percentages are 5 for 5%. null empties a cell.";

fn sets() -> Value {
    json!({ "type": "array", "minItems": 1, "maxItems": 200, "description": CELLS, "items": { "type": "object", "required": ["path", "value"], "additionalProperties": false,
        "properties": { "path": { "type": "string" }, "value": {}, "old": { "description": "What the cell held when you read it. When it holds something else by now, nothing is saved." } } } })
}

const KINDS: &[&str] = &["voyage", "relet", "tc"];

pub const TOOLS: &[Tool] = &[
    Tool {
        name: FIND,
        does: "Finds voyage estimates by name, ship, account, cargo or port, the newest first, each with its options and their profit. `sample` above 0 marks made-up ones.",
        reads: true,
        props: || page(json!({ "q": words("Words to look for. Without it, all."), "days": id("Only those changed in the last so many days.") })),
        need: &[],
        covers: &["estimates.list"],
    },
    Tool {
        name: OPTIONS,
        does: "One option of an estimate in full: every cell (`body`), the result (`calc`: days, revenue, opex, hire, profit, daily earnings, fuel, schedule of each leg) and the `checks` to tell the user of. A leg `by` guess is a rough distance, not for navigation. Times are local to the port.",
        reads: true,
        props: || json!({ "id": id("Of the option, from voyage_estimate_find.") }),
        need: &["id"],
        covers: &["doc.get"],
    },
    Tool {
        name: VESSELS,
        does: "Finds ships of the person's list, with their measures and speed and consumption sets.",
        reads: true,
        props: || page(json!({ "q": words("Words of the name."), "id": id("Only this ship.") })),
        need: &[],
        covers: &["vessels.list"],
    },
    Tool {
        name: VOYAGES,
        does: "Finds voyages, or with `id` reads one in full: legs with what was recorded, expected against actual result (`voyage.pnl`), and what is `left` to enter. With `laytime` also the demurrage results another plugin worked out for it.",
        reads: true,
        props: || {
            page(json!({ "id": id("Read this voyage in full."), "q": words("Ship, number, account, cargo or port."), "state": pick(&["open", "done"], "Only these."), "laytime": { "type": "boolean", "description": "With `id`: also the laytime results." } }))
        },
        need: &[],
        covers: &["voyages.list", "voyages.get", "laytime.list"],
    },
    Tool { name: OFFHIRES, does: "The times off hire of one voyage, with days and the amount deducted.", reads: true, props: || json!({ "voyage_id": id("Of the voyage.") }), need: &["voyage_id"], covers: &[] },
    Tool {
        name: MILESTONES,
        does: "The kept copies of a voyage, side by side with the first estimate and the voyage now: days, revenue, cost, profit. With `id`, one copy in full.",
        reads: true,
        props: || json!({ "voyage_id": id("Of the voyage."), "ids": { "type": "array", "maxItems": 6, "items": { "type": "integer" }, "description": "Only these copies. Without it, the newest six." }, "id": id("Read this copy in full instead.") }),
        need: &[],
        covers: &["milestones.compare"],
    },
    Tool {
        name: PORTS,
        does: "Finds ports with position and time zone. With `charges_of`, what that port cost on earlier voyages and estimates, recorded amounts first.",
        reads: true,
        props: || {
            json!({ "q": words("Part of the name, or a two-letter country."), "mine": { "type": "boolean", "description": "Only ports the person added." }, "hidden": { "type": "boolean", "description": "Also hidden ones." }, "charges_of": words("The name of a port."),
                "limit": { "type": "integer", "minimum": 1, "maximum": 100, "description": "Rows to give. 20 without it." } })
        },
        need: &[],
        covers: &["ports.list", "charges.past"],
    },
    Tool {
        name: DISTANCES,
        does: "The miles between two ports: what the person used before (`remembered`), and rough estimates over sea by how much they avoid emission zones (`plain`, `less`, `least`). Estimates are not for navigation. Without ports, the list of remembered distances.",
        reads: true,
        props: || {
            page(json!({ "from": words("Name of a port."), "to": words("Name of a port."), "canals": { "type": "array", "items": { "type": "string", "enum": ["suez", "panama", "kiel"] }, "description": "Canals that may be used. Without it, suez and panama." }, "q": words("For the list: a port.") }))
        },
        need: &[],
        covers: &["distances.list"],
    },
    Tool {
        name: ANALYZE,
        does: "What-if on one sheet. Saves nothing: `sets` in the answer are the cells to give to voyage_estimate_edit_option `set`.\n- `target`: the freight rate for a profit (`total`, or `daily` for each day), leaving the cargoes in `fixed` alone, shared `same` or by `miles`.\n- `sensitivity`: a table around the value of `of`, with the point of no profit.\n- `solve`: `find` one of qty, profit, hire, rate from the others.\n- `speed`: every pair of speed sets.\n- `loadable`: how much can be loaded.\n- `toll`: a canal toll by steps, for `leg`.",
        reads: true,
        props: || {
            let number = |of: &str| json!({ "type": "number", "description": of });
            json!({
                "doc": words("`option:<id>` or `voyage:<id>`."), "what": pick(&["target", "sensitivity", "solve", "speed", "loadable", "toll"], "Which question."),
                "total": number("target: profit of the whole voyage."), "daily": number("target: profit for each day."), "fixed": list_of_text("target: ids of cargoes whose rate stays."), "share": pick(&["same", "miles"], "target: one rate for all, or by distance."),
                "of": pick(&["rate", "hire", "qty", "fuel"], "sensitivity: what varies."), "fuel": words("sensitivity: which fuel."), "step": number("sensitivity: between rows."), "pick": { "description": "sensitivity: the value to apply. speed: [ballast set, laden set] to apply." },
                "find": pick(&["qty", "profit", "hire", "rate"], "solve: the unknown."), "qty": number("solve"), "profit": number("solve"), "hire": number("solve"), "rate": number("solve"), "prices": some("solve: price by fuel."),
                "loadable": some("loadable: sf, sf_unit (m3 or cbf), space (grain or bale), fuel, water, constants, other, limits. Without it, those of the sheet."), "leg": words("toll: id of the canal row."), "toll": some("toll: steps [{to, rate}], tons, sdr, extra. Without it, those of the leg."),
            })
        },
        need: &["doc", "what"],
        covers: &["analyze"],
    },
    Tool {
        name: COMPARE,
        does: "Two to eight options side by side, with the gap of each to the base and what it would need to earn as much (`reach`): its hire a day with `by` cargo, its rate with `by` vessel. Null means it does not apply, not zero. Across currencies there are no gaps.",
        reads: true,
        props: || json!({ "ids": { "type": "array", "minItems": 2, "maxItems": 8, "items": { "type": "integer" }, "description": "Of options." }, "base": id("The option to measure against. Without it, the first."), "by": pick(&["cargo", "vessel"], "Same cargo on different ships, or same ship with different cargoes.") }),
        need: &["ids"],
        covers: &["compare"],
    },
    Tool {
        name: READ_TEXT,
        does: "Reads a cargo inquiry, a ship description, port charges or a port report, and proposes values with the words they came from. Saves nothing: show the user, then save what they accept with the edit tools.",
        reads: true,
        props: || {
            json!({ "kind": pick(&["cargo", "vessel", "charge", "record"], "What to look for."), "text": words("The text, up to 40,000 characters."), "file": { "type": "object", "description": "Instead of text: PDF, PNG, JPEG or text up to 10 MB.", "properties": { "name": { "type": "string" }, "data": { "type": "string", "description": "base64" } } },
                "doc": words("For record: `voyage:<id>` it is about.") })
        },
        need: &["kind"],
        covers: &["read"],
    },
    Tool {
        name: EXPORT,
        does: "Makes a PDF or a spreadsheet of options or of one voyage in the plugin's folder and gives its path. It is sent nowhere.",
        reads: false,
        props: || {
            json!({ "docs": list_of_text("`option:<id>`, several for one paper each, or one `voyage:<id>`."), "as": pick(&["pdf", "xlsx"], "pdf without it."), "lang": pick(&["ko", "en", "ja", "zh", "de", "fr", "es"], "Of the paper. en without it."),
                "landscape": { "type": "boolean" }, "note": { "type": "boolean", "description": "With the note. True without it." }, "reason": { "type": "boolean", "description": "Voyage: with the reason. True without it." }, "milestones": { "type": "array", "items": { "type": "integer" }, "description": "Voyage: kept copies to show." } })
        },
        need: &["docs"],
        covers: &["paper", "paper.save"],
    },
    Tool { name: SETTINGS, does: "The settings, and how many estimates, voyages, ships and deleted things there are.", reads: true, props: || json!({}), need: &[], covers: &["state"] },
    Tool { name: TRASH, does: "What was deleted in the last 30 days, with the id and the tool that restores it.", reads: true, props: || page(json!({})), need: &[], covers: &["trash.list"] },
    Tool {
        name: DATES,
        does: "Arrivals and departures of open voyages between two days, the earliest first, up to 500. `at` is UTC, `tz` the zone of the port, `planned` that it was not recorded yet. Made-up and finished voyages are left out.",
        reads: true,
        props: || json!({ "from": words("First day, 2027-01-07."), "to": words("Last day, at most 366 days after the first.") }),
        need: &["from", "to"],
        covers: &[],
    },
];

const UNDO: &str = "Takes back the assistant's last change of it. Cells changed by others since stay.";
const REDO: &str = "Does again what `undo` took back.";

pub const EDITS: &[Edit] = &[
    Edit {
        name: EDIT,
        does: "Changes estimates as a whole. Their contents are changed with voyage_estimate_edit_option.",
        props: || json!({ "id": id("Of the estimate."), "name": words("Its name."), "kind": pick(KINDS, "Of the first option: an own voyage, a relet, or a time charter out. voyage without it."), "option_id": id("Of an option of this estimate.") }),
        acts: &[
            Act { name: "add", does: "Makes one with a blank option. The answer has both ids.", needs: &["name", "kind"], asks: false, covers: &["estimates.add"] },
            Act { name: "rename", does: "Gives it another name.", needs: &["id", "name"], asks: false, covers: &["estimates.rename"] },
            Act { name: "copy", does: "Copies it with all options.", needs: &["id", "name"], asks: false, covers: &["estimates.copy"] },
            Act { name: "main", does: "Marks the leading option, the one the list shows.", needs: &["id", "option_id"], asks: false, covers: &["estimates.main"] },
            Act { name: "delete", does: "Puts it into the trash for 30 days.", needs: &["id"], asks: false, covers: &["estimates.delete"] },
            Act { name: "restore", does: "Takes it out of the trash.", needs: &["id"], asks: false, covers: &["estimates.restore", "trash.restore"] },
        ],
    },
    Edit {
        name: EDIT_OPTION,
        does: "Changes one option of an estimate. Each answer has the profit after the change.",
        props: || {
            json!({
                "id": id("Of the option."), "estimate_id": id("Of the estimate."), "kind": pick(KINDS, "An own voyage, a relet, or a time charter out."), "body": some("Optional: a part of a sheet to start from, as voyage_estimate_read_text gives it."),
                "sets": sets(), "list": pick(&["cargo", "legs", "other", "sets", "steps", "limits", "charge_items"], "Which rows: cargoes, route, other costs, speed sets, hire periods, draft limits, port cost items."),
                "leg": words("Id of a route row. For rows: only with charge_items."), "after": words("Optional: id of the row to put it after. Without it, at the end."), "row": some("Cells of the new row. A route row has type (load, discharge, bunker, canal, pass) and port."),
                "ids": list_of_text("Ids of rows."), "row_id": words("Id of the row."), "to": id("Its new place, 0 for the first."), "on": { "type": "boolean", "description": "True links them, false parts them." }, "rate": { "type": "number", "description": "Optional: tons a day of all together." }, "idle": { "type": "number", "description": "Optional: days besides." },
                "vessel_id": id("From voyage_estimate_vessels."), "canal": pick(&["suez", "panama", "kiel"], "Which canal."), "currency": words("Three letters."), "how": pick(&["convert", "keep"], "Convert the amounts, or keep the figures."),
                "name": words("Its name."), "values": some("Any of hire, hire_comm, address, broker, rate, comms, hold, prices {fuel: price}, charge {port: amount}."), "dry": { "type": "boolean", "description": "Optional: only show what it would do." }, "batch": words("From `set_all`."),
            })
        },
        acts: &[
            Act { name: "add", does: "Adds an option to an estimate.", needs: &["estimate_id", "kind", "body"], asks: false, covers: &["options.add"] },
            Act { name: "set", does: "Sets cells. All of them or none.", needs: &["id", "sets"], asks: false, covers: &["doc.set"] },
            Act { name: "add_row", does: "Adds a row.", needs: &["id", "list", "leg", "after", "row"], asks: false, covers: &["doc.add"] },
            Act { name: "remove_row", does: "Removes rows.", needs: &["id", "list", "leg", "ids"], asks: false, covers: &["doc.remove"] },
            Act { name: "move_row", does: "Moves a row.", needs: &["id", "list", "row_id", "to"], asks: false, covers: &["doc.move"] },
            Act { name: "link_ports", does: "Makes neighbouring port rows one stay at one rate, or parts them.", needs: &["id", "ids", "on", "rate", "idle"], asks: false, covers: &["doc.group"] },
            Act { name: "fill_distance", does: "Fills blank distances from earlier ones, else with rough estimates. Typed ones stay.", needs: &["id"], asks: false, covers: &["doc.fill"] },
            Act { name: "add_canal", does: "Puts a canal row before a route row.", needs: &["id", "leg", "canal"], asks: false, covers: &["doc.canal_row"] },
            Act { name: "take_vessel", does: "Puts a ship of the list into the sheet.", needs: &["id", "vessel_id"], asks: false, covers: &["doc.vessel"] },
            Act { name: "currency", does: "Changes the currency of the sheet.", needs: &["id", "currency", "how"], asks: false, covers: &["doc.currency"] },
            Act { name: "rename", does: "Gives it another name.", needs: &["id", "name"], asks: false, covers: &["options.rename"] },
            Act { name: "move", does: "Moves it among the options.", needs: &["id", "to"], asks: false, covers: &["options.move"] },
            Act { name: "copy", does: "Copies it beside itself.", needs: &["id"], asks: false, covers: &["options.copy"] },
            Act { name: "convert", does: "Makes an own voyage a relet or back. To or from a time charter it makes a new option.", needs: &["id", "kind"], asks: false, covers: &["options.convert"] },
            Act { name: "set_all", does: "Puts the same values into every option of an estimate. The answer has a `batch`.", needs: &["estimate_id", "values", "dry"], asks: false, covers: &["options.set_all"] },
            Act { name: "undo_all", does: "Takes a `set_all` back.", needs: &["batch"], asks: false, covers: &["options.unset_all"] },
            Act { name: "undo", does: UNDO, needs: &["id"], asks: false, covers: &["doc.undo"] },
            Act { name: "redo", does: REDO, needs: &["id"], asks: false, covers: &["doc.redo"] },
            Act { name: "delete", does: "Puts it into the trash for 30 days.", needs: &["id"], asks: false, covers: &["options.delete"] },
            Act { name: "restore", does: "Takes it out of the trash.", needs: &["id"], asks: false, covers: &["options.restore"] },
        ],
    },
    Edit {
        name: EDIT_VESSEL,
        does: "Changes the person's list of ships. Estimates keep the copy they have.",
        props: || {
            json!({ "id": id("Of the ship."), "values": some("name, dwt, draft (m), tpc, built, type, grain, bale (m3), gt, suez, panama (net tonnages), and sets: [{id, name, ballast, laden (knots), main: {fuel, ballast, laden, idle, work}, main_zone, aux: {fuel, sea, idle, work}, aux_zone}] in tons a day. `sets` replaces all sets.") })
        },
        acts: &[
            Act { name: "add", does: "Adds a ship.", needs: &["values"], asks: false, covers: &["vessels.save"] },
            Act { name: "set", does: "Changes the given values. The answer has what they were.", needs: &["id", "values"], asks: false, covers: &["vessels.save"] },
            Act { name: "delete", does: "Puts it into the trash for 30 days.", needs: &["id"], asks: false, covers: &["vessels.delete"] },
            Act { name: "restore", does: "Takes it out of the trash.", needs: &["id"], asks: false, covers: &["vessels.restore"] },
        ],
    },
    Edit {
        name: EDIT_VOYAGE,
        does: "Starts voyages and keeps what really happened. The first estimate of a voyage never changes.",
        props: || {
            json!({
                "id": id("Of the voyage."), "option_id": id("The option to start from."), "no": words("The voyage number, like 2601."), "leg": words("Id of the route row."),
                "values": some("Only what is known: arrived, sailed (local time of the port, 2027-01-07T08:00), rob_in, rob_out {fuel: tons on board}, took {fuel: {qty, price}}, miles, zone_miles, idle (days), charge, dem, des {amount, state: done when final, none when there is none}."),
                "sets": sets(), "cargo": words("Id of the cargo."), "port": words("The other port."), "qty": { "type": "number", "description": "Tons to discharge there." }, "text": words("Why the result differs, in the user's language."),
                "row": { "description": "Id of the laytime result." }, "rate": { "type": "number", "description": "Optional: its currency in that of the voyage." },
            })
        },
        acts: &[
            Act { name: "start", does: "Starts a voyage from an option, whose values are kept as the first estimate.", needs: &["option_id", "no"], asks: false, covers: &["voyages.start"] },
            Act { name: "record", does: "Keeps what happened on one leg.", needs: &["id", "leg", "values"], asks: false, covers: &["doc.set"] },
            Act { name: "terms", does: "Changes any cell of the voyage's sheet.", needs: &["id", "sets"], asks: false, covers: &["doc.set"] },
            Act { name: "split_discharge", does: "Discharges a part of one cargo at another port too.", needs: &["id", "cargo", "port", "qty"], asks: false, covers: &["doc.split"] },
            Act { name: "take_laytime", does: "Puts a demurrage or despatch result into a leg.", needs: &["id", "row", "leg", "rate"], asks: false, covers: &["laytime.take"] },
            Act { name: "reason", does: "Saves why the result differs from the estimate.", needs: &["id", "text"], asks: false, covers: &["doc.set"] },
            Act { name: "undo", does: UNDO, needs: &["id"], asks: false, covers: &["doc.undo"] },
            Act { name: "redo", does: REDO, needs: &["id"], asks: false, covers: &["doc.redo"] },
            Act { name: "finish", does: "Closes it. When items are left it answers with them instead.", needs: &["id"], asks: false, covers: &["voyages.finish"] },
            Act { name: "reopen", does: "Opens a finished one for changes.", needs: &["id"], asks: false, covers: &["voyages.reopen"] },
            Act { name: "delete", does: "Removes it for good, with its off-hires and kept copies.", needs: &["id"], asks: true, covers: &["voyages.delete"] },
        ],
    },
    Edit {
        name: EDIT_OFFHIRE,
        does: "Changes the times a ship was off hire.",
        props: || {
            json!({ "id": id("Of the off-hire."), "voyage_id": id("Of the voyage."), "values": some("where (port or sea), leg (id of the route row), reason, from, to (local time of that port, 2027-01-07T08:00; no `to` while it goes on), pct (100 for full), fuel and extra (amounts deducted too).") })
        },
        acts: &[
            Act { name: "add", does: "Adds one.", needs: &["voyage_id", "values"], asks: false, covers: &["offhires.save"] },
            Act { name: "set", does: "Changes the given values.", needs: &["id", "values"], asks: false, covers: &["offhires.save"] },
            Act { name: "delete", does: "Puts it into the trash for 30 days.", needs: &["id"], asks: false, covers: &["offhires.delete"] },
            Act { name: "restore", does: "Takes it out of the trash.", needs: &["id"], asks: false, covers: &["offhires.restore"] },
        ],
    },
    Edit {
        name: EDIT_MILESTONE,
        does: "Changes the kept copies of a voyage. The voyage itself does not change.",
        props: || json!({ "id": id("Of the copy."), "voyage_id": id("Of the voyage."), "name": words("Its name."), "sets": sets() }),
        acts: &[
            Act { name: "add", does: "Keeps a copy of the voyage as it is now.", needs: &["voyage_id", "name"], asks: false, covers: &["milestones.add"] },
            Act { name: "rename", does: "Gives it another name.", needs: &["id", "name"], asks: false, covers: &["milestones.rename"] },
            Act { name: "set", does: "Changes cells of the copy.", needs: &["id", "sets"], asks: false, covers: &["doc.set"] },
            Act { name: "delete", does: "Puts it into the trash for 30 days.", needs: &["id"], asks: false, covers: &["milestones.delete"] },
            Act { name: "restore", does: "Takes it out of the trash.", needs: &["id"], asks: false, covers: &["milestones.restore"] },
        ],
    },
    Edit {
        name: EDIT_PORT,
        does: "Changes the ports the person added, and which built-in ones are shown.",
        props: || json!({ "id": id("Of a port the person added."), "name": words("Of a built-in port."), "values": some("name, country (two letters), lat, lon (decimal degrees), tz (like Asia/Seoul), zone (true inside an emission zone).") }),
        acts: &[
            Act { name: "add", does: "Adds a port.", needs: &["values"], asks: false, covers: &["ports.save"] },
            Act { name: "set", does: "Changes the given values.", needs: &["id", "values"], asks: false, covers: &["ports.save"] },
            Act { name: "hide", does: "Leaves a built-in port out of the lists.", needs: &["name"], asks: false, covers: &["ports.hide"] },
            Act { name: "show", does: "Shows it again.", needs: &["name"], asks: false, covers: &["ports.hide"] },
            Act { name: "delete", does: "Puts it into the trash for 30 days.", needs: &["id"], asks: false, covers: &["ports.delete"] },
            Act { name: "restore", does: "Takes it out of the trash.", needs: &["id"], asks: false, covers: &["ports.restore"] },
        ],
    },
    Edit {
        name: EDIT_DISTANCE,
        does: "Changes the remembered distances, which fill new estimates.",
        props: || json!({ "id": id("Of the distance. Optional for `set`: without it, a new one."), "values": some("a, b (ports), miles, zone_miles (of them inside emission zones), canals (like \"suez,panama\").") }),
        acts: &[
            Act { name: "set", does: "Adds or changes one.", needs: &["id", "values"], asks: false, covers: &["distances.save"] },
            Act { name: "delete", does: "Puts it into the trash for 30 days.", needs: &["id"], asks: false, covers: &["distances.delete"] },
            Act { name: "restore", does: "Takes it out of the trash.", needs: &["id"], asks: false, covers: &["distances.restore"] },
        ],
    },
    Edit {
        name: EDIT_SETTINGS,
        does: "Changes the settings.",
        props: || {
            json!({ "key": pick(&["alert", "digits", "currency", "fuels", "tolls", "company", "approvers"], "alert: by how much a voyage's result must move before a notice, 0 for never. digits: decimals shown, 0 to 4. currency: of new estimates. fuels: list of names. tolls: steps of each canal. company, approvers: on papers."), "value": { "description": "The new value." } })
        },
        acts: &[Act { name: "set", does: "Sets one. The answer has what it was.", needs: &["key", "value"], asks: false, covers: &["settings.set"] }],
    },
    Edit {
        name: SAMPLE,
        does: "The made-up estimate and voyages to look around with.",
        props: || json!({}),
        acts: &[
            Act { name: "load", does: "Adds what is missing of it.", needs: &[], asks: false, covers: &["sample.load"] },
            Act { name: "clear", does: "Removes it for good. What the person made stays.", needs: &[], asks: true, covers: &["sample.clear"] },
        ],
    },
    Edit {
        name: EMPTY_TRASH,
        does: "Removes what is in the trash.",
        props: || json!({}),
        acts: &[Act { name: "empty", does: "Removes all of it for good.", needs: &[], asks: true, covers: &["trash.empty"] }],
    },
];
