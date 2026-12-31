//! The tables of the storage: which columns they have, how a row is read and written, and how it looks to the screen.
use crate::read::{self, TOP};
use plugin_kit::db;
use plugin_kit::rpc::{Out, user};
use plugin_kit::rusqlite::types::{Value as Sql, ValueRef};
use plugin_kit::rusqlite::{Connection, Params, params_from_iter};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::tell;
use std::collections::HashMap;

pub type Row = Map<String, Value>;

/// Reading a column whose type is known.
pub trait Get {
    fn i(&self, k: &str) -> i64;
    fn oi(&self, k: &str) -> Option<i64>;
    fn s(&self, k: &str) -> &str;
    fn b(&self, k: &str) -> bool;
}
impl Get for Row {
    fn i(&self, k: &str) -> i64 {
        self.oi(k).unwrap_or(0)
    }
    fn oi(&self, k: &str) -> Option<i64> {
        self.get(k).and_then(Value::as_i64)
    }
    fn s(&self, k: &str) -> &str {
        self.get(k).and_then(Value::as_str).unwrap_or_default()
    }
    fn b(&self, k: &str) -> bool {
        self.get(k).and_then(Value::as_bool).unwrap_or(false)
    }
}

/// `json!({ … })` as a row.
pub fn row(v: Value) -> Row {
    match v {
        Value::Object(m) => m,
        _ => Row::new(),
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Text(usize),
    Day,
    Clock,
    Month,
    /// Won, from this many up.
    Won(i64),
    /// Won, or nothing. The number is the least there may be.
    WonOrNone(i64),
    Minutes,
    One(&'static [&'static str]),
    Flag,
    Member,
    Project,
    Figure,
    /// Won for most figures, a count for the others.
    Number,
}

pub struct Field {
    pub name: &'static str,
    pub kind: Kind,
    /// The error when it is empty.
    pub need: Option<&'static str>,
}

const fn f(name: &'static str, kind: Kind) -> Field {
    Field { name, kind, need: None }
}
const fn must(name: &'static str, kind: Kind, error: &'static str) -> Field {
    Field { name, kind, need: Some(error) }
}

const NAME: usize = 60;
const NO: usize = 60;
const LINE: usize = 200;
const TEXT: usize = 2000;
const DIRS: &[&str] = &["in", "out"];

pub struct Table {
    pub name: &'static str,
    pub fields: &'static [Field],
}

