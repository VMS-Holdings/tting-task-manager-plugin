//! Members, proxies, the attendance list, items of the agenda and lines of the accounts: saving, taking away and listing them.
//! Every row goes through `clean`, from wherever it comes.
use crate::agenda;
use crate::check::Book;
use crate::matching::plain;
use crate::rules;
use crate::store::{self, Cols, Meeting, Undo, maybe, number, sql, yes};
use crate::util::{Ctx, date, flag, id, ids, int, long, name, one_of, over, text, time};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::rusqlite::types::Value as Sql;
use plugin_kit::serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};

pub const MEMBERS_TOP: usize = 10_000;
const RECORDS_TOP: usize = 20_000;
const ITEMS_TOP: usize = 200;
pub const ACCOUNTS_TOP: usize = 500;
/// What an amount may be, in won. Above it a screen could no longer hold the number exactly.
pub const AMOUNT_TOP: i64 = 1_000_000_000_000_000;
const VOTES_TOP: i64 = 1_000_000;
const PAGE: usize = 100;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    Member,
    Proxy,
    Attend,
    Item,
    Account,
}

impl What {
    pub fn of(v: &Value) -> Out<Self> {
        Ok(match v.as_str() {
            Some("member") => What::Member,
            Some("proxy") => What::Proxy,
            Some("attend") => What::Attend,
            Some("item") => What::Item,
            Some("account") => What::Account,
            _ => return Err(user("error.kind")),
        })
    }

    pub fn table(self) -> &'static str {
        match self {
            What::Member => "members",
            What::Proxy => "proxies",
            What::Attend => "attends",
            What::Item => "items",
            What::Account => "accounts",
        }
    }

    fn top(self) -> usize {
        match self {
            What::Member => MEMBERS_TOP,
            What::Item => ITEMS_TOP,
            What::Account => ACCOUNTS_TOP,
            _ => RECORDS_TOP,
        }
    }

    /// The columns that say who a record is about. What was settled about it ends when one of them changes.
    fn who(self) -> &'static [&'static str] {
        match self {
            What::Member => &["status"],
            What::Proxy => &["principal", "principal_no", "holder", "holder_no"],
            What::Attend => &["name", "no", "how", "role"],
            _ => &[],
        }
    }

    fn target(self) -> &'static str {
        match self {
            What::Member => "member",
            What::Proxy => "proxy",
            _ => "attend",
        }
    }
}

fn clean_member(m: &Meeting, row: &Value) -> Out<Cols> {
    let (joined, left) = (date(row, "joined")?, date(row, "left")?);
    if joined.as_ref().zip(left.as_ref()).is_some_and(|(j, l)| l < j) {
        return Err(user("error.left_early"));
    }
    let role = one_of(row, "role", &["", "chair", "director", "auditor"], "")?;
    if m.board() && role.is_empty() {
        return Err(user("error.role"));
    }
    Ok(vec![
        ("no", sql(&text(row, "no", 30)?)),
        ("name", sql(&name(row, "name")?)),
        ("kind", sql(one_of(row, "kind", &["person", "group"], "person")?)),
        ("rep", sql(&text(row, "rep", 100)?)),
        ("contact", sql(&text(row, "contact", 100)?)),
        ("joined", maybe(&joined)),
        ("left_on", maybe(&left)),
        ("status", sql(one_of(row, "status", &["ok", "pending"], "ok")?)),
        ("role", sql(role)),
    ])
}

fn clean_proxy(row: &Value) -> Out<Cols> {
    let (principal, holder) = (text(row, "principal", 100)?, text(row, "holder", 100)?);
    if principal.is_empty() || holder.is_empty() {
        return Err(user("error.both_names"));
    }
    let revoked = flag(row, "revoked")?;
    let revoked_on = date(row, "revoked_on")?;
    Ok(vec![
        ("principal", sql(&principal)),
        ("principal_no", sql(&text(row, "principal_no", 30)?)),
        ("holder", sql(&holder)),
        ("holder_no", sql(&text(row, "holder_no", 30)?)),
        ("relation", sql(one_of(row, "relation", &["member", "family", "unknown"], "unknown")?)),
        ("paper", yes(flag(row, "paper")?)),
        ("given_date", maybe(&date(row, "given_date")?)),
        ("given_time", maybe(&time(row, "given_time")?)),
        ("revoked", yes(revoked)),
        ("revoked_on", maybe(&revoked_on.filter(|_| revoked))),
        ("memo", sql(&long(row, "memo", 500)?)),
    ])
}

