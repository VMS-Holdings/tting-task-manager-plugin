//! What an assistant can do here: the same data, actions and rules as the screen. Most changes show a card first. The card is
//! made by a dry run of the same changes, and again when it runs: when that no longer comes out as on the card, nothing happens.
use crate::app::App;
use crate::book::{self, Book, Settings, Staff, Terms, squeeze};
use crate::calc::{self, Line, Sheet, Totals};
use crate::draft::{Names, Row};
use crate::item::{Item, Kind, Rate};
use crate::ledger::{self, Ledger};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, s};
use crate::say::{Say, wire};
use crate::{day, diff, hours, hr, issue, item, sample, share, slip, state};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};

const LEDGERS: &str = "payroll_ledgers";
const LEDGER: &str = "payroll_ledger";
const BASIS: &str = "payroll_basis";
const COMPARE: &str = "payroll_compare";
const ISSUES: &str = "payroll_issues";
const SLIP: &str = "payroll_slip";
const STAFF: &str = "payroll_staff";
const SETUP: &str = "payroll_setup";
const FROM_HR: &str = "payroll_from_hr";
const FROM_ATTENDANCE: &str = "payroll_from_attendance";
const RECORDS: &str = "payroll_records";
const EDIT_LEDGER: &str = "payroll_edit_ledger";
const EDIT_STAFF: &str = "payroll_edit_staff";
const EDIT_SETUP: &str = "payroll_edit_setup";
const MONTH_PAY: &str = "payroll_month_pay";
/// The tools other plugins may call by name. They only read.
pub const GIVES: [&str; 1] = [MONTH_PAY];

/// Rows of one call that changes something.
const MOST: usize = 200;
/// People in one answer, with their items and with sums only.
const PAGE: usize = 50;
const PAGE_SUMS: usize = 200;
/// People named for one ledger whose pay changes along with something else.
const NAMED: usize = 30;
const QUOTE: usize = 300;
/// What the app shows of a card.
const CARD_ROWS: usize = 12;
const ROW_CHARS: usize = 1400;

/// One action of a tool that changes something.
struct Act {
    tool: &'static str,
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
}

const fn act(tool: &'static str, name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str]) -> Act {
    Act { tool, name, does, needs, may, asks: false }
}

const fn asks(tool: &'static str, name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str]) -> Act {
    Act { tool, name, does, needs, may, asks: true }
}

const PUT: Act = asks(RECORDS, "records", "", &["records"], &["month"]);
const ACTS: [Act; 25] = [
    act(EDIT_LEDGER, "new_ledger", "Makes the ledger of a month with everyone employed in it. Without `month`, the month after the last ledger. Hours and amounts of the last ledger come along only when asked for.", &[], &["month", "pay_day", "copy_hours", "copy_once"]),
    act(EDIT_LEDGER, "save_ledger", "Changes the pay day, the memo or the note on the payslips, or puts people back who were left out.", &[], &["month", "pay_day", "memo", "word", "put_back"]),
    act(EDIT_LEDGER, "pass_issue", "Marks an issue as fine as it is (`missing` hours that are really none, or something the user has looked at), or with `seen` false shows it again. Only when the user says so.", &["issue"], &["month", "seen"]),
    act(EDIT_LEDGER, "load_sample", "Fills an empty plugin with a made-up company of six to look around.", &[], &[]),
    asks(EDIT_LEDGER, "leave_out", "Takes people out of one month's ledger.", &["people"], &["month"]),
    asks(EDIT_LEDGER, "set_amount", "Puts an amount of this month in place of the calculated one, for one person and any item. `amount` null goes back to the calculated amount. Taxes and insurance that depend on it follow.", &["staff", "item", "amount"], &["month", "why"]),
    asks(EDIT_LEDGER, "take_attendance", "Enters the overtime and holiday work payroll_from_attendance shows, for the people the user picked. It replaces what is there, and remembers who is who.", &["attendance"], &["month"]),
    asks(EDIT_LEDGER, "close_ledger", "Locks the ledger as it is. The card lists what is still to check. Not possible while someone has no pay terms or a net pay below 0.", &[], &["month"]),
    asks(EDIT_LEDGER, "reopen_ledger", "Unlocks a closed ledger. It is calculated again with the pay terms and rates of now.", &[], &["month"]),
    asks(EDIT_LEDGER, "delete_ledger", "Deletes a ledger that is not closed, with its hours and amounts.", &[], &["month"]),
    asks(EDIT_LEDGER, "clear_sample", "Removes the made-up employees and ledgers. The user's own stay.", &[], &[]),
    act(EDIT_STAFF, "add_staff", "Adds 1 to 200 employees. Each needs `name` and `joined`. Their pay terms come after with `set_terms`.", &["staff_rows"], &[]),
    act(EDIT_STAFF, "fill_staff", "Fills in `number`, `dept` or `title` where it is still empty. Refused when there is another value already. `left` changes the pay, so it goes through change_staff.", &["staff_rows"], &[]),
    asks(EDIT_STAFF, "change_staff", "Changes or empties (null) values that are there.", &["staff_rows"], &[]),
    asks(EDIT_STAFF, "take_hr", "Takes over what the user picked from payroll_from_hr. New employees need pay terms after that.", &["hr_people"], &[]),
    asks(EDIT_STAFF, "set_terms", "Sets what employees are paid from a month on: only the given fields change, the rest is as in the terms before. `staff` and `since` go inside each row of `terms`, not beside `action`. Closed ledgers stay as they are. To begin a raise next year, give that month as `since`.", &["terms"], &[]),
    asks(EDIT_STAFF, "delete_terms", "Removes the terms of one employee that begin in `since`. The ones before count again.", &["staff", "since"], &[]),
    asks(EDIT_STAFF, "delete_staff", "Deletes an employee with all hours and amounts, only when put in by mistake. Not possible for someone in a closed ledger. For someone who left, give `left` instead.", &["staff"], &[]),
    asks(EDIT_SETUP, "add_item", "Adds a pay or deduction item.", &["name", "side", "kind"], &["own", "times", "ordinary", "free"]),
    asks(EDIT_SETUP, "change_item", "Changes the given fields of an item. `active` false stops using it. Insurance and tax cannot be changed.", &["item"], &["name", "own", "times", "ordinary", "free", "active"]),
    asks(EDIT_SETUP, "delete_item", "Deletes an item that was never used. Otherwise set `active` to false.", &["item"], &[]),
    asks(EDIT_SETUP, "set_rate", "Sets the employee's share of insurance from a month on. Fields left out stay as they were. It also marks that line as confirmed by the user.", &["since"], &["pension", "health", "care", "employ", "low", "high"]),
    asks(EDIT_SETUP, "delete_rate", "Removes the rates that begin in `since`.", &["since"], &[]),
    asks(EDIT_SETUP, "reset_rates", "Puts back the rates the plugin came with.", &[], &[]),
    asks(EDIT_SETUP, "set_settings", "Changes the settings.", &[], &["company", "pay_on", "pay_next", "prorate", "check_times"]),
];

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

/// A message of the screen in English. Others stay.
fn in_english(app: &App, e: Fault) -> Fault {
    if !e.1.starts_with("error.") && !e.1.starts_with("bad.") {
        return e;
    }
    let (key, vars) = e.1.split_once('|').unwrap_or((&e.1, "{}"));
    let vars: Map<String, Value> = serde_json::from_str(vars).unwrap_or_default();
    let vars: Vec<(&str, String)> = vars.iter().map(|(k, v)| (k.as_str(), v.as_str().map_or_else(|| v.to_string(), String::from))).collect();
    tell(english(app).t(key, &vars))
}

fn english(app: &App) -> Say {
    Say { lang: "en".into(), ..app.say() }
}

// ---------- the list ----------

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn whom(about: &str) -> Value {
    json!({ "type": ["integer", "string"], "description": about })
}

