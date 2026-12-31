//! The tools as the assistant is told of them: what each takes, which methods of the screen it covers, and which tables it reaches.
//! What they do is in `tools`.
use crate::ports::REGIONS;
use crate::rpc::{Fault, Out, USER_ERROR, s};
use crate::{LANGS, model};
use serde_json::{Map, Value, json};

pub const STATUS: &str = "voyage_emissions_status";
pub const VOYAGES: &str = "voyage_emissions_voyages";
pub const REPORTS: &str = "voyage_emissions_reports";
pub const STATEMENTS: &str = "voyage_emissions_statements";
pub const ANNUAL: &str = "voyage_emissions_annual";
pub const EXPORT: &str = "voyage_emissions_export";
pub const EDIT_SHIP: &str = "voyage_emissions_edit_ship";
pub const EDIT_REPORT: &str = "voyage_emissions_edit_report";
pub const EDIT_FUEL: &str = "voyage_emissions_edit_fuel";
pub const EDIT_OFFHIRE: &str = "voyage_emissions_edit_offhire";
pub const EDIT_PARTY: &str = "voyage_emissions_edit_party";
pub const EDIT_STATEMENT: &str = "voyage_emissions_edit_statement";
pub const SAMPLE: &str = "voyage_emissions_sample";

/// Reports in one call.
pub const MOST: usize = 100;

/// A tool that changes nothing that is kept.
struct Read {
    name: &'static str,
    does: &'static str,
    props: fn() -> Value,
    need: &'static [&'static str],
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
    /// Makes files.
    makes: bool,
}

/// A tool that changes one kind of record, one of `acts` at a time.
pub struct Edit {
    pub name: &'static str,
    does: &'static str,
    /// The schema of every argument its actions take, by name.
    props: fn() -> Value,
    acts: &'static [Act],
}

pub struct Act {
    pub name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    pub may: &'static [&'static str],
    /// A person approves it on a card.
    pub asks: bool,
    covers: &'static [&'static str],
    /// Methods that only say beforehand what it would do, as its card does.
    foretells: &'static [&'static str],
}

const ACT: Act = Act { name: "", does: "", needs: &[], may: &[], asks: false, covers: &[], foretells: &[] };

const READS: &[Read] = &[
    Read {
        name: STATUS,
        does: "A year of every ship: EU and UK allowances so far and expected, FuelEU balance and penalty, CII, open checks. An estimate or a CII value that cannot be worked out is null, with the reason in `expected_why` or `why`. With `ship` also its off-hire spans, parties and particulars.",
        props: || json!({ "ship": ship(), "year": year() }),
        need: &[],
        covers: &["boot", "overview", "ship"],
        makes: false,
    },
    Read {
        name: VOYAGES,
        does: "Finds voyages: route, dates, scope, allowances and CO2e, 100 at a time, with how many there are in `found`. With `id` one voyage leg by leg and how its allowances were worked out.",
        props: || {
            json!({ "ship": ship(), "year": year(), "id": text("A voyage id. Give nothing else with it."), "q": text("Part of a ship, a port or a voyage number."),
                "scope": one(&["100", "50", "0", "uk"], "Percent of EU scope, or voyages with UK allowances."), "status": one(&["open", "done", "fix", "settled"], "Under way, finished, with open checks, with a statement."),
                "sort": one(&["date", "eua", "co2e"], "Default date, newest first."), "offset": offset() })
        },
        need: &[],
        covers: &["voyages", "voyage"],
        makes: false,
    },
    Read {
        name: REPORTS,
        does: "Reads the fuel reports of a ship, newest first, 200 at a time, with how many there are in `found`. Or the open checks, or the factors of the fuels.",
        props: || {
            json!({ "ship": ship(), "from": from(), "to": to(), "what": one(&["reports", "checks", "fuels"], "Default reports. `checks` takes only `ship`, `fuels` nothing else."), "offset": offset() })
        },
        need: &[],
        covers: &["reports", "report", "checks", "fuels"],
        makes: false,
    },
    Read {
        name: STATEMENTS,
        does: "Lists the statements. With `id` the whole content of one. With `preview` what a new one would say and what blocks it. Nothing is kept.",
        props: || {
            let mut asks = statement_props();
            asks["kind"] = one(&["voyage", "period"], "`voyage` takes `voyage`, `period` takes `ships`, `from` and `to`.");
            json!({ "ship": ship(), "year": year(), "id": { "type": "integer", "description": "Of a statement. Give nothing else with it." }, "preview": schema(only(&asks, ASK), &["kind"]) })
        },
        need: &[],
        covers: &["statements", "statement", "statement.preview"],
        makes: false,
    },
    Read {
        name: ANNUAL,
        does: "A ship's year in the order of the IMO data collection (`dcs`) or of EU MRV (`mrv`).",
        props: || json!({ "ship": ship(), "year": year(), "scheme": scheme() }),
        need: &["ship", "year", "scheme"],
        covers: &["annual"],
        makes: false,
    },
    Read {
        name: EXPORT,
        does: "Writes a file and gives its path: a statement by `id`, the annual report of `ship`, `year` and `scheme`, the reports as CSV, or an empty CSV to fill in. Nothing is sent.",
        props: || {
            json!({ "what": one(&["statement", "annual", "reports", "template"], "What to write."), "format": one(&["html", "csv"], "For a statement or an annual report. Reports are always CSV."),
                "id": { "type": "integer", "description": "Of the statement." }, "ship": ship(), "year": year(), "scheme": scheme() })
        },
        need: &["what"],
        covers: &["export"],
        makes: true,
    },
];

