//! Who signs the minutes, what a person in charge has confirmed, and making the minutes final.
use crate::agenda;
use crate::check::Book;
use crate::matching::plain;
use crate::minutes;
use crate::store::{self, Meeting, maybe, number, sql, yes};
use crate::util::{Ctx, date, flag, id, ids, one_of, text};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::rusqlite::types::Value as Sql;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{db, now_ms};
use std::collections::HashSet;

pub struct Signer {
    /// None for one that follows from the attendance and is written down when the minutes become final.
    pub id: Option<i64>,
    pub member: Option<i64>,
    pub name: String,
    pub role: &'static str,
    pub here: bool,
    pub signed: bool,
    pub on: Option<String>,
}

impl Signer {
    fn json(&self) -> Value {
        json!({ "id": self.id, "member": self.member, "name": self.name, "role": self.role, "here": self.here, "signed": self.signed, "signed_on": self.on })
    }
}

/// The chair among those who came. None when nobody or several bear the name.
fn chair(book: &Book) -> Option<i64> {
    let key = plain(&book.meeting.chair);
    let mut found = book.direct().filter(|m| !key.is_empty() && plain(&m.name) == key);
    let first = found.next()?.id;
    found.next().is_none().then_some(first)
}

/// Everyone who has to be there signs, nobody is picked.
fn derived(m: &Meeting) -> bool {
    m.board() && m.rules.sign_all
}

pub fn signers(c: &Connection, book: &Book) -> Out<Vec<Signer>> {
    let m = &book.meeting;
    let here: HashSet<i64> = book.direct().map(|x| x.id).collect();
    let kept = store::signers(c, m.id)?;
    let chaired = plain(&m.chair);
    let came = book.attends.iter().zip(&book.out.attends).any(|(a, o)| plain(&a.name) == chaired && o.0 != Some(crate::matching::State::Dropped));
    let of = |s: &store::Signer| {
        let role = ["chair", "member", "director"].into_iter().find(|r| *r == s.role).unwrap_or("member");
        Signer { id: Some(s.id), member: s.member, name: s.name.clone(), role, here: if role == "chair" { came } else { s.member.is_some_and(|x| here.contains(&x)) }, signed: s.signed, on: s.signed_on.clone() }
    };
    if m.done {
        return Ok(kept.iter().map(of).collect());
    }
    let first = chair(book);
    let mut out = vec![];
    if !m.chair.is_empty() {
        out.push(Signer { id: None, member: first, name: m.chair.clone(), role: "chair", here: came, signed: false, on: None });
    }
    if derived(m) {
        out.extend(book.direct().filter(|x| Some(x.id) != first).map(|x| Signer { id: None, member: Some(x.id), name: x.name.clone(), role: "director", here: true, signed: false, on: None }));
    } else {
        out.extend(kept.iter().filter(|s| s.role != "chair" && (s.member != first || first.is_none())).map(of));
    }
    Ok(out)
}

/// How many have to sign, the chair included.
pub fn needed(m: &Meeting, all: &[Signer]) -> i64 {
    let others = all.iter().filter(|s| s.role != "chair" && s.here).count() as i64;
    match (m.board(), m.rules.sign_all) {
        (true, true) => 1 + others,
        (true, false) => 1 + others.max(1),
        _ => 1 + m.rules.sign_members,
    }
}

fn short(m: &Meeting, all: &[Signer]) -> i64 {
    let there = all.iter().filter(|s| s.role == "chair" || s.here).count() as i64;
    (needed(m, all) - there).max(0)
}

/// Signed and all, for the lists. Before the minutes are final: how many it will take.
pub fn progress(c: &Connection, m: &Meeting) -> Out<(i64, i64)> {
    if m.done {
        return Ok(db::one(c, "SELECT coalesce(sum(signed), 0), count(*) FROM signers WHERE meeting = ?1", [m.id], |r| Ok((r.get(0)?, r.get(1)?)))?.unwrap_or_default());
    }
    if !m.board() {
        return Ok((0, 1 + m.rules.sign_members));
    }
    let book = Book::of(c, m.clone())?;
    Ok((0, needed(m, &signers(c, &book)?)))
}