fn prop(k: &str) -> Value {
    let flag = |about: &str| json!({ "type": "boolean", "description": about });
    let pct = |about: &str| json!({ "type": "number", "minimum": 0, "maximum": 50, "description": format!("Percent of {about}.") });
    let won = |about: &str| json!({ "type": "integer", "minimum": 0, "description": about });
    let many = |about: &str| json!({ "type": "array", "minItems": 1, "maxItems": MOST, "items": { "type": ["integer", "string"] }, "description": about });
    match k {
        "month" => text("YYYY-MM, the month the pay is for. Default: the latest ledger."),
        "pay_day" => text("YYYY-MM-DD, the day it is paid. For a new ledger the default comes from the settings."),
        "copy_hours" => flag("Take over last ledger's hours and days."),
        "copy_once" => flag("Take over last ledger's amounts of one month only, such as bonuses."),
        "memo" => text("A note for the user only, at most 500 characters. Replaces the one there."),
        "word" => text("A note on every payslip of the month, at most 200 characters. Replaces the one there."),
        "put_back" => many("Names or ids of employees who were left out."),
        "people" => many("Names or ids of employees."),
        "issue" => text("`id` of an issue from payroll_issues."),
        "seen" => flag("Default: true."),
        "staff" => whom("Name or id of an employee."),
        "item" => whom("Name or id of an item, as in payroll_setup."),
        "amount" => json!({ "type": ["integer", "null"], "description": "Won. null: back to the calculated amount." }),
        "why" => text("Why, at most 100 characters."),
        "since" => text("YYYY-MM, the first month it counts for."),
        "name" => text("Name of the item, at most 30 characters."),
        "side" => json!({ "type": "string", "enum": ["pay", "deduct"] }),
        "kind" => json!({ "type": "string", "enum": ["month", "hours", "days", "once"], "description": "`month`: the same every month, from the pay terms. `hours`, `days`: a unit price times what is entered, only for pay. `once`: an amount entered for one month." }),
        "own" => flag("For `hours` and `days`: the unit price is set for each person in the pay terms. Otherwise it is the ordinary hourly wage."),
        "times" => json!({ "type": "number", "description": "For `hours` and `days`: how many times the unit price, 0.01 to 10. Overtime is 1.5." }),
        "ordinary" => flag("For pay of kind `month`: counts for the ordinary hourly wage."),
        "free" => json!({ "type": "string", "enum": ["", "meal", "car", "child"], "description": "Free of tax up to a limit as meals, own car or childcare. Empty: taxed." }),
        "active" => flag("In use."),
        "pension" => pct("the standard monthly income for national pension"),
        "health" => pct("the taxable pay for health insurance"),
        "care" => pct("the taxable pay for long-term care insurance, such as 0.4724"),
        "employ" => pct("the taxable pay for employment insurance"),
        "low" => won("Lowest standard monthly income for national pension, in won."),
        "high" => won("Highest standard monthly income for national pension, in won."),
        "company" => text("Name of the company, on the payslips."),
        "pay_on" => json!({ "type": "integer", "minimum": 0, "maximum": 28, "description": "Usual day of the month to pay on. 0: the last day." }),
        "pay_next" => flag("Paid in the month after."),
        "prorate" => flag("Monthly pay is paid by the days employed for those who join or leave during the month."),
        "check_times" => flag("Points out overtime items below 1.5 times. Off for a workplace of fewer than 5."),
        "staff_rows" => json!({ "type": "array", "minItems": 1, "maxItems": MOST, "description": "One for each employee.", "items": schema(json!({
            "staff": whom("Name or id of the employee. Not for add_staff."), "name": text("At most 40 characters."), "number": json!({ "type": ["string", "null"], "description": "Employee number, at most 20 characters, not twice." }),
            "dept": { "type": ["string", "null"] }, "title": { "type": ["string", "null"], "description": "Position, such as Senior." }, "joined": text("First day of work, YYYY-MM-DD."),
            "left": { "type": ["string", "null"], "description": "Last day of work, YYYY-MM-DD." },
        }), &[]) }),
        "attendance" => json!({ "type": "array", "minItems": 1, "maxItems": MOST, "description": "One for each person the user picked.", "items": schema(json!({
            "id": text("`id` of a person from payroll_from_attendance."), "staff": { "type": "integer", "description": "Id of the employee the user says it is. Needed when the row has no `staff`. Never choose yourself." },
        }), &["id"]) }),
        "hr_people" => json!({ "type": "array", "minItems": 1, "maxItems": MOST, "description": "One for each person the user picked.", "items": schema(json!({
            "id": text("`id` of a person from payroll_from_hr."), "staff": { "type": ["integer", "string"], "description": "`staff` of the row or of the option the user says it is, or `new` for someone who is not an employee here yet. Never choose between `options` yourself." },
            "fields": { "type": "array", "items": { "type": "string", "enum": ["dept", "joined", "left"] }, "description": "What to take over from `changes`. Leave it out for `new`, or to only remember who it is." },
        }), &["id", "staff"]) }),
        "terms" => json!({ "type": "array", "minItems": 1, "maxItems": MOST, "description": "One for each employee.", "items": schema(json!({
            "staff": prop("staff"), "since": text("YYYY-MM, the first month the terms count for. Default: the earliest ledger that is not closed, or this month."),
            "amounts": { "type": "object", "additionalProperties": { "type": ["integer", "null"] }, "description": "Won a month by name or id of an item of kind `month`, or the unit price of an item with `own`. Such as {\"기본급\": 3300000}." },
            "hours": { "type": "number", "description": "Contracted hours a month, 1 to 209. Default 209." }, "day_hours": { "type": "number", "description": "Hours a day. Default 8." },
            "pension": flag("National pension is taken off."), "health": flag("Health and long-term care insurance are taken off."), "employ": flag("Employment insurance is taken off."),
            "pension_base": { "type": ["integer", "null"], "description": "Standard monthly income notified for national pension, in won. null: worked out from the monthly pay." },
            "health_base": { "type": ["integer", "null"], "description": "Monthly pay notified for health insurance, in won. null: the taxable pay of the month." },
            "family": { "type": "integer", "minimum": 1, "description": "Dependents for income tax with the employee, so at least 1." }, "kids": { "type": "integer", "minimum": 0, "description": "Children of 8 to 20 among them." },
            "infants": { "type": "integer", "minimum": 0, "description": "Children up to 6 among them." }, "tax": { "type": "integer", "enum": [80, 100, 120], "description": "Percent of the income tax table." },
        }), &["staff"]) }),
        "records" => json!({ "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(json!({
            "staff": prop("staff"), "item": whom("Name or id of an item of kind `hours`, `days` or `once`."),
            "value": { "type": ["number", "null"], "description": "Hours (at most two decimals), days (in halves) or won, by the kind of the item. null empties it." },
            "how": { "type": "string", "enum": ["set", "add"], "description": "`set` (default) replaces what is there, `add` adds to it." },
            "quote": text("The words of the user's message or list this comes from, copied as they are. It is shown with the amount."),
        }), &["staff", "item", "value"]) }),
        _ => json!({ "type": "string" }),
    }
}

fn props(keys: &[&str]) -> Map<String, Value> {
    keys.iter().map(|k| (k.to_string(), prop(k))).collect()
}

fn edit_tool(name: &str, does: &str, outside: bool) -> Option<Value> {
    let acts: Vec<&Act> = ACTS.iter().filter(|a| a.tool == name && (!outside || !a.asks)).collect();
    let join = |keys: &[&str]| keys.join("`, `");
    let line = |a: &&Act| {
        let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs `{}`.", join(a.needs)) };
        let may = if a.may.is_empty() { String::new() } else { format!(" May have `{}`.", join(a.may)) };
        format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
    };
    let mut all = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
    for a in &acts {
        all.extend(props(a.needs));
        all.extend(props(a.may));
    }
    let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
    let mut tool = json!({ "name": name, "description": format!("{does}\n{}", acts.iter().map(line).collect::<Vec<_>>().join("\n")), "inputSchema": schema(Value::Object(all), &["action"]),
        "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
    if !asking.is_empty() {
        tool["ask"] = json!(asking);
    }
    (!acts.is_empty()).then_some(tool)
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let read = |name: &str, does: &str, props: Value, need: &[&str]| json!({ "name": name, "description": does, "annotations": { "readOnlyHint": true }, "inputSchema": schema(props, need) });
    let offset = json!({ "type": "integer", "minimum": 0, "description": "Where to go on, from `next_offset`." });
    let dept = text("Only this department.");
    let mut out = vec![
        read(LEDGERS, "The monthly pay ledgers of the company, the latest first: month, pay day, closed or not, people and sums in won. Pay follows the Korean rules for insurance and income tax. `sample` marks made-up data: tell the user when an answer rests on it.", json!({}), &[]),
        read(LEDGER, "One month's pay ledger: for each person every pay and deduction item, hours and days, gross pay (`pay`), deductions (`deduct`) and net pay (`net`) in won, with `totals`, and `found_totals` of the people asked for. `by_hand` names items whose amount was put in by hand. Every amount is calculated by the plugin: never work out pay, tax, insurance or sums yourself, use the numbers given here. To see what a change would do, call the tool that changes it: its card shows the result before anything is saved. 50 people at a time, or 200 with `detail` `sums`.",
            json!({ "month": prop("month"), "dept": dept, "staff": prop("staff"), "detail": { "type": "string", "enum": ["items", "sums"], "description": "`sums`: only the sums of each person." }, "offset": offset }), &[]),
        read(BASIS, "How amounts of one person were made: the formula with its numbers, where they come from, the words of the message an entry was read from, and last month's amount. Use it to explain an amount. Without `item`, every item that has an amount.",
            json!({ "month": prop("month"), "staff": prop("staff"), "item": whom("Name or id of an item, or `pay`, `deduct`, `net`, `taxable`.") }), &["staff"]),
        read(COMPARE, "The month against the one before: sums, and for each person whose pay differs the items before and after and why, the largest difference first. Reasons: `hours` other hours, `once` an amount of one month only, `terms` pay terms changed, `part` paid by days employed, `rates` insurance rates changed, `set` put in by hand, `follow` follows from the taxable pay. `new` was not there last month, `gone` is not there this month. Use it with payroll_issues to write a summary for whoever approves the pay: only these numbers, no made-up reasons.",
            json!({ "month": prop("month"), "staff": prop("staff"), "offset": offset }), &[]),
        read(ISSUES, "What to look at before paying: missing pay terms, net pay below 0, hours that were there last month and are not now, large changes, minimum wage, taxed childcare allowance, joining or leaving during the month, low overtime rates, rates to confirm. `blocks`: the ledger cannot be closed with it. `seen`: the user said it is fine. `can_pass`: pass_issue of payroll_edit_ledger can mark it so.", json!({ "month": prop("month") }), &[]),
        read(SLIP, "The payslip of one person as text to send: each item with its amount and how it was calculated. `draft`: the ledger is not closed, so amounts can still change.", json!({ "month": prop("month"), "staff": prop("staff") }), &["staff"]),
        read(STAFF, "Employees and what they are paid from now on (`terms`): amounts by item, insurance, dependents. 100 at a time. With `staff`, one person with the terms of every period. Never add up or work out pay from it: use payroll_ledger.",
            json!({ "find": text("Part of a name, employee number or department."), "staff": prop("staff"), "left": { "type": "boolean", "description": "Also those who left." }, "offset": offset }), &[]),
        read(FROM_HR, "Where the employees here differ from the HR records plugin: `new` is not here yet, `change` has another department, first or last day, `who` has the same name as the people in `options` and only the user knows which of them it is, or that it is someone new. Empty when nothing differs or that plugin is not there. `read_on`: it did not answer now, this is from that day.", json!({}), &[]),
        read(FROM_ATTENDANCE, "The month in the Attendance and leave plugin: for each person the overtime and holiday work to enter with take_attendance, and what the ledger has now. A person without `staff` is not matched yet: ask the user which of `options` it is. `only_told` has what is not entered and why it matters: days of leave and absence, `nights` (days with work between 22:00 and 06:00, whose hours are not known because the time of the breaks is not), `leave_worked` (came on a day of leave), `missing` (a clock time is missing, so that day is not counted). Never turn these into hours or won yourself.",
            json!({ "month": prop("month") }), &[]),
        read(SETUP, "The pay and deduction items with their ids and kinds, the insurance rates (employee's share, in percent) from each month on, and the settings.", json!({}), &[]),
        read(MONTH_PAY, "Only the gross pay of everyone in one closed month as one sum in won, always without the made-up sample: what another plugin counts as labor cost. `month` is the month worked. The employer's share of insurance is not in it. `pay` is null unless `state` is `closed`: `open` is not closed yet, `one_person` means only one person was paid, so the sum would be that person's pay, and `none` that there is no payroll. For net pay, deductions, people or a month that is still open, use payroll_ledger.",
            json!({ "month": text("YYYY-MM.") }), &["month"]),
    ];
    if !outside {
        out.push(json!({ "name": RECORDS, "ask": true, "annotations": { "readOnlyHint": false, "destructiveHint": false }, "inputSchema": schema(json!({ "month": prop("month"), "records": prop("records") }), &["records"]),
            "description": "Enters hours, days and amounts of one month only (overtime, holiday work, bonuses, other deductions) into a ledger that is not closed. The user sees every value and net pay before and after on a card and approves it. All are saved, or none.
Read the user's messages yourself and give one row for each entry, with its `quote`:
- Only what is decided for this month's pay. Nothing of other months, already paid or called off. When a number is missing, ask: never guess it.
- Several times of the same work for one person (`연장 5시간이랑 3시간`) are the same item: give each its own row with `how` `add`. Never move one to another item. With a total and its parts, only the total. Work on a holiday or day off is holiday work: up to 8 hours a day in one item and the hours beyond in the other. Hours between 22:00 and 06:00 also count as night work, only when that is said.
- Money in won, in full. What is taken off goes to a deduction item. A changed monthly pay is not entered here but with set_terms of payroll_edit_staff.
Give the hours, never an amount for them: the plugin calculates the pay." }));
    }
    out.extend(edit_tool(EDIT_LEDGER, "Makes, corrects, closes and deletes monthly pay ledgers. Hours and bonuses are entered with payroll_records. The result tells whose net pay changed.", outside));
    out.extend(edit_tool(EDIT_STAFF, "Adds and changes employees and what they are paid. Resident numbers, bank accounts, addresses, phone numbers and emails are not kept here: never give them. The result tells whose net pay changed in ledgers that are not closed.", outside));
    out.extend(edit_tool(EDIT_SETUP, "Changes pay and deduction items, insurance rates and settings. Every ledger that is not closed is calculated again; the card shows by how much.", outside));
    out
}

// ---------- arguments ----------

fn known_fields(args: &Value, known: &[&str], what: &str) -> Out<()> {
    match args.as_object().into_iter().flatten().find(|(k, _)| !known.contains(&k.as_str())) {
        Some((k, _)) => Err(tell(format!("{what} does not take `{k}`. It takes: {}", if known.is_empty() { "nothing".into() } else { known.join(", ") }))),
        None => Ok(()),
    }
}

/// The ledger of `month`, or the latest.
fn month_in(c: &Connection, args: &Value) -> Out<String> {
    let said = s(args, "month");
    if !said.is_empty() && day::first(&said).is_none() {
        return Err(tell("`month` must be YYYY-MM"));
    }
    match ledger::pick(c, &said)? {
        Some(m) if said.is_empty() || m == said => Ok(m),
        Some(m) => Err(tell(format!("There is no ledger of {said}. The latest is {m}. See {LEDGERS}, or make it with new_ledger of {EDIT_LEDGER}."))),
        None => Err(tell(format!("There is no ledger yet. Make one with new_ledger of {EDIT_LEDGER}."))),
    }
}

fn since_in(v: &Value) -> Out<String> {
    let since = s(v, "since");
    if day::first(&since).is_none() { Err(tell("`since` must be YYYY-MM")) } else { Ok(since) }
}

fn about(p: &Staff) -> String {
    let number = if p.number.is_empty() { String::new() } else { format!("no. {}", p.number) };
    let left = p.left.as_ref().map(|d| format!("left {d}")).unwrap_or_default();
    let all: Vec<String> = [p.name.clone(), p.dept.clone(), p.title.clone(), number, left].into_iter().filter(|s| !s.is_empty()).collect();
    format!("id {} ({})", p.id, all.join(", "))
}

/// By id, whole name or employee number. Several of one name come back as a question.
fn person<'a>(book: &'a Book, v: &Value) -> Out<&'a Staff> {
    if let Some(p) = v.as_i64().and_then(|id| book.person(id)) {
        return Ok(p);
    }
    let said = squeeze(v.as_str().unwrap_or_default());
    let bare = said.strip_suffix(['님', '씨']).unwrap_or(&said);
    let named = |name: &str| book.staff.iter().filter(|p| !name.is_empty() && squeeze(&p.name) == name).collect::<Vec<_>>();
    let mut found = named(&said);
    if found.is_empty() {
        found = named(bare);
    }
    if found.is_empty() {
        found = book.staff.iter().filter(|p| !said.is_empty() && squeeze(&p.number) == said).collect();
    }
    if found.is_empty() {
        found.extend(said.parse().ok().and_then(|id| book.person(id)));
    }
    let list = |all: &[&Staff]| all.iter().take(20).map(|p| about(p)).collect::<Vec<_>>().join("; ");
    match found[..] {
        [one] => Ok(one),
        [] => {
            let like: Vec<&Staff> = book.staff.iter().filter(|p| !bare.is_empty() && (squeeze(&p.name).contains(bare) || bare.contains(&squeeze(&p.name)))).collect();
            let hint = if like.is_empty() { format!("Look with {STAFF}.") } else { format!("Similar: {}.", list(&like)) };
            Err(tell(format!("There is no employee {v}. {hint}")))
        }
        _ => Err(tell(format!("Several employees are called {v}: {}. Ask the user who is meant, then give the id.", list(&found)))),
    }
}

/// By id, or by its name in the language of the app or in English.
fn item_of<'a>(app: &App, book: &'a Book, v: &Value) -> Out<&'a Item> {
    if let Some(i) = v.as_i64().and_then(|id| book.item(id)) {
        return Ok(i);
    }
    let said = squeeze(v.as_str().unwrap_or_default());
    let (own, en) = (app.say(), english(app));
    let by = |f: &dyn Fn(&Item) -> String| book.items.iter().find(|i| !said.is_empty() && squeeze(&f(i)) == said);
    let found = by(&|i| i.shown(&own)).or_else(|| by(&|i| i.shown(&en))).or_else(|| by(&|i| i.code.clone())).or_else(|| book.item(said.parse().ok()?));
    found.ok_or_else(|| {
        let all: Vec<String> = book.items.iter().filter(|i| i.active).map(|i| format!("{} (id {}, {})", i.shown(&own), i.id, i.kind.name())).collect();
        tell(format!("There is no item {v}. There are: {}", all.join(", ")))
    })
}

fn rows_in<'a>(args: &'a Value, k: &str) -> Out<&'a Vec<Value>> {
    args[k].as_array().filter(|a| (1..=MOST).contains(&a.len())).ok_or_else(|| tell(format!("`{k}` must be a list of 1 to {MOST}")))
}