const REPORT: &[&str] = &["time_utc", "kind", "port", "to_port", "purpose", "distance_nm", "cargo_t", "shore_kwh", "voyage_no", "note", "used", "rob", "taken"];
const REPORT_MAY: &[&str] = &["time_utc", "kind", "port", "to_port", "purpose", "distance_nm", "cargo_t", "shore_kwh", "voyage_no", "note", "used", "rob", "taken", "clear"];
const ASK: &[&str] = &["kind", "voyage", "ships", "from", "to", "party", "eua_price", "uka_price", "lang"];

pub const EDITS: &[Edit] = &[
    Edit {
        name: EDIT_SHIP,
        does: "Changes the ships and what they bring into a year. Give only what the user said or what stands in a document of theirs. Never make up a value: leave it out.",
        props: || {
            json!({ "ship": ship(), "name": text("Name."), "imo": text("IMO number, seven digits. Empty: none."), "kind": one(&model::KINDS, "Kind of ship."), "gt": { "type": "integer", "description": "Gross tonnage." },
                "dwt": { "type": "integer", "description": "Deadweight in tonnes." }, "ice": one(&model::ICES, "Ice class. Empty: none."), "lng_main": engine(), "lng_aux": engine(), "clear": clear(&["dwt"]), "year": year(),
                "carry_t": number("Tonnes of CO2e, below zero for a deficit."), "deficits": { "type": "integer", "minimum": 1, "maximum": 20 } })
        },
        acts: &[
            Act { name: "add_ship", does: "Registers a ship.", needs: &["name", "kind", "gt"], may: &["imo", "dwt", "ice", "lng_main", "lng_aux"], covers: &["ship.save"], ..ACT },
            Act { name: "update_ship", does: "Changes the given fields of a ship.", needs: &["ship"], may: &["name", "imo", "kind", "gt", "dwt", "ice", "lng_main", "lng_aux", "clear"], covers: &["ship.save"], ..ACT },
            Act { name: "update_year", does: "Sets the FuelEU balance a ship brought over from the year before, in tonnes, and how many years in a row it fell short.", needs: &["ship", "year"], may: &["carry_t", "deficits"], covers: &["year.save"], ..ACT },
            Act { name: "delete_ship", does: "Removes a ship with its reports, off-hire spans and parties. Its statements stay.", needs: &["ship"], asks: true, covers: &["ship.delete"], foretells: &["ship.count"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_REPORT,
        does: "Changes the fuel reports and settles their open checks. Voyages are made from the reports. Give only what the user said or what stands in a document of theirs. Never make up a value: leave it out.",
        props: || {
            let mut p = report_props();
            p["ship"] = ship();
            p["id"] = json!({ "type": "integer", "description": "Of a report, from voyage_emissions_reports." });
            p["ids"] = json!({ "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": 5000, "description": "Of reports. Give no `ship`, `from` or `to` with it." });
            p["reports"] = json!({ "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(only(&p, REPORT), &["time_utc", "kind"]) });
            p["clear"] = clear(&["port", "to_port", "distance_nm", "cargo_t", "shore_kwh"]);
            p["key"] = text("Key of the check, from voyage_emissions_reports.");
            (p["from"], p["to"]) = (from(), to());
            p
        },
        acts: &[
            Act { name: "add_reports", does: "Adds 1 to 100 reports of one ship. Adds nothing when one of the times is taken already.", needs: &["ship", "reports"], covers: &["report.save", "voyage.save", "rows.save", "csv.save"], ..ACT },
            Act { name: "update_report", does: "Changes the given fields of one report.", needs: &["id"], may: REPORT_MAY, covers: &["report.save"], ..ACT },
            Act { name: "fix_distance", does: "Sets a distance with one zero too many to the value the check suggests.", needs: &["key"], covers: &["check.fix"], ..ACT },
            Act { name: "confirm_check", does: "Says that an odd value is right. Blocking checks cannot be confirmed: the report has to be put right.", needs: &["key"], may: &["note"], asks: true, covers: &["check.confirm"], ..ACT },
            // The screen writes over reports without asking, after showing them: `rows.save` and `csv.save` stay out of `asks`.
            Act { name: "overwrite_reports", does: "Puts 1 to 100 reports of one ship in and writes over those of the same time.", needs: &["ship", "reports"], asks: true, ..ACT },
            Act { name: "delete_reports", does: "Removes reports by `ids`, or those of `ship` from `from` up to and without `to`.", may: &["ids", "ship", "from", "to"], asks: true, covers: &["report.delete", "range.delete"], foretells: &["range.count"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_FUEL,
        does: "Changes the fuels of the user's own. Of the built-in fuels only the slip of LPG can be changed. Give only what the user said or what stands in a document of theirs. Never make up a value: leave it out.",
        props: || {
            json!({ "fuel": text("Fuel id or name, from voyage_emissions_reports."), "name": text("Name."), "class": one(&["fossil", "bio", "synth"], "Kind of fuel."), "co2": number("Tonnes per tonne of fuel."), "ch4": number("Tonnes per tonne of fuel."), "n2o": number("Tonnes per tonne of fuel."),
                "slip": number("Share that slips through unburnt, 0 to 1."), "lcv": number("MJ per gram."), "e": number("FuelEU E value or well-to-tank value in g/MJ. Needed for a fossil fuel."),
                "certified": flag("Has a proof of sustainability."), "clear": clear(&["slip", "e"]) })
        },
        acts: &[
            Act { name: "add_fuel", does: "Adds a fuel of the user's own.", needs: &["name", "class", "co2", "ch4", "n2o", "lcv"], may: &["slip", "e", "certified"], covers: &["fuel.save"], ..ACT },
            Act { name: "update_fuel", does: "Changes the given fields of a fuel. Reports that use it are worked out anew.", needs: &["fuel"], may: &["name", "class", "co2", "ch4", "n2o", "slip", "lcv", "e", "certified", "clear"], covers: &["fuel.save"], ..ACT },
            Act { name: "delete_fuel", does: "Removes a fuel of the user's own that no report uses.", needs: &["fuel"], asks: true, covers: &["fuel.delete"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_OFFHIRE,
        does: "Changes the off-hire spans of a ship: times that are kept out of the charterer's share. Give only what the user said or what stands in a document of theirs. Never make up a value: leave it out.",
        props: || {
            json!({ "id": { "type": "integer", "description": "Of a span, from voyage_emissions_status with a ship." }, "ship": ship(), "start_utc": text(WHEN), "stop_utc": text(WHEN), "reason": one(&model::OFFHIRE_REASONS, "Why."),
                "used": fuels(true, "Fuel burnt in the span. Empty: its share of the reports by time."), "note": text("Free text.") })
        },
        acts: &[
            Act { name: "add_offhire", does: "Adds a span that is kept out of the charterer's share.", needs: &["ship", "start_utc", "stop_utc", "reason"], may: &["used", "note"], covers: &["offhire.save"], ..ACT },
            Act { name: "update_offhire", does: "Changes the given fields of an off-hire span.", needs: &["id"], may: &["start_utc", "stop_utc", "reason", "used", "note"], covers: &["offhire.save"], ..ACT },
            Act { name: "delete_offhire", does: "Removes an off-hire span.", needs: &["id"], asks: true, covers: &["offhire.delete"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_PARTY,
        does: "Changes the charterers of a ship to settle with. Give only what the user said or what stands in a document of theirs. Never make up a value: leave it out.",
        props: || {
            json!({ "id": { "type": "integer", "description": "Of a party, from voyage_emissions_status with a ship." }, "ship": ship(), "name": text("Name."), "start_utc": text(WHEN), "stop_utc": text("UTC, `YYYY-MM-DD HH:MM`. Left out: open."),
                "share_percent": number("0 to 100."), "eu": flag("Settles EU allowances. Default true."), "uk": flag("Settles UK allowances."), "fueleu": flag("Settles FuelEU."), "clear": clear(&["stop_utc"]) })
        },
        acts: &[
            Act { name: "add_party", does: "Adds a charterer to settle with.", needs: &["ship", "name", "start_utc", "share_percent"], may: &["stop_utc", "eu", "uk", "fueleu"], covers: &["party.save"], ..ACT },
            Act { name: "update_party", does: "Changes the given fields of a party.", needs: &["id"], may: &["name", "start_utc", "stop_utc", "share_percent", "eu", "uk", "fueleu", "clear"], covers: &["party.save"], ..ACT },
            Act { name: "delete_party", does: "Removes a party.", needs: &["id"], asks: true, covers: &["party.delete"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_STATEMENT,
        does: "Makes and changes the statements that settle with a charterer. Nothing is sent.",
        props: || {
            let mut p = statement_props();
            p["id"] = json!({ "type": "integer", "description": "Of a statement, from voyage_emissions_statements." });
            p["status"] = one(&["draft", "sent", "settled"], "Status.");
            p["note"] = text("Free text. Empty: removes it.");
            p
        },
        acts: &[
            Act { name: "create_statement", does: "Makes a statement and keeps its numbers. Look at the preview of voyage_emissions_statements first.", needs: &["kind"], may: &["voyage", "ships", "from", "to", "party", "eua_price", "uka_price", "lang"], covers: &["statement.create"], ..ACT },
            Act { name: "update_note", does: "Writes the note of a statement that is still a draft.", needs: &["id", "note"], covers: &["statement.set"], ..ACT },
            Act { name: "set_status", does: "Marks a statement as draft, sent or settled. Nothing is sent.", needs: &["id", "status"], asks: true, covers: &["statement.set"], ..ACT },
            Act { name: "new_version", does: "Makes a new version of a statement from the reports as they are now. The old one is kept as replaced.", needs: &["id"], covers: &["statement.renew"], ..ACT },
            Act { name: "delete_statement", does: "Removes one version of a statement.", needs: &["id"], asks: true, covers: &["statement.delete"], ..ACT },
        ],
    },
    Edit {
        name: SAMPLE,
        does: "The made-up ships to look around with.",
        props: || json!({}),
        acts: &[
            Act { name: "load_sample", does: "Adds made-up ships to look around with.", covers: &["sample.load"], ..ACT },
            Act { name: "clear_sample", does: "Removes the made-up ships and all that was added to them.", asks: true, covers: &["sample.clear"], ..ACT },
        ],
    },
];

/// Methods no tool does the work of.
const LEFT_OUT: &[(&str, &str)] = &[
    ("rev", "The screen asks it every two seconds to see whether something changed."),
    ("undo", "Takes back what the person has just done, from the line at the bottom of the screen. It goes by a token only the screen is given. The assistant puts the old values back with the tool that changes them."),
    ("ports", "Suggests ports while the person types a name. The tools take a code or a name and look it up in the same list."),
    ("port.ask", "Has a model guess which listed port a name means. The assistant knows as much itself and gives the code."),
    ("report.blank", "An empty form with what most likely comes next filled in, for the person to change."),
    ("report.preview", "What a report comes to while it is still being typed. The assistant sees the same in voyage_emissions_voyages and in the open checks once it is saved."),
    ("read", "Has a model read pasted text into rows for the person to look over. The assistant reads the text itself and adds the reports with voyage_emissions_edit_report."),
    ("csv.open", "Takes the file the person picked in the screen. The assistant reads a file it was given itself and adds the reports with voyage_emissions_edit_report."),
    ("csv.ask", "Has a model match the columns of that file."),
    ("csv.preview", "Shows the rows of that file before they are saved."),
    ("mail", "Has a model write a message to the crew about the open checks, for the person to copy. The assistant has the checks from voyage_emissions_reports and writes it itself."),
    ("statement.explain", "Has a model draft the note of a statement. The assistant has the same numbers from voyage_emissions_statements and writes the note with voyage_emissions_edit_statement."),
    ("statement.summary", "The numbers of a statement in a few sentences, for the person to copy. The assistant has them from voyage_emissions_statements."),
];

/// One table of the storage. `why` says why no tool reads it.
struct Table {
    name: &'static str,
    reads: &'static [&'static str],
    changes: &'static [&'static str],
    why: &'static str,
}

const DATA: &[Table] = &[
    Table { name: "settings", reads: &[STATEMENTS], changes: &[EDIT_STATEMENT], why: "" },
    Table { name: "ships", reads: &[STATUS], changes: &[EDIT_SHIP, SAMPLE], why: "" },
    Table { name: "ship_years", reads: &[STATUS], changes: &[EDIT_SHIP, SAMPLE], why: "" },
    Table { name: "reports", reads: &[REPORTS, VOYAGES, STATUS, ANNUAL], changes: &[EDIT_REPORT, EDIT_SHIP, SAMPLE], why: "" },
    Table { name: "fuels", reads: &[REPORTS], changes: &[EDIT_FUEL], why: "" },
    Table { name: "offhires", reads: &[STATUS, VOYAGES], changes: &[EDIT_OFFHIRE, EDIT_SHIP, SAMPLE], why: "" },
    Table { name: "parties", reads: &[STATUS, VOYAGES], changes: &[EDIT_PARTY, EDIT_SHIP, SAMPLE], why: "" },
    Table { name: "confirms", reads: &[], changes: &[EDIT_REPORT, EDIT_SHIP, SAMPLE], why: "Odd values a person said are right. They are left out of the open checks, and the screen shows them nowhere either." },
    Table { name: "statements", reads: &[STATEMENTS], changes: &[EDIT_STATEMENT, SAMPLE], why: "" },
    Table { name: "undo", reads: &[], changes: &[EDIT_SHIP, EDIT_REPORT, EDIT_FUEL, EDIT_OFFHIRE, EDIT_PARTY, EDIT_STATEMENT, SAMPLE], why: "What the rows held before a change, for one day, so that the person can take it back on the screen." },
];

/// An error for the assistant, in plain English.
pub fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

// ---------- schemas ----------

const WHEN: &str = "UTC, `YYYY-MM-DD HH:MM`.";

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn only(props: &Value, names: &[&str]) -> Value {
    names.iter().map(|k| (k.to_string(), props[*k].clone())).collect::<Map<_, _>>().into()
}

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn number(about: &str) -> Value {
    json!({ "type": "number", "description": about })
}

fn flag(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

fn one(list: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": list, "description": about })
}

/// Values are taken away by name. A `null` could as well mean that the assistant has nothing to say about the field.
fn clear(list: &[&str]) -> Value {
    json!({ "type": "array", "items": { "type": "string", "enum": list }, "description": "Fields to leave empty from now on." })
}

fn ship() -> Value {
    json!({ "type": ["integer", "string"], "description": "Id or name of the ship." })
}

fn year() -> Value {
    json!({ "type": "integer", "minimum": 1990, "maximum": 2099 })
}

fn offset() -> Value {
    json!({ "type": "integer", "minimum": 0, "description": "Rows to skip." })
}

fn from() -> Value {
    text("First moment, UTC. A day alone means its 00:00.")
}

fn to() -> Value {
    text("First moment after the span, UTC. For a span up to and with 30 September give `2026-10-01`.")
}

fn scheme() -> Value {
    one(&["dcs", "mrv"], "IMO data collection or EU MRV.")
}

fn engine() -> Value {
    one(&["", "otto_ms", "otto_ss", "diesel_ss", "lbsi"], "LNG engine. Empty: burns no LNG.")
}

fn fuels(machine: bool, about: &str) -> Value {
    let mut p = json!({ "fuel": text("Fuel id, such as HFO, LFO, MGO, LNG."), "t": number("Tonnes.") });
    if machine {
        p["machine"] = one(&model::MACHINES, "`none` when it is not split.");
    }
    json!({ "type": "array", "description": about, "items": schema(p, &["fuel", "t"]) })
}

fn port(about: &str) -> Value {
    let region = one(&REGIONS, "`eea`: Norway, Iceland. `om_`: outermost regions of France, Spain, Portugal. `gb`, `ni`: UK.");
    json!({ "type": ["string", "object"], "description": format!("{about} UN/LOCODE or name. For a port that is not known {{ name, region }}."), "properties": { "name": { "type": "string" }, "region": region }, "required": ["name", "region"], "additionalProperties": false })
}

fn report_props() -> Value {
    json!({
        "time_utc": text(WHEN), "kind": one(&model::EVENTS, "Departure, noon (any report at sea), arrival, anchored, anchor up."), "port": port("Where it was. Needed for a departure and an arrival."), "to_port": port("Where a departure is bound."),
        "purpose": one(&model::PURPOSES, "Why an arrival. Only cargo and passengers make a port of call."), "distance_nm": number("Nautical miles since the report before."), "cargo_t": number("Tonnes on board."),
        "shore_kwh": number("Shore power in kWh since the report before."), "voyage_no": text("Free text."), "note": text("Free text."), "used": fuels(true, "Fuel burnt since the report before."),
        "rob": fuels(false, "Fuel left on board."), "taken": fuels(false, "Fuel taken on."),
    })
}

fn statement_props() -> Value {
    let price = json!({ "type": ["number", "null"], "description": "Price of one allowance in EUR or GBP. Left out: the one in the settings. Null: no money on the statement." });
    json!({
        "kind": one(&["voyage", "period"], "`voyage` takes `voyage`, `period` takes `ships`, `from` and `to`."), "voyage": text("Voyage id, from voyage_emissions_voyages."),
        "ships": { "type": "array", "items": { "type": ["integer", "string"] }, "description": "Ids or names, for a statement over a span of time." }, "from": from(), "to": to(),
        "party": { "type": "integer", "description": "Id of the party, from voyage_emissions_status with a ship. Without it the statement is for the whole company." },
        "eua_price": price, "uka_price": price, "lang": one(&LANGS, "Language of the statement."),
    })
}

// ---------- what the app is told ----------

impl Read {
    fn json(&self) -> Value {
        json!({ "name": self.name, "description": self.does, "inputSchema": schema((self.props)(), self.need), "annotations": { "readOnlyHint": !self.makes }, "covers": self.covers })
    }
}

impl Act {
    fn line(&self) -> String {
        let named = |says: &str, all: &[&str]| if all.is_empty() { String::new() } else { format!(" {says} `{}`.", all.join("`, `")) };
        format!("- `{}`: {}{}{}{}", self.name, self.does, named("Needs", self.needs), named("Takes", self.may), if self.asks { " The user approves it on a card." } else { "" })
    }
}

impl Edit {
    /// None: every action needs a card, and outside the app there is none.
    pub fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        if acts.is_empty() {
            return None;
        }
        let all = (self.props)();
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
        for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
            props.insert(k.to_string(), all[*k].clone());
        }
        let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let mut covers: Vec<&str> = acts.iter().flat_map(|a| a.covers.iter().chain(a.foretells)).copied().collect();
        covers.sort_unstable();
        covers.dedup();
        let lines: Vec<String> = acts.iter().map(|a| a.line()).collect();
        let mut edit = json!({ "name": self.name, "description": format!("{}\n{}", self.does, lines.join("\n")), "inputSchema": schema(Value::Object(props), &["action"]),
            "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() }, "covers": covers });
        if !asking.is_empty() {
            edit["ask"] = json!(asking);
        }
        Some(edit)
    }

    /// The action asked for, with everything it needs and nothing it does not take.
    pub fn act(&self, args: &Value, outside: bool) -> Out<&'static Act> {
        let name = s(args, "action");
        let Some(act) = self.acts.iter().find(|a| a.name == name) else {
            return Err(tell(format!("`action` of {} must be one of: {}", self.name, self.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))));
        };
        if outside && act.asks {
            return Err(tell(format!("`{name}` works only in a conversation inside the app, where the user can approve it")));
        }
        let all = (self.props)();
        let mut props = Map::from_iter([("action".to_string(), text(""))]);
        for k in act.needs.iter().chain(act.may) {
            props.insert(k.to_string(), all[*k].clone());
        }
        fits(&schema(Value::Object(props), act.needs), args, "", &format!("`{name}` of {}", self.name))?;
        aside(self.name, args)?;
        if name.starts_with("update_") && !act.may.is_empty() && act.may.iter().all(|k| args[*k].is_null()) {
            return Err(tell(format!("`{name}` of {} was given nothing to change. It may have: {}. Nothing was done.", self.name, act.may.join(", "))));
        }
        if let Some(k) = args["clear"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| !args[*k].is_null()) {
            return Err(tell(format!("`{k}` is both given and in `clear`. Nothing was done.")));
        }
        Ok(act)
    }
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let mut all: Vec<Value> = READS.iter().map(Read::json).chain(EDITS.iter().filter_map(|e| e.json(outside))).collect();
    if outside {
        all.iter_mut().filter_map(Value::as_object_mut).for_each(|t| drop(t.remove("covers")));
    }
    all
}

/// The part of the answer to `activate` that says what the assistant can do, and what a person must allow first.
pub fn all() -> Value {
    let mut asks: Vec<&str> = EDITS.iter().flat_map(|e| e.acts).filter(|a| a.asks).flat_map(|a| a.covers).copied().collect();
    asks.sort_unstable();
    asks.dedup();
    let left_out: Map<String, Value> = LEFT_OUT.iter().map(|(m, why)| (m.to_string(), json!(why))).collect();
    let data: Map<String, Value> = DATA.iter().map(|t| (t.name.to_string(), json!({ "reads": t.reads, "changes": t.changes, "why": t.why }))).collect();
    json!({ "tools": list(false), "asks": asks, "left_out": left_out, "data": data })
}

/// Some assistants send every argument there is, with null for those they do not mean. It stays only where the schema gives it a meaning.
/// An empty `clear` and a blank port are no more than that: only `clear` with a name in it empties a field.
fn meant(of: &Value, v: &Value) -> Value {
    let gives = |of: &Value| of["type"].as_array().is_some_and(|t| t.iter().any(|t| t == "null"));
    let says = |k: &str, v: &Value| match k {
        "clear" => v.as_array().is_none_or(|l| !l.is_empty()),
        "port" | "to_port" => v.as_str().is_none_or(|t| !t.trim().is_empty()),
        _ => true,
    };
    match v {
        Value::Object(o) => o.iter().map(|(k, v)| (k, &of["properties"][k], v)).filter(|(k, p, v)| (!v.is_null() || gives(p)) && says(k, v)).map(|(k, p, v)| (k.clone(), meant(p, v))).collect::<Map<_, _>>().into(),
        Value::Array(a) => a.iter().map(|v| meant(&of["items"], v)).collect(),
        other => other.clone(),
    }
}

pub fn meant_for(name: &str, args: &Value) -> Value {
    let tool = list(false).into_iter().find(|t| t["name"] == name).unwrap_or_default();
    meant(&tool["inputSchema"], args)
}

/// What stands in the call and would be left aside, with what makes it so. An argument nobody reads would look as if it had been followed.
fn aside(name: &str, args: &Value) -> Out<()> {
    type Left = (&'static str, &'static [&'static str]);
    let of = |v: &Value| -> Left {
        match v["kind"].as_str() {
            Some("voyage") => ("with `kind` voyage", &["ships", "from", "to"]),
            Some("period") => ("with `kind` period", &["voyage"]),
            _ => ("", &[]),
        }
    };
    let what = s(args, "what");
    let (why, names): Left = match name {
        VOYAGES if !args["id"].is_null() => ("together with `id`", &["ship", "year", "q", "scope", "status", "sort", "offset"]),
        REPORTS if what == "checks" => ("with `what` checks", &["from", "to", "offset"]),
        REPORTS if what == "fuels" => ("with `what` fuels", &["ship", "from", "to", "offset"]),
        STATEMENTS if !args["preview"].is_null() => ("together with `preview`", &["ship", "year", "id"]),
        STATEMENTS if !args["id"].is_null() => ("together with `id`", &["ship", "year"]),
        EXPORT if what == "statement" => ("with `what` statement", &["ship", "year", "scheme"]),
        EXPORT if what == "annual" => ("with `what` annual", &["id"]),
        EXPORT if what == "reports" => ("with `what` reports", &["id", "scheme"]),
        EXPORT if what == "template" => ("with `what` template", &["id", "ship", "year", "scheme"]),
        EDIT_STATEMENT => of(args),
        EDIT_REPORT if !args["ids"].is_null() => ("together with `ids`", &["ship", "from", "to"]),
        _ => ("", &[]),
    };
    let found = names.iter().find(|k| !args[**k].is_null()).map(|k| (*k, why));
    let inside = || (name == STATEMENTS).then(|| of(&args["preview"])).and_then(|(why, names)| names.iter().find(|k| !args["preview"][**k].is_null()).map(|k| (*k, why)));
    match found.or_else(inside) {
        Some((k, why)) => Err(tell(format!("{name} takes no `{k}` {why}. Nothing was done."))),
        None => Ok(()),
    }
}

/// Refuses what a reading tool does not take.
pub fn may_read(name: &str, args: &Value) -> Out<()> {
    let tool = READS.iter().find(|r| r.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    fits(&schema((tool.props)(), tool.need), args, "", name)?;
    aside(name, args)?;
    let need: &[&str] = match args["what"].as_str() {
        Some("statement") => &["id"],
        Some("annual") => &["ship", "year", "scheme"],
        _ => &[],
    };
    if let Some(k) = need.iter().find(|k| args[**k].is_null()) {
        return Err(tell(format!("{name} with `what` {} needs `{k}`. Nothing was done.", s(args, "what"))));
    }
    if name == EXPORT && args["format"] == "html" && need.is_empty() {
        return Err(tell(format!("{name} with `what` {} makes only CSV. Nothing was done.", s(args, "what"))));
    }
    Ok(())
}

/// Refuses what the schema does not take: an argument nobody reads would look as if it had been followed.
/// `at` is where `v` stands in the call, and empty for the call itself.
fn fits(of: &Value, v: &Value, at: &str, call: &str) -> Out<()> {
    let here = if at.is_empty() { call.to_string() } else { format!("`{at}`") };
    let no = |why: String| Err(tell(format!("{here} {why}. Nothing was done.")));
    if v.is_null() {
        return Ok(());
    }
    let is = |kind: &str| match kind {
        "integer" => v.is_i64(),
        "number" => v.is_number(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        "object" => v.is_object(),
        _ => false,
    };
    let kinds: Vec<&str> = of["type"].as_str().into_iter().chain(of["type"].as_array().into_iter().flatten().filter_map(Value::as_str)).collect();
    if !kinds.iter().any(|k| is(k)) {
        return no(format!("must be of type {}", kinds.join(" or ")));
    }
    if let Some(all) = of["enum"].as_array().filter(|all| !all.contains(v)) {
        return no(format!("must be one of: {}", all.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")));
    }
    if let Some(n) = v.as_i64().filter(|n| of["minimum"].as_i64().is_some_and(|m| *n < m) || of["maximum"].as_i64().is_some_and(|m| *n > m)) {
        return no(format!("is {n} and must be {} to {}", of["minimum"], of["maximum"]));
    }
    if let Some(list) = v.as_array() {
        let (least, most) = (of["minItems"].as_u64().unwrap_or(0) as usize, of["maxItems"].as_u64().map_or(usize::MAX, |n| n as usize));
        if !(least..=most).contains(&list.len()) {
            return no(format!("must hold {least} to {most}"));
        }
        for (n, one) in list.iter().enumerate() {
            if one.is_null() {
                return no(format!("holds null at {n}"));
            }
            fits(&of["items"], one, &format!("{at}[{n}]"), call)?;
        }
    }
    let Some(given) = v.as_object() else { return Ok(()) };
    for (k, one) in given {
        match of["properties"].get(k) {
            Some(p) => fits(p, one, &if at.is_empty() { k.clone() } else { format!("{at}.{k}") }, call)?,
            None if one.is_null() => {}
            None => return no(format!("takes no `{k}`")),
        }
    }
    match of["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| v[*k].is_null()) {
        Some(k) => no(format!("needs `{k}`")),
        None => Ok(()),
    }
}
