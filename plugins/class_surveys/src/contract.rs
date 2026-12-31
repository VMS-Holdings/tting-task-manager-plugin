//! The tools as the assistant is told of them: what each takes, which methods of the screen it covers, and which tables it reaches.
//! What they do is in `tools`.
use crate::app::TO;
use crate::rpc::{Fault, Out, USER_ERROR, s};
use crate::rules;
use crate::view::REASONS;
use serde_json::{Map, Value, json};

pub const OVERVIEW: &str = "class_surveys_overview";
pub const VESSELS: &str = "class_surveys_vessels";
pub const FLEETS: &str = "class_surveys_fleets";
pub const CERTS: &str = "class_surveys_certs";
pub const ITEMS: &str = "class_surveys_items";
pub const BOOKINGS: &str = "class_surveys_bookings";
pub const PORTS: &str = "class_surveys_ports";
pub const PLAN: &str = "class_surveys_plan";
pub const NOTICES: &str = "class_surveys_notices";
pub const SETTINGS: &str = "class_surveys_settings";
pub const BUNDLES: &str = "class_surveys_bundles";
pub const EDIT_VESSEL: &str = "class_surveys_edit_vessel";
pub const EDIT_FLEET: &str = "class_surveys_edit_fleet";
pub const EDIT_CERT: &str = "class_surveys_edit_cert";
pub const EDIT_ITEM: &str = "class_surveys_edit_item";
pub const EDIT_BOOKING: &str = "class_surveys_edit_booking";
pub const EDIT_PORT: &str = "class_surveys_edit_port";
pub const EDIT_NOTICES: &str = "class_surveys_edit_notices";
pub const EDIT_SETTINGS: &str = "class_surveys_edit_settings";
pub const EXPORT: &str = "class_surveys_export";
pub const SAMPLE: &str = "class_surveys_sample";
const MOST: usize = 100;

/// A tool that changes nothing.
pub struct Read {
    pub name: &'static str,
    pub does: &'static str,
    pub props: fn() -> Value,
    pub need: &'static [&'static str],
    /// The methods of the screen it does the work of.
    pub covers: &'static [&'static str],
}

/// A tool that changes one kind of record, one of `acts` at a time.
pub struct Edit {
    pub name: &'static str,
    /// The kind of record, in the words of `work`. Empty: no records.
    pub what: &'static str,
    pub does: &'static str,
    /// The schema of every argument its actions take, by name.
    pub props: fn() -> Value,
    pub acts: &'static [Act],
}

pub struct Act {
    pub name: &'static str,
    pub does: &'static str,
    pub needs: &'static [&'static str],
    pub may: &'static [&'static str],
    /// A person approves it on a card.
    pub asks: bool,
    pub covers: &'static [&'static str],
    /// Methods that only say beforehand what it would do, as its card or its answer does.
    pub foretells: &'static [&'static str],
}

const ACT: Act = Act {
    name: "",
    does: "",
    needs: &[],
    may: &[],
    asks: false,
    covers: &[],
    foretells: &[],
};