fn clean_attend(row: &Value) -> Out<Cols> {
    Ok(vec![
        ("name", sql(&name(row, "name")?)),
        ("no", sql(&text(row, "no", 30)?)),
        ("how", sql(one_of(row, "how", &["direct", "proxy"], "direct")?)),
        ("role", sql(one_of(row, "role", &["member", "guest"], "member")?)),
        ("memo", sql(&long(row, "memo", 500)?)),
    ])
}

fn clean_account(row: &Value) -> Out<Cols> {
    let side = one_of(row, "side", &["before", "after"], "after")?;
    let amount = int(row, "amount").ok().flatten().filter(|n| n.abs() <= AMOUNT_TOP).ok_or_else(|| user("error.amount"))?;
    Ok(vec![("side", sql(side)), ("section", sql(&text(row, "section", 100)?)), ("item", sql(&name(row, "item")?)), ("amount", Sql::Integer(amount))])
}

fn clean_item(c: &Connection, m: &Meeting, row: &Value) -> Out<Cols> {
    let kind = one_of(row, "kind", &["report", "vote", "discuss", "other"], "vote")?;
    let votes = kind == "vote";
    let count = |key: &str| if votes { int(row, key).ok().filter(|n| n.is_none_or(|n| (0..=VOTES_TOP).contains(&n))).ok_or_else(|| user("error.votes")) } else { Ok(None) };
    let there: HashSet<i64> = db::all(c, "SELECT id FROM members WHERE meeting = ?1", [m.id], |r| r.get(0))?.into_iter().collect();
    // The list of the screen holds people, a tool sends ids.
    let mut excluded = ids(row, "excluded");
    excluded.extend(row["excluded"].as_array().into_iter().flatten().filter_map(|e| e["id"].as_i64()));
    excluded.retain(|e| votes && there.contains(e));
    Ok(vec![
        ("title", sql(&name(row, "title")?)),
        ("kind", sql(kind)),
        ("rule", sql(&rules::item_rule(&row["rule"])?.to_string())),
        ("detail", sql(&long(row, "detail", 5000)?)),
        ("memo", sql(&long(row, "memo", 20_000)?)),
        ("yes", number(count("yes")?)),
        ("no", number(count("no_")?)),
        ("abstain", number(count("abstain")?)),
        ("excluded", sql(&json!(excluded).to_string())),
        ("excluded_why", sql(&if votes { long(row, "excluded_why", 500)? } else { String::new() })),
        ("attach", sql(&agenda::clean_attach(c, m, &row["attach"])?.to_string())),
    ])
}

pub fn clean(c: &Connection, m: &Meeting, what: What, row: &Value) -> Out<Cols> {
    match what {
        What::Member => clean_member(m, row),
        What::Proxy => clean_proxy(row),
        What::Attend => clean_attend(row),
        What::Account => clean_account(row),
        What::Item => clean_item(c, m, row),
    }
}

fn col<'a>(cols: &'a Cols, key: &str) -> &'a str {
    match cols.iter().find(|x| x.0 == key) {
        Some((_, Sql::Text(s))) => s,
        _ => "",
    }
}

/// The row as the screen has it, or null.
fn now(ctx: &Ctx, c: &Connection, m: &Meeting, what: What, of: i64) -> Rpc {
    Ok(match what {
        What::Member => {
            let book = Book::of(c, m.clone())?;
            book.member(of).map(|i| book.members[i].json(book.out.votes[i]))
        }
        What::Proxy => store::proxies(c, m.id)?.iter().find(|p| p.id == of).map(|p| p.json()),
        What::Attend => store::attends(c, m.id)?.iter().find(|a| a.id == of).map(|a| a.json()),
        What::Account => store::accounts(c, m.id)?.iter().find(|a| a.id == of).map(|a| a.json()),
        What::Item => agenda::list(ctx, c, m.id)?["items"].as_array().into_iter().flatten().find(|i| i["id"] == of).cloned(),
    }
    .unwrap_or(Value::Null))
}

