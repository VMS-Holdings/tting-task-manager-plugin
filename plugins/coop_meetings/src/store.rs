//! The rows of a meeting, read whole, and changes that can be taken back.
use crate::rules::{COOP, Rules};
use crate::util::json as parse;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::types::{Value as Sql, ValueRef};
use plugin_kit::rusqlite::{Connection, params_from_iter};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{db, now_ms, unique};
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};

const DAY_MS: i64 = 86_400_000;
/// Every table with rows of a meeting.
pub const OF_MEETING: [&str; 9] = ["members", "proxies", "attends", "items", "accounts", "paragraphs", "decisions", "signers", "confirms"];

#[derive(Clone, Debug)]
pub struct Meeting {
    pub id: i64,
    pub kind: String,
    pub name: String,
    pub date: Option<String>,
    pub time: Option<String>,
    pub place: String,
    pub base: Option<String>,
    pub notice: Option<String>,
    pub chair: String,
    pub clerk: String,
    pub open: bool,
    pub rules: Rules,
    pub sample: bool,
    pub done: bool,
    pub failed: bool,
    pub final_at: Option<i64>,
    pub v: i64,
}

impl Meeting {
    pub fn board(&self) -> bool {
        self.kind == "board"
    }
    pub fn takes_proxies(&self) -> bool {
        self.rules.proxy_kinds.contains(&self.kind.as_str())
    }
}

#[derive(Clone, Debug)]
pub struct Member {
    pub id: i64,
    pub no: String,
    pub name: String,
    pub group: bool,
    pub rep: String,
    pub contact: String,
    pub joined: Option<String>,
    pub left: Option<String>,
    pub pending: bool,
    pub role: String,
    pub v: i64,
}

impl Member {
    pub fn brief(&self) -> Value {
        json!({ "id": self.id, "no": self.no, "name": self.name })
    }
    pub fn json(&self, vote: bool) -> Value {
        json!({ "id": self.id, "no": self.no, "name": self.name, "kind": if self.group { "group" } else { "person" }, "rep": self.rep, "contact": self.contact,
            "joined": self.joined, "left": self.left, "status": if self.pending { "pending" } else { "ok" }, "role": self.role, "vote": vote, "v": self.v })
    }
}

#[derive(Clone, Debug)]
pub struct Proxy {
    pub id: i64,
    pub principal: String,
    pub principal_no: String,
    pub holder: String,
    pub holder_no: String,
    pub relation: String,
    pub paper: bool,
    pub given_date: Option<String>,
    pub given_time: Option<String>,
    pub revoked: bool,
    pub revoked_on: Option<String>,
    pub memo: String,
    pub v: i64,
}

impl Proxy {
    pub fn json(&self) -> Value {
        json!({ "id": self.id, "principal": self.principal, "principal_no": self.principal_no, "holder": self.holder, "holder_no": self.holder_no, "relation": self.relation,
            "paper": self.paper, "given_date": self.given_date, "given_time": self.given_time, "revoked": self.revoked, "revoked_on": self.revoked_on, "memo": self.memo, "v": self.v })
    }
}

#[derive(Clone, Debug)]
pub struct Attend {
    pub id: i64,
    pub name: String,
    pub no: String,
    /// Came for someone else.
    pub proxy: bool,
    pub guest: bool,
    pub memo: String,
    pub v: i64,
}

impl Attend {
    pub fn json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "no": self.no, "how": if self.proxy { "proxy" } else { "direct" }, "role": if self.guest { "guest" } else { "member" }, "memo": self.memo, "v": self.v })
    }
}

/// What a person settled about one record.
#[derive(Clone, Debug, Default)]
pub struct Decision {
    pub target: String,
    pub of: i64,
    pub choice: String,
    pub member: Option<i64>,
    /// The holder is another person than the one with the same name on other proxies. Stays when more is settled later.
    pub other: bool,
    pub reasons: Vec<String>,
    pub memo: String,
    pub at: i64,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub id: i64,
    pub title: String,
    pub kind: String,
    pub rule: Value,
    pub detail: String,
    pub memo: String,
    pub yes: Option<i64>,
    pub no: Option<i64>,
    pub abstain: Option<i64>,
    pub excluded: Vec<i64>,
    pub excluded_why: String,
    pub attach: Vec<Value>,
    pub v: i64,
}