/// Tells which row it is about.
fn at_row(at: &str, e: Fault) -> Fault {
    if at.is_empty() { e } else { tell(format!("{at}: {}", e.1)) }
}

/// Leaves out what is empty, to keep answers short.
fn lean(v: Value) -> Value {
    let Value::Object(m) = v else { return v };
    m.into_iter().filter(|(_, v)| !(v.is_null() || v == "" || v == &json!([]) || v == &json!({}) || v == &json!(false))).collect::<Map<_, _>>().into()
}

fn offset_in(args: &Value) -> usize {
    args["offset"].as_u64().unwrap_or(0) as usize
}

fn next_offset(from: usize, shown: usize, all: usize) -> Option<usize> {
    (from + shown < all).then_some(from + shown)
}

// ---------- looking ----------

fn sums(t: Totals) -> Value {
    json!({ "people": t.people, "pay": t.pay, "deduct": t.deduct, "net": t.net })
}

fn ledgers(app: &App) -> Rpc {
    let c = app.db()?;
    let book = Book::load(&c)?;
    let all = state::months(&c, &book)?;
    done(format!("{} ledgers.", all.len()), json!({ "ledgers": all, "next_month": ledger::next_month(&c)?, "employees": book.staff.len(), "sample": sample::here(&c)? }))
}

/// One person of a ledger. `short`: only the sums.
fn line_json(sheet: &Sheet, prev: Option<&Sheet>, x: &Line, short: bool, say: &Say) -> Value {
    let was = prev.map(|p| p.line(x.staff.id));
    let mut v = json!({
        "id": x.staff.id, "name": x.staff.name, "number": x.staff.number, "dept": x.staff.dept, "title": x.staff.title, "no_terms": x.terms.is_none(), "pay": x.pay, "deduct": x.deduct, "net": x.net,
        "net_last_month": was.flatten().map(|w| w.net), "new": was.is_some_and(|w| w.is_none()), "days_employed": x.part.then(|| format!("{} of {}", x.days.0, x.days.1)),
    });
    if !short {
        let of = |f: &dyn Fn(&Item, &calc::Cell) -> Option<Value>| -> Value { x.cells.iter().filter_map(|c| sheet.item(c.item).map(|i| (i, c))).filter_map(|(i, c)| Some((i.shown(say), f(i, c)?))).collect::<Map<_, _>>().into() };
        let value = |kind: Kind| of(&move |i, c| c.value.filter(|_| i.kind == kind).map(wire));
        v["pay_items"] = of(&|i, c| (i.pay && c.amount != 0).then(|| json!(c.amount)));
        v["deduct_items"] = of(&|i, c| (!i.pay && c.amount != 0).then(|| json!(c.amount)));
        (v["hours"], v["days"]) = (value(Kind::Hours), value(Kind::Days));
        v["by_hand"] = json!(x.cells.iter().filter(|c| c.set.is_some()).filter_map(|c| sheet.item(c.item)).map(|i| i.shown(say)).collect::<Vec<_>>());
        (v["tax_free"], v["taxable"], v["ordinary_hourly"]) = (json!(x.free), json!(x.taxable), json!(x.hourly));
    }
    let nets = (json!(x.pay), json!(x.deduct), json!(x.net));
    let mut v = lean(v);
    (v["pay"], v["deduct"], v["net"]) = nets;
    v
}

fn ledger_view(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let (book, say) = (Book::load(&c)?, app.say());
    let l = ledger::get(&c, &month_in(&c, args)?)?;
    let (sheet, prev) = (ledger::sheet(&c, &book, &l)?, ledger::before(&c, &book, &l.month)?);
    let only = if args["staff"].is_null() { None } else { Some(person(&book, &args["staff"])?) };
    if let Some(p) = only.filter(|p| sheet.line(p.id).is_none()) {
        return Err(tell(format!("{} is not in the ledger of {}.", p.name, l.month)));
    }
    let dept = squeeze(&s(args, "dept"));
    let found: Vec<&Line> = sheet.lines.iter().filter(|x| only.is_none_or(|p| p.id == x.staff.id) && (dept.is_empty() || squeeze(&x.staff.dept) == dept)).collect();
    if found.is_empty() && !dept.is_empty() {
        let mut all: Vec<&str> = sheet.lines.iter().map(|x| x.staff.dept.as_str()).filter(|d| !d.is_empty()).collect();
        all.sort_unstable();
        all.dedup();
        return Err(tell(format!("Nobody in the ledger of {} is in that department. There are: {}", l.month, all.join(", "))));
    }
    let short = args["detail"] == "sums";
    let from = offset_in(args);
    let people: Vec<Value> = found.iter().skip(from).take(if short { PAGE_SUMS } else { PAGE }).map(|x| line_json(&sheet, prev.as_ref(), x, short, &say)).collect();
    let some = Sheet { lines: found.iter().map(|x| (*x).clone()).collect(), items: vec![], ..sheet.clone() };
    let left = issue::list(&book, &l, &sheet, prev.as_ref()).iter().filter(|i| !i.seen).count();
    let out: Vec<&str> = l.left_out.iter().filter_map(|id| book.person(*id)).map(|p| p.name.as_str()).collect();
    let next = next_offset(from, people.len(), found.len());
    let mut v = lean(json!({
        "month": l.month, "pay_day": l.pay_day, "company": sheet.company, "sample": l.sample, "totals": sums(sheet.totals()), "last_month": prev.as_ref().map(|p| sums(p.totals())), "memo": l.memo, "word_on_payslips": l.word,
        "left_out": out, "entries_waiting_on_screen": !l.draft.is_null(), "people": people, "next_offset": next, "found_totals": (found.len() != sheet.lines.len()).then(|| sums(some.totals())),
    }));
    (v["closed"], v["issues_to_check"]) = (json!(l.closed()), json!(left));
    let t = some.totals();
    done(format!("{}{}: {} people, gross {} won, deductions {} won, net {} won.", l.month, if l.closed() { " (closed)" } else { "" }, t.people, t.pay, t.deduct, t.net), v)
}