/// What a person types in, by table.
pub const TABLES: &[Table] = &[
    Table { name: "orgs", fields: &[must("name", Kind::Text(NAME), "error.need_name"), f("owner", Kind::Text(NAME))] },
    Table { name: "months", fields: &[f("book_balance", Kind::WonOrNone(-TOP + 1))] },
    Table {
        name: "members",
        fields: &[
            must("no", Kind::Text(NO), "error.need_no"),
            must("name", Kind::Text(NAME), "error.need_name"),
            f("kind", Kind::One(&["person", "resident", "group"])),
            f("role", Kind::Text(NAME)),
            f("joined", Kind::Day),
            f("status", Kind::One(&["normal", "pending", "check"])),
            f("payer", Kind::Text(NAME)),
            f("payer_relation", Kind::Text(NAME)),
            f("opening", Kind::WonOrNone(0)),
        ],
    },
    Table {
        name: "share_entries",
        fields: &[
            must("member", Kind::Member, "error.need_no"),
            f("month", Kind::Month),
            f("date", Kind::Day),
            f("kind", Kind::One(&["pay", "refund", "carry"])),
            must("amount", Kind::Won(1), "error.bad_amount"),
        ],
    },
    Table {
        name: "bank_txs",
        fields: &[
            must("date", Kind::Day, "error.bad_date"),
            f("time", Kind::Clock),
            f("payer", Kind::Text(LINE)),
            f("memo", Kind::Text(LINE)),
            must("dir", Kind::One(DIRS), "error.nothing"),
            must("amount", Kind::Won(1), "error.bad_amount"),
            f("balance", Kind::WonOrNone(-TOP + 1)),
            f("mark", Kind::One(&["", "card", "internal"])),
        ],
    },
    Table {
        name: "vouchers",
        fields: &[
            must("date", Kind::Day, "error.bad_date"),
            f("summary", Kind::Text(LINE)),
            f("debit", Kind::Text(LINE)),
            f("credit", Kind::Text(LINE)),
            must("amount", Kind::Won(1), "error.bad_amount"),
            f("approval_no", Kind::Text(NO)),
            f("dir", Kind::One(&["in", "out", "none"])),
        ],
    },
    Table {
        name: "approvals",
        fields: &[
            must("no", Kind::Text(NO), "error.need_no"),
            f("kind", Kind::One(&["spend", "contract", "general"])),
            f("title", Kind::Text(LINE)),
            f("note", Kind::Text(TEXT)),
            f("amount", Kind::WonOrNone(0)),
            f("status", Kind::One(&["waiting", "review", "approved"])),
            f("decided", Kind::Day),
            f("paid", Kind::Day),
        ],
    },
    Table {
        name: "card_payments",
        fields: &[
            must("code", Kind::Text(NO), "error.need_no"),
            must("date", Kind::Day, "error.bad_date"),
            f("store", Kind::Text(LINE)),
            must("amount", Kind::Won(0), "error.bad_amount"),
            f("cancelled", Kind::Won(0)),
        ],
    },
    Table {
        name: "projects",
        fields: &[
            must("name", Kind::Text(NAME), "error.need_name"),
            f("item", Kind::Text(NAME)),
            f("plan", Kind::WonOrNone(0)),
            f("needs_sign", Kind::Flag),
            f("sign_rule", Kind::Text(LINE)),
        ],
    },
    Table {
        name: "allocations",
        fields: &[
            must("code", Kind::Text(NO), "error.need_no"),
            f("month", Kind::Month),
            must("project", Kind::Project, "error.need_name"),
            must("amount", Kind::Won(0), "error.bad_amount"),
            f("approval_no", Kind::Text(NO)),
            f("allowed", Kind::One(&["yes", "no", "unknown"])),
            f("used_for", Kind::Text(LINE)),
        ],
    },
    Table {
        name: "services",
        fields: &[
            must("user_no", Kind::Text(NO), "error.need_no"),
            must("date", Kind::Day, "error.bad_date"),
            f("minutes", Kind::Minutes),
            must("project", Kind::Project, "error.need_name"),
            f("signed", Kind::Flag),
            f("cancelled", Kind::Flag),
            f("journal_at", Kind::Text(LINE)),
            f("journal", Kind::Text(TEXT)),
        ],
    },
    Table {
        name: "reported",
        fields: &[must("doc", Kind::Text(NAME), "error.need_name"), must("figure", Kind::Figure, "error.nothing"), must("value", Kind::Number, "error.bad_amount")],
    },
];

pub fn table(name: &str) -> Out<&'static Table> {
    TABLES.iter().find(|t| t.name == name).ok_or_else(|| tell(format!("`table` must be one of: {}", TABLES.iter().map(|t| t.name).collect::<Vec<_>>().join(", "))))
}

impl Table {
    pub fn field(&self, name: &str) -> Option<&'static Field> {
        self.fields.iter().find(|f| f.name == name)
    }
}