#[derive(Clone, Debug)]
pub struct Acc {
    pub id: i64,
    pub before: bool,
    pub section: String,
    pub item: String,
    pub amount: i64,
    pub pair: Option<i64>,
    pub v: i64,
}

impl Acc {
    pub fn json(&self) -> Value {
        json!({ "id": self.id, "side": if self.before { "before" } else { "after" }, "section": self.section, "item": self.item, "amount": self.amount, "v": self.v })
    }
}

#[derive(Clone, Debug)]
pub struct Paragraph {
    pub key: String,
    pub after: Option<String>,
    pub text: Option<String>,
    pub ai: bool,
    pub skip: bool,
}

#[derive(Clone, Debug)]
pub struct Signer {
    pub id: i64,
    pub member: Option<i64>,
    pub name: String,
    pub role: String,
    pub signed: bool,
    pub signed_on: Option<String>,
}

// ---------- reading ----------
pub const MEETING: &str = "SELECT id, kind, name, date, time, place, base_date, notice_date, chair, clerk, open, rules, sample, final, failed, final_at, v FROM meetings";

pub fn meetings(c: &Connection, tail: &str, id: i64) -> Out<Vec<Meeting>> {
    // Every statement names ?1, so that one function serves them all.
    let found = db::all(c, &format!("{MEETING} WHERE (?1 = 0 OR id = ?1) {tail}"), [id], |r| {
        let rules: String = r.get(11)?;
        Ok(Meeting {
            id: r.get(0)?,
            kind: r.get(1)?,
            name: r.get(2)?,
            date: r.get(3)?,
            time: r.get(4)?,
            place: r.get(5)?,
            base: r.get(6)?,
            notice: r.get(7)?,
            chair: r.get(8)?,
            clerk: r.get(9)?,
            open: r.get(10)?,
            rules: Rules::default().with(&parse(&rules)).unwrap_or_default(),
            sample: r.get(12)?,
            done: r.get(13)?,
            failed: r.get(14)?,
            final_at: r.get(15)?,
            v: r.get(16)?,
        })
    })?;
    Ok(found)
}

pub fn meeting(c: &Connection, id: i64) -> Out<Meeting> {
    if id == 0 {
        return Err(user("error.gone"));
    }
    meetings(c, "", id)?.pop().ok_or_else(|| user("error.gone"))
}

/// A meeting whose records may change.
pub fn draft(c: &Connection, id: i64) -> Out<Meeting> {
    let m = meeting(c, id)?;
    if m.done { Err(user("error.final")) } else { Ok(m) }
}

pub fn members(c: &Connection, meeting: i64) -> Out<Vec<Member>> {
    let all = db::all(c, "SELECT id, no, name, kind, rep, contact, joined, left_on, status, role, v FROM members WHERE meeting = ?1 ORDER BY id", [meeting], |r| {
        Ok(Member {
            id: r.get(0)?,
            no: r.get(1)?,
            name: r.get(2)?,
            group: r.get::<_, String>(3)? == "group",
            rep: r.get(4)?,
            contact: r.get(5)?,
            joined: r.get(6)?,
            left: r.get(7)?,
            pending: r.get::<_, String>(8)? == "pending",
            role: r.get(9)?,
            v: r.get(10)?,
        })
    })?;
    Ok(all)
}

pub fn proxies(c: &Connection, meeting: i64) -> Out<Vec<Proxy>> {
    let sql = "SELECT id, principal, principal_no, holder, holder_no, relation, paper, given_date, given_time, revoked, revoked_on, memo, v FROM proxies WHERE meeting = ?1 ORDER BY id";
    let all = db::all(c, sql, [meeting], |r| {
        Ok(Proxy {
            id: r.get(0)?,
            principal: r.get(1)?,
            principal_no: r.get(2)?,
            holder: r.get(3)?,
            holder_no: r.get(4)?,
            relation: r.get(5)?,
            paper: r.get(6)?,
            given_date: r.get(7)?,
            given_time: r.get(8)?,
            revoked: r.get(9)?,
            revoked_on: r.get(10)?,
            memo: r.get(11)?,
            v: r.get(12)?,
        })
    })?;
    Ok(all)
}