pub const READS: &[Read] = &[
    Read {
        name: OVERVIEW,
        does: "Where the user's vessels stand today: how many are in each state, the most urgent surveys, the latest bookings, the fleets, and whether made-up sample data is in. All dates and states are computed here: use them, do not compute your own. Start here.",
        props: || json!({ "fleet": fleet() }),
        need: &[],
        covers: &["shell", "home"],
    },
    Read {
        name: VESSELS,
        does: "Lists the vessels, each with its state and next survey. With `id` one vessel in full: its details, surveys, certificates, port calls and bookings. `company` as an id is the company itself.",
        props: || json!({ "id": { "type": ["integer", "string"], "description": "Of the vessel, or `company`." }, "fleet": fleet(), "state": state(), "offset": offset() }),
        need: &[],
        covers: &["vessels", "vessel"],
    },
    Read {
        name: FLEETS,
        does: "Lists the fleets, the groups the user made of their vessels, with their vessel ids. `picked` is the fleet the screens show now; without it they show all vessels.",
        props: || json!({}),
        need: &[],
        covers: &["shell"],
    },
    Read {
        name: CERTS,
        does: "Lists the certificates of the vessels and the company. With `id` one certificate in full: its surveys, its files, the versions it replaced, and `past`, the surveys whose window had closed before it was entered and that have no day yet.",
        props: || {
            json!({ "id": number("Of the certificate."), "fleet": fleet(), "state": state(), "from": day("First expiry."), "to": day("Last expiry."),
                "old": { "type": "boolean", "description": "Also replaced certificates." }, "offset": offset() })
        },
        need: &[],
        covers: &["certs", "cert"],
    },
    Read {
        name: ITEMS,
        does: "Lists the surveys, audits and renewals still to do, the most urgent first. With `id` one of them in full, also when it is done. All dates and states are computed here: use them, do not compute your own. `windows` are the days it can be done on: with two of them, not between them. `left` in a record is the days until it is due.",
        props: || json!({ "id": number("Of the item."), "fleet": fleet(), "state": state(), "from": day("First due day."), "to": day("Last due day."), "offset": offset() }),
        need: &[],
        covers: &["schedule", "item"],
    },
    Read {
        name: BOOKINGS,
        does: "Lists the bookings: requests to a class office for a surveyor's visit. With `id` one in full, with its letter and the crew's checklist.",
        props: || json!({ "id": number("Of the booking."), "fleet": fleet(), "status": { "type": "string", "enum": STATUSES }, "from": day("First visit day."), "to": day("Last visit day."), "offset": offset() }),
        need: &[],
        covers: &["bookings", "booking"],
    },
    Read {
        name: PORTS,
        does: "Lists the port calls of the vessels.",
        props: || json!({ "fleet": fleet(), "from": day("In port on this day or later."), "to": day("In port on this day or earlier."), "offset": offset() }),
        need: &[],
        covers: &["vessel", "schedule"],
    },
    Read {
        name: PLAN,
        does: "What one vessel can have done in one visit: its surveys grouped by days they share, and each of its coming port calls with what can be done there and what would be missed. `pick` is the best port by these numbers.",
        props: || json!({ "vessel": { "type": ["integer", "string"], "description": "Id, or `company`." } }),
        need: &["vessel"],
        covers: &["plan"],
    },
    Read {
        name: NOTICES,
        does: "Lists the notices of the last weeks, the newest first. `read` is true on those the user has seen.",
        props: || json!({ "offset": offset() }),
        need: &[],
        covers: &["notices"],
    },
    Read {
        name: SETTINGS,
        does: "The settings: from how many days before the due day a survey counts as soon, the notices, and the company's name.",
        props: || json!({}),
        need: &[],
        covers: &["settings"],
    },
    Read {
        name: BUNDLES,
        does: "What was last packed for a charterer, port, flag state, insurer or someone else with class_surveys_export: the certificates in their order, the recipient and the title.",
        props: || json!({}),
        need: &[],
        covers: &["bundle.recall"],
    },
];