fn basis(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let (book, say) = (Book::load(&c)?, app.say());
    let month = month_in(&c, args)?;
    let who = person(&book, &args["staff"])?;
    let l = ledger::get(&c, &month)?;
    let sheet = ledger::sheet(&c, &book, &l)?;
    let x = sheet.line(who.id).ok_or_else(|| tell(format!("{} is not in the ledger of {month}.", who.name)))?;
    let sum = |v: &Value| v.as_str().filter(|k| ["pay", "deduct", "net", "taxable"].contains(k)).map(|k| json!(k));
    let wanted: Vec<Value> = if args["item"].is_null() {
        let cells = x.cells.iter().filter(|c| c.amount != 0 || c.value.is_some() || c.set.is_some()).map(|c| json!(c.item));
        cells.chain(["pay", "taxable", "deduct", "net"].map(|k| json!(k))).collect()
    } else {
        vec![sum(&args["item"]).map_or_else(|| item_of(app, &book, &args["item"]).map(|i| json!(i.id)), Ok)?]
    };
    let one = |i: Value| -> Rpc {
        let v = state::basis(&c, &book, &json!({ "month": month, "staff": who.id, "item": i }), &say)?;
        let quotes = v["quotes"].as_array().filter(|q| !q.is_empty());
        let mut out = lean(json!({ "item": v["name"], "formula": v["formula"], "steps": v["steps"], "from": v["from"], "value": v["value"], "quotes": quotes, "tax_free": v["free"], "last_month": v["prev"]["amount"],
            "by_hand": v["set"], "calculated": if v["set"].is_null() { &Value::Null } else { &v["calc"] } }));
        out["amount"] = v["amount"].clone();
        Ok(out)
    };
    let all: Vec<Value> = wanted.into_iter().map(one).collect::<Out<_>>()?;
    done(format!("{} in {month}: net {} won.", who.name, x.net), json!({ "month": month, "id": who.id, "name": who.name, "closed": l.closed(), "sample": l.sample, "amounts": all }))
}

fn compare(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let (book, say) = (Book::load(&c)?, app.say());
    let l = ledger::get(&c, &month_in(&c, args)?)?;
    let sheet = ledger::sheet(&c, &book, &l)?;
    let Some(prev) = ledger::before(&c, &book, &l.month)? else {
        return done(format!("There is no ledger of the month before {}.", l.month), json!({ "month": l.month, "now": sums(sheet.totals()), "last_month": null, "sample": l.sample }));
    };
    let only = if args["staff"].is_null() { None } else { Some(person(&book, &args["staff"])?.id) };
    let all = diff::json(&sheet, &prev, &say);
    let lines: Vec<&Value> = all["lines"].as_array().into_iter().flatten().filter(|m| only.map_or(m["kind"] != "same", |id| m["staff"] == id)).collect();
    let item = |x: &Value| lean(json!({ "item": x["name"], "before": x["was"], "after": x["now"], "diff": x["diff"], "value_before": x["value_was"], "value_after": x["value_now"], "why": x["why"] }));
    let row = |m: &&Value| {
        let items: Vec<Value> = m["changes"].as_array().into_iter().flatten().map(item).collect();
        let mut v = lean(json!({ "id": m["staff"], "name": m["name"], "kind": m["kind"], "why": m["why"], "items": items }));
        (v["net_before"], v["net_after"], v["net_diff"]) = (m["was"].clone(), m["now"].clone(), m["diff"].clone());
        v
    };
    let from = offset_in(args);
    let shown: Vec<Value> = lines.iter().skip(from).take(PAGE).map(row).collect();
    let (now, was) = (sheet.totals(), prev.totals());
    let same = all["lines"].as_array().into_iter().flatten().filter(|m| m["kind"] == "same").count();
    done(format!("Net pay of {} is {} won, {} won {} than in {}.", l.month, now.net, (now.net - was.net).abs(), if now.net < was.net { "less" } else { "more" }, prev.month), json!({
        "month": l.month, "now": sums(now), "last_month": sums(was), "diff": { "people": now.people - was.people, "pay": now.pay - was.pay, "deduct": now.deduct - was.deduct, "net": now.net - was.net },
        "changed": lines.len(), "unchanged": same, "people": shown, "next_offset": next_offset(from, shown.len(), lines.len()), "sample": l.sample,
    }))
}

fn issues(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let (book, say) = (Book::load(&c)?, app.say());
    let l = ledger::get(&c, &month_in(&c, args)?)?;
    let all = issue::list(&book, &l, &ledger::sheet(&c, &book, &l)?, ledger::before(&c, &book, &l.month)?.as_ref());
    let row = |i: &issue::Issue| json!({ "id": i.id, "kind": i.kind, "staff": i.staff, "text": i.words(&say), "blocks": i.blocks, "seen": i.seen, "can_pass": i.passes() });
    let left = all.iter().filter(|i| !i.seen).count();
    let said = if l.closed() { format!("The ledger of {} is closed.", l.month) } else { format!("{left} things to check in {}.", l.month) };
    done(said, json!({ "month": l.month, "closed": l.closed(), "to_check": left, "issues": all.iter().take(MOST).map(row).collect::<Vec<_>>(), "more": all.len().saturating_sub(MOST), "sample": l.sample }))
}

fn payslip(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let (book, say) = (Book::load(&c)?, app.say());
    let month = month_in(&c, args)?;
    let who = person(&book, &args["staff"])?;
    let v = slip::view(&c, &book, &month, who.id, &say)?;
    done(format!("Payslip of {} for {month}.", who.name), json!({ "month": month, "id": who.id, "name": who.name, "draft": v["closed"] != true, "text": slip::write(&v, &say), "sample": ledger::get(&c, &month)?.sample }))
}

fn month_pay(app: &App, args: &Value) -> Rpc {
    let found = share::month_pay(app, args).map_err(|e| if e.1 == "bad.month" { tell("`month` must be YYYY-MM") } else { e })?;
    let month = s(&found, "month");
    let said = match found["state"].as_str() {
        Some("closed") => format!("Gross pay of {month}: {} won.", found["pay"]),
        Some("open") => format!("The payroll of {month} is not closed yet, so there is no sum."),
        Some("one_person") => format!("Only one person was paid in {month}, so the sum is not given."),
        _ => format!("There is no payroll of {month}."),
    };
    done(said, found)
}

fn terms_json(book: &Book, t: &Value, say: &Say) -> Value {
    let mut v = t.clone();
    let named = |(k, n): (&String, &Value)| Some((book.item(k.parse().ok()?)?.shown(say), n.clone()));
    v["amounts"] = t["amounts"].as_object().into_iter().flatten().filter_map(named).collect::<Map<_, _>>().into();
    v
}

fn staff(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let (book, say) = (Book::load(&c)?, app.say());
    let month = day::month_of(day::today()).max(item::FIRST_MONTH.into());
    let only = if args["staff"].is_null() { None } else { Some(person(&book, &args["staff"])?.id) };
    let find = squeeze(&s(args, "find"));
    let all = book::people(&book, &month, &day::write(day::today()));
    let fits = |p: &&Value| {
        only.map_or(args["left"] == true || p["status"] != "left", |id| p["id"] == id) && (find.is_empty() || ["name", "number", "dept"].iter().any(|k| squeeze(p[*k].as_str().unwrap_or_default()).contains(&find)))
    };
    let found: Vec<&Value> = all.iter().filter(fits).collect();
    let row = |p: &&Value| {
        let every: Vec<&Value> = p["terms"].as_array().into_iter().flatten().collect();
        let now = every.iter().rev().find(|t| t["since"].as_str().is_some_and(|m| m <= month.as_str()));
        let later: Vec<&Value> = every.iter().filter(|t| t["since"].as_str().is_some_and(|m| m > month.as_str())).map(|t| &t["since"]).collect();
        let mut v = json!({ "id": p["id"], "name": p["name"], "number": p["number"], "dept": p["dept"], "title": p["title"], "joined": p["joined"], "left": p["left"], "sample": p["sample"], "ordinary_hourly": p["hourly"] });
        if only.is_some() {
            v["terms_of_every_period"] = json!(every.iter().map(|t| terms_json(&book, t, &say)).collect::<Vec<_>>());
        } else {
            (v["terms"], v["changes_later"]) = (now.map_or(Value::Null, |t| terms_json(&book, t, &say)), json!(later));
        }
        let mut v = lean(v);
        v["status"] = p["status"].clone();
        v
    };
    let from = offset_in(args);
    let shown: Vec<Value> = found.iter().skip(from).take(100).map(row).collect();
    done(format!("{} employees.", found.len()), json!({ "found": found.len(), "terms_as_of": month, "people": shown, "next_offset": next_offset(from, shown.len(), found.len()) }))
}

fn setup(app: &App) -> Rpc {
    let v = state::setup(app)?;
    let rate = |r: &Value| {
        let mut r = r.clone();
        r["to_confirm"] = r["check"].clone();
        r.as_object_mut().map(|o| (o.remove("check"), o.remove("care_share")));
        r
    };
    let item = |i: &Value| json!({ "id": i["id"], "name": i["name"], "side": i["side"], "kind": i["kind"], "own": i["own"], "times": i["times"], "ordinary": i["ordinary"], "free": i["free"], "active": i["active"] });
    let each = |k: &str, f: &dyn Fn(&Value) -> Value| v[k].as_array().into_iter().flatten().map(f).collect::<Vec<_>>();
    let mut settings = v["settings"].clone();
    settings["pay_on"] = settings["pay_day"].clone();
    settings.as_object_mut().map(|o| o.remove("pay_day"));
    done("Items, rates and settings.", json!({ "items": each("items", &item), "rates": each("rates", &rate), "settings": settings, "sample": sample::here(&app.db()?)? }))
}

fn from_hr(app: &App) -> Rpc {
    let v = hr::read(app)?;
    let rows = v["rows"].as_array().cloned().unwrap_or_default();
    done(format!("{} people differ from HR records.", rows.len()), json!({ "people": rows, "same": v["same"], "read_on": v["read_on"] }))
}

fn from_attendance(app: &App, args: &Value) -> Rpc {
    let month = month_in(&app.db()?, args)?;
    let v = hours::read(app, &json!({ "month": month }))?;
    if v.is_null() {
        return done(format!("There is nothing to take for {month}: no attendance, or the ledger is closed."), json!({ "month": month, "people": [] }));
    }
    let c = app.db()?;
    let (book, say, now) = (Book::load(&c)?, app.say(), ledger::entries(&c, &month)?.records);
    let (rows, notes) = hours::kept(&c, &month, &say)?;
    let names = Names::new(book.staff.iter(), &book);
    let mut by: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
    rows.iter().for_each(|r| by.entry(&r.theirs).or_default().push(r));
    let entry = |r: &&Row| {
        let there = r.staff.zip(r.item).and_then(|at| now.get(&at)).map(|x| wire(x.value));
        json!({ "item": r.item.and_then(|id| book.item(id)).map(|i| i.shown(&say)), "hours": r.value.map(wire), "in_ledger": there, "quote": r.quotes.first() })
    };
    let person = |(id, of): (&str, &Vec<&Row>)| {
        let options: Vec<Value> = names.named(&of[0].said).iter().filter(|_| of[0].staff.is_none()).map(|p| json!({ "staff": p.id, "name": p.name, "dept": p.dept, "joined": p.joined })).collect();
        json!({ "id": id, "name": of[0].said, "staff": of[0].staff, "options": options, "entries": of.iter().map(entry).collect::<Vec<_>>() })
    };
    let people: Vec<Value> = by.iter().map(|(id, of)| person((id, of))).collect();
    done(format!("{} people with extra hours in {month}.", people.len()), json!({ "month": month, "people": people, "only_told": notes["people"], "until": notes["until"], "read_on": v["read_on"] }))
}

// ---------- changing ----------

