//! The tools as an assistant is told of them: what each takes, which methods of the screen it does the work of, and which tables it
//! reaches. What they do is in `tools`.
use crate::rpc::{Fault, Out, USER_ERROR};
use crate::say::{hundredths, wire};
use serde_json::{Map, Value, json};

pub const LEDGERS: &str = "payroll_ledgers";
pub const LEDGER: &str = "payroll_ledger";
pub const BASIS: &str = "payroll_basis";
pub const COMPARE: &str = "payroll_compare";
pub const ISSUES: &str = "payroll_issues";
pub const SLIP: &str = "payroll_slip";
pub const STAFF: &str = "payroll_staff";
pub const SETUP: &str = "payroll_setup";
pub const FROM_HR: &str = "payroll_from_hr";
pub const FROM_ATTENDANCE: &str = "payroll_from_attendance";
pub const MONTH_PAY: &str = "payroll_month_pay";
pub const RECORDS: &str = "payroll_records";
pub const EDIT_LEDGER: &str = "payroll_edit_ledger";
pub const EDIT_STAFF: &str = "payroll_edit_staff";
pub const EDIT_ITEM: &str = "payroll_edit_item";
pub const EDIT_RATE: &str = "payroll_edit_rate";
pub const EDIT_SETTINGS: &str = "payroll_edit_settings";
pub const SAMPLE: &str = "payroll_sample";
/// The tools other plugins may call by name. They only read.
pub const GIVES: [&str; 1] = [MONTH_PAY];

/// Rows of one call that changes something.
pub const MOST: usize = 200;

/// One action of a tool that changes something.
pub struct Act {
    pub tool: &'static str,
    pub name: &'static str,
    does: &'static str,
    pub needs: &'static [&'static str],
    pub may: &'static [&'static str],
    /// A person approves it on a card.
    pub asks: bool,
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
    /// Methods that only say beforehand what it would do, as its card or its answer does.
    foretells: &'static [&'static str],
}

const ACT: Act = Act { tool: "", name: "", does: "", needs: &[], may: &[], asks: false, covers: &[], foretells: &[] };

