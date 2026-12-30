//! Every field of a contact, a company and a deal. The table, the filters, the history, import and export all go by this list.
use plugin_kit::serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Type {
    Text,
    Long,
    Email,
    Domain,
    Url,
    Phone,
    Choice(&'static [&'static str]),
    Money,
    Int,
    Percent,
    Date,
    Moment,
    Owner,
    Stage,
    /// The primary company, or the first contact of a deal.
    Tied,
    Flag,
}

/// How a field may change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Edit {
    /// Also for many records at once.
    Bulk,
    One,
    /// Worked out from other data.
    No,
}

#[derive(Debug, Clone, Copy)]
pub struct Field {
    pub key: &'static str,
    pub ty: Type,
    pub edit: Edit,
}

const fn f(key: &'static str, ty: Type, edit: Edit) -> Field {
    Field { key, ty, edit }
}

/// In the order a relation moves on.
pub const LIFECYCLE: &[&str] = &["subscriber", "lead", "prospect", "qualified", "opportunity", "customer", "evangelist", "other"];
pub const STATUS: &[&str] = &["new", "open", "in_progress", "open_deal", "unqualified", "attempted", "connected", "bad_timing"];
pub const ROLE: &[&str] = &["decision_maker", "budget_holder", "influencer", "user", "blocker", "other"];
pub const CTYPE: &[&str] = &["prospect", "partner", "reseller", "vendor", "other"];
pub const DTYPE: &[&str] = &["new", "existing"];
pub const PRIORITY: &[&str] = &["low", "medium", "high"];
pub const CALL_OUTCOME: &[&str] = &["connected", "no_answer", "busy", "voicemail", "message", "booked", "wrong_number"];
pub const MEETING_OUTCOME: &[&str] = &["scheduled", "completed", "rescheduled", "no_show", "canceled"];
pub const DIRECTION: &[&str] = &["out", "in"];
pub const CHANNEL: &[&str] = &["email", "text", "chat", "post"];
pub const TASK_TYPE: &[&str] = &["todo", "call", "email"];
pub const REPEAT_UNIT: &[&str] = &["day", "week", "month", "year"];
/// Currency and how many decimals it has.
pub const CURRENCY: &[(&str, u32)] = &[("KRW", 0), ("USD", 2), ("JPY", 0), ("CNY", 2), ("EUR", 2), ("BRL", 2)];
/// What a stage may ask for.
pub const REQUIRABLE: &[&str] = &["amount", "close", "priority", "dtype", "next_step", "descr", "won_reason", "lost_reason", "contact", "company"];
/// The most a deal can be worth, in whole units of its currency.
pub const AMOUNT_TOP: i64 = 9_999_900_000_000;

use Edit::{Bulk, No, One};
use Type::*;

pub const CONTACT: &[Field] = &[
    f("name", Text, No),
    f("email", Email, One),
    f("last", Text, One),
    f("first", Text, One),
    f("job", Text, Bulk),
    f("phone", Phone, One),
    f("mobile", Phone, One),
    f("company", Tied, No),
    f("company_text", Text, Bulk),
    f("owner", Owner, Bulk),
    f("lifecycle", Choice(LIFECYCLE), Bulk),
    f("status", Choice(STATUS), Bulk),
    f("role", Choice(ROLE), Bulk),
    f("city", Text, Bulk),
    f("website", Url, One),
    f("deals_n", Int, No),
    f("created", Moment, No),
    f("last_activity", Moment, No),
    f("last_contact", Moment, No),
    f("next_activity", Moment, No),
    f("quiet_days", Int, No),
    f("activities_n", Int, No),
    f("contacts_n", Int, No),
];

pub const COMPANY: &[Field] = &[
    f("name", Text, One),
    f("domain", Domain, One),
    f("website", Url, One),
    f("industry", Text, Bulk),
    f("ctype", Choice(CTYPE), Bulk),
    f("employees", Int, Bulk),
    f("revenue", Money, Bulk),
    f("phone", Phone, One),
    f("city", Text, Bulk),
    f("country", Text, Bulk),
    f("descr", Long, Bulk),
    f("owner", Owner, Bulk),
    f("lifecycle", Choice(LIFECYCLE), Bulk),
    f("status", Choice(STATUS), Bulk),
    f("people_n", Int, No),
    f("deals_n", Int, No),
    f("created", Moment, No),
    f("last_activity", Moment, No),
    f("last_contact", Moment, No),
    f("next_activity", Moment, No),
    f("quiet_days", Int, No),
    f("activities_n", Int, No),
    f("contacts_n", Int, No),
];

pub const DEAL: &[Field] = &[
    f("name", Text, One),
    f("stage", Stage, Bulk),
    f("amount", Money, Bulk),
    f("prob", Percent, Bulk),
    f("close", Date, Bulk),
    f("company", Tied, No),
    f("contact", Tied, No),
    f("owner", Owner, Bulk),
    f("dtype", Choice(DTYPE), Bulk),
    f("priority", Choice(PRIORITY), Bulk),
    f("next_step", Text, Bulk),
    f("descr", Long, Bulk),
    f("won_reason", Text, Bulk),
    f("lost_reason", Text, Bulk),
    f("weighted", Money, No),
    f("stage_days", Int, No),
    f("stuck", Flag, No),
    f("created", Moment, No),
    f("last_activity", Moment, No),
    f("last_contact", Moment, No),
    f("next_activity", Moment, No),
    f("quiet_days", Int, No),
    f("activities_n", Int, No),
    f("contacts_n", Int, No),
];

pub const KINDS: [&str; 3] = ["contact", "company", "deal"];

pub fn of(kind: &str) -> &'static [Field] {
    match kind {
        "contact" => CONTACT,
        "company" => COMPANY,
        "deal" => DEAL,
        _ => &[],
    }
}

pub fn get(kind: &str, key: &str) -> Option<&'static Field> {
    of(kind).iter().find(|f| f.key == key)
}

impl Type {
    pub fn key(self) -> &'static str {
        match self {
            Text => "text",
            Long => "long",
            Email => "email",
            Domain => "domain",
            Url => "url",
            Phone => "phone",
            Choice(_) => "choice",
            Money => "money",
            Int => "int",
            Percent => "percent",
            Date => "date",
            Moment => "moment",
            Owner => "owner",
            Stage => "stage",
            Tied => "company",
            Flag => "flag",
        }
    }
}

impl Field {
    pub fn json(&self) -> Value {
        let options = if let Choice(all) = self.ty { json!(all) } else { Value::Null };
        json!({ "key": self.key, "type": self.ty.key(), "options": options, "edit": self.edit != No, "bulk": self.edit == Bulk, "column": self.key != "stuck" })
    }
}