pub const EDITS: &[Edit] = &[
    Edit {
        name: EDIT_VESSEL,
        what: "vessel",
        does: "Changes the vessels.",
        props: || records(vessel_fields(), &["name"]),
        acts: &[
            Act {
                name: "add",
                does: "Adds 1 to 100 vessels, all or none.",
                needs: &["rows"],
                may: &["sure"],
                covers: &["vessel.save"],
                ..ACT
            },
            Act {
                name: "update",
                does: UPDATE,
                needs: &["changes"],
                may: &["sure"],
                covers: &["vessel.save"],
                ..ACT
            },
            Act {
                name: "delete",
                does: "Deletes 1 to 100 vessels with their certificates, items, port calls, bookings and files.",
                needs: &["ids"],
                asks: true,
                covers: &["delete"],
                foretells: &["delete.look"],
                ..ACT
            },
        ],
    },
    Edit {
        name: EDIT_FLEET,
        what: "fleet",
        does: "Changes the fleets, the groups of vessels, and which of them the screens show. The vessels themselves stay as they are.",
        props: || {
            let mut all = records(fleet_fields(), &["name"]);
            all["fleet"] = number("Id of the fleet. Without it all vessels.");
            all
        },
        acts: &[
            Act {
                name: "add",
                does: "Adds 1 to 100 fleets, all or none.",
                needs: &["rows"],
                covers: &["fleet.save"],
                ..ACT
            },
            Act {
                name: "update",
                does: UPDATE,
                needs: &["changes"],
                covers: &["fleet.save"],
                ..ACT
            },
            Act {
                name: "pick",
                does: "Shows only one fleet on the user's screens.",
                may: &["fleet"],
                covers: &["fleet.pick"],
                ..ACT
            },
            Act {
                name: "delete",
                does: "Deletes 1 to 100 fleets. Their vessels stay.",
                needs: &["ids"],
                asks: true,
                covers: &["delete"],
                foretells: &["delete.look"],
                ..ACT
            },
        ],
    },
    Edit {
        name: EDIT_CERT,
        what: "cert",
        does: "Changes the certificates of the vessels and the company. Also for certificates read from a photo in the conversation: copy only what is printed and leave out what you cannot read. Certificates bring their own survey items: do not add those yourself.",
        props: || {
            let mut all = records(cert_fields(), &["kind"]);
            all["files"] =
                ids("Ids of the files, from `files` of a certificate read with its `id`.");
            all
        },
        acts: &[
            Act {
                name: "add",
                does: "Adds 1 to 100 certificates, all or none. One that is there with the same kind, number and expiry is not added twice. The answer has the survey items each one brought, and `past`.",
                needs: &["rows"],
                may: &["sure"],
                covers: &["cert.save"],
                foretells: &["cert.preview"],
                ..ACT
            },
            Act {
                name: "update",
                does: UPDATE,
                needs: &["changes"],
                may: &["sure"],
                covers: &["cert.save"],
                foretells: &["cert.preview"],
                ..ACT
            },
            Act {
                name: "delete",
                does: "Deletes 1 to 100 certificates with their items and files.",
                needs: &["ids"],
                asks: true,
                covers: &["delete"],
                foretells: &["delete.look"],
                ..ACT
            },
            Act {
                name: "delete_files",
                does: "Deletes 1 to 100 files kept with certificates. The certificates stay.",
                needs: &["files"],
                asks: true,
                covers: &["files.delete"],
                ..ACT
            },
        ],
    },
    Edit {
        name: EDIT_ITEM,
        what: "item",
        does: "Changes the survey items. Those of a certificate come from its dates and cannot be added here.",
        props: || {
            let mut all = records(item_fields(), &["kind"]);
            let change = &mut all["changes"]["items"]["properties"];
            change.as_object_mut().map(|c| c.remove("kind"));
            change["base"] = day(
                "The anniversary date its days are counted around. Only for an item of a certificate.",
            );
            change["gap_from"] = day("Where the closed period between its two windows starts.");
            change["gap_to"] = day("Where that period ends.");
            all["item"] = number("Id of the item.");
            all["date"] = day("The day it was done, not after today.");
            all["cert"] = schema(new_cert_fields(), &[]);
            all
        },
        acts: &[
            Act {
                name: "add",
                does: "Adds 1 to 100 items that no certificate brings: a bottom inspection, or one of the user's own.",
                needs: &["rows"],
                covers: &["item.save"],
                ..ACT
            },
            Act {
                name: "update",
                does: UPDATE,
                needs: &["changes"],
                covers: &["item.save"],
                ..ACT
            },
            Act {
                name: "reset",
                does: "Puts the dates of an item back to what the rules give, when somebody changed them by hand.",
                needs: &["item"],
                covers: &["item.reset"],
                ..ACT
            },
            Act {
                name: "complete",
                does: "Records an item as done. A renewal also takes `cert`, the new certificate; without it the item waits for the new certificate.",
                needs: &["item", "date"],
                may: &["cert"],
                covers: &["item.complete"],
                foretells: &["complete.preview"],
                ..ACT
            },
            Act {
                name: "delete",
                does: "Deletes 1 to 100 items.",
                needs: &["ids"],
                asks: true,
                covers: &["delete"],
                foretells: &["delete.look"],
                ..ACT
            },
        ],
    },
    Edit {
        name: EDIT_BOOKING,
        what: "booking",
        does: "Changes the bookings, with their letter and the crew's checklist. A booking here is only a record: nothing is sent to the class society.",
        props: || {
            let mut all = records(booking_fields(), &["items"]);
            all["changes"]["items"]["properties"]["prep"] = json!({ "type": "array", "maxItems": MOST, "description": "The whole checklist as it should be, to tick, reword or remove lines.",
                "items": schema(json!({ "text": text(""), "done": { "type": "boolean" } }), &["text"]) });
            all["booking"] = number("Id of the booking.");
            all["status"] =
                json!({ "type": "string", "enum": ["requested", "ongoing", "canceled"] });
            all["date"] = day("The day it was done, not after today.");
            all["cert"] = schema(new_cert_fields(), &[]);
            all["items"] = json!({ "type": "array", "items": schema(json!({ "id": number("Of the item."), "date": day(""), "cert": schema(new_cert_fields(), &[]) }), &["id"]) });
            all["lang"] = json!({ "type": "string", "enum": crate::LANGS });
            all["subject"] = text("");
            all["body"] = text("");
            all["lines"] =
                json!({ "type": "array", "items": { "type": "string" }, "maxItems": MOST });
            all
        },
        acts: &[
            Act {
                name: "add",
                does: "Adds 1 to 100 bookings, all or none.",
                needs: &["rows"],
                covers: &["booking.save"],
                ..ACT
            },
            Act {
                name: "update",
                does: UPDATE,
                needs: &["changes"],
                covers: &["booking.save"],
                ..ACT
            },
            Act {
                name: "set_status",
                does: "Moves a booking to `status`. A canceled one can go back to requested. Use `complete` when it is finished.",
                needs: &["booking", "status"],
                covers: &["booking.status"],
                ..ACT
            },
            Act {
                name: "complete",
                does: "Records the surveys of a booking as done. With `date` all its items, or `items` one by one; items left out go back to not booked. A renewal also takes `cert`, the new certificate; without it the item waits for the new certificate.",
                needs: &["booking"],
                may: &["date", "items", "cert"],
                covers: &["booking.complete"],
                foretells: &["complete.preview"],
                ..ACT
            },
            Act {
                name: "write_letter",
                does: "Puts the letter to the class office in a booking: your `subject` and `body`, or without them one written from the data in `lang` (default English). Refused when the person edited the letter. Nothing is sent.",
                needs: &["booking"],
                may: &["lang", "subject", "body"],
                covers: &["letter.write", "booking.save"],
                ..ACT
            },
            Act {
                name: "replace_letter",
                does: "Replaces a letter the person edited.",
                needs: &["booking", "subject", "body"],
                asks: true,
                ..ACT
            },
            Act {
                name: "write_prep",
                does: "Adds `lines` to the crew's checklist, or without them the usual ones for its surveys. Lines already there stay.",
                needs: &["booking"],
                may: &["lines"],
                covers: &["prep.write", "booking.save"],
                ..ACT
            },
            Act {
                name: "delete",
                does: "Deletes 1 to 100 bookings. Their items stay.",
                needs: &["ids"],
                asks: true,
                covers: &["delete"],
                foretells: &["delete.look"],
                ..ACT
            },
        ],
    },
    Edit {
        name: EDIT_PORT,
        what: "port",
        does: "Changes the port calls of the vessels.",
        props: || records(port_fields(), &["port", "arrive"]),
        acts: &[
            Act {
                name: "add",
                does: "Adds 1 to 100 port calls, all or none.",
                needs: &["rows"],
                may: &["sure"],
                covers: &["port.save"],
                ..ACT
            },
            Act {
                name: "update",
                does: UPDATE,
                needs: &["changes"],
                may: &["sure"],
                covers: &["port.save"],
                ..ACT
            },
            Act {
                name: "delete",
                does: "Deletes 1 to 100 port calls.",
                needs: &["ids"],
                asks: true,
                covers: &["delete"],
                foretells: &["delete.look"],
                ..ACT
            },
        ],
    },
    Edit {
        name: EDIT_NOTICES,
        what: "",
        does: "Changes the notices.",
        props: || json!({}),
        acts: &[Act {
            name: "mark_read",
            does: "Marks all of them as seen.",
            covers: &["notices.read"],
            ..ACT
        }],
    },
    Edit {
        name: EDIT_SETTINGS,
        what: "",
        does: "Changes the settings.",
        props: || json!({ "set": schema(settings_fields(), &[]) }),
        acts: &[Act {
            name: "update",
            does: "Only the fields in `set` change.",
            needs: &["set"],
            covers: &["settings.save"],
            ..ACT
        }],
    },
    Edit {
        name: EXPORT,
        what: "",
        does: "Makes a file of certificates for the user. Nothing is sent.",
        props: || {
            json!({ "certs": ids("Certificate ids, in the order to show."), "to": { "type": "string", "enum": TO, "description": "Who it is for." }, "recipient": text("Their name."), "title": text(""),
                "file": number("Id of the file, from `files` of a certificate read with its `id`.") })
        },
        acts: &[
            Act {
                name: "zip",
                does: "Packs certificates with their files and a list.",
                needs: &["certs"],
                may: &["to", "recipient", "title"],
                covers: &["bundle.make"],
                ..ACT
            },
            Act {
                name: "csv",
                does: "Makes only the list.",
                needs: &["certs"],
                covers: &["csv.make"],
                ..ACT
            },
            Act {
                name: "file",
                does: "Copies out one file kept with a certificate.",
                needs: &["file"],
                covers: &["files.save"],
                ..ACT
            },
        ],
    },
    Edit {
        name: SAMPLE,
        what: "",
        does: "A made-up fleet to look around with.",
        props: || json!({}),
        acts: &[
            Act {
                name: "load",
                does: "Adds it.",
                covers: &["sample.load"],
                ..ACT
            },
            Act {
                name: "clear",
                does: "Deletes it, with whatever was added to its vessels.",
                asks: true,
                covers: &["sample.clear"],
                ..ACT
            },
        ],
    },
];

