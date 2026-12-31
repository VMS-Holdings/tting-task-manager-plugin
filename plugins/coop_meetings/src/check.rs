//! A meeting with all its records and what the matching says about them, and settling what it leaves open.
use crate::matching::{Outcome, Records, Review, run};
use crate::store::{self, Attend, Decision, Meeting, Member, Proxy, Undo, maybe, number, sql};
use crate::util::{Ctx, id, long};
use plugin_kit::now_ms;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};

pub struct Book {
    pub meeting: Meeting,
    pub members: Vec<Member>,
    pub proxies: Vec<Proxy>,
    pub attends: Vec<Attend>,
    pub decisions: Vec<Decision>,
    pub out: Outcome,
}

impl Book {
    pub fn load(c: &Connection, id: i64) -> Out<Self> {
        Self::of(c, store::meeting(c, id)?)
    }

    pub fn of(c: &Connection, meeting: Meeting) -> Out<Self> {
        let id = meeting.id;
        let (members, proxies, attends, decisions) = (store::members(c, id)?, store::proxies(c, id)?, store::attends(c, id)?, store::decisions(c, id)?);
        let mut book = Book { meeting, members, proxies, attends, decisions, out: Outcome::default() };
        book.out = book.outcome(&book.decisions);
        Ok(book)
    }

    fn outcome(&self, decisions: &[Decision]) -> Outcome {
        run(&Records { meeting: &self.meeting, members: &self.members, proxies: &self.proxies, attends: &self.attends, decisions })
    }

    /// The count there would be with one more thing settled, or one settled anew.
    pub fn sure_with(&self, d: &Decision) -> i64 {
        let mut all: Vec<Decision> = self.decisions.iter().filter(|x| (&x.target, x.of) != (&d.target, d.of)).cloned().collect();
        if !d.choice.is_empty() {
            all.push(d.clone());
        }
        self.outcome(&all).tally.sure
    }

    pub fn tally(&self) -> Value {
        let t = &self.out.tally;
        json!({ "ready": t.why.is_none(), "why": t.why, "voters": t.voters, "need": t.need, "direct": t.direct, "proxy": t.proxy, "sure": t.sure, "most": t.most,
            "open": t.open, "state": t.state, "no_joined": t.no_joined, "doubled": t.doubled })
    }

    pub fn member(&self, id: i64) -> Option<usize> {
        self.members.binary_search_by_key(&id, |m| m.id).ok()
    }

    /// Those who came themselves and count.
    pub fn direct(&self) -> impl Iterator<Item = &Member> {
        self.out.people.iter().filter(|p| p.1.is_none()).map(|p| &self.members[p.0])
    }

    fn brief(&self, i: Option<usize>) -> Value {
        i.map_or(Value::Null, |i| self.members[i].brief())
    }

    fn review(&self, r: &Review) -> Value {
        let choices: Vec<Value> = r
            .choices
            .iter()
            .map(|c| json!({ "code": c.code, "member": if c.code == "direct" { Value::Null } else { self.brief(c.member) }, "blocked": c.blocked, "blocked_by": c.blocked_by, "memo": c.memo }))
            .collect();
        let candidates: Vec<Value> = r
            .candidates
            .iter()
            .map(|i| {
                let m = &self.members[*i];
                json!({ "id": m.id, "no": m.no, "name": m.name, "kind": if m.group { "group" } else { "person" }, "joined": m.joined, "vote": self.out.votes[*i] })
            })
            .collect();
        json!({ "target": r.target, "id": r.id, "name": r.name, "no": r.no, "reasons": r.reasons, "seen": r.seen(), "changed": r.changed,
            "attends": r.attends.iter().map(|i| self.attends[*i].json()).collect::<Vec<_>>(), "proxy": r.proxy.map(|i| self.proxies[i].json()),
            "candidates": candidates, "group": r.holder.as_ref().map(|h| &h.0), "holder": r.holder.as_ref().map(|h| json!({ "name": h.0, "n": h.1, "max": h.2 })), "choices": choices })
    }

    /// Name and number of what a decision is about.
    pub fn about(&self, d: &Decision) -> (String, String) {
        let found = match d.target.as_str() {
            "attend" => self.attends.iter().position(|a| a.id == d.of).map(|i| (self.attends[i].name.clone(), self.attends[i].no.clone(), self.out.attends[i].1)),
            "proxy" => self.proxies.iter().position(|p| p.id == d.of).map(|i| (self.proxies[i].principal.clone(), self.proxies[i].principal_no.clone(), self.out.proxies[i].1)),
            _ => self.member(d.of).map(|i| (String::new(), String::new(), Some(i))),
        };
        match found {
            Some((name, no, Some(m))) if name.is_empty() || no.is_empty() => (if name.is_empty() { self.members[m].name.clone() } else { name }, self.members[m].no.clone()),
            Some((name, no, _)) => (name, no),
            None => Default::default(),
        }
    }