pub fn attends(c: &Connection, meeting: i64) -> Out<Vec<Attend>> {
    let all = db::all(c, "SELECT id, name, no, how, role, memo, v FROM attends WHERE meeting = ?1 ORDER BY id", [meeting], |r| {
        Ok(Attend { id: r.get(0)?, name: r.get(1)?, no: r.get(2)?, proxy: r.get::<_, String>(3)? == "proxy", guest: r.get::<_, String>(4)? == "guest", memo: r.get(5)?, v: r.get(6)? })
    })?;
    Ok(all)
}

/// `reasons` holds `{ seen: [reason], other: bool }`.
pub fn decisions(c: &Connection, meeting: i64) -> Out<Vec<Decision>> {
    let all = db::all(c, "SELECT target, of_id, choice, member, reasons, memo, at FROM decisions WHERE meeting = ?1 ORDER BY at, id", [meeting], |r| {
        let kept = parse(&r.get::<_, String>(4)?);
        let reasons = kept["seen"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
        Ok(Decision { target: r.get(0)?, of: r.get(1)?, choice: r.get(2)?, member: r.get(3)?, other: kept["other"] == true, reasons, memo: r.get(5)?, at: r.get(6)? })
    })?;
    Ok(all)
}

pub fn items(c: &Connection, meeting: i64) -> Out<Vec<Item>> {
    let sql = "SELECT id, title, kind, rule, detail, memo, yes, no, abstain, excluded, excluded_why, attach, v FROM items WHERE meeting = ?1 ORDER BY pos, id";
    let all = db::all(c, sql, [meeting], |r| {
        let text = |i: usize| r.get::<_, String>(i).map(|s| parse(&s));
        Ok(Item {
            id: r.get(0)?,
            title: r.get(1)?,
            kind: r.get(2)?,
            rule: text(3)?,
            detail: r.get(4)?,
            memo: r.get(5)?,
            yes: r.get(6)?,
            no: r.get(7)?,
            abstain: r.get(8)?,
            excluded: text(9)?.as_array().into_iter().flatten().filter_map(Value::as_i64).collect(),
            excluded_why: r.get(10)?,
            attach: text(11)?.as_array().cloned().unwrap_or_default(),
            v: r.get(12)?,
        })
    })?;
    Ok(all)
}

pub fn accounts(c: &Connection, meeting: i64) -> Out<Vec<Acc>> {
    let all = db::all(c, "SELECT id, side, section, item, amount, pair, v FROM accounts WHERE meeting = ?1 ORDER BY pos, id", [meeting], |r| {
        Ok(Acc { id: r.get(0)?, before: r.get::<_, String>(1)? == "before", section: r.get(2)?, item: r.get(3)?, amount: r.get(4)?, pair: r.get(5)?, v: r.get(6)? })
    })?;
    Ok(all)
}

pub fn paragraphs(c: &Connection, meeting: i64) -> Out<Vec<Paragraph>> {
    let all = db::all(c, "SELECT key, after_key, text, by, skip FROM paragraphs WHERE meeting = ?1 ORDER BY id", [meeting], |r| {
        Ok(Paragraph { key: r.get(0)?, after: r.get(1)?, text: r.get(2)?, ai: r.get::<_, String>(3)? == "ai", skip: r.get(4)? })
    })?;
    Ok(all)
}

pub fn signers(c: &Connection, meeting: i64) -> Out<Vec<Signer>> {
    let all = db::all(c, "SELECT id, member, name, role, signed, signed_on FROM signers WHERE meeting = ?1 ORDER BY role <> 'chair', id", [meeting], |r| {
        Ok(Signer { id: r.get(0)?, member: r.get(1)?, name: r.get(2)?, role: r.get(3)?, signed: r.get(4)?, signed_on: r.get(5)? })
    })?;
    Ok(all)
}

pub fn put_coop(c: &Connection, value: &Value) -> Out<()> {
    Ok(db::put_setting(c, COOP, value)?)
}

// ---------- writing ----------
pub type Cols = Vec<(&'static str, Sql)>;

pub fn sql(s: &str) -> Sql {
    Sql::Text(s.into())
}
pub fn maybe(s: &Option<String>) -> Sql {
    s.as_ref().map_or(Sql::Null, |s| Sql::Text(s.clone()))
}
pub fn number(n: Option<i64>) -> Sql {
    n.map_or(Sql::Null, Sql::Integer)
}
pub fn yes(b: bool) -> Sql {
    Sql::Integer(b.into())
}

/// A new row takes an id no table has given yet, so that the id of one kind of row is never the id of another.
pub fn insert<K: AsRef<str>>(c: &Connection, table: &str, cols: &[(K, Sql)]) -> Out<i64> {
    let mut names: Vec<&str> = cols.iter().map(|x| x.0.as_ref()).collect();
    let mut marks: Vec<String> = (1..=cols.len()).map(|n| format!("?{n}")).collect();
    if !names.contains(&"id") {
        names.push("id");
        marks.push("(SELECT coalesce(max(seq), 0) + 1 FROM sqlite_sequence)".into());
    }
    c.prepare_cached(&format!("INSERT INTO {table} ({}) VALUES ({})", names.join(", "), marks.join(", ")))?.execute(params_from_iter(cols.iter().map(|x| &x.1)))?;
    Ok(c.last_insert_rowid())
}

pub fn update(c: &Connection, table: &str, id: i64, cols: &[(&str, Sql)]) -> Out<()> {
    let sets: Vec<String> = cols.iter().enumerate().map(|(i, x)| format!("{} = ?{}", x.0, i + 2)).collect();
    let values = std::iter::once(Sql::Integer(id)).chain(cols.iter().map(|x| x.1.clone()));
    c.prepare_cached(&format!("UPDATE {table} SET {} WHERE id = ?1", sets.join(", ")))?.execute(params_from_iter(values))?;
    Ok(())
}

pub fn delete(c: &Connection, table: &str, id: i64) -> Out<()> {
    c.prepare_cached(&format!("DELETE FROM {table} WHERE id = ?1"))?.execute([id])?;
    Ok(())
}

fn whole_row(c: &Connection, table: &str, id: i64) -> Out<Value> {
    let mut st = c.prepare_cached(&format!("SELECT * FROM {table} WHERE id = ?1"))?;
    let names: Vec<String> = st.column_names().map(|n| n.to_string()).collect();
    let mut rows = st.query([id])?;
    let Some(r) = rows.next()? else { return Ok(Value::Null) };
    let mut out = Map::new();
    for (i, name) in names.into_iter().enumerate() {
        let v = match r.get_ref(i)? {
            ValueRef::Integer(n) => json!(n),
            ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
            _ => Value::Null,
        };
        out.insert(name, v);
    }
    Ok(Value::Object(out))
}

/// What a row says, without its place among the others. Undoing must not throw away what was changed since.
fn mark(row: &Value) -> String {
    let mut h = DefaultHasher::new();
    for (k, v) in row.as_object().into_iter().flatten().filter(|x| x.0 != "pos") {
        (k, v.to_string()).hash(&mut h);
    }
    format!("{:x}", h.finish())
}

/// The rows a change touches, as they were before it.
pub struct Undo<'a> {
    c: &'a Connection,
    meeting: i64,
    rows: Vec<Value>,
}

impl<'a> Undo<'a> {
    pub fn new(c: &'a Connection, meeting: i64) -> Self {
        Undo { c, meeting, rows: vec![] }
    }

    /// Before a row changes or goes.
    pub fn keep(&mut self, table: &str, id: i64) -> Out<()> {
        let row = whole_row(self.c, table, id)?;
        self.rows.push(json!({ "table": table, "id": id, "row": row }));
        Ok(())
    }

    pub fn insert(&mut self, table: &str, cols: &[(&str, Sql)]) -> Out<i64> {
        let id = insert(self.c, table, cols)?;
        self.rows.push(json!({ "table": table, "id": id, "row": null }));
        Ok(id)
    }

    pub fn update(&mut self, table: &str, id: i64, cols: &[(&str, Sql)]) -> Out<()> {
        self.keep(table, id)?;
        update(self.c, table, id, cols)
    }

    pub fn delete(&mut self, table: &str, id: i64) -> Out<()> {
        self.keep(table, id)?;
        delete(self.c, table, id)
    }

    /// Takes away what was settled about a record.
    pub fn forget(&mut self, target: &str, of: i64) -> Out<()> {
        let found = db::one(self.c, "SELECT id FROM decisions WHERE target = ?1 AND of_id = ?2", (target, of), |r| r.get(0))?;
        if let Some(id) = found { self.delete("decisions", id) } else { Ok(()) }
    }

    /// Takes away the choices of this member for proxies and lines of the attendance list.
    pub fn forget_choices_of(&mut self, member: i64) -> Out<()> {
        for id in db::all(self.c, "SELECT id FROM decisions WHERE member = ?1 AND target <> 'member'", [member], |r| r.get(0))? {
            self.delete("decisions", id)?;
        }
        Ok(())
    }

    /// Ends the change: what `undo` is called with.
    pub fn done(mut self) -> Out<String> {
        for one in &mut self.rows {
            let now = whole_row(self.c, one["table"].as_str().unwrap_or_default(), one["id"].as_i64().unwrap_or(0))?;
            one["then"] = json!(mark(&now));
        }
        let (id, now) = (unique(), now_ms());
        self.c.execute("DELETE FROM undo WHERE at < ?1", [now - DAY_MS])?;
        self.c.execute("INSERT INTO undo (id, meeting, rows, at) VALUES (?1, ?2, ?3, ?4)", (&id, self.meeting, Value::Array(self.rows).to_string(), now))?;
        db::bump(self.c)?;
        Ok(id)
    }
}

pub fn undo(c: &Connection, id: &str) -> Rpc {
    let gone = || user("error.undo_gone");
    let (of, rows, at) = db::one(c, "SELECT meeting, rows, at FROM undo WHERE id = ?1", [id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?.ok_or_else(gone)?;
    if at < now_ms() - DAY_MS {
        return Err(gone());
    }
    draft(c, of)?;
    let rows = parse(&rows).as_array().cloned().ok_or_else(gone)?;
    // All go before any comes back: two rows may have swapped a number that only one can have. When a row changed twice, what
    // was kept first is what it was at the very beginning.
    let mut back: BTreeMap<(&str, i64), (&Value, i64)> = BTreeMap::new();
    for one in rows.iter().rev() {
        let table = OF_MEETING.iter().find(|t| one["table"] == **t).ok_or_else(gone)?;
        let id = one["id"].as_i64().ok_or_else(gone)?;
        // One that changed twice is gone already when it comes up again.
        let v = if back.contains_key(&(*table, id)) {
            0
        } else {
            let now = whole_row(c, table, id)?;
            if one["then"] != mark(&now) {
                return Err(gone());
            }
            delete(c, table, id)?;
            now["v"].as_i64().unwrap_or(0)
        };
        let kept = back.entry((table, id)).or_insert((&Value::Null, v));
        kept.0 = &one["row"];
    }
    for ((table, _), (row, v)) in &back {
        let cols: Vec<(String, Sql)> = row
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, x)| {
                let x = match x {
                    // Never a number the row had before: an editor that is still open has to notice.
                    Value::Number(n) if k == "v" => Sql::Integer(n.as_i64().unwrap_or(0).max(*v) + 1),
                    Value::Number(n) => number(n.as_i64()),
                    Value::String(s) => sql(s),
                    _ => Sql::Null,
                };
                (k.clone(), x)
            })
            .collect();
        if !cols.is_empty() {
            insert(c, table, &cols).map_err(|_| gone())?;
        }
    }
    c.execute("DELETE FROM undo WHERE id = ?1", [id])?;
    db::bump(c)?;
    Ok(json!({ "n": back.len() }))
}