/// One change as the screen makes it.
struct Step {
    method: &'static str,
    args: Value,
    /// The row of the call it comes from.
    at: String,
}

fn step(method: &'static str, args: Value) -> Step {
    Step { method, args, at: String::new() }
}

/// What the changes are made to, before or after them.
struct World {
    book: Book,
    /// The ledgers that are not closed.
    sheets: Vec<Sheet>,
}

fn world(c: &Connection) -> Out<World> {
    let book = Book::load(c)?;
    let sheets = ledger::open_months(c)?.iter().map(|m| ledger::sheet(c, &book, &ledger::get(c, m)?)).collect::<Out<_>>()?;
    Ok(World { book, sheets })
}

struct Trial {
    was: World,
    now: World,
    out: Vec<Value>,
}

impl Trial {
    /// Both sheets of a month that was open and still is.
    fn month(&self, month: &str) -> Option<(&Sheet, &Sheet)> {
        let of = |w: &'_ World| w.sheets.iter().position(|s| s.month == month);
        Some((&self.was.sheets[of(&self.was)?], &self.now.sheets[of(&self.now)?]))
    }

    /// Each open ledger with the people whose net pay differs, the largest difference first.
    fn moves(&self) -> Vec<(&Sheet, &Sheet, Vec<Value>)> {
        let months = self.now.sheets.iter().filter_map(|n| self.month(&n.month));
        months
            .map(|(w, n)| {
                let mut lines = ledger::moved(w, n);
                lines.sort_by_key(|l| -(l["to"].as_i64().unwrap_or(0) - l["from"].as_i64().unwrap_or(0)).abs());
                (w, n, lines)
            })
            .filter(|(_, _, lines)| !lines.is_empty())
            .collect()
    }
}

fn apply(app: &App, c: &Connection, steps: &[Step]) -> Out<Trial> {
    let was = world(c)?;
    let mut out = vec![];
    for x in steps {
        out.push(app.change(c, x.method, &x.args).map_err(|e| at_row(&x.at, in_english(app, e)))?);
    }
    Ok(Trial { was, now: world(c)?, out })
}

/// What the changes would do. Nothing is kept.
fn dry(app: &App, c: &Connection, steps: &[Step]) -> Out<Trial> {
    c.execute_batch("SAVEPOINT dry")?;
    let tried = apply(app, c, steps);
    c.execute_batch("ROLLBACK TO dry; RELEASE dry")?;
    tried
}

struct Plan {
    steps: Vec<Step>,
    said: String,
    month: String,
    /// For the card: cells before and after, by person.
    cells: Vec<Cell>,
    result: Value,
}

struct Cell {
    staff: i64,
    item: i64,
    was: Option<i64>,
    now: Option<i64>,
    quotes: Vec<String>,
    row: usize,
}

fn plan_of(steps: Vec<Step>, said: impl Into<String>) -> Plan {
    Plan { steps, said: said.into(), month: String::new(), cells: vec![], result: json!({}) }
}

fn records(app: &App, c: &Connection, book: &Book, args: &Value) -> Out<Plan> {
    let month = month_in(c, args)?;
    ledger::open(c, &month)?;
    let kept = ledger::entries(c, &month)?.records;
    let mut cells: Vec<Cell> = vec![];
    let mut set: Vec<(i64, i64)> = vec![];
    for (n, r) in rows_in(args, "records")?.iter().enumerate() {
        let wrong = |e: Fault| at_row(&format!("`records[{n}]`"), in_english(app, e));
        known_fields(r, &["staff", "item", "value", "how", "quote"], "a record").map_err(wrong)?;
        let who = person(book, &r["staff"]).map_err(wrong)?.id;
        let i = item_of(app, book, &r["item"]).map_err(wrong)?;
        if !i.kind.entered() {
            return Err(wrong(tell(format!("{} is not entered by the month. Use set_amount of {EDIT_LEDGER} for another amount this month, or set_terms of {EDIT_STAFF} for every month.", i.shown(&app.say())))));
        }
        let value = ledger::check_value(i.kind, i.pay, &r["value"]).map_err(wrong)?;
        let add = r["how"] == "add";
        if r.get("value").is_none() || (add && r["value"].is_null()) {
            return Err(wrong(tell("`value` is needed. Ask the user when the number is not known.")));
        }
        let key = (who, i.id);
        let at = cells.iter().position(|x| (x.staff, x.item) == key).unwrap_or_else(|| {
            let old = kept.get(&key);
            cells.push(Cell { staff: who, item: i.id, was: old.map(|o| o.value), now: old.map(|o| o.value), quotes: old.map(|o| o.quotes.clone()).unwrap_or_default(), row: n });
            cells.len() - 1
        });
        let x = &mut cells[at];
        if add {
            x.now = Some(x.now.unwrap_or(0) + value.unwrap_or(0)).filter(|n| *n != 0);
        } else {
            if set.contains(&key) || x.now != x.was {
                return Err(wrong(tell("The same employee and item is there twice. Give one row, or `how` `add` for each part.")));
            }
            set.push(key);
            x.now = value;
            x.quotes.clear();
        }
        let quote = book::clip(&s(r, "quote"), QUOTE);
        if !quote.is_empty() && !x.quotes.contains(&quote) {
            x.quotes.push(quote);
        }
    }
    let all = cells.len();
    cells.retain(|x| x.was != x.now);
    if cells.is_empty() {
        return Err(tell("Every value is in the ledger already. Nothing was changed."));
    }
    let steps = cells.iter().map(|x| {
        let money = book.item(x.item).is_some_and(|i| i.kind == Kind::Once);
        let value = x.now.map_or(Value::Null, |n| if money { json!(n) } else { wire(n) });
        let quotes = if x.now.is_some() { x.quotes.clone() } else { vec![] };
        Step { method: "record.set", args: json!({ "month": month, "staff": x.staff, "item": x.item, "value": value, "quotes": quotes }), at: format!("`records[{}]`", x.row) }
    });
    Ok(Plan { steps: steps.collect(), said: format!("{} entries saved in {month}.", cells.len()), result: json!({ "month": month, "saved": cells.len(), "already_there": all - cells.len() }), month, cells })
}

/// The hours of the attendance for the people named, each matched to an employee.
fn attendance(app: &App, c: &Connection, args: &Value) -> Out<Plan> {
    let month = month_in(c, args)?;
    ledger::open(c, &month)?;
    let (rows, _) = hours::kept(c, &month, &app.say())?;
    let kept = ledger::entries(c, &month)?.records;
    let (mut steps, mut cells): (Vec<Step>, Vec<Cell>) = (vec![], vec![]);
    for (n, p) in rows_in(args, "attendance")?.iter().enumerate() {
        let wrong = |e: Fault| at_row(&format!("`attendance[{n}]`"), e);
        known_fields(p, &["id", "staff"], "a person").map_err(wrong)?;
        let mut of = rows.iter().filter(|r| p["id"] == r.theirs).peekable();
        let first = of.peek().ok_or_else(|| wrong(tell(format!("There is no such person with extra hours. Look with {FROM_ATTENDANCE}."))))?;
        let who = p["staff"].as_i64().or(first.staff).ok_or_else(|| wrong(tell(format!("{} is not matched yet. Ask the user who it is and give `staff`.", first.said))))?;
        if cells.iter().any(|x| x.staff == who) {
            return Err(wrong(tell("The same employee is there twice.")));
        }
        steps.push(step("hours.match", json!({ "id": first.theirs, "name": first.said, "staff": who })));
        for r in of {
            let item = r.item.ok_or_else(|| wrong(tell("The item for these hours is not in use. Enter them with payroll_records.")))?;
            let was = kept.get(&(who, item)).map(|x| x.value);
            cells.push(Cell { staff: who, item, was, now: r.value, quotes: r.quotes.clone(), row: n });
        }
    }
    cells.retain(|x| x.was != x.now);
    if cells.is_empty() {
        return Err(tell("Every value is in the ledger already. Nothing was changed."));
    }
    steps.extend(cells.iter().map(|x| Step {
        method: "record.set",
        args: json!({ "month": month, "staff": x.staff, "item": x.item, "value": x.now.map(wire), "quotes": x.quotes }),
        at: format!("`attendance[{}]`", x.row),
    }));
    Ok(Plan { steps, said: format!("{} entries saved in {month}.", cells.len()), result: json!({ "month": month, "saved": cells.len() }), month, cells })
}

/// The fields of a row that are given, as they are saved.
fn staff_rows(book: &Book, act: &Act, args: &Value) -> Out<Plan> {
    const FIELDS: [&str; 7] = ["staff", "name", "number", "dept", "title", "joined", "left"];
    let mut steps: Vec<Step> = vec![];
    let mut met = vec![];
    for (n, r) in rows_in(args, "staff_rows")?.iter().enumerate() {
        let at = format!("`staff_rows[{n}]`");
        let wrong = |e: Fault| at_row(&at, e);
        known_fields(r, &FIELDS, "an employee").map_err(wrong)?;
        let mut v = json!({});
        for k in &FIELDS[1..] {
            if let Some(x) = r.get(*k) {
                v[*k] = if x.is_null() && *k != "left" { json!("") } else { x.clone() };
            }
        }
        if act.name == "add_staff" {
            if !r["staff"].is_null() {
                return Err(wrong(tell("`staff` is for someone who is there already. Use fill_staff or change_staff.")));
            }
            let twin = |name: &str, joined: &str| squeeze(name) == squeeze(&s(r, "name")) && joined == s(r, "joined");
            if let Some(p) = book.staff.iter().find(|p| twin(&p.name, &p.joined)) {
                return Err(wrong(tell(format!("{} who joined on {} is there already: id {}. Nobody was added.", p.name, p.joined, p.id))));
            }
            if met.iter().any(|(name, joined): &(String, String)| twin(name, joined)) {
                return Err(wrong(tell("The same name and first day is there twice. Nobody was added.")));
            }
            met.push((s(r, "name"), s(r, "joined")));
            steps.push(Step { at, ..step("staff.save", v) });
            continue;
        }
        let p = person(book, &r["staff"]).map_err(wrong)?;
        if steps.iter().any(|x| x.args["id"] == p.id) {
            return Err(wrong(tell(format!("{} is there twice.", p.name))));
        }
        let old = p.json();
        let same = |k: &str| v.get(k).is_none_or(|x| x == &old[k] || (old[k].is_null() && x == ""));
        if act.name == "fill_staff" {
            if !same("left") {
                return Err(wrong(tell("`left` changes the pay. Use change_staff. Nothing was saved.")));
            }
            if let Some(k) = FIELDS[1..].iter().find(|k| !same(k) && !(old[**k].is_null() || old[**k] == "")) {
                return Err(wrong(tell(format!("{} has `{k}` {} already. Ask the user, then use change_staff. Nothing was saved.", p.name, old[*k]))));
            }
        }
        if !FIELDS[1..].iter().all(|k| same(k)) {
            v["id"] = json!(p.id);
            steps.push(Step { at, ..step("staff.save", v) });
        }
    }
    if steps.is_empty() {
        return Err(tell("Everything is already so. Nothing was changed."));
    }
    let n = steps.len();
    Ok(plan_of(steps, format!("{n} employees {}.", if act.name == "add_staff" { "added. They need pay terms: use set_terms" } else { "saved" })))
}