const UPDATE: &str = "Changes 1 to 100 of them, all or none. Give each its `id`, the `rev` you read, and only the fields that change. A stale `rev` is refused with the current record.";
const STATUSES: [&str; 4] = ["requested", "ongoing", "done", "canceled"];

/// Methods no tool does the work of.
const LEFT_OUT: &[(&str, &str)] = &[
    (
        "rev",
        "The screen asks it every two seconds to see whether something changed.",
    ),
    (
        "undo",
        "Takes back a change right after the click on the screen. The assistant corrects or deletes a record with the tool for its kind.",
    ),
    (
        "plan.advise",
        "Asks a model to choose among the ports. The assistant has the same ports and numbers from class_surveys_plan and chooses itself.",
    ),
    (
        "read.start",
        "Has a model read pasted text and dropped files, for the person to look over. The assistant reads them itself and saves what it read with the tool for each kind.",
    ),
    (
        "read.look",
        "Says how far the reading the person began on the screen is.",
    ),
    (
        "read.stop",
        "Stops the reading the person began on the screen.",
    ),
    (
        "read.save",
        "Saves the rows the person looked over on the screen. They are certificates, days of surveys, port calls and answers of an office, and each of these has a tool of its own.",
    ),
    (
        "files.view",
        "Shows a picture to the person. A tool answers in text; class_surveys_certs names the files.",
    ),
    (
        "files.add",
        "Takes in files the person picked or dropped in the window. The plugin can open no file outside its own folder, so a tool has none to give it.",
    ),
    (
        "files.put",
        "The same for a screen without the app around it, which sends the bytes.",
    ),
];