// ---------- what a person confirms ----------
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Quorum,
    Sign,
}

impl Kind {
    pub fn read(args: &Value) -> Out<Self> {
        Ok(if one_of(args, "kind", &["quorum", "sign"], "quorum")? == "sign" { Kind::Sign } else { Kind::Quorum })
    }
    fn code(self) -> &'static str {
        if self == Kind::Quorum { "quorum" } else { "sign" }
    }
}

struct Confirm {
    ok: bool,
    stale: bool,
    by: Option<String>,
    at: Option<i64>,
}

impl Confirm {
    fn json(&self) -> Value {
        json!({ "ok": self.ok, "stale": self.stale, "by": self.by, "at": self.at })
    }
}

/// A meeting with all that signing depends on.
pub struct Desk<'a> {
    pub book: &'a Book,
    pub items: Vec<Value>,
    pub signers: Vec<Signer>,
    blanks: i64,
    ai: i64,
    quorum: Confirm,
    sign: Confirm,
}

fn numbers(book: &Book, items: &[Value], all: &[Signer], kind: Kind) -> String {
    if kind == Kind::Sign {
        let who: Vec<Value> = all.iter().filter(|s| s.here || s.role == "chair").map(|s| json!([s.member, s.name, s.role])).collect();
        return json!({ "chair": book.meeting.chair, "signers": who, "need": needed(&book.meeting, all) }).to_string();
    }
    let t = &book.out.tally;
    let votes: Vec<Value> = items.iter().map(|i| json!([i["id"], i["title"], i["kind"], i["rule"], i["present"], i["need"], i["yes"], i["no_"], i["abstain"], i["result"]])).collect();
    json!({ "voters": t.voters, "need": t.need, "direct": t.direct, "proxy": t.proxy, "items": votes }).to_string()
}