fn terms_rows(app: &App, c: &Connection, book: &Book, args: &Value) -> Out<Plan> {
    let first = ledger::work_month(c)?;
    let mut steps: Vec<Step> = vec![];
    for (n, r) in rows_in(args, "terms")?.iter().enumerate() {
        let at = format!("`terms[{n}]`");
        let wrong = |e: Fault| at_row(&at, e);
        known_fields(r, &["staff", "since", "amounts", "hours", "day_hours", "pension", "health", "employ", "pension_base", "health_base", "family", "kids", "infants", "tax"], "pay terms").map_err(wrong)?;
        let p = person(book, &r["staff"]).map_err(wrong)?;
        let mut v = r.clone();
        v["staff"] = json!(p.id);
        v["since"] = json!(if s(r, "since").is_empty() { first.clone() } else { since_in(r).map_err(wrong)? });
        let mut amounts = Map::new();
        for (k, won) in r["amounts"].as_object().into_iter().flatten() {
            let i = item_of(app, book, &json!(k)).map_err(wrong)?;
            if !i.in_terms() {
                return Err(wrong(tell(format!("{} is not part of the pay terms. Use {RECORDS} for one month.", i.shown(&app.say())))));
            }
            amounts.insert(i.id.to_string(), won.clone());
        }
        v["amounts"] = amounts.into();
        if steps.iter().any(|x| x.args["staff"] == v["staff"] && x.args["since"] == v["since"]) {
            return Err(wrong(tell(format!("{} is there twice for the same month.", p.name))));
        }
        steps.push(Step { at, ..step("terms.save", v) });
    }
    let n = steps.len();
    Ok(plan_of(steps, format!("Pay terms of {n} saved.")))
}

fn ids(book: &Book, v: &Value) -> Out<Vec<i64>> {
    v.as_array().into_iter().flatten().map(|x| Ok(person(book, x)?.id)).collect()
}

fn given(args: &Value, of: &[(&str, &str)]) -> Value {
    of.iter().filter_map(|(from, to)| Some((to.to_string(), args.get(*from)?.clone()))).collect::<Map<_, _>>().into()
}

/// The changes an action stands for.
fn plan(app: &App, c: &Connection, act: &Act, args: &Value) -> Out<Plan> {
    let book = Book::load(c)?;
    // Only what needs a ledger that is there.
    let on = |steps: &dyn Fn(&str) -> Out<Vec<Step>>, said: &dyn Fn(&str) -> String| -> Out<Plan> {
        let month = month_in(c, args)?;
        Ok(Plan { month: month.clone(), result: json!({ "month": month }), ..plan_of(steps(&month)?, said(&month)) })
    };
    let one = |method: &'static str| move |m: &str| Ok(vec![step(method, json!({ "month": m, "anyway": true }))]);
    match act.name {
        "records" => records(app, c, &book, args),
        "new_ledger" => Ok(plan_of(vec![step("ledger.new", given(args, &[("month", "month"), ("pay_day", "pay_day"), ("copy_hours", "hours"), ("copy_once", "once")]))], "The ledger was made.")),
        "save_ledger" => {
            if ["pay_day", "memo", "word", "put_back"].iter().all(|k| args[*k].is_null()) {
                return Err(tell("Give at least one of `pay_day`, `memo`, `word`, `put_back`."));
            }
            let mut v = given(args, &[("pay_day", "pay_day"), ("memo", "memo"), ("word", "word")]);
            v["put_back"] = json!(ids(&book, &args["put_back"])?);
            on(&|m| Ok(vec![step("ledger.save", merge(&v, m))]), &|m| format!("The ledger of {m} was saved."))
        }
        "pass_issue" => {
            let v = json!({ "id": s(args, "issue"), "seen": args["seen"] != false });
            on(&|m| Ok(vec![step("issue.see", merge(&v, m))]), &|_| if args["seen"] == false { "It is to be checked again.".into() } else { "Marked as fine.".into() })
        }
        "load_sample" => Ok(plan_of(vec![step("sample.load", json!({}))], "A made-up company was added. Tell the user that its people and amounts are made up.")),
        "clear_sample" => {
            if !sample::here(c)? {
                return Err(tell("There is no sample to remove."));
            }
            Ok(plan_of(vec![step("sample.clear", json!({}))], "The sample was removed."))
        }
        "leave_out" => {
            rows_in(args, "people")?;
            let who = ids(&book, &args["people"])?;
            on(&|m| {
                let l = ledger::open(c, m)?;
                if let Some(id) = who.iter().find(|id| !calc::members(&book, m, &l.left_out).any(|p| p.id == **id)) {
                    return Err(tell(format!("{} is not in the ledger of {m}.", book.person(*id).map_or("", |p| &p.name))));
                }
                Ok(vec![step("ledger.save", merge(&json!({ "leave_out": who }), m))])
            }, &|m| format!("{} left out of the ledger of {m}.", who.len()))
        }
        "set_amount" => {
            let (who, i) = (person(&book, &args["staff"])?, item_of(app, &book, &args["item"])?);
            let v = json!({ "staff": who.id, "item": i.id, "amount": args["amount"], "why": args["why"] });
            let mut p = on(&|m| Ok(vec![step("amount.set", merge(&v, m))]), &|m| format!("{} of {} in {m} was {}.", i.shown(&app.say()), who.name, if args["amount"].is_null() { "put back to the calculated amount" } else { "put in by hand" }))?;
            p.cells = vec![Cell { staff: who.id, item: i.id, was: None, now: None, quotes: vec![], row: 0 }];
            Ok(p)
        }
        "close_ledger" => on(&one("ledger.close"), &|m| format!("The ledger of {m} is closed.")),
        "reopen_ledger" => on(&one("ledger.reopen"), &|m| format!("The ledger of {m} is open again.")),
        "delete_ledger" => on(&one("ledger.delete"), &|m| format!("The ledger of {m} was deleted.")),
        "take_attendance" => attendance(app, c, args),
        "take_hr" => {
            let picked = rows_in(args, "hr_people")?.iter().map(|p| {
                known_fields(p, &["id", "staff", "fields"], "a person")?;
                Ok(json!({ "id": p["id"], "as": p["staff"], "fields": p["fields"] }))
            });
            let rows = picked.collect::<Out<Vec<_>>>()?;
            Ok(plan_of(vec![step("hr.take", json!({ "rows": rows }))], format!("{} people taken over from HR records.", rows.len())))
        }
        "add_staff" | "fill_staff" | "change_staff" => staff_rows(&book, act, args),
        "set_terms" => terms_rows(app, c, &book, args),
        "delete_terms" => {
            let (p, since) = (person(&book, &args["staff"])?, since_in(args)?);
            if !book.terms.get(&p.id).is_some_and(|all| all.iter().any(|t| t.since == since)) {
                return Err(tell(format!("{} has no terms that begin in {since}. See {STAFF} with `staff`.", p.name)));
            }
            Ok(plan_of(vec![step("terms.delete", json!({ "staff": p.id, "since": since }))], format!("The terms of {} from {since} were removed.", p.name)))
        }
        "delete_staff" => {
            let p = person(&book, &args["staff"])?;
            Ok(Plan { cells: vec![Cell { staff: p.id, item: 0, was: None, now: None, quotes: vec![], row: 0 }], ..plan_of(vec![step("staff.delete", json!({ "id": p.id }))], format!("{} was deleted.", p.name)) })
        }
        "add_item" | "change_item" => {
            let mut v = given(args, &["name", "side", "kind", "own", "times", "ordinary", "free", "active"].map(|k| (k, k)));
            if act.name == "change_item" {
                v["id"] = json!(item_of(app, &book, &args["item"])?.id);
            }
            Ok(plan_of(vec![step("item.save", v)], "The item was saved."))
        }
        "delete_item" => {
            let i = item_of(app, &book, &args["item"])?;
            Ok(plan_of(vec![step("item.delete", json!({ "id": i.id }))], format!("{} was deleted.", i.shown(&app.say()))))
        }
        "set_rate" => Ok(plan_of(vec![step("rate.save", given(args, &["since", "pension", "health", "care", "employ", "low", "high"].map(|k| (k, k))))], "The rates were saved.")),
        "delete_rate" => {
            let since = since_in(args)?;
            if !book.rates.iter().any(|r| r.since == since) {
                return Err(tell(format!("No rates begin in {since}. See {SETUP}.")));
            }
            Ok(plan_of(vec![step("rate.delete", json!({ "since": since }))], "The rates were removed."))
        }
        "reset_rates" => Ok(plan_of(vec![step("rate.delete", json!({ "all": true }))], "The rates are the first ones again.")),
        _ => Ok(plan_of(vec![step("settings.save", given(args, &[("company", "company"), ("pay_on", "pay_day"), ("pay_next", "pay_next"), ("prorate", "prorate"), ("check_times", "check_times")]))], "The settings were saved.")),
    }
}

fn merge(v: &Value, month: &str) -> Value {
    let mut v = v.clone();
    v["month"] = json!(month);
    v
}

// ---------- the card ----------

/// A label with one or more lines. `cut`: what follows from the change and may be shortened. What is approved never is.
struct Part {
    label: String,
    lines: Vec<String>,
    cut: bool,
}

fn part(label: String, line: String) -> Part {
    Part { label, lines: vec![line], cut: false }
}

type Fields = Vec<(String, String)>;

fn yes(on: bool, say: &Say) -> String {
    say.t(if on { "card.yes" } else { "card.no" }, &[])
}

fn or_none(text: &str, say: &Say) -> String {
    if text.is_empty() { say.t("common.none", &[]) } else { text.into() }
}

fn staff_fields(p: &Staff, say: &Say) -> Fields {
    let all = [("name", p.name.as_str()), ("number", &p.number), ("dept", &p.dept), ("title", &p.title), ("joined", &p.joined), ("left", p.left.as_deref().unwrap_or_default())];
    all.into_iter().map(|(k, v)| (say.t(&format!("common.{k}"), &[]), or_none(v, say))).collect()
}

fn terms_fields(t: &Terms, items: &[Item], say: &Say) -> Fields {
    let base = |n: Option<i64>| n.map_or_else(|| say.t("card.not_given", &[]), |n| say.won(n));
    let hours = |n: i64| say.t("common.hours", &[("n", say.num(n))]);
    let mut out: Fields = items.iter().filter(|i| i.in_terms()).map(|i| (i.shown(say), say.won(t.amount(i.id)))).collect();
    let rest = [
        ("card.hours", hours(t.hours)), ("card.day_hours", hours(t.day_hours)), ("card.pension", yes(t.pension, say)), ("card.health", yes(t.health, say)), ("card.employ", yes(t.employ, say)),
        ("card.pension_base", base(t.pension_base)), ("card.health_base", base(t.health_base)), ("card.family", say.comma(t.family)), ("card.kids", say.comma(t.kids)), ("card.infants", say.comma(t.infants)), ("card.tax", format!("{}%", t.tax)),
    ];
    out.extend(rest.map(|(k, v)| (say.t(k, &[]), v)));
    out
}