/// One table of the storage. `why` says why no tool reads it, or none changes it.
struct Table {
    name: &'static str,
    reads: &'static [&'static str],
    changes: &'static [&'static str],
    why: &'static str,
}

const DATA: &[Table] = &[
    Table {
        name: "vessels",
        reads: &[VESSELS, OVERVIEW],
        changes: &[EDIT_VESSEL, SAMPLE],
        why: "",
    },
    Table {
        name: "fleets",
        reads: &[FLEETS],
        changes: &[EDIT_FLEET, SAMPLE],
        why: "",
    },
    Table {
        name: "certs",
        reads: &[CERTS],
        changes: &[EDIT_CERT, EDIT_ITEM, EDIT_BOOKING, EDIT_VESSEL, SAMPLE],
        why: "",
    },
    Table {
        name: "cert_files",
        reads: &[CERTS],
        changes: &[EDIT_CERT, EDIT_VESSEL],
        why: "",
    },
    Table {
        name: "items",
        reads: &[ITEMS],
        changes: &[EDIT_ITEM, EDIT_CERT, EDIT_BOOKING, EDIT_VESSEL, SAMPLE],
        why: "",
    },
    Table {
        name: "bookings",
        reads: &[BOOKINGS],
        changes: &[EDIT_BOOKING, EDIT_ITEM, EDIT_VESSEL, SAMPLE],
        why: "",
    },
    Table {
        name: "booking_items",
        reads: &[BOOKINGS],
        changes: &[EDIT_BOOKING, EDIT_ITEM, EDIT_CERT, EDIT_VESSEL, SAMPLE],
        why: "",
    },
    Table {
        name: "ports",
        reads: &[PORTS],
        changes: &[EDIT_PORT, EDIT_VESSEL, SAMPLE],
        why: "",
    },
    Table {
        name: "notices",
        reads: &[NOTICES],
        changes: &[EDIT_NOTICES, SAMPLE],
        why: "",
    },
    Table {
        name: "settings",
        reads: &[SETTINGS, FLEETS, BUNDLES],
        changes: &[EDIT_SETTINGS, EDIT_FLEET, EXPORT],
        why: "",
    },
    Table {
        name: "undo",
        reads: &[],
        changes: &[],
        why: "The rows of the last changes as they were, for the undo button right after a change. The next start empties it, and what they hold is in the other tables.",
    },
];