fn next_pos(c: &Connection, table: &str, meeting: i64) -> Out<i64> {
    Ok(db::count(c, &format!("SELECT coalesce(max(pos), 0) + 1 FROM {table} WHERE meeting = ?1"), [meeting])?)
}

fn how_many(c: &Connection, what: What, meeting: i64, side: &str) -> Out<usize> {
    let more = if what == What::Account { "AND side = ?2" } else { "AND ?2 = ?2" };
    Ok(db::count(c, &format!("SELECT count(*) FROM {} WHERE meeting = ?1 {more}", what.table()), (meeting, side))? as usize)
}

fn add(c: &Connection, undo: &mut Undo, m: &Meeting, what: What, mut cols: Cols, pos: Option<i64>) -> Out<i64> {
    cols.push(("meeting", Sql::Integer(m.id)));
    if matches!(what, What::Item | What::Account) {
        cols.push(("pos", Sql::Integer(pos.map_or_else(|| next_pos(c, what.table(), m.id), Ok)?)));
    }
    undo.insert(what.table(), &cols)
}

fn change(undo: &mut Undo, what: What, of: i64, old: &Value, mut cols: Cols) -> Out<()> {
    let same = what.who().iter().all(|k| old[*k].as_str().unwrap_or_default() == col(&cols, k));
    if !same {
        undo.forget(what.target(), of)?;
    }
    cols.push(("v", Sql::Integer(old["v"].as_i64().unwrap_or(0) + 1)));
    undo.update(what.table(), of, &cols)
}

pub fn save(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let what = What::of(&args["what"])?;
    let m = store::draft(c, id(args, "meeting")?)?;
    let of = args["id"].as_i64();
    let old = match of {
        Some(of) => now(ctx, c, &m, what, of)?,
        None => Value::Null,
    };
    if of.is_some() && (old.is_null() || args["v"].as_i64().is_some_and(|v| old["v"] != v)) {
        return Ok(json!({ "conflict": { "now": old } }));
    }
    let row = over(&old, &args["row"]);
    let cols = clean(c, &m, what, &row)?;
    if what == What::Member && !col(&cols, "no").is_empty() {
        let taken = db::count(c, "SELECT count(*) FROM members WHERE meeting = ?1 AND no = ?2 AND id <> ?3", (m.id, col(&cols, "no"), of.unwrap_or(0)))?;
        if taken > 0 {
            return Err(user("error.no_double"));
        }
    }
    if of.is_none() && how_many(c, what, m.id, col(&cols, "side"))? >= what.top() {
        return Err(user("error.too_many"));
    }
    let mut undo = Undo::new(c, m.id);
    let saved = match of {
        Some(of) => {
            change(&mut undo, what, of, &old, cols)?;
            of
        }
        None => add(c, &mut undo, &m, what, cols, None)?,
    };
    if what == What::Item {
        agenda::hold_votes(ctx, c, m.id, &[saved])?;
    }
    Ok(json!({ "id": saved, "undo": undo.done()? }))
}

/// Which of `ids` are not rows of this list of the meeting.
pub fn missing(c: &Connection, meeting: i64, what: &str, ids: &[i64]) -> Out<Vec<i64>> {
    let what = What::of(&json!(what))?;
    let mut out = vec![];
    for of in ids {
        if db::count(c, &format!("SELECT count(*) FROM {} WHERE id = ?1 AND meeting = ?2", what.table()), (of, meeting))? == 0 {
            out.push(*of);
        }
    }
    Ok(out)
}

pub fn remove(c: &Connection, args: &Value) -> Rpc {
    let what = What::of(&args["what"])?;
    let m = store::draft(c, id(args, "meeting")?)?;
    let mut undo = Undo::new(c, m.id);
    let mut n = 0;
    for of in ids(args, "ids") {
        if db::count(c, &format!("SELECT count(*) FROM {} WHERE id = ?1 AND meeting = ?2", what.table()), (of, m.id))? == 0 {
            continue;
        }
        if !what.who().is_empty() {
            undo.forget(what.target(), of)?;
        }
        undo.delete(what.table(), of)?;
        n += 1;
    }
    if n == 0 {
        return Err(user("error.gone"));
    }
    Ok(json!({ "n": n, "undo": undo.done()? }))
}