/// One value as it is stored. Members and projects stay as they came: the caller finds them.
pub fn clean(field: &Field, v: &Value) -> Out<Value> {
    let text = match v {
        Value::Null => String::new(),
        Value::String(s) => s.trim().to_string(),
        Value::Bool(b) => b.to_string(),
        other => other.to_string(),
    };
    if text.is_empty() {
        return match (field.need, field.kind) {
            (Some(error), _) => Err(user(error)),
            (None, Kind::WonOrNone(_) | Kind::Minutes) => Ok(Value::Null),
            (None, Kind::Won(_)) => Ok(json!(0)),
            (None, Kind::Flag) => Ok(json!(false)),
            (None, Kind::Month) => Err(user("error.bad_month")),
            (None, Kind::One(all)) if !all.contains(&"") => Err(unlisted(field.name, all)),
            _ => Ok(json!("")),
        };
    }
    let least = |n: i64| read::won(&text).filter(|v| *v >= n).map(Value::from).ok_or_else(|| user("error.bad_amount"));
    match field.kind {
        Kind::Text(most) if text.chars().count() > most => Err(user("error.too_long")),
        Kind::Text(_) | Kind::Member | Kind::Figure => Ok(json!(text)),
        Kind::Project => Ok(v.as_i64().map_or_else(|| json!(text), Value::from)),
        Kind::Day => read::day(&text).filter(|_| read::is_month(&read::month_of(&text))).map(|d| json!(read::iso(d))).ok_or_else(|| user("error.bad_date")),
        Kind::Clock => read::clock(&text).map(Value::from).ok_or_else(|| user("error.bad_date")),
        Kind::Month if read::is_month(&text) => Ok(json!(text)),
        Kind::Month => Err(user("error.bad_month")),
        Kind::Won(n) | Kind::WonOrNone(n) => least(n),
        Kind::Number => least(-TOP + 1),
        Kind::Minutes => read::minutes(&text, false).filter(|n| (0..=60_000).contains(n)).map(Value::from).ok_or_else(|| user("error.bad_amount")),
        Kind::Flag => match text.as_str() {
            "true" | "1" => Ok(json!(true)),
            "false" | "0" => Ok(json!(false)),
            _ => Err(tell(format!("`{}` must be true or false", field.name))),
        },
        Kind::One(all) if all.contains(&text.as_str()) => Ok(json!(text)),
        Kind::One(all) => Err(unlisted(field.name, all)),
    }
}
fn unlisted(name: &str, all: &[&str]) -> plugin_kit::rpc::Fault {
    tell(format!("`{name}` must be one of: {}", all.join(", ")))
}

/// Whether money goes into or out of the bank by the two accounts of a voucher.
pub fn direction(debit: &str, credit: &str) -> &'static str {
    let bank = |s: &str| ["예금", "통장", "預金", "存款", "bank", "deposit", "corriente", "courant", "corrente", "banc"].iter().any(|w| s.to_lowercase().contains(w));
    match (bank(debit), bank(credit)) {
        (true, false) => "in",
        (false, true) => "out",
        _ => "none",
    }
}

// ---------- the storage ----------
fn flag(table: &str, column: &str) -> bool {
    matches!(column, "needs_sign" | "signed" | "sample" | "closed" | "undone") || (table == "services" && column == "cancelled")
}

pub fn load<P: Params>(c: &Connection, table: &str, tail: &str, p: P) -> Out<Vec<Row>> {
    let mut st = c.prepare_cached(&format!("SELECT * FROM {table} {tail}"))?;
    let names: Vec<String> = st.column_names().map(String::from).collect();
    let read = st.query_map(p, |r| {
        let mut out = Row::new();
        for (i, name) in names.iter().enumerate() {
            let v = match r.get_ref(i)? {
                ValueRef::Integer(n) if flag(table, name) => json!(n != 0),
                ValueRef::Integer(n) => json!(n),
                ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                _ => Value::Null,
            };
            out.insert(name.clone(), v);
        }
        Ok(out)
    })?;
    Ok(read.collect::<Result<_, _>>()?)
}

pub fn get(c: &Connection, table: &str, id: i64) -> Out<Option<Row>> {
    Ok(load(c, table, "WHERE id = ?1", [id])?.pop())
}

/// The row of this organization, or `error.gone`.
pub fn own(c: &Connection, table: &str, org: i64, id: i64) -> Out<Row> {
    get(c, table, id)?.filter(|r| r.i("org") == org || (table == "orgs" && id == org)).ok_or_else(|| user("error.gone"))
}

fn sql(v: &Value) -> Sql {
    match v {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer((*b).into()),
        Value::Number(n) => n.as_i64().map_or(Sql::Null, Sql::Integer),
        Value::String(s) => Sql::Text(s.clone()),
        other => Sql::Text(other.to_string()),
    }
}