/// An error for the assistant, in plain English.
pub fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

// ---------- schemas ----------
pub fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn field(kind: &str, about: &str) -> Value {
    if about.is_empty() {
        json!({ "type": kind })
    } else {
        json!({ "type": kind, "description": about })
    }
}

fn text(about: &str) -> Value {
    field("string", about)
}

fn day(about: &str) -> Value {
    text(format!("YYYY-MM-DD. {about}").trim_end())
}

fn number(about: &str) -> Value {
    field("integer", about)
}

fn ids(about: &str) -> Value {
    json!({ "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": about })
}

fn fleet() -> Value {
    number("Only the vessels of this fleet, from class_surveys_fleets.")
}

fn state() -> Value {
    json!({ "type": "string", "enum": rules::STATES, "description": "`overdue`, `soon` (due within the days set, default 30), `due` (the window is open), `later`, `none` (no date)." })
}

fn offset() -> Value {
    json!({ "type": "integer", "minimum": 0, "description": "Rows to skip. A list holds 200; `left` of the result counts the rest." })
}

/// The arguments of adding, changing and deleting records with these `fields`.
fn records(all: Value, need: &[&str]) -> Value {
    let mut change = all.clone();
    // Whose record it is stays as it was.
    for k in ["vessel", "vessel_name"] {
        change.as_object_mut().map(|c| c.remove(k));
    }
    change["id"] = number("Of the record.");
    change["rev"] = number("Of the record as you read it.");
    json!({
        "rows": { "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(all, need) },
        "changes": { "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(change, &["id", "rev"]) },
        "ids": ids("Of the records."),
        "sure": { "type": "boolean", "description": "Only after the user agreed to what an earlier call asked." }
    })
}

fn of_vessel(mut fields: Value, company: &str) -> Value {
    fields["vessel"] =
        json!({ "type": ["integer", "string"], "description": format!("Id{company}.") });
    fields["vessel_name"] = text("Instead of `vessel`: the exact name.");
    fields
}

fn vessel_fields() -> Value {
    json!({
        "name": text(""), "imo": text("7 digits."), "kind": { "type": "string", "enum": rules::VESSEL_KINDS }, "class": text("The class society."), "flag": text(""),
        "built": day(""), "gt": number("Gross tonnage."), "note": text("")
    })
}

fn fleet_fields() -> Value {
    json!({ "name": text(""), "vessels": { "type": "array", "items": { "type": "integer" }, "description": "Vessel ids." } })
}

fn cert_fields() -> Value {
    let kinds: Vec<&str> = rules::KINDS.iter().map(|k| k.code).collect();
    let past = json!({ "key": text("From `past` of the certificate, such as annual:2."), "done_on": day("") });
    let fields = json!({
        "kind": { "type": "string", "enum": kinds, "description": "The company holds only `doc` and `other`." }, "custom": text("The name, when `kind` is other."),
        "form": { "type": "string", "enum": rules::FORMS, "description": "`none` has no expiry. Default by kind." }, "number": text(""), "issuer": text(""), "issued": day(""), "expires": day(""),
        "cycle": day("Start of the five years, only for a certificate shorter than that."), "extended": day("Only when the flag state extended it."), "note": text(""),
        "past": { "type": "array", "items": schema(past, &["key", "done_on"]), "description": "Days of surveys done before." }
    });
    of_vessel(fields, ", or `company` for the company itself")
}

fn item_fields() -> Value {
    let fields = json!({
        "kind": { "type": "string", "enum": ["bottom", "other"] }, "name": text("When `kind` is other."), "last_on": day("Last done."), "opens": day("First day it can be done."), "due": day(""),
        "repeat": number("Months until the next one, 1 to 120.")
    });
    of_vessel(fields, ", or `company` for the company itself")
}

fn port_fields() -> Value {
    of_vessel(
        json!({ "port": text("Its name."), "arrive": day(""), "depart": day("Default the day of arrival."), "note": text("") }),
        "",
    )
}

fn booking_fields() -> Value {
    let fields = json!({
        "items": { "type": "array", "items": { "type": "integer" }, "description": "Ids of its survey items." }, "office": text("The class office."), "port": text(""), "arrive": day(""), "depart": day(""),
        "attend": day("The surveyor's visit."), "attend_end": day("Its last day."), "time": text("HH:MM"), "mail_to": text(""), "note": text("")
    });
    of_vessel(fields, ", or `company` for the company itself")
}

fn new_cert_fields() -> Value {
    json!({
        "issued": day(""), "expires": day("Without it the usual term is used."), "number": text(""), "issuer": text(""),
        "later": { "type": "boolean", "description": "The new certificate is not here yet." }
    })
}

fn settings_fields() -> Value {
    let mut out = json!({
        "soon": number("Days before the due day that count as soon, 1 to 180."),
        "notify": { "type": "boolean", "description": "Any notices at all." },
        "before": { "type": "array", "items": { "type": "integer" }, "maxItems": 8, "description": "Days before the due day to tell, 1 to 365." },
        "at": text("HH:MM, when the notices of the day come."),
        "fleet": { "type": ["integer", "null"], "description": "Only notices of this fleet." },
        "company": text("The company's name.")
    });
    for (why, does) in REASONS.iter().zip([
        "a window opens",
        "due soon",
        "overdue",
        "a visit is tomorrow",
        "a visit day has passed",
        "several can be done in one port",
    ]) {
        out[*why] = json!({ "type": "boolean", "description": format!("Tell when {does}.") });
    }
    out
}

// ---------- what the app is told ----------
impl Read {
    fn json(&self) -> Value {
        json!({ "name": self.name, "description": self.does, "annotations": { "readOnlyHint": true }, "inputSchema": schema((self.props)(), self.need), "covers": self.covers })
    }
}

impl Edit {
    /// None: every action needs a card, and outside the app there is none.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        if acts.is_empty() {
            return None;
        }
        let line = |a: &&Act| {
            let named = |says: &str, all: &[&str]| {
                if all.is_empty() {
                    String::new()
                } else {
                    format!(" {says} `{}`.", all.join("`, `"))
                }
            };
            let card = if a.asks {
                " The user approves it on a card."
            } else {
                ""
            };
            format!(
                "- `{}`: {}{}{}{card}",
                a.name,
                a.does,
                named("Needs", a.needs),
                named("May have", a.may)
            )
        };
        let all = (self.props)();
        let names: Vec<&str> = acts.iter().map(|a| a.name).collect();
        let mut props = Map::from_iter([(
            "action".to_string(),
            json!({ "type": "string", "enum": names }),
        )]);
        for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
            props.insert(k.to_string(), all[*k].clone());
        }
        let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let mut covers: Vec<&str> = acts
            .iter()
            .flat_map(|a| a.covers.iter().chain(a.foretells))
            .copied()
            .collect();
        covers.sort_unstable();
        covers.dedup();
        let mut edit = json!({
            "name": self.name, "description": format!("{}\n{}", self.does, acts.iter().map(line).collect::<Vec<_>>().join("\n")),
            "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() }, "covers": covers
        });
        if !asking.is_empty() {
            edit["ask"] = json!(asking);
        }
        Some(edit)
    }
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let edits = EDITS.iter().filter_map(|e| e.json(outside));
    let mut all: Vec<Value> = READS.iter().map(Read::json).chain(edits).collect();
    if outside {
        for t in all.iter_mut().filter_map(Value::as_object_mut) {
            t.remove("covers");
        }
    }
    all
}