/// How a member of one list is found in another: by the number, or without one by name and day of joining.
pub fn same_person(no: &str, name: &str, joined: &str) -> String {
    if no.is_empty() { format!("n:{}:{joined}", plain(name)) } else { format!("#{no}") }
}

/// Puts many rows in at once. `replace` is for the roster and one side of the accounts: a member that is in both keeps its id, so that
/// what was settled about it stays. Another name under the number is another person, with a new id.
pub fn put(c: &Connection, m: &Meeting, what: What, rows: &[Value], replace: bool) -> Rpc {
    if rows.is_empty() {
        return Err(user("error.nothing"));
    }
    if rows.len() > what.top() {
        return Err(user("error.too_many"));
    }
    let clean = rows.iter().map(|r| clean(c, m, what, r)).collect::<Out<Vec<Cols>>>()?;
    let mut undo = Undo::new(c, m.id);
    let mut n = 0;
    if what == What::Member {
        let old = store::members(c, m.id)?;
        // Without numbers, several can have the same name.
        let mut known: HashMap<String, VecDeque<usize>> = HashMap::new();
        for (i, o) in old.iter().enumerate() {
            known.entry(same_person(&o.no, &o.name, o.joined.as_deref().unwrap_or_default())).or_default().push_back(i);
        }
        let keys: Vec<String> = clean.iter().map(|x| same_person(col(x, "no"), col(x, "name"), col(x, "joined"))).collect();
        let mut seen = HashSet::new();
        for (key, x) in keys.iter().zip(&clean) {
            if !seen.insert(key.as_str()) && !col(x, "no").is_empty() {
                return Err(user("error.no_double"));
            }
        }
        let found: Vec<Option<usize>> = keys.iter().map(|k| known.get_mut(k)?.pop_front()).collect();
        let stays: HashSet<usize> = found.iter().zip(&clean).filter_map(|(i, x)| i.filter(|i| plain(&old[*i].name) == plain(col(x, "name")))).collect();
        let taken: HashSet<usize> = found.iter().flatten().copied().collect();
        let mut count = old.len();
        for (i, o) in old.iter().enumerate().filter(|(i, _)| !stays.contains(i) && (replace || taken.contains(i))) {
            if taken.contains(&i) {
                undo.forget_choices_of(o.id)?;
            }
            undo.forget("member", o.id)?;
            undo.delete("members", o.id)?;
            count -= 1;
        }
        for (at, cols) in found.into_iter().zip(clean) {
            match at.filter(|i| stays.contains(i)).map(|i| &old[i]) {
                Some(o) => {
                    let was = o.json(false);
                    let same = ["no", "name", "kind", "rep", "contact", "joined", "status", "role"].iter().all(|k| was[*k].as_str().unwrap_or_default() == col(&cols, k)) && o.left.as_deref().unwrap_or_default() == col(&cols, "left_on");
                    if !same {
                        change(&mut undo, what, o.id, &was, cols)?;
                    }
                    n += usize::from(!same || replace);
                }
                None => {
                    add(c, &mut undo, m, what, cols, None)?;
                    (n, count) = (n + 1, count + 1);
                }
            }
        }
        if count > MEMBERS_TOP {
            return Err(user("error.too_many"));
        }
    } else {
        let sides: HashSet<String> = clean.iter().map(|x| col(x, "side").to_string()).collect();
        if replace {
            if what != What::Account {
                return Err(user("error.kind"));
            }
            for a in store::accounts(c, m.id)?.iter().filter(|a| sides.contains(if a.before { "before" } else { "after" })) {
                undo.delete("accounts", a.id)?;
            }
        }
        let first = if what == What::Account || what == What::Item { next_pos(c, what.table(), m.id)? } else { 0 };
        for (pos, cols) in (first..).zip(clean) {
            add(c, &mut undo, m, what, cols, Some(pos))?;
            n += 1;
        }
        for side in sides {
            if how_many(c, what, m.id, &side)? > what.top() {
                return Err(user("error.too_many"));
            }
        }
    }
    Ok(json!({ "n": n, "undo": undo.done()? }))
}