impl<'a> Desk<'a> {
    pub fn new(ctx: &Ctx, c: &Connection, book: &'a Book) -> Out<Self> {
        let (items, signers) = (agenda::items(ctx, c, book)?, signers(c, book)?);
        let (blanks, ai) = minutes::left(ctx, c, book, &items, &signers)?;
        let look = |kind: Kind| -> Out<Confirm> {
            let kept = db::one(c, "SELECT by_name, at, numbers FROM confirms WHERE meeting = ?1 AND kind = ?2", (book.meeting.id, kind.code()), |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))?;
            Ok(kept.map_or(Confirm { ok: false, stale: false, by: None, at: None }, |(by, at, was)| {
                let same = book.meeting.done || (book.out.tally.settled() && was == numbers(book, &items, &signers, kind));
                Confirm { ok: same, stale: !same, by: Some(by), at: Some(at) }
            }))
        };
        let (quorum, sign) = (look(Kind::Quorum)?, look(Kind::Sign)?);
        Ok(Desk { book, items, signers, blanks, ai, quorum, sign })
    }

    /// The numbers can be confirmed as they are.
    pub fn may_confirm(&self, kind: Kind) -> bool {
        let t = &self.book.out.tally;
        let failed = matches!(t.state, "unmet" | "none");
        t.settled() && (kind == Kind::Quorum || (!self.book.meeting.chair.is_empty() && (failed || short(&self.book.meeting, &self.signers) == 0)))
    }

    /// What is left before the minutes can be final: code, how many, and the step where it is done.
    pub fn todo(&self) -> Vec<(&'static str, i64, &'static str)> {
        let (m, t) = (&self.book.meeting, &self.book.out.tally);
        if m.done {
            return vec![];
        }
        let results = self.items.iter().filter(|i| matches!(i["result"].as_str(), Some("fill" | "over"))).count() as i64;
        let one = |b: bool| i64::from(b);
        let all = [
            ("base", one(t.why == Some("base")), "info"),
            ("roster", one(t.why == Some("roster")), "members"),
            ("attend", one(t.why == Some("attend")), "records"),
            ("review", t.open, "check"),
            ("unmet", one(t.settled() && matches!(t.state, "unmet" | "none")), "check"),
            ("agenda", one(self.items.is_empty()), "agenda"),
            ("results", results, "agenda"),
            ("chair", one(m.chair.is_empty()), "info"),
            ("signers", (short(m, &self.signers) - one(m.chair.is_empty())).max(0), "sign"),
            ("blanks", self.blanks, "minutes"),
            ("ai", self.ai, "minutes"),
            ("confirm_quorum", one(!self.quorum.ok), "sign"),
            ("confirm_sign", one(!self.sign.ok), "sign"),
        ];
        all.into_iter().filter(|x| x.1 > 0).collect()
    }

    pub fn can(&self, failed: bool) -> bool {
        let m = &self.book.meeting;
        if m.done {
            return false;
        }
        let left = self.todo();
        // A meeting that did not come about needs neither votes nor all who would have signed.
        if failed { left.iter().any(|x| x.0 == "unmet") && left.iter().all(|x| matches!(x.0, "unmet" | "agenda" | "results" | "signers")) } else { left.is_empty() }
    }

    pub fn confirmed(&self) -> bool {
        self.quorum.ok && self.sign.ok
    }

    pub fn json(&self) -> Value {
        let m = &self.book.meeting;
        let first = chair(self.book);
        let pool: Vec<Value> = if derived(m) { vec![] } else { self.book.direct().filter(|x| Some(x.id) != first).map(|x| x.brief()).collect() };
        let items: Vec<Value> = self.items.iter().map(|i| json!({ "id": i["id"], "title": i["title"], "no": i["no"], "need": i["need"], "present": i["present"], "result": i["result"], "rule": i["rule"] })).collect();
        json!({ "tally": self.book.tally(), "todo": self.todo().iter().map(|(code, n, step)| json!({ "code": code, "n": n, "step": step })).collect::<Vec<_>>(),
            "quorum": self.quorum.json(), "sign": self.sign.json(), "items": items, "chair": m.chair, "signers": self.signers.iter().map(Signer::json).collect::<Vec<_>>(),
            "need": if m.done { self.signers.len() as i64 } else { needed(m, &self.signers) }, "short": if m.done { 0 } else { short(m, &self.signers) }, "pool": pool,
            "final": m.done, "failed": m.failed, "can_final": self.can(false), "can_fail": self.can(true) })
    }
}

pub fn get(ctx: &Ctx, c: &Connection, meeting: i64) -> Rpc {
    let book = Book::load(c, meeting)?;
    Ok(Desk::new(ctx, c, &book)?.json())
}

/// The people the general meeting elected to sign, or a board that does not have everyone sign.
pub fn pick(c: &Connection, args: &Value) -> Rpc {
    let book = Book::of(c, store::draft(c, id(args, "meeting")?)?)?;
    let m = &book.meeting;
    if derived(m) {
        return Err(user("error.choice"));
    }
    let picked = ids(args, "members");
    let kept = store::signers(c, m.id)?;
    let here: HashSet<i64> = book.direct().map(|x| x.id).collect();
    let first = chair(&book);
    if picked.len() > 100 {
        return Err(user("error.too_many"));
    }
    for p in &picked {
        if Some(*p) == first {
            return Err(user("error.chair_twice"));
        }
        // Who was picked before and is no longer counted may stay on the list until a person takes them off.
        if !here.contains(p) && !kept.iter().any(|s| s.member == Some(*p)) {
            return Err(user("error.signer"));
        }
    }
    for s in kept.iter().filter(|s| s.member.is_none_or(|x| !picked.contains(&x))) {
        store::delete(c, "signers", s.id)?;
    }
    let role = if m.board() { "director" } else { "member" };
    for p in picked.iter().filter(|p| !kept.iter().any(|s| s.member == Some(**p))) {
        let who = book.member(*p).map(|i| book.members[i].name.clone()).ok_or_else(|| user("error.gone"))?;
        store::insert(c, "signers", &[("meeting", Sql::Integer(m.id)), ("member", number(Some(*p))), ("name", sql(&who)), ("role", sql(role))])?;
    }
    db::bump(c)?;
    Ok(json!({}))
}