/// The part of the answer to `activate` that says what the assistant can do, and what a person must allow first.
pub fn all() -> Value {
    let acts = EDITS.iter().flat_map(|e| e.acts).filter(|a| a.asks);
    let mut asks: Vec<&str> = acts.flat_map(|a| a.covers).copied().collect();
    asks.sort_unstable();
    asks.dedup();
    let left_out: Map<String, Value> = LEFT_OUT
        .iter()
        .map(|(m, why)| (m.to_string(), json!(why)))
        .collect();
    let data = DATA.iter().map(|t| {
        (
            t.name.to_string(),
            json!({ "reads": t.reads, "changes": t.changes, "why": t.why }),
        )
    });
    json!({ "tools": list(false), "asks": asks, "left_out": left_out, "data": data.collect::<Map<_, _>>() })
}

/// Some assistants send every argument there is, with null for those they do not mean. It stays only where the schema gives it a meaning.
fn meant(of: &Value, v: &Value) -> Value {
    match v {
        Value::Object(given) => {
            let takes = |k: &str| &of["properties"][k];
            let none = |k: &str| {
                let kinds = takes(k)["type"].as_array();
                kinds.is_some_and(|all| all.iter().any(|t| t == "null"))
            };
            let kept = given.iter().filter(|(k, v)| !v.is_null() || none(k));
            kept.map(|(k, v)| (k.clone(), meant(takes(k), v)))
                .collect::<Map<_, _>>()
                .into()
        }
        Value::Array(all) => all.iter().map(|v| meant(&of["items"], v)).collect(),
        other => other.clone(),
    }
}