pub fn insert(c: &Connection, table: &str, r: &Row) -> Out<()> {
    let (names, marks): (Vec<&str>, Vec<&str>) = r.keys().map(|k| (k.as_str(), "?")).unzip();
    c.prepare_cached(&format!("INSERT INTO {table} ({}) VALUES ({})", names.join(", "), marks.join(", ")))?.execute(params_from_iter(r.values().map(sql)))?;
    Ok(())
}

pub fn update(c: &Connection, table: &str, id: i64, patch: &Row) -> Out<()> {
    let set: Vec<String> = patch.keys().map(|k| format!("{k} = ?")).collect();
    let values = patch.values().map(sql).chain([Sql::Integer(id)]);
    c.prepare_cached(&format!("UPDATE {table} SET {} WHERE id = ?", set.join(", ")))?.execute(params_from_iter(values))?;
    Ok(())
}

/// The month a row counts in, or none for what belongs to no month. All rows of an approval code count in the month of its first
/// payment.
pub fn counts_in(c: &Connection, table: &str, r: &Row) -> Out<Option<String>> {
    let of_code = || -> Out<Option<String>> {
        Ok(db::one(c, "SELECT min(substr(date, 1, 7)) FROM card_payments WHERE org = ?1 AND code = ?2", (r.i("org"), r.s("code")), |x| x.get::<_, Option<String>>(0))?.flatten())
    };
    Ok(match table {
        "share_entries" | "months" | "reported" | "decisions" => Some(r.s("month").to_string()),
        "bank_txs" | "vouchers" | "services" => Some(read::month_of(r.s("date"))),
        "card_payments" => {
            let mine = read::month_of(r.s("date"));
            Some(of_code()?.map_or(mine.clone(), |m| m.min(mine)))
        }
        "allocations" => Some(of_code()?.unwrap_or_else(|| r.s("month").to_string())),
        _ => None,
    })
}

// ---------- names of rows ----------
/// What members and projects are called.
#[derive(Default)]
pub struct Names {
    pub members: HashMap<i64, (String, String)>,
    pub projects: HashMap<i64, String>,
}
impl Names {
    pub fn load(c: &Connection, org: i64) -> Out<Names> {
        let members = db::all(c, "SELECT id, no, name FROM members WHERE org = ?1", [org], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?;
        let projects = db::all(c, "SELECT id, name FROM projects WHERE org = ?1", [org], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(Names { members: members.into_iter().collect(), projects: projects.into_iter().collect() })
    }
    pub fn member(&self, id: i64) -> String {
        self.members.get(&id).map_or(String::new(), |(no, name)| format!("{no} {name}"))
    }
    pub fn project(&self, id: i64) -> &str {
        self.projects.get(&id).map_or("", String::as_str)
    }

    /// The row in a few words, for the history, the cards and the pairs.
    pub fn label(&self, table: &str, r: &Row) -> String {
        let two = |a: &str, b: &str| [a, b].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
        match table {
            "orgs" => r.s("name").into(),
            "months" => r.s("month").into(),
            "members" => two(r.s("no"), r.s("name")),
            "share_entries" => self.member(r.i("member")),
            "bank_txs" => (if r.s("payer").is_empty() { r.s("memo") } else { r.s("payer") }).into(),
            "vouchers" => two(r.s("approval_no"), r.s("summary")),
            "approvals" => two(r.s("no"), r.s("title")),
            "card_payments" => two(r.s("code"), r.s("store")),
            "projects" => r.s("name").into(),
            "allocations" => two(r.s("code"), self.project(r.i("project"))),
            "services" => two(r.s("user_no"), r.s("date")),
            _ => r.s("doc").into(),
        }
    }

    /// A value as the history and the comparison of files keep it: names for ids, words for yes and no.
    pub fn shown(&self, table: &str, field: &str, v: &Value) -> String {
        match (field, v) {
            (_, Value::Null) => String::new(),
            ("signed", Value::Bool(b)) => (if *b { "signed" } else { "unsigned" }).into(),
            ("cancelled", Value::Bool(b)) => (if *b { "cancelled" } else { "" }).into(),
            (_, Value::Bool(b)) => (if *b { "yes" } else { "no" }).into(),
            (_, Value::String(s)) => s.clone(),
            ("member", v) if table == "share_entries" => self.member(v.as_i64().unwrap_or(0)),
            ("project", v) => self.project(v.as_i64().unwrap_or(0)).into(),
            (_, v) => v.to_string(),
        }
    }
}

/// The item a change of this row belongs to, for the history of one item.
pub fn key_of(table: &str, r: &Row) -> String {
    match table {
        "share_entries" => format!("share-{}", r.i("id")),
        "bank_txs" => format!("tx-{}", r.i("id")),
        "vouchers" => format!("voucher-{}", r.i("id")),
        "services" => format!("sign-{}", r.i("id")),
        "reported" => format!("doc-{}", r.i("id")),
        "card_payments" | "allocations" => spend_key(r.s("code")),
        "months" => "balance".into(),
        _ => String::new(),
    }
}

/// As `encodeURIComponent` writes it, since the key is part of a place.
pub fn spend_key(code: &str) -> String {
    let mut out = String::from("spend-");
    for b in code.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) { out.push(b as char) } else { out.push_str(&format!("%{b:02X}")) }
    }
    out
}