fn item_fields(i: &Item, say: &Say) -> Fields {
    let timed = matches!(i.kind, Kind::Hours | Kind::Days);
    let word = |k: &str| say.t(k, &[]);
    let mut out = vec![(word("common.name"), i.shown(say)), (word("card.side"), word(&format!("total.{}", if i.pay { "pay" } else { "deduct" }))), (word("card.kind"), word(&format!("kind.{}", i.kind.name())))];
    if timed {
        out.push((word("card.own"), word(if i.own { "card.own_each" } else { "card.own_hourly" })));
        out.push((word("card.times"), say.num(i.times)));
    }
    if i.pay {
        if i.kind == Kind::Month {
            out.push((word("card.ordinary"), yes(i.ordinary, say)));
        }
        out.push((word("card.free"), word(&format!("free.{}", if i.free.is_empty() { "none" } else { &i.free }))));
    }
    out.push((word("card.active"), yes(i.active, say)));
    out
}

fn rate_fields(r: &Rate, say: &Say) -> Fields {
    let word = |k: &str| say.t(k, &[]);
    vec![
        (word("item.pension"), say.pct(r.pension)), (word("item.health"), say.pct(r.health)), (word("item.care"), say.pct(r.care)), (word("item.employ"), say.pct(r.employ)), (word("card.low"), say.won(r.low)), (word("card.high"), say.won(r.high)),
        (word("card.check"), word(if r.check { "card.check_open" } else { "card.check_done" })),
    ]
}

fn settings_fields(x: &Settings, say: &Say) -> Fields {
    let word = |k: &str| say.t(k, &[]);
    let on = if x.pay_day == 0 { word("card.last_day") } else { say.t("card.day_of", &[("n", x.pay_day.to_string())]) };
    vec![
        (word("card.company"), or_none(&x.company, say)), (word("card.pay_on"), on), (word("card.pay_next"), yes(x.pay_next, say)), (word("card.prorate"), yes(x.prorate, say)), (word("card.check_times"), yes(x.check_times, say)),
    ]
}

/// `기본급 3,300,000원 → 3,500,000원`, one for each field that differs.
fn differ(was: &Fields, now: &Fields) -> Vec<String> {
    let old = |k: &str| was.iter().find(|(l, _)| l == k).map(|(_, v)| v.as_str());
    now.iter().filter(|(k, v)| old(k) != Some(v)).map(|(k, v)| old(k).map_or_else(|| format!("{k} {v}"), |o| format!("{k} {o} → {v}"))).collect()
}

fn plain_fields(f: &Fields) -> Vec<String> {
    f.iter().map(|(k, v)| format!("{k} {v}")).collect()
}

fn terms_lines(t: &Trial, say: &Say) -> Vec<String> {
    let (was, now) = (&t.was.book, &t.now.book);
    let mut out = vec![];
    for p in &now.staff {
        let of = |b: &Book| b.terms.get(&p.id).cloned().unwrap_or_default();
        let (old, new) = (of(was), of(now));
        let line = |since: &str, what: String| format!("{}, {}: {what}", p.name, say.t("card.since", &[("month", say.month(since))]));
        for x in new.iter().filter(|x| !old.contains(x)) {
            let before = old.iter().find(|o| o.since == x.since).or_else(|| was.terms_at(p.id, &x.since));
            let fields = |t: &Terms| terms_fields(t, &now.items, say);
            let what = match before {
                Some(b) => differ(&fields(b), &fields(x)),
                // The family counts for the tax even when nobody said it.
                None => {
                    let family = format!("{} {}", say.t("card.family", &[]), say.comma(x.family));
                    let mut all: Vec<String> = now.items.iter().filter(|i| i.in_terms() && x.amount(i.id) != 0).map(|i| format!("{} {}", i.shown(say), say.won(x.amount(i.id)))).collect();
                    all.extend(differ(&fields(&Terms { amounts: x.amounts.clone(), family: x.family, ..Terms::default() }), &fields(x)));
                    all.push(family);
                    all
                }
            };
            if !what.is_empty() {
                out.push(line(&x.since, what.join(", ")));
            }
        }
        for x in old.iter().filter(|o| !new.iter().any(|n| n.since == o.since)) {
            out.push(line(&x.since, say.t("card.removed", &[])));
        }
    }
    out
}

fn item_lines(t: &Trial, say: &Say) -> Vec<String> {
    let mut out = vec![];
    for i in &t.now.book.items {
        match t.was.book.item(i.id) {
            None => out.extend(plain_fields(&item_fields(i, say))),
            Some(o) if o != i => out.push(format!("{}: {}", o.shown(say), differ(&item_fields(o, say), &item_fields(i, say)).join(", "))),
            _ => {}
        }
    }
    out.extend(t.was.book.items.iter().filter(|o| t.now.book.item(o.id).is_none()).map(|o| o.shown(say)));
    out
}

fn rate_lines(t: &Trial, say: &Say) -> Vec<String> {
    let mut out = vec![];
    let since = |r: &Rate| say.t("card.since", &[("month", say.month(&r.since))]);
    for r in t.now.book.rates.iter().filter(|r| !t.was.book.rates.contains(r)) {
        // A new line starts from the rates that were in force until then.
        let what = match t.was.book.rates.iter().filter(|o| o.since <= r.since).max_by(|a, b| a.since.cmp(&b.since)) {
            Some(o) => differ(&rate_fields(o, say), &rate_fields(r, say)),
            None => plain_fields(&rate_fields(r, say)),
        };
        out.push(format!("{}: {}", since(r), if what.is_empty() { say.t("card.rate_same", &[]) } else { what.join(", ") }));
    }
    let gone = t.was.book.rates.iter().filter(|o| !t.now.book.rates.iter().any(|r| r.since == o.since));
    out.extend(gone.map(|o| format!("{}: {}", since(o), say.t("card.removed", &[]))));
    out
}

fn arrow(from: Option<i64>, to: Option<i64>, say: &Say) -> String {
    let won = |n: Option<i64>| n.map_or_else(|| say.t("common.none", &[]), |n| say.won(n));
    if from == to { won(to) } else { format!("{} → {}", won(from), won(to)) }
}

/// The lines of a person's cells with the net pay they lead to.
fn cell_lines(act: &Act, p: &Plan, t: &Trial, say: &Say) -> Out<Vec<String>> {
    let (was, now) = t.month(&p.month).ok_or_else(|| tell("That ledger is closed."))?;
    let mut by: BTreeMap<i64, Vec<String>> = BTreeMap::new();
    for x in &p.cells {
        let i = t.now.book.item(x.item).ok_or_else(|| tell("There is no such item."))?;
        let value = |n: Option<i64>| match (n, i.kind) {
            (None, _) => say.t("common.none", &[]),
            (Some(n), Kind::Hours) => say.t("common.hours", &[("n", say.num(n))]),
            (Some(n), Kind::Days) => say.t("common.days", &[("n", say.num(n))]),
            (Some(n), _) => say.won(n),
        };
        let what = if act.name != "set_amount" {
            format!("{} → {}", value(x.was), value(x.now))
        } else {
            let of = |s: &Sheet| s.line(x.staff).and_then(|l| l.cell(x.item)).cloned();
            let (a, b) = (of(was), of(now));
            let how = |c: &Option<calc::Cell>| c.as_ref().map_or(String::new(), |c| if c.set.is_some() { format!("{} ({})", say.won(c.amount), say.t("step.set", &[])) } else { say.won(c.amount) });
            if a == b {
                return Err(tell("It is already so. Nothing was changed."));
            }
            format!("{} → {}", how(&a), how(&b))
        };
        by.entry(x.staff).or_default().push(format!("{} {what}", i.shown(say)));
    }
    let line = |(id, what): (i64, Vec<String>)| {
        let net = |s: &Sheet| s.line(id).map(|l| l.net);
        let name = t.now.book.person(id).map_or("", |p| &p.name);
        say.t("card.line", &[("what", what.join(", ")), ("net", arrow(net(was), net(now), say)), ("name", name.into())])
    };
    Ok(by.into_iter().map(line).collect())
}

/// Who comes in, what changes, and whom the person says someone is.
fn hr_lines(p: &Plan, t: &Trial, say: &Say) -> Vec<String> {
    let nobody = Staff::default();
    let met: Vec<i64> = p.steps[0].args["rows"].as_array().into_iter().flatten().filter_map(|r| r["as"].as_i64()).collect();
    let line = |x: &Staff| {
        let was = t.was.book.person(x.id);
        let what = differ(&staff_fields(was.unwrap_or(&nobody), say), &staff_fields(x, say));
        let same = if met.contains(&x.id) { vec![say.t("card.matched", &[("day", say.day(&x.joined))])] } else { vec![] };
        let all = [same, what].concat();
        (!all.is_empty()).then(|| format!("{}{}: {}", x.name, if was.is_none() { format!(" ({})", say.t("hr.new", &[])) } else { String::new() }, all.join(", ")))
    };
    t.now.book.staff.iter().filter_map(line).collect()
}

/// How the ledgers that are not closed change along.
fn follow(t: &Trial, people: bool, say: &Say) -> Vec<Part> {
    let one = |(w, n, lines): (&Sheet, &Sheet, Vec<Value>)| {
        let mut out = vec![say.t("card.total", &[("what", arrow(Some(w.totals().net), Some(n.totals().net), say))])];
        if people {
            out.extend(lines.iter().take(NAMED).map(|l| format!("{}: {}", l["name"].as_str().unwrap_or_default(), arrow(l["from"].as_i64(), l["to"].as_i64(), say))));
            if lines.len() > NAMED {
                out.push(say.t("card.more", &[("n", (lines.len() - NAMED).to_string())]));
            }
        }
        Part { label: say.t("card.net_of", &[("month", say.month(&n.month))]), lines: out, cut: true }
    };
    let mut out: Vec<Part> = t.moves().into_iter().map(one).collect();
    if out.is_empty() {
        out.push(part(say.t("card.net", &[]), say.t("card.net_same", &[])));
    }
    out
}

fn ledger_parts(c: &Connection, act: &Act, p: &Plan, t: &Trial, say: &Say) -> Out<Vec<Part>> {
    let l: Ledger = ledger::get(c, &p.month)?;
    let sheet = ledger::sheet(c, &t.was.book, &l)?;
    let sum = sheet.totals();
    let word = |k: &str| say.t(k, &[]);
    let mut out = vec![part(word("card.month"), say.month(&l.month))];
    let total = |k: &str, n: i64| part(word(&format!("total.{k}")), say.won(n));
    match act.name {
        "close_ledger" => {
            out.extend([part(word("total.people"), say.comma(sum.people)), total("pay", sum.pay), total("deduct", sum.deduct), total("net", sum.net)]);
            let left: Vec<String> = issue::list(&t.was.book, &l, &sheet, ledger::before(c, &t.was.book, &l.month)?.as_ref()).iter().filter(|i| !i.seen).map(|i| i.words(say)).collect();
            let label = say.t("card.issues", &[("n", left.len().to_string())]);
            out.push(if left.is_empty() { part(label, word("common.none")) } else { Part { label, lines: left, cut: true } });
            if !l.draft.is_null() {
                out.push(part(word("card.draft"), word("card.draft_left")));
            }
        }
        "reopen_ledger" => {
            let v = ledger::reopen_preview(c, &l.month)?;
            let mut lines = vec![say.t("card.total", &[("what", arrow(v["from"].as_i64(), v["to"].as_i64(), say))])];
            lines.extend(v["changes"].as_array().into_iter().flatten().map(|x| format!("{}: {}", x["name"].as_str().unwrap_or_default(), arrow(x["from"].as_i64(), x["to"].as_i64(), say))));
            out.push(if lines.len() == 1 { part(word("card.net"), word("card.net_same")) } else { Part { label: word("card.net"), lines, cut: true } });
        }
        _ => {
            let e = ledger::entries(c, &l.month)?;
            out.extend([part(word("total.people"), say.comma(sum.people)), total("net", sum.net), part(word("card.entries"), say.comma((e.records.len() + e.amounts.len()) as i64))]);
        }
    }
    Ok(out)
}