pub const PUT: Act = Act { tool: RECORDS, name: "records", needs: &["records"], may: &["month"], asks: true, covers: &["record.set"], foretells: &["trial"], ..ACT };
pub const ACTS: [Act; 29] = [
    Act { tool: EDIT_LEDGER, name: "new_ledger", does: "Makes the ledger of a month with everyone employed in it. Without `month`, the month after the last ledger. Hours and amounts of the last ledger come along only when asked for.", may: &["month", "pay_day", "copy_hours", "copy_once"], covers: &["ledger.new"], foretells: &["ledger.preview"], ..ACT },
    Act { tool: EDIT_LEDGER, name: "save_ledger", does: "Changes the pay day, the memo or the note on the payslips, or puts people back who were left out.", may: &["month", "pay_day", "memo", "word", "put_back"], covers: &["ledger.save"], ..ACT },
    Act { tool: EDIT_LEDGER, name: "pass_issue", does: "Marks an issue as fine as it is (`missing` hours that are really none, or something the user has looked at), or with `seen` false shows it again. Only when the user says so.", needs: &["issue"], may: &["month", "seen"], covers: &["issue.see"], ..ACT },
    Act { tool: EDIT_LEDGER, name: "leave_out", does: "Takes people out of one month's ledger.", needs: &["people"], may: &["month"], asks: true, covers: &["ledger.save"], foretells: &["trial"] },
    Act { tool: EDIT_LEDGER, name: "set_amount", does: "Puts an amount of this month in place of the calculated one, for one person and any item. `amount` null goes back to the calculated amount. Taxes and insurance that depend on it follow.", needs: &["staff", "item", "amount"], may: &["month", "why"], asks: true, covers: &["amount.set"], foretells: &["trial"] },
    Act { tool: EDIT_LEDGER, name: "take_attendance", does: "Enters the overtime and holiday work payroll_from_attendance shows, for the people the user picked. It replaces what is there, and remembers who is who.", needs: &["attendance"], may: &["month"], asks: true, covers: &["hours.take", "hours.match"], ..ACT },
    Act { tool: EDIT_LEDGER, name: "enter_waiting", does: "Enters the entries that wait on the screen (`entries_waiting_on_screen` of payroll_ledger): what the user pasted there and left switched on. Only the user sees them, on the screen and on the card. What still has to be corrected goes on waiting.", may: &["month"], asks: true, covers: &["draft.apply"], ..ACT },
    Act { tool: EDIT_LEDGER, name: "drop_waiting", does: "Throws away the entries that wait on the screen. What is in the ledger stays.", may: &["month"], asks: true, covers: &["draft.clear"], ..ACT },
    Act { tool: EDIT_LEDGER, name: "undo_waiting", does: "Takes back what was entered last from the entries that waited on the screen, and lets them wait again. Values changed since then stay.", may: &["month"], asks: true, covers: &["undo"], ..ACT },
    Act { tool: EDIT_LEDGER, name: "close_ledger", does: "Locks the ledger as it is. The card lists what is still to check. Not possible while someone has no pay terms or a net pay below 0.", may: &["month"], asks: true, covers: &["ledger.close"], ..ACT },
    Act { tool: EDIT_LEDGER, name: "reopen_ledger", does: "Unlocks a closed ledger. It is calculated again with the pay terms and rates of now.", may: &["month"], asks: true, covers: &["ledger.reopen"], foretells: &["ledger.reopen_check"], ..ACT },
    Act { tool: EDIT_LEDGER, name: "delete_ledger", does: "Deletes a ledger that is not closed, with its hours and amounts.", may: &["month"], asks: true, covers: &["ledger.delete"], ..ACT },
    Act { tool: EDIT_STAFF, name: "add_staff", does: "Adds 1 to 200 employees. Each needs `name` and `joined`. Their pay terms come after with `set_terms`.", needs: &["staff_rows"], covers: &["staff.save", "roster.apply"], ..ACT },
    Act { tool: EDIT_STAFF, name: "fill_staff", does: "Fills in `number`, `dept` or `title` where it is still empty. Refused when there is another value already. `left` changes the pay, so it goes through change_staff.", needs: &["staff_rows"], covers: &["staff.save"], ..ACT },
    Act { tool: EDIT_STAFF, name: "change_staff", does: "Changes or empties (null) values that are there.", needs: &["staff_rows"], asks: true, covers: &["staff.save", "roster.apply"], foretells: &["trial"], ..ACT },
    Act { tool: EDIT_STAFF, name: "take_hr", does: "Takes over what the user picked from payroll_from_hr. New employees need pay terms after that.", needs: &["hr_people"], asks: true, covers: &["hr.take"], foretells: &["trial"], ..ACT },
    Act { tool: EDIT_STAFF, name: "set_terms", does: "Sets what employees are paid from a month on: only the given fields change, the rest is as in the terms before. `staff` and `since` go inside each row of `terms`, not beside `action`. Closed ledgers stay as they are. To begin a raise next year, give that month as `since`.", needs: &["terms"], asks: true, covers: &["terms.save", "roster.apply"], foretells: &["estimate", "trial"], ..ACT },
    Act { tool: EDIT_STAFF, name: "delete_terms", does: "Removes the terms of one employee that begin in `since`. The ones before count again.", needs: &["staff", "since"], asks: true, covers: &["terms.delete"], foretells: &["trial"], ..ACT },
    Act { tool: EDIT_STAFF, name: "delete_staff", does: "Deletes an employee with all hours and amounts, only when put in by mistake. Not possible for someone in a closed ledger. For someone who left, give `left` instead.", needs: &["staff"], asks: true, covers: &["staff.delete"], foretells: &["staff.delete_check"], ..ACT },
    Act { tool: EDIT_ITEM, name: "add_item", does: "Adds a pay or deduction item.", needs: &["name", "side", "kind"], may: &["own", "times", "ordinary", "free"], asks: true, covers: &["item.save"], ..ACT },
    Act { tool: EDIT_ITEM, name: "change_item", does: "Changes the given fields of an item. `active` false stops using it. Insurance and tax cannot be changed.", needs: &["item"], may: &["name", "own", "times", "ordinary", "free", "active"], asks: true, covers: &["item.save"], foretells: &["trial"] },
    Act { tool: EDIT_ITEM, name: "delete_item", does: "Deletes an item that was never used. Otherwise set `active` to false.", needs: &["item"], asks: true, covers: &["item.delete"], ..ACT },
    Act { tool: EDIT_ITEM, name: "order_items", does: "Puts items in another order, in the ledger and on the payslips. Items left out come after.", needs: &["items"], covers: &["item.order"], ..ACT },
    Act { tool: EDIT_RATE, name: "set_rate", does: "Sets the employee's share of insurance from a month on. Fields left out stay as they were. It also marks that line as confirmed by the user.", needs: &["since"], may: &["pension", "health", "care", "employ", "low", "high"], asks: true, covers: &["rate.save"], foretells: &["trial"] },
    Act { tool: EDIT_RATE, name: "delete_rate", does: "Removes the rates that begin in `since`.", needs: &["since"], asks: true, covers: &["rate.delete"], foretells: &["trial"], ..ACT },
    Act { tool: EDIT_RATE, name: "reset_rates", does: "Puts back the rates the plugin came with.", asks: true, covers: &["rate.delete"], foretells: &["trial"], ..ACT },
    Act { tool: EDIT_SETTINGS, name: "set_settings", does: "Changes the settings.", may: &["company", "pay_on", "pay_next", "prorate", "check_times"], asks: true, covers: &["settings.save"], foretells: &["trial"], ..ACT },
    Act { tool: SAMPLE, name: "load_sample", does: "Fills an empty plugin with a made-up company of six to look around.", covers: &["sample.load"], ..ACT },
    Act { tool: SAMPLE, name: "clear_sample", does: "Removes the made-up employees and ledgers. The user's own stay.", asks: true, covers: &["sample.clear"], foretells: &["sample.clear_check"], ..ACT },
];