    pub fn check(&self) -> Value {
        let settled: Vec<Value> = self
            .out
            .settled
            .iter()
            .rev()
            .map(|i| {
                let d = &self.decisions[*i];
                let (name, no) = self.about(d);
                json!({ "target": d.target, "id": d.of, "name": name, "no": no, "choice": d.choice, "member": self.brief(d.member.and_then(|m| self.member(m))), "memo": d.memo, "at": d.at })
            })
            .collect();
        let people: Vec<Value> = self
            .out
            .people
            .iter()
            .map(|(i, holder)| {
                let m = &self.members[*i];
                json!({ "id": m.id, "no": m.no, "name": m.name, "by": if holder.is_some() { "proxy" } else { "direct" }, "holder": holder })
            })
            .collect();
        json!({ "tally": self.tally(), "reviews": self.out.reviews.iter().map(|r| self.review(r)).collect::<Vec<_>>(), "settled": settled, "people": people })
    }

    pub fn records(&self) -> Value {
        // Without a day to count on, nothing is matched and every record still waits.
        let put = |mut row: Value, (state, member): &(Option<crate::matching::State>, Option<usize>)| {
            row["state"] = json!(state.map_or("review", |s| s.code()));
            row["member"] = self.brief(*member);
            row
        };
        json!({ "proxies": self.proxies.iter().zip(&self.out.proxies).map(|(p, o)| put(p.json(), o)).collect::<Vec<_>>(),
            "attends": self.attends.iter().zip(&self.out.attends).map(|(a, o)| put(a.json(), o)).collect::<Vec<_>>() })
    }

    /// What a choice would settle, or why it cannot be made. None: what is open is no longer what was seen.
    pub fn settle(&self, args: &Value, seen: Option<&str>) -> Out<Option<Decision>> {
        let (target, of) = (args["target"].as_str().unwrap_or_default(), id(args, "id")?);
        let Some(r) = self.out.reviews.iter().find(|r| r.target == target && r.id == of) else { return Ok(None) };
        if seen.is_some_and(|s| s != r.seen()) {
            return Ok(None);
        }
        let code = args["choice"].as_str().unwrap_or_default();
        let member = args["member"].as_i64();
        let wants = matches!(code, "person" | "principal");
        let choice = r.choices.iter().find(|x| x.code == code && (!wants || x.member.map(|i| self.members[i].id) == member)).filter(|x| x.blocked.is_none()).ok_or_else(|| user("error.choice"))?;
        let memo = long(args, "memo", 500)?;
        if choice.memo && memo.is_empty() {
            return Err(user("error.memo"));
        }
        // Who somebody is stays settled when more is settled about the same proxy.
        let old = self.decisions.iter().find(|d| d.target == target && d.of == of);
        let keep = old.filter(|_| target == "proxy");
        Ok(Some(Decision {
            target: target.into(),
            of,
            choice: code.into(),
            member: if wants { member } else { keep.and_then(|d| d.member) },
            other: code == "other_holder" || keep.is_some_and(|d| d.other),
            reasons: r.reasons.iter().map(|s| s.to_string()).collect(),
            memo,
            at: now_ms(),
        }))
    }
}

pub fn keep(undo: &mut Undo, meeting: i64, d: &Decision) -> Out<()> {
    undo.forget(&d.target, d.of)?;
    let reasons = json!({ "seen": d.reasons, "other": d.other });
    undo.insert(
        "decisions",
        &[
            ("meeting", number(Some(meeting))),
            ("target", sql(&d.target)),
            ("of_id", number(Some(d.of))),
            ("choice", sql(&d.choice)),
            ("member", number(d.member)),
            ("reasons", maybe(&Some(reasons.to_string()))),
            ("memo", sql(&d.memo)),
            ("at", number(Some(d.at))),
        ],
    )?;
    Ok(())
}

pub fn decide(c: &Connection, args: &Value) -> Rpc {
    let m = store::draft(c, id(args, "meeting")?)?;
    let book = Book::of(c, m)?;
    let Some(d) = book.settle(args, Some(args["seen"].as_str().unwrap_or_default()))? else { return Ok(json!({ "changed": true })) };
    let mut undo = Undo::new(c, book.meeting.id);
    keep(&mut undo, book.meeting.id, &d)?;
    Ok(json!({ "undo": undo.done()? }))
}

pub fn undecide(c: &Connection, args: &Value) -> Rpc {
    let m = store::draft(c, id(args, "meeting")?)?;
    let (target, of) = (args["target"].as_str().unwrap_or_default(), id(args, "id")?);
    if !store::decisions(c, m.id)?.iter().any(|d| d.target == target && d.of == of) {
        return Err(user("error.gone"));
    }
    let mut undo = Undo::new(c, m.id);
    undo.forget(target, of)?;
    Ok(json!({ "undo": undo.done()? }))
}

/// For a sheet: the reasons and the choice in words.
pub fn words(ctx: &Ctx, book: &Book, d: &Decision) -> String {
    let who = d.member.and_then(|m| book.member(m)).map(|i| &book.members[i]);
    let vars = [("no", who.map_or(String::new(), |m| m.no.clone())), ("name", who.map_or(String::new(), |m| m.name.clone()))];
    let code = if d.choice == "accept" && d.reasons.iter().any(|r| r == "no_paper") { "accept_paper" } else { &d.choice };
    ctx.t(&format!("choice.{code}"), &vars).trim().to_string()
}

pub fn reasons(ctx: &Ctx, all: &[impl AsRef<str>]) -> String {
    all.iter().map(|r| ctx.say(&format!("reason.{}", r.as_ref()))).collect::<Vec<_>>().join(", ")
}