fn parts(c: &Connection, act: &Act, p: &Plan, t: &Trial, say: &Say) -> Out<Vec<Part>> {
    let word = |k: &str| say.t(k, &[]);
    let changed = |lines: Vec<String>| {
        if lines.is_empty() { Err(tell("It is already so. Nothing was changed.")) } else { Ok(Part { label: word("card.changes"), lines, cut: false }) }
    };
    Ok(match act.name {
        "records" | "take_attendance" | "set_amount" => {
            let mut out = vec![part(word("card.month"), say.month(&p.month)), changed(cell_lines(act, p, t, say)?)?];
            let why = p.steps.first().map(|x| s(&x.args, "why")).unwrap_or_default();
            if !why.is_empty() {
                out.push(part(word("card.why"), why));
            }
            out.extend(follow(t, false, say));
            out
        }
        "close_ledger" | "reopen_ledger" | "delete_ledger" => ledger_parts(c, act, p, t, say)?,
        "clear_sample" => {
            let n = &t.out[0];
            let count = |k: &str, of: &str| part(word(k), n[of].to_string());
            vec![count("card.sample_staff", "staff"), count("card.sample_ledgers", "ledgers"), count("card.sample_own", "own")]
        }
        "leave_out" => {
            let who = p.steps[0].args["leave_out"].as_array().into_iter().flatten().filter_map(|id| t.was.book.person(id.as_i64()?)).map(|x| x.name.clone()).collect();
            let mut out = vec![part(word("card.month"), say.month(&p.month)), changed(who)?];
            out.extend(follow(t, true, say));
            out
        }
        "delete_staff" => {
            let who = t.was.book.person(p.cells[0].staff).ok_or_else(|| tell("There is no such employee."))?;
            let line = [&who.name, &who.dept, &who.title, &who.number].into_iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(", ");
            let mut out = vec![part(word("card.staff"), line), part(word("card.entries"), t.out[0]["records"].to_string())];
            out.extend(follow(t, true, say));
            out
        }
        name => {
            let lines = match name {
                "change_staff" => {
                    let line = |p: &Staff| {
                        let what = differ(&staff_fields(t.was.book.person(p.id)?, say), &staff_fields(p, say));
                        (!what.is_empty()).then(|| format!("{}: {}", t.was.book.person(p.id).map_or("", |o| &o.name), what.join(", ")))
                    };
                    t.now.book.staff.iter().filter_map(line).collect()
                }
                "take_hr" => hr_lines(p, t, say),
                "set_terms" | "delete_terms" => terms_lines(t, say),
                "add_item" | "change_item" | "delete_item" => item_lines(t, say),
                "set_rate" | "delete_rate" | "reset_rates" => rate_lines(t, say),
                _ => differ(&settings_fields(&t.was.book.settings, say), &settings_fields(&t.now.book.settings, say)),
            };
            let mut out = vec![changed(lines)?];
            // A closed ledger of a month the new terms cover keeps its own.
            let closed = |m: &str| Ok::<bool, Fault>(crate::db::count(c, "SELECT count(*) FROM ledgers WHERE closed_at IS NOT NULL AND month >= ?1", [m])? > 0);
            if name.ends_with("_terms") && p.steps.iter().map(|x| closed(&s(&x.args, "since"))).collect::<Out<Vec<_>>>()?.contains(&true) {
                out.push(part(word("card.closed"), word("card.closed_stay")));
            }
            out.extend(follow(t, true, say));
            out
        }
    })
}

/// Rows as the app shows them: at most 12 of 1,500 letters. What is approved has to fit whole; what follows from it may be cut.
fn rows(parts: Vec<Part>, say: &Say) -> Out<Vec<(String, String)>> {
    let pack = |lines: &[String]| {
        let mut out: Vec<String> = vec![];
        for l in lines {
            match out.last_mut().filter(|t| t.chars().count() + l.chars().count() < ROW_CHARS) {
                Some(t) => *t = format!("{t}\n{l}"),
                None => out.push(l.clone()),
            }
        }
        out
    };
    let mut left = CARD_ROWS;
    let mut need: usize = parts.iter().map(|p| if p.cut { 1 } else { pack(&p.lines).len() }).sum();
    if need > CARD_ROWS || parts.iter().filter(|p| !p.cut).flat_map(|p| &p.lines).any(|l| l.chars().count() > ROW_CHARS) {
        return Err(tell("This is too much for the user to check on one card. Split it into calls with fewer rows."));
    }
    let mut out = vec![];
    for p in parts {
        let mut texts = pack(&p.lines);
        need -= if p.cut { 1 } else { texts.len() };
        let room = left - need;
        if texts.len() > room {
            let shown: usize = texts[..room].iter().map(|t| t.lines().count()).sum();
            texts.truncate(room);
            if let Some(last) = texts.last_mut() {
                *last += &format!("\n{}", say.t("card.more", &[("n", (p.lines.len() - shown).to_string())]));
            }
        }
        left -= texts.len();
        for (n, text) in texts.into_iter().enumerate() {
            out.push((if n == 0 { p.label.clone() } else { format!("{} ({})", p.label, n + 1) }, text));
        }
    }
    Ok(out)
}

/// Changes when anything on the card does, also what it had no room for. In one language, whatever the person reads.
fn stamp(app: &App, c: &Connection, act: &Act, p: &Plan, t: &Trial) -> Out<String> {
    let mut h = DefaultHasher::new();
    for x in parts(c, act, p, t, &english(app))? {
        (x.label, x.lines).hash(&mut h);
    }
    for (_, n, lines) in t.moves() {
        (&n.month, json!(lines).to_string()).hash(&mut h);
    }
    for x in &p.steps {
        (x.method, x.args.to_string()).hash(&mut h);
    }
    Ok(format!("{:x}", h.finish()))
}

// ---------- running ----------

/// The action a call names, once its arguments fit it.
fn act_of(name: &str, args: &Value) -> Out<&'static Act> {
    let of: Vec<&'static Act> = if name == RECORDS { vec![&PUT] } else { ACTS.iter().filter(|a| a.tool == name).collect() };
    let said = args["action"].as_str().unwrap_or_default();
    let act = if name == RECORDS { Some(&PUT) } else { of.iter().find(|a| a.name == said).copied() };
    let act = act.ok_or_else(|| tell(if of.is_empty() { format!("unknown tool: {name}") } else { format!("`action` must be one of: {}", of.iter().map(|a| a.name).collect::<Vec<_>>().join(", ")) }))?;
    let takes: Vec<&str> = act.needs.iter().chain(act.may).copied().collect();
    let what = if name == RECORDS { RECORDS.to_string() } else { format!("`{}`", act.name) };
    known_fields(args, &if name == RECORDS { takes } else { [&["action"], takes.as_slice()].concat() }, &what)?;
    match act.needs.iter().find(|k| args.get(**k).is_none_or(|v| v.is_null() && **k != "amount")) {
        Some(k) => Err(tell(format!("{what} needs `{k}`"))),
        None => Ok(act),
    }
}

/// The ledgers whose sums changed along, for the assistant.
fn moved_json(t: &Trial) -> Value {
    let one = |(w, n, lines): (&Sheet, &Sheet, Vec<Value>)| {
        let people: Vec<Value> = lines.iter().take(NAMED).map(|l| json!({ "id": l["staff"], "name": l["name"], "net_before": l["from"], "net_after": l["to"] })).collect();
        json!({ "month": n.month, "net_before": w.totals().net, "net_after": n.totals().net, "people": people, "more_people": lines.len().saturating_sub(NAMED) })
    };
    json!(t.moves().into_iter().map(one).collect::<Vec<_>>())
}

fn edit(app: &App, act: &Act, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    if act.asks && outside {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
    }
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let p = plan(app, &tx, act, args)?;
    if act.asks {
        let now = stamp(app, &tx, act, &p, &dry(app, &tx, &p.steps)?)?;
        match given {
            Some(x) if *x == json!(now) => {}
            Some(_) => return Err(tell("What this would change is no longer what the user approved, so nothing was done. Call it again to show a new card.")),
            None => return Err(tell("This needs the user's approval on a card in the app. Nothing was done.")),
        }
    }
    let t = apply(app, &tx, &p.steps)?;
    let mut result = p.result.clone();
    result["ledgers_changed"] = moved_json(&t);
    match act.name {
        "add_staff" => result["ids"] = t.out.iter().map(|v| v["id"].clone()).collect(),
        "new_ledger" | "load_sample" => {
            let month = s(&t.out[0], "month");
            result["month"] = json!(month);
            result["totals"] = t.now.sheets.iter().find(|x| x.month == month).map_or(Value::Null, |x| sums(x.totals()));
        }
        "add_item" => result["id"] = t.out[0]["id"].clone(),
        _ => {}
    }
    tx.commit()?;
    done(p.said, result)
}

fn run(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let look = |known: &[&str]| known_fields(args, known, name);
    match name {
        LEDGERS => look(&[]).and_then(|()| ledgers(app)),
        LEDGER => look(&["month", "dept", "staff", "detail", "offset"]).and_then(|()| ledger_view(app, args)),
        BASIS => look(&["month", "staff", "item"]).and_then(|()| basis(app, args)),
        COMPARE => look(&["month", "staff", "offset"]).and_then(|()| compare(app, args)),
        ISSUES => look(&["month"]).and_then(|()| issues(app, args)),
        SLIP => look(&["month", "staff"]).and_then(|()| payslip(app, args)),
        STAFF => look(&["find", "staff", "left", "offset"]).and_then(|()| staff(app, args)),
        FROM_HR => look(&[]).and_then(|()| from_hr(app)),
        FROM_ATTENDANCE => look(&["month"]).and_then(|()| from_attendance(app, args)),
        SETUP => look(&[]).and_then(|()| setup(app)),
        MONTH_PAY => look(&["month"]).and_then(|()| month_pay(app, args)),
        _ => edit(app, act_of(name, args)?, args, stamp, outside),
    }
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, args, stamp, outside).map_err(|e| in_english(app, e))
}

fn card_of(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let act = act_of(name, args)?;
    if !act.asks {
        return Ok(json!({ "title": "", "rows": [], "stamp": "" }));
    }
    let say = Say { lang: lang.into(), ..app.say() };
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let p = plan(app, &tx, act, args)?;
    let t = dry(app, &tx, &p.steps)?;
    let shown = rows(parts(&tx, act, &p, &t, &say)?, &say)?;
    let rows: Vec<Value> = shown.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
    Ok(json!({ "title": say.t(&format!("card.title_{}", act.name), &[]), "rows": rows, "stamp": stamp(app, &tx, act, &p, &t)? }))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    card_of(app, name, args, lang).map_err(|e| in_english(app, e))
}