/// Methods no tool does the work of.
const LEFT_OUT: [(&str, &str); 10] = [
    ("rev", "The screen asks it all the time to see whether something changed."),
    ("read", "Has a model read pasted text or a file into entries for the person to check on the screen. The assistant reads the text itself and enters it with payroll_records."),
    ("read.stop", "Stops the reading the person began on the screen."),
    ("draft.row", "Corrects one of the entries that wait on the screen. They hold what the person pasted, which the assistant is not given; it enters its own with payroll_records."),
    ("draft.columns", "Says what the columns of a table the person pasted mean. The assistant is not given that table; it reads one itself and uses payroll_records."),
    ("roster.read", "Turns a pasted list or a file of employees into rows for the person to check. The assistant reads the list itself and uses add_staff and set_terms of payroll_edit_staff."),
    ("review", "Has a model write the text that asks for approval before paying. The assistant writes it itself from payroll_compare and payroll_issues."),
    ("review.stop", "Stops the writing the person began on the screen."),
    ("review.save", "Keeps what the person changed in that text on the screen, to copy it from there. The assistant gives its own text in the conversation."),
    ("export", "Saves files with the pay of everyone to the downloads of the person. Taking them out of the plugin is left to the person."),
];
/// Asked for each time although no action does it: files with everyone's pay leave the plugin.
const ALSO_ASKS: [&str; 1] = ["export"];

/// Each table with the tools that read it and those that change it.
const DATA: [(&str, &[&str], &[&str]); 9] = [
    ("settings", &[SETUP], &[EDIT_SETTINGS]),
    ("staff", &[STAFF], &[EDIT_STAFF, SAMPLE]),
    ("terms", &[STAFF], &[EDIT_STAFF, SAMPLE]),
    ("items", &[SETUP], &[EDIT_ITEM]),
    ("rates", &[SETUP], &[EDIT_RATE]),
    ("ledgers", &[LEDGERS, LEDGER, ISSUES], &[EDIT_LEDGER, SAMPLE]),
    ("records", &[LEDGER, BASIS], &[RECORDS, EDIT_LEDGER, EDIT_STAFF, SAMPLE]),
    ("amounts", &[LEDGER, BASIS], &[EDIT_LEDGER, EDIT_STAFF, SAMPLE]),
    ("links", &[FROM_HR, FROM_ATTENDANCE], &[EDIT_STAFF, EDIT_LEDGER]),
];