/// The arguments of a call, without what was left empty.
pub fn given(name: &str, args: &Value) -> Value {
    let tool = list(false).into_iter().find(|t| t["name"] == name);
    meant(&tool.unwrap_or_default()["inputSchema"], args)
}

/// Refuses what the schema of a tool does not take: an argument nobody reads would look as if it had been followed.
/// `at` is where `v` stands in the call, and empty for the call itself.
pub fn fits(of: &Value, v: &Value, at: &str, call: &str) -> Out<()> {
    let here = if at.is_empty() {
        call.to_string()
    } else {
        format!("`{at}`")
    };
    let no = |why: String| Err(tell(format!("{here} {why}. Nothing was done.")));
    if v.is_null() {
        return Ok(());
    }
    let is = |kind: &Value| match kind.as_str().unwrap_or_default() {
        "integer" => v.is_i64(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        "object" => v.is_object(),
        _ => false,
    };
    let kinds = match &of["type"] {
        Value::Array(all) => all.clone(),
        one => vec![one.clone()],
    };
    if !kinds.iter().any(is) {
        let kinds: Vec<&str> = kinds.iter().filter_map(Value::as_str).collect();
        return no(format!("must be of type {}", kinds.join(" or ")));
    }
    if let Some(all) = of["enum"].as_array().filter(|all| !all.contains(v)) {
        let all: Vec<&str> = all.iter().filter_map(Value::as_str).collect();
        return no(format!("must be one of: {}", all.join(", ")));
    }
    if v.as_i64()
        .zip(of["minimum"].as_i64())
        .is_some_and(|(n, least)| n < least)
    {
        return no(format!("must be {} or more", of["minimum"]));
    }
    if let Some(list) = v.as_array() {
        let (least, most) = (
            of["minItems"].as_u64().unwrap_or(0) as usize,
            of["maxItems"].as_u64().map_or(usize::MAX, |n| n as usize),
        );
        if list.len() < least || list.len() > most {
            return no(if most == usize::MAX {
                format!("must hold {least} or more")
            } else {
                format!("must hold {least} to {most}")
            });
        }
        for (n, one) in list.iter().enumerate() {
            fits(&of["items"], one, &format!("{at}[{n}]"), call)?;
        }
    }
    let Some(given) = v.as_object() else {
        return Ok(());
    };
    for (k, one) in given {
        match of["properties"].get(k) {
            Some(p) => fits(
                p,
                one,
                &if at.is_empty() {
                    k.clone()
                } else {
                    format!("{at}.{k}")
                },
                call,
            )?,
            None if one.is_null() => {}
            None => return no(format!("takes no `{k}`")),
        }
    }
    let mut need = of["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str);
    match need.find(|k| v[*k].is_null()) {
        Some(k) => no(format!("needs `{k}`")),
        None => Ok(()),
    }
}

/// The action asked for, with everything it needs and nothing it does not take.
pub fn act_of(tool: &Edit, args: &Value) -> Out<&'static Act> {
    let name = s(args, "action");
    let Some(act) = tool.acts.iter().find(|a| a.name == name) else {
        let all: Vec<&str> = tool.acts.iter().map(|a| a.name).collect();
        return Err(tell(format!(
            "`action` of {} must be one of: {}",
            tool.name,
            all.join(", ")
        )));
    };
    let all = (tool.props)();
    let mut props = Map::from_iter([("action".to_string(), text(""))]);
    for k in act.needs.iter().chain(act.may) {
        props.insert(k.to_string(), all[*k].clone());
    }
    fits(
        &schema(Value::Object(props), act.needs),
        args,
        "",
        &format!("`{name}` of {}", tool.name),
    )?;
    Ok(act)
}