pub fn import_save(c: &Connection, args: &Value) -> Rpc {
    let what = What::of(&args["what"])?;
    if what == What::Item {
        return Err(user("error.kind"));
    }
    let m = store::draft(c, id(args, "meeting")?)?;
    let replace = one_of(args, "mode", &["add", "replace"], "add")? == "replace";
    let mut rows: Vec<Value> = args["rows"].as_array().cloned().unwrap_or_default();
    if let (What::Account, Some(side)) = (what, args["side"].as_str()) {
        for r in rows.iter_mut().filter(|r| r.is_object()) {
            r["side"] = json!(side);
        }
    }
    put(c, &m, what, &rows, replace)
}

/// The roster of another meeting. Who is on this one already stays as they are.
pub fn copy(c: &Connection, args: &Value) -> Rpc {
    let m = store::draft(c, id(args, "meeting")?)?;
    let from = store::meeting(c, id(args, "from")?)?;
    let have: HashSet<String> = store::members(c, m.id)?.iter().map(|o| same_person(&o.no, &o.name, o.joined.as_deref().unwrap_or_default())).collect();
    let all = store::members(c, from.id)?;
    let fits = |o: &&store::Member| !m.board() || !o.role.is_empty();
    let rows: Vec<Value> = all.iter().filter(fits).filter(|o| !have.contains(&same_person(&o.no, &o.name, o.joined.as_deref().unwrap_or_default()))).map(|o| o.json(false)).collect();
    if rows.is_empty() {
        return Err(user(if all.is_empty() || all.iter().any(|o| fits(&o)) { "error.nothing" } else { "error.role" }));
    }
    put(c, &m, What::Member, &rows, false)
}

/// The roster, searched, narrowed down and sorted, a hundred at a time.
pub fn members(c: &Connection, args: &Value) -> Rpc {
    let book = Book::load(c, id(args, "meeting")?)?;
    let q = plain(args["q"].as_str().unwrap_or_default());
    let is = |key: &str, word: &str| args[key].as_str().is_none_or(|s| matches!(s, "" | "all") || s == word);
    let vote = match &args["vote"] {
        Value::Bool(b) => Some(*b),
        Value::String(s) if matches!(s.as_str(), "yes" | "true" | "1") => Some(true),
        Value::String(s) if matches!(s.as_str(), "no" | "false" | "0") => Some(false),
        _ => None,
    };
    let mut found: Vec<usize> = (0..book.members.len())
        .filter(|i| {
            let m = &book.members[*i];
            is("status", if m.pending { "pending" } else { "ok" })
                && is("kind", if m.group { "group" } else { "person" })
                && vote.is_none_or(|v| v == book.out.votes[*i])
                && (q.is_empty() || [&m.name, &m.no, &m.rep, &m.contact].iter().any(|s| plain(s).contains(&q)))
        })
        .collect();
    let by_no = |i: &usize| {
        let no = &book.members[*i].no;
        (no.is_empty(), no.parse::<u64>().unwrap_or(u64::MAX), no.clone())
    };
    match args["sort"].as_str() {
        Some("name") => found.sort_by_cached_key(|i| (book.members[*i].name.clone(), by_no(i))),
        Some("joined") => found.sort_by_cached_key(|i| (book.members[*i].joined.clone().unwrap_or("9999".into()), by_no(i))),
        _ => found.sort_by_cached_key(by_no),
    }
    let pages = found.len().div_ceil(PAGE).max(1);
    let page = args["page"].as_u64().unwrap_or(1).clamp(1, pages as u64) as usize;
    let rows: Vec<Value> = found.iter().skip((page - 1) * PAGE).take(PAGE).map(|i| book.members[*i].json(book.out.votes[*i])).collect();
    Ok(json!({ "rows": rows, "total": found.len(), "all": book.members.len(), "voters": book.out.tally.voters, "page": page, "pages": pages }))
}