/// An error for the assistant, in plain English.
pub fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

// ---------- schemas ----------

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
        "items" => json!({ "type": "array", "minItems": 1, "items": { "type": ["integer", "string"] }, "description": "Names or ids of items in their new order." }),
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

// ---------- the list ----------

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
        "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() }, "covers": covered(&acts) });
    if !asking.is_empty() {
        tool["ask"] = json!(asking);
    }
    (!acts.is_empty()).then_some(tool)
}

fn covered(acts: &[&Act]) -> Vec<&'static str> {
    sorted(acts.iter().flat_map(|a| a.covers.iter().chain(a.foretells)).copied().collect())
}

fn sorted(mut all: Vec<&'static str>) -> Vec<&'static str> {
    all.sort_unstable();
    all.dedup();
    all
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let read = |name: &str, covers: &[&str], does: &str, props: Value, need: &[&str]| json!({ "name": name, "description": does, "annotations": { "readOnlyHint": true }, "inputSchema": schema(props, need), "covers": covers });
    let offset = json!({ "type": "integer", "minimum": 0, "description": "Where to go on, from `next_offset`." });
    let dept = text("Only this department.");
    let mut out = vec![
        read(LEDGERS, &["state", "glance"], "The monthly pay ledgers of the company, the latest first: month, pay day, closed or not, people and sums in won. Pay follows the Korean rules for insurance and income tax. `sample` marks made-up data: tell the user when an answer rests on it.", json!({}), &[]),
        read(LEDGER, &["state"], "One month's pay ledger: for each person every pay and deduction item, hours and days, gross pay (`pay`), deductions (`deduct`) and net pay (`net`) in won, with `totals`, and `found_totals` of the people asked for. `by_hand` names items whose amount was put in by hand. Every amount is calculated by the plugin: never work out pay, tax, insurance or sums yourself, use the numbers given here. To see what a change would do, call the tool that changes it: its card shows the result before anything is saved. 50 people at a time, or 200 with `detail` `sums`.",
            json!({ "month": prop("month"), "dept": dept, "staff": prop("staff"), "detail": { "type": "string", "enum": ["items", "sums"], "description": "`sums`: only the sums of each person." }, "offset": offset }), &[]),
        read(BASIS, &["basis"], "How amounts of one person were made: the formula with its numbers, where they come from, the words of the message an entry was read from, and last month's amount. Use it to explain an amount. Without `item`, every item that has an amount.",
            json!({ "month": prop("month"), "staff": prop("staff"), "item": whom("Name or id of an item, or `pay`, `deduct`, `net`, `taxable`.") }), &["staff"]),
        read(COMPARE, &["compare"], "The month against the one before: sums, and for each person whose pay differs the items before and after and why, the largest difference first. Reasons: `hours` other hours, `once` an amount of one month only, `terms` pay terms changed, `part` paid by days employed, `rates` insurance rates changed, `set` put in by hand, `follow` follows from the taxable pay. `new` was not there last month, `gone` is not there this month. Use it with payroll_issues to write a summary for whoever approves the pay: only these numbers, no made-up reasons.",
            json!({ "month": prop("month"), "staff": prop("staff"), "offset": offset }), &[]),
        read(ISSUES, &["state"], "What to look at before paying: missing pay terms, net pay below 0, hours that were there last month and are not now, large changes, minimum wage, taxed childcare allowance, joining or leaving during the month, low overtime rates, rates to confirm. `blocks`: the ledger cannot be closed with it. `seen`: the user said it is fine. `can_pass`: pass_issue of payroll_edit_ledger can mark it so. `found` counts them all, also those `more` leaves out.", json!({ "month": prop("month") }), &[]),
        read(SLIP, &["slip", "slip.text"], "The payslip of one person as text to send: each item with its amount and how it was calculated. `draft`: the ledger is not closed, so amounts can still change.", json!({ "month": prop("month"), "staff": prop("staff") }), &["staff"]),
        read(STAFF, &["people"], "Employees and what they are paid from now on (`terms`): amounts by item, insurance, dependents. 100 at a time. With `staff`, one person with the terms of every period. Never add up or work out pay from it: use payroll_ledger.",
            json!({ "find": text("Part of a name, employee number or department."), "staff": prop("staff"), "left": { "type": "boolean", "description": "Also those who left." }, "offset": offset }), &[]),
        read(FROM_HR, &["hr.read"], "Where the employees here differ from the HR records plugin: `new` is not here yet, `change` has another department, first or last day, `who` has the same name as the people in `options` and only the user knows which of them it is, or that it is someone new. Empty when nothing differs or that plugin is not there. `read_on`: it did not answer now, this is from that day. `update_needed`: that plugin is too old to ask, so tell the user to update it.", json!({}), &[]),
        read(FROM_ATTENDANCE, &["hours.read"], "The month in the Attendance and leave plugin: for each person the overtime and holiday work to enter with take_attendance, and what the ledger has now. A person without `staff` is not matched yet: ask the user which of `options` it is. `only_told` has what is not entered and why it matters: days of leave and absence, `nights` (days with work between 22:00 and 06:00, whose hours are not known because the time of the breaks is not), `leave_worked` (came on a day of leave), `missing` (a clock time is missing, so that day is not counted). Never turn these into hours or won yourself. `update_needed`: that plugin is too old to ask, so tell the user to update it.",
            json!({ "month": prop("month") }), &[]),
        read(SETUP, &["setup"], "The pay and deduction items with their ids and kinds, the insurance rates (employee's share, in percent) from each month on, and the settings.", json!({}), &[]),
        read(MONTH_PAY, &[], "Only the gross pay of everyone in one closed month as one sum in won, always without the made-up sample: what another plugin counts as labor cost. `month` is the month worked. The employer's share of insurance is not in it. `pay` is null unless `state` is `closed`: `open` is not closed yet, `one_person` means only one person was paid, so the sum would be that person's pay, and `none` that there is no payroll. For net pay, deductions, people or a month that is still open, use payroll_ledger.",
            json!({ "month": text("YYYY-MM.") }), &["month"]),
    ];
    if !outside {
        out.push(json!({ "name": RECORDS, "ask": true, "covers": covered(&[&PUT]), "annotations": { "readOnlyHint": false, "destructiveHint": false }, "inputSchema": schema(json!({ "month": prop("month"), "records": prop("records") }), &["records"]),
            "description": "Enters hours, days and amounts of one month only (overtime, holiday work, bonuses, other deductions) into a ledger that is not closed. The user sees every value and net pay before and after on a card and approves it. All are saved, or none.
Read the user's messages yourself and give one row for each entry, with its `quote`:
- Only what is decided for this month's pay. Nothing of other months, already paid or called off. When a number is missing, ask: never guess it.
- Several times of the same work for one person (`연장 5시간이랑 3시간`) are the same item: give each its own row with `how` `add`. Never move one to another item. With a total and its parts, only the total. Work on a holiday or day off is holiday work: up to 8 hours a day in one item and the hours beyond in the other. Hours between 22:00 and 06:00 also count as night work, only when that is said.
- Money in won, in full. What is taken off goes to a deduction item. A changed monthly pay is not entered here but with set_terms of payroll_edit_staff.
Give the hours, never an amount for them: the plugin calculates the pay." }));
    }
    out.extend(edit_tool(EDIT_LEDGER, "Makes, corrects, closes and deletes monthly pay ledgers. Hours and bonuses are entered with payroll_records. The result tells whose net pay changed.", outside));
    out.extend(edit_tool(EDIT_STAFF, "Adds and changes employees and what they are paid. Resident numbers, bank accounts, addresses, phone numbers and emails are not kept here: never give them. The result tells whose net pay changed in ledgers that are not closed.", outside));
    out.extend(edit_tool(EDIT_ITEM, "Changes pay and deduction items. Every ledger that is not closed is calculated again; the card shows by how much.", outside));
    out.extend(edit_tool(EDIT_RATE, "Changes the insurance rates. Every ledger that is not closed is calculated again; the card shows by how much.", outside));
    out.extend(edit_tool(EDIT_SETTINGS, "Changes the settings. Every ledger that is not closed is calculated again; the card shows by how much.", outside));
    out.extend(edit_tool(SAMPLE, "Adds and removes the made-up company to look around with.", outside));
    if outside {
        out.iter_mut().filter_map(Value::as_object_mut).for_each(|t| drop(t.remove("covers")));
    }
    out
}

/// The part of the answer to `activate` that says what the assistant can do, and what a person must allow first.
pub fn all() -> Value {
    let asks = ACTS.iter().chain([&PUT]).filter(|a| a.asks).flat_map(|a| a.covers).chain(&ALSO_ASKS).copied().collect();
    let left_out: Map<String, Value> = LEFT_OUT.iter().map(|(m, why)| (m.to_string(), json!(why))).collect();
    let data: Map<String, Value> = DATA.iter().map(|(t, reads, changes)| (t.to_string(), json!({ "reads": reads, "changes": changes }))).collect();
    json!({ "tools": list(false), "asks": sorted(asks), "left_out": left_out, "data": data })
}

// ---------- arguments ----------

fn kinds(of: &Value) -> Vec<&str> {
    of["type"].as_str().into_iter().chain(of["type"].as_array().into_iter().flatten().filter_map(Value::as_str)).collect()
}

fn inside<'a>(of: &'a Value, k: &str) -> &'a Value {
    of["properties"].get(k).unwrap_or(&of["additionalProperties"])
}

/// Some assistants send every argument there is, with null for those they do not mean: null stays only where the schema gives it
/// a meaning. Others write numbers as text.
fn meant(of: &Value, v: &Value) -> Value {
    let kinds = kinds(of);
    match v {
        Value::Object(o) => o.iter().filter(|(k, v)| !v.is_null() || self::kinds(inside(of, k)).contains(&"null")).map(|(k, v)| (k.clone(), meant(inside(of, k), v))).collect::<Map<_, _>>().into(),
        Value::Array(a) => a.iter().map(|v| meant(&of["items"], v)).collect(),
        Value::String(t) if !kinds.contains(&"string") && (kinds.contains(&"number") || kinds.contains(&"integer")) => {
            t.trim().parse().ok().filter(|n: &f64| n.is_finite() && n.fract() != 0.0).map(|n| json!(n)).or_else(|| hundredths(v).map(wire)).unwrap_or_else(|| v.clone())
        }
        other => other.clone(),
    }
}

/// Refuses a value of another type or outside its list: it would be left aside, and the answer be about something else.
fn fits(of: &Value, v: &Value, at: &str) -> Out<()> {
    let kinds = kinds(of);
    let is = |kind: &&str| match *kind {
        "integer" => v.is_i64() || v.is_u64(),
        "number" => v.is_number(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        "object" => v.is_object(),
        _ => v.is_null(),
    };
    if !kinds.is_empty() && !kinds.iter().any(is) {
        return Err(tell(format!("`{at}` must be of type {}. Nothing was done.", kinds.join(" or "))));
    }
    if let Some(all) = of["enum"].as_array().filter(|all| !all.contains(v)) {
        let all: Vec<String> = all.iter().map(|x| x.as_str().map_or_else(|| x.to_string(), |x| if x.is_empty() { "empty".into() } else { x.into() })).collect();
        return Err(tell(format!("`{at}` must be one of: {}. Nothing was done.", all.join(", "))));
    }
    if let Some(n) = v.as_i64().filter(|n| *n < 0 && of["minimum"] == 0) {
        return Err(tell(format!("`{at}` is {n} and must be 0 or more. Nothing was done.")));
    }
    v.as_array().into_iter().flatten().enumerate().try_for_each(|(n, x)| fits(&of["items"], x, &format!("{at}[{n}]")))?;
    v.as_object().into_iter().flatten().try_for_each(|(k, x)| fits(inside(of, k), x, &if at.is_empty() { k.clone() } else { format!("{at}.{k}") }))
}

/// The arguments as they are meant, for `call` and for `card` alike.
pub fn given(name: &str, args: &Value) -> Out<Value> {
    let tool = list(false).into_iter().find(|t| t["name"] == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    let args = if args.is_null() { json!({}) } else { meant(&tool["inputSchema"], args) };
    // Which action there is, and what it takes, is told with more words later.
    let mut of = tool["inputSchema"].clone();
    of["properties"]["action"] = json!({});
    fits(&of, &args, "")?;
    Ok(args)
}