pub fn mark(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let m = store::meeting(c, id(args, "meeting")?)?;
    if !m.done {
        return Err(user("error.not_final"));
    }
    let of = id(args, "id")?;
    if !store::signers(c, m.id)?.iter().any(|s| s.id == of) {
        return Err(user("error.gone"));
    }
    let on = flag(args, "on")?;
    let day = date(args, "date")?.unwrap_or_else(|| ctx.today.clone());
    store::update(c, "signers", of, &[("signed", yes(on)), ("signed_on", maybe(&on.then_some(day)))])?;
    db::bump(c)?;
    Ok(json!({}))
}

pub fn confirm(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let book = Book::of(c, store::draft(c, id(args, "meeting")?)?)?;
    let kind = Kind::read(args)?;
    let by = text(args, "by", 100)?;
    if by.is_empty() {
        return Err(user("error.by"));
    }
    let desk = Desk::new(ctx, c, &book)?;
    if !desk.may_confirm(kind) {
        return Err(user("error.not_ready"));
    }
    let now = numbers(&book, &desk.items, &desk.signers, kind);
    c.execute("INSERT OR REPLACE INTO confirms (meeting, kind, by_name, at, numbers) VALUES (?1, ?2, ?3, ?4, ?5)", (book.meeting.id, kind.code(), by, now_ms(), now))?;
    db::bump(c)?;
    Ok(json!({}))
}

pub fn finalize(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let mut book = Book::of(c, store::draft(c, id(args, "meeting")?)?)?;
    let failed = flag(args, "failed")?;
    let desk = Desk::new(ctx, c, &book)?;
    if !desk.can(failed) {
        return Err(user("error.not_ready"));
    }
    let who = desk.signers;
    let of = book.meeting.id;
    c.execute("DELETE FROM signers WHERE meeting = ?1", [of])?;
    for s in who.iter().filter(|s| s.role == "chair" || s.here) {
        store::insert(c, "signers", &[("meeting", Sql::Integer(of)), ("member", number(s.member)), ("name", sql(&s.name)), ("role", sql(s.role))])?;
    }
    (book.meeting.done, book.meeting.failed) = (true, failed);
    let text = json!({ "original": minutes::make(ctx, c, &book, false)?, "public": minutes::make(ctx, c, &book, true)? });
    c.execute("UPDATE meetings SET final = 1, failed = ?2, final_at = ?3, final_text = ?4, v = v + 1 WHERE id = ?1", (of, failed, now_ms(), text.to_string()))?;
    db::bump(c)?;
    Ok(json!({}))
}

pub fn reopen(c: &Connection, args: &Value) -> Rpc {
    let m = store::meeting(c, id(args, "meeting")?)?;
    if !m.done {
        return Err(user("error.not_final"));
    }
    c.execute("UPDATE meetings SET final = 0, failed = 0, final_at = NULL, final_text = NULL, v = v + 1 WHERE id = ?1", [m.id])?;
    c.execute("DELETE FROM confirms WHERE meeting = ?1", [m.id])?;
    c.execute("DELETE FROM signers WHERE meeting = ?1 AND (role = 'chair' OR ?2)", (m.id, derived(&m)))?;
    c.execute("UPDATE signers SET signed = 0, signed_on = NULL WHERE meeting = ?1", [m.id])?;
    db::bump(c)?;
    Ok(json!({}))
}