// ---------- what the screen gets ----------
/// The pairs of a row, each with the row on its other side.
pub fn links_of(c: &Connection, names: &Names, table: &str, id: i64) -> Out<Vec<Value>> {
    let found = match table {
        "share_entries" => load(c, "links", "WHERE kind = 'share' AND row = ?1 AND undone = 0 ORDER BY id", [id])?,
        "vouchers" => load(c, "links", "WHERE kind = 'book' AND row = ?1 AND undone = 0 ORDER BY id", [id])?,
        "bank_txs" => load(c, "links", "WHERE tx = ?1 AND undone = 0 ORDER BY kind DESC, id", [id])?,
        _ => vec![],
    };
    let mut out = vec![];
    for l in found {
        let (other, at) = match (table, l.s("kind")) {
            ("bank_txs", "share") => ("share_entries", l.i("row")),
            ("bank_txs", _) => ("vouchers", l.i("row")),
            _ => ("bank_txs", l.i("tx")),
        };
        let Some(r) = get(c, other, at)? else { continue };
        out.push(json!({ "id": l["id"], "tx": l["tx"], "row": l["row"], "amount": l["amount"], "by": l["by"], "why": l["why"],
            "other": { "table": other, "id": at, "label": names.label(other, &r), "date": r.s("date") } }));
    }
    Ok(out)
}

/// The row with everything the contract adds to its columns. `issue`: the item it is in.
pub fn dress(c: &Connection, names: &Names, table: &str, r: &Row, issue: Option<&str>) -> Out<Value> {
    let mut out = r.clone();
    let id = r.i("id");
    out.remove("org");
    out.remove("batch");
    let corrections = db::all(c, "SELECT field, was, now, reason, by, at FROM corrections WHERE tbl = ?1 AND row = ?2 ORDER BY id DESC LIMIT 100", (table, id), |x| {
        Ok(json!({ "field": x.get::<_, String>(0)?, "was": x.get::<_, String>(1)?, "now": x.get::<_, String>(2)?, "reason": x.get::<_, String>(3)?, "by": x.get::<_, String>(4)?, "at": x.get::<_, i64>(5)? }))
    })?;
    out.insert("table".into(), json!(table));
    out.insert("corrections".into(), json!(corrections));
    out.insert("issue".into(), json!(issue));
    out.insert("links".into(), json!(links_of(c, names, table, id)?));
    if table == "share_entries" {
        let (no, name) = names.members.get(&r.i("member")).cloned().unwrap_or_default();
        out.insert("member_no".into(), json!(no));
        out.insert("member_name".into(), json!(name));
    }
    if matches!(table, "allocations" | "services") {
        out.insert("project_name".into(), json!(names.project(r.i("project"))));
    }
    Ok(Value::Object(out))
}
