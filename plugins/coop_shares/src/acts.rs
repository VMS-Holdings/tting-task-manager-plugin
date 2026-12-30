//! What a person or an assistant changes. Each checks what it was given and edits `Work::now`; saving is `store`'s.
use crate::book::Book;
use crate::bring;
use crate::coop::{self, CURRENCIES, Change, Data, Deposit, Fee, Kind, Learned, Member, NAME_MAX, NO_MAX, Part, Refund, SHARES_TOP, Setup, amount_top, clip, norm, take, unit_top};
use crate::day;
use crate::matching;
use crate::rpc::{Out, Rpc, s, user};
use crate::store::{PERSON, Work, differing};
use serde_json::{Map, Value, json};

pub fn ready(data: &Data) -> Out<()> {
    if data.setup.is_some() { Ok(()) } else { Err(user("error.setup_first")) }
}

/// A day up to today, or the error when there is none.
fn date(w: &Work, args: &Value, key: &str, missing: &str) -> Out<String> {
    let text = s(args, key);
    if text.is_empty() {
        return Err(user(missing));
    }
    let d = day::parse(&text).map(day::text).ok_or_else(|| user("error.date_bad"))?;
    if d > w.today { Err(user("error.date_future")) } else { Ok(d) }
}

fn amount(w: &Work, v: &Value) -> Out<i64> {
    let n = v.as_i64().filter(|n| *n > 0).ok_or_else(|| user("error.amount_bad"))?;
    if n > amount_top(w.now.digits()) { Err(user("error.amount_top")) } else { Ok(n) }
}

fn shares(v: &Value, least: i64) -> Out<i64> {
    let n = v.as_i64().filter(|n| *n >= least).ok_or_else(|| user("error.shares_bad"))?;
    if n > SHARES_TOP { Err(user("error.shares_top")) } else { Ok(n) }
}

pub fn time(text: &str) -> Option<String> {
    let parts: Vec<&str> = text.split(':').collect();
    let two = |p: &str, top: u32| p.len() <= 2 && p.parse::<u32>().is_ok_and(|n| n < top) && !p.is_empty();
    match parts[..] {
        [""] => Some(String::new()),
        [h, m] if two(h, 24) && two(m, 60) => Some(format!("{h:0>2}:{m:0>2}")),
        [h, m, x] if two(h, 24) && two(m, 60) && two(x, 60) => Some(format!("{h:0>2}:{m:0>2}:{x:0>2}")),
        _ => None,
    }
}

/// The record as it is now. A person's form says which version it was opened on.
fn found<T: Clone>(w: &Work, of: impl Fn(&Data) -> Option<(T, i64)>, args: &Value) -> Out<T> {
    let (row, ver) = of(&w.now).ok_or_else(|| user("error.gone"))?;
    match args["ver"].as_i64() {
        Some(v) if v == ver => Ok(row),
        None if w.who != PERSON => Ok(row),
        _ => Err(user("error.changed")),
    }
}

fn member_of(w: &Work, args: &Value) -> Out<Member> {
    let id = args["member_id"].as_i64().ok_or_else(|| user("error.member_missing"))?;
    w.now.members.get(&id).cloned().ok_or_else(|| user("error.gone"))
}

pub fn ids(args: &Value) -> Vec<i64> {
    let mut all: Vec<i64> = vec![];
    for id in args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64) {
        if !all.contains(&id) {
            all.push(id);
        }
    }
    all
}

fn full(v: Value) -> Option<Value> {
    let keep = |v: &Value| !v.is_null() && *v != json!("");
    Some(Value::Object(v.as_object()?.iter().filter(|(_, v)| keep(v)).map(|(k, v)| (k.clone(), v.clone())).collect::<Map<_, _>>()))
}

// ---------- setup ----------
fn setup_of(w: &Work, args: &Value) -> Out<Setup> {
    let currency = s(args, "currency");
    let kind = s(args, "kind");
    if !CURRENCIES.contains(&currency.as_str()) || !["ordinary", "social"].contains(&kind.as_str()) {
        return Err(user("error.failed"));
    }
    let digits = coop::digits(&currency);
    if w.now.has_money() && w.now.setup.is_some() && digits != w.now.digits() {
        return Err(user("error.currency_digits"));
    }
    let unit = args["unit"].as_i64().filter(|u| (1..=unit_top(digits)).contains(u)).ok_or_else(|| user("error.unit_range"))?;
    Ok(Setup { kind, unit, currency, sample: false })
}

/// What a new setup would do: the share capital before and after, and the deposits back on hold.
pub fn setup_check(w: &Work, args: &Value) -> Out<(i64, i64, usize)> {
    let mut next = w.now.clone();
    next.setup = Some(setup_of(w, args)?);
    let total = |d: &Data| Book::new(d, &w.today).totals().2;
    let histories = next.histories();
    for list in histories.values() {
        coop::check_history(list, next.unit(), next.digits())?;
    }
    matching::settle(&mut next);
    Ok((total(&w.now), total(&next), matching::reheld(&w.now, &next).len()))
}

pub fn setup_save(w: &mut Work, args: &Value) -> Rpc {
    let mut next = setup_of(w, args)?;
    let fields = |s: &Setup| json!({ "kind": s.kind, "unit": s.unit, "currency": s.currency });
    let old = w.now.setup.take();
    // Saved as it was: it is still the sample's.
    next.sample = old.as_ref().is_some_and(|o| o.sample && fields(o) == fields(&next));
    if !next.sample {
        w.now.own_setup = None;
    }
    let (before, after) = differing(old.as_ref().map_or_else(|| json!({}), fields), fields(&next));
    w.now.setup = Some(next);
    if after != Some(json!({})) {
        w.log("setup", None, json!({}), before, after, false);
    }
    Ok(json!({}))
}

// ---------- members ----------
fn member_fields(m: &Member, joined: &str) -> Value {
    json!({ "name": m.name, "no": m.no, "joined": joined, "phone4": m.phone4, "aliases": m.aliases.join(", "), "due": m.due.clone().unwrap_or_default(), "note": m.note })
}

pub fn joined_of(data: &Data, member: i64) -> Option<&Change> {
    data.history(member).into_iter().find(|c| c.kind == Kind::Join)
}

pub fn member_save(w: &mut Work, args: &Value) -> Out<i64> {
    ready(&w.now)?;
    let id = args["id"].as_i64();
    let old = id.map(|id| found(w, |d| d.members.get(&id).map(|m| (m.clone(), m.ver)), args)).transpose()?;
    let name = clip(&s(args, "name"), NAME_MAX);
    if name.is_empty() {
        return Err(user("error.name_missing"));
    }
    let joined = date(w, args, "joined", "error.joined_missing")?;
    let due = match s(args, "due") {
        d if d.is_empty() => None,
        d => Some(day::parse(&d).map(day::text).ok_or_else(|| user("error.date_bad"))?),
    };
    let no = match clip(&s(args, "no"), NO_MAX) {
        n if n.is_empty() => old.as_ref().map_or_else(|| w.now.free_no(), |m| m.no.clone()),
        n => n,
    };
    if w.now.no_taken(&no, id.unwrap_or(0)) {
        return Err(user("error.no_taken"));
    }
    let given = args["aliases"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from);
    let mut m = Member { no, phone4: coop::phone4(&s(args, "phone")), aliases: coop::aliases(given, &name), due, note: coop::note(&s(args, "note")), name, ..old.clone().unwrap_or_default() };
    if let Some(old) = old {
        let first = joined_of(&w.now, m.id).cloned().ok_or_else(|| user("error.gone"))?;
        let (before, after) = differing(member_fields(&old, &first.date), member_fields(&m, &joined));
        w.now.changes.insert(first.id, Change { date: joined, ..first });
        w.now.members.insert(m.id, m.clone());
        // Taken out by hand: should it be written in again, it is the person's own.
        for d in w.now.deposits.values_mut() {
            d.learned = d.learned.take().filter(|l| l.member != m.id || m.aliases.iter().any(|a| norm(a) == norm(&l.name)));
        }
        if after != Some(json!({})) {
            w.log("member_edit", Some(m.id), json!({ "name": m.name }), before, after, m.sample);
        }
        return Ok(m.id);
    }
    let n = shares(&args["shares"], 0)?;
    m.id = take(&mut w.now.next.members);
    let mut after = member_fields(&m, &joined);
    after["shares"] = json!(n);
    w.log("member_add", Some(m.id), json!({ "name": m.name }), None, full(after), false);
    let id = take(&mut w.now.next.changes);
    w.now.changes.insert(id, Change { id, member: m.id, date: joined, kind: Kind::Join, shares: n, sample: false, ver: 1 });
    w.now.members.insert(m.id, m.clone());
    Ok(m.id)
}

/// Deposits with a part of this member, and the refunds and fees kept under them.
pub fn touches(data: &Data, member: i64) -> (usize, usize) {
    let deposits = data.deposits.values().filter(|d| d.parts.iter().any(|p| p.member == Some(member))).count();
    let records = data.refunds.values().filter(|r| r.member == member).count() + data.fees.values().filter(|f| f.member == member).count();
    (deposits, records)
}

/// The register's rows of a member and what hangs on them. Deposits go back on hold whole.
pub fn remove_member(data: &mut Data, id: i64) {
    for d in data.deposits.values_mut() {
        if d.parts.iter().any(|p| p.member == Some(id)) {
            d.free();
        }
        if d.returned_from == Some(id) {
            d.returned_from = None;
        }
    }
    data.changes.retain(|_, c| c.member != id);
    data.refunds.retain(|_, r| r.member != id);
    data.fees.retain(|_, f| f.member != id);
    data.members.remove(&id);
}

pub fn member_delete(w: &mut Work, id: i64) -> Rpc {
    let m = w.now.members.get(&id).cloned().ok_or_else(|| user("error.gone"))?;
    remove_member(&mut w.now, id);
    w.log("member_delete", Some(id), json!({ "name": m.name }), None, None, m.sample);
    w.scrub.push(id);
    Ok(json!({}))
}

// ---------- changes ----------
pub fn change_save(w: &mut Work, args: &Value) -> Rpc {
    ready(&w.now)?;
    let m = member_of(w, args)?;
    let kind = Kind::of(&s(args, "kind")).ok_or_else(|| user("error.failed"))?;
    let old = args["id"].as_i64().map(|id| found(w, |d| d.changes.get(&id).map(|c| (c.clone(), c.ver)), args)).transpose()?;
    if old.as_ref().is_some_and(|o| o.member != m.id) {
        return Err(user("error.changed"));
    }
    let on = date(w, args, "date", "error.date_bad")?;
    let kind = old.as_ref().map_or(kind, |o| o.kind);
    let n = match kind {
        Kind::Leave => 0,
        Kind::Join => shares(&args["shares"], 0)?,
        _ => shares(&args["shares"], 1)?,
    };
    let list = w.now.history(m.id);
    match (&old, kind) {
        (None, Kind::Join) => {
            let last = list.last().ok_or_else(|| user("error.gone"))?;
            if last.kind != Kind::Leave {
                return Err(user("error.joined_already"));
            }
            if on <= last.date {
                return Err(user("error.rejoin_early"));
            }
        }
        (Some(o), Kind::Join) => {
            // The day a member left before this join, if they had.
            let at = list.iter().position(|c| c.id == o.id).unwrap_or(0);
            if at > 0 && on <= list[at - 1].date {
                return Err(user("error.rejoin_early"));
            }
            if list.get(at + 1).is_some_and(|next| on > next.date) {
                return Err(user("error.join_late"));
            }
        }
        _ => {}
    }
    let fields = |c: &Change| if c.kind == Kind::Leave { json!({ "date": c.date }) } else { json!({ "date": c.date, "shares": c.shares }) };
    let vars = json!({ "name": m.name, "shares": n, "kind": kind.name() });
    let c = Change { id: old.as_ref().map_or_else(|| take(&mut w.now.next.changes), |o| o.id), member: m.id, date: on, kind, shares: n, sample: old.as_ref().is_some_and(|o| o.sample), ver: 1 };
    match &old {
        Some(o) => {
            let (before, after) = differing(fields(o), fields(&c));
            w.log("change_edit", Some(m.id), vars, before, after, m.sample);
        }
        None => {
            let act = ["change_join", "change_add", "change_reduce", "change_leave"][kind as usize];
            w.log(act, Some(m.id), vars, None, Some(fields(&c)), m.sample);
        }
    }
    w.now.changes.insert(c.id, c);
    let r = &args["refund"];
    let given = |k: &str| r[k].as_i64().unwrap_or(0);
    if r.is_object() && (given("paid") > 0 || (given("closed") > 0 && !w.now.social())) {
        refund_save(w, &json!({ "member_id": m.id, "date": r["date"], "paid": r["paid"], "closed": r["closed"], "note": "", "again": args["again"] }))?;
    }
    Ok(json!({}))
}

pub fn change_delete(w: &mut Work, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or(0);
    let c = w.now.changes.get(&id).cloned().ok_or_else(|| user("error.gone"))?;
    if joined_of(&w.now, c.member).is_some_and(|first| first.id == id) {
        return Err(user("error.first_join"));
    }
    w.now.changes.remove(&id);
    let m = w.now.members[&c.member].clone();
    w.log("change_delete", Some(m.id), json!({ "name": m.name, "shares": c.shares, "kind": c.kind.name() }), Some(json!({ "date": c.date, "shares": c.shares })), None, m.sample);
    let gives = matches!(c.kind, Kind::Reduce | Kind::Leave);
    let refunds = w.now.refunds.values().filter(|r| gives && r.member == c.member && r.date >= c.date).count();
    Ok(json!({ "refunds": refunds }))
}

// ---------- deposits ----------
fn deposit_fields(d: &Deposit) -> Value {
    json!({ "date": d.date, "time": d.time, "payer": d.name, "amount": d.amount, "memo": d.memo })
}

fn deposit_vars(d: &Deposit) -> Value {
    json!({ "payer": d.name, "money": d.amount })
}

/// Reads and checks the fields of one deposit into `d`.
pub fn deposit_read(w: &Work, args: &Value, d: &mut Deposit) -> Out<()> {
    d.date = date(w, args, "date", "error.date_bad")?;
    d.time = time(&s(args, "time")).ok_or_else(|| user("error.date_bad"))?;
    d.name = clip(&s(args, "name"), NAME_MAX);
    d.amount = amount(w, &args["amount"])?;
    d.memo = clip(&coop::mask(&s(args, "memo")), coop::NOTE_MAX);
    Ok(())
}

pub fn deposit_save(w: &mut Work, args: &Value) -> Out<i64> {
    ready(&w.now)?;
    let Some(id) = args["id"].as_i64() else {
        let mut d = Deposit::default();
        deposit_read(w, args, &mut d)?;
        if args["again"] != json!(true) && bring::has_deposit(&w.now, &d) {
            let payer = if d.name.is_empty() { w.texts.t(&w.lang, "deposits.no_name", &[]) } else { d.name.clone() };
            return Err(user(format!("error.same_deposit {}", json!({ "date": d.date, "payer": payer, "money": w.money(d.amount) }))));
        }
        d.id = take(&mut w.now.next.deposits);
        w.log("deposit_add", None, deposit_vars(&d), None, full(deposit_fields(&d)), false);
        w.now.deposits.insert(d.id, d.clone());
        return Ok(d.id);
    };
    let old = found(w, |d| d.deposits.get(&id).map(|d| (d.clone(), d.ver)), args)?;
    let mut d = old.clone();
    deposit_read(w, args, &mut d)?;
    let (mut before, mut after) = (deposit_fields(&old), deposit_fields(&d));
    if d.amount != old.amount && !old.held() && !old.auto() {
        before["parts"] = json!(w.parts_text(&old));
        after["parts"] = json!("");
        d.free();
    }
    let (before, after) = differing(before, after);
    if after != Some(json!({})) {
        w.log("deposit_edit", old.first_member(), with_members(deposit_vars(&d), &old), before, after, d.sample);
    }
    w.direct.insert(id);
    w.now.deposits.insert(id, d);
    Ok(id)
}

/// The members a line of the log speaks of, so that their names can leave it when they are deleted.
fn with_members(mut vars: Value, d: &Deposit) -> Value {
    vars["members"] = json!(d.parts.iter().filter_map(|p| p.member).collect::<Vec<_>>());
    vars
}

/// Takes back the name a link added, unless another deposit of that payer is linked to the member too.
fn forget(w: &mut Work, d: &mut Deposit) {
    let Some(l) = d.learned.take() else { return };
    let key = norm(&l.name);
    let also = |o: &&mut Deposit| o.id != d.id && !o.held() && !o.auto() && norm(&o.name) == key && o.parts.iter().all(|p| p.member == Some(l.member));
    if let Some(o) = w.now.deposits.values_mut().find(also) {
        o.learned = Some(l);
    } else if let Some(m) = w.now.members.get_mut(&l.member) {
        m.aliases.retain(|a| norm(a) != key);
    }
}

pub fn deposits_resolve(w: &mut Work, args: &Value) -> Rpc {
    ready(&w.now)?;
    let items = args["items"].as_array().filter(|a| !a.is_empty()).ok_or_else(|| user("error.nothing"))?;
    for item in items {
        let id = item["id"].as_i64().unwrap_or(0);
        let mut d = w.now.deposits.get(&id).cloned().ok_or_else(|| user("error.gone"))?;
        if !d.held() {
            return Err(user("error.settled"));
        }
        found(w, |now| now.deposits.get(&id).map(|d| ((), d.ver)), item)?;
        let mut parts = vec![];
        for p in item["parts"].as_array().into_iter().flatten() {
            let kind = s(p, "kind");
            if !["share", "fee", "annual", "other"].contains(&kind.as_str()) {
                return Err(user("error.failed"));
            }
            let member = p["member_id"].as_i64();
            if member.is_some_and(|m| !w.now.members.contains_key(&m)) || (member.is_none() && kind != "other") {
                return Err(user("error.member_missing"));
            }
            parts.push(Part { kind, member, amount: amount(w, &p["amount"])?, note: coop::note(&s(p, "note")) });
        }
        if parts.is_empty() || parts.iter().map(|p| p.amount).sum::<i64>() != d.amount {
            return Err(user("error.split_sum"));
        }
        d.parts = parts;
        d.by = Some("person".into());
        d.returned = false;
        d.returned_from = None;
        d.hint = None;
        // Left from a link that a new amount undid.
        forget(w, &mut d);
        let mut who: Vec<i64> = d.parts.iter().filter_map(|p| p.member).collect();
        who.dedup();
        let one = if let [one] = who[..] { Some(one) } else { None };
        if let (Some(m), true) = (one, item["remember"].as_bool().unwrap_or(false)) {
            let m = w.now.members.get_mut(&m).unwrap();
            let knows = |m: &Member| m.aliases.iter().any(|a| norm(a) == norm(&d.name));
            let before = knows(m);
            let all = m.aliases.iter().cloned().chain([d.name.clone()]);
            m.aliases = coop::aliases(all, &m.name);
            d.learned = (!before && knows(m)).then(|| Learned { member: m.id, name: d.name.clone() });
        }
        let mut vars = with_members(deposit_vars(&d), &d);
        vars["name"] = one.map_or(Value::Null, |m| json!(w.name(m)));
        let act = match (d.state(), d.parts.len()) {
            ("out", _) => "deposit_out",
            (_, 1) => "deposit_link",
            _ => "deposit_split",
        };
        let text = w.parts_text(&d);
        w.log(act, one, vars, Some(json!({ "parts": "" })), Some(json!({ "parts": text })), d.sample);
        w.now.deposits.insert(id, d);
    }
    Ok(json!({}))
}

pub fn deposits_reopen(w: &mut Work, ids: &[i64]) -> Rpc {
    let mut n = 0;
    for id in ids {
        let old = w.now.deposits.get(id).cloned().ok_or_else(|| user("error.gone"))?;
        if old.held() {
            continue;
        }
        let mut d = old.clone();
        d.free();
        forget(w, &mut d);
        d.returned = true;
        d.returned_from = old.first_member();
        let text = w.parts_text(&old);
        w.log("deposit_reopen", old.first_member(), with_members(deposit_vars(&d), &old), Some(json!({ "parts": text })), Some(json!({ "parts": "" })), d.sample);
        w.direct.insert(*id);
        w.now.deposits.insert(*id, d);
        n += 1;
    }
    Ok(json!({ "n": n }))
}

pub fn deposits_delete(w: &mut Work, ids: &[i64]) -> Rpc {
    for id in ids {
        let d = w.now.deposits.remove(id).ok_or_else(|| user("error.gone"))?;
        w.log("deposit_delete", d.first_member(), with_members(deposit_vars(&d), &d), full(deposit_fields(&d)), None, d.sample);
    }
    Ok(json!({ "n": ids.len() }))
}

// ---------- refunds and fees ----------
pub fn refund_save(w: &mut Work, args: &Value) -> Out<i64> {
    ready(&w.now)?;
    let m = member_of(w, args)?;
    let id = args["id"].as_i64();
    let old = id.map(|id| found(w, |d| d.refunds.get(&id).map(|r| (r.clone(), r.ver)), args)).transpose()?;
    let on = date(w, args, "date", "error.date_bad")?;
    let top = amount_top(w.now.digits());
    let given = |k: &str| args[k].as_i64().filter(|n| *n >= 0).ok_or_else(|| user("error.amount_bad"));
    let paid = given("paid")?;
    // A social cooperative gives back exactly what was paid in.
    let closed = if w.now.social() || args["closed"].is_null() { paid } else { given("closed")? };
    if paid.max(closed) == 0 {
        return Err(user("error.amount_bad"));
    }
    if paid.max(closed) > top {
        return Err(user("error.amount_top"));
    }
    let r = Refund {
        id: old.as_ref().map_or_else(|| take(&mut w.now.next.refunds), |o| o.id),
        member: m.id,
        date: on,
        paid,
        closed,
        note: coop::note(&s(args, "note")),
        batch: old.as_ref().map(|o| o.batch.clone()).unwrap_or_default(),
        sample: old.as_ref().is_some_and(|o| o.sample),
        ver: 1,
    };
    if old.is_none() && args["again"] != json!(true) && bring::has_refund(&w.now, &r) {
        return Err(user(format!("error.same_refund {}", json!({ "date": r.date, "name": w.told(m.id), "money": w.money(r.paid) }))));
    }
    let fields = |w: &Work, r: &Refund| json!({ "member": w.told(r.member), "date": r.date, "paid": r.paid, "closed": r.closed, "note": r.note });
    let vars = json!({ "name": m.name, "money": r.paid });
    match &old {
        Some(o) => {
            let (before, after) = differing(fields(w, o), fields(w, &r));
            let vars = json!({ "name": m.name, "money": r.paid, "members": [o.member, r.member] });
            w.log("refund_edit", Some(m.id), vars, before, after, r.sample);
        }
        None => {
            let after = full(fields(w, &r));
            w.log("refund_add", Some(m.id), vars, None, after, m.sample);
        }
    }
    let id = r.id;
    w.now.refunds.insert(id, r);
    Ok(id)
}

pub fn refunds_delete(w: &mut Work, ids: &[i64]) -> Rpc {
    for id in ids {
        let r = w.now.refunds.remove(id).ok_or_else(|| user("error.gone"))?;
        let name = w.name(r.member);
        w.log("refund_delete", Some(r.member), json!({ "name": name, "money": r.paid }), full(json!({ "date": r.date, "paid": r.paid, "closed": r.closed, "note": r.note })), None, r.sample);
    }
    Ok(json!({ "n": ids.len() }))
}

pub fn fee_save(w: &mut Work, args: &Value) -> Out<i64> {
    ready(&w.now)?;
    let m = member_of(w, args)?;
    let id = args["id"].as_i64();
    let old = id.map(|id| found(w, |d| d.fees.get(&id).map(|f| (f.clone(), f.ver)), args)).transpose()?;
    let kind = s(args, "kind");
    if !["fee", "annual"].contains(&kind.as_str()) {
        return Err(user("error.failed"));
    }
    let f = Fee {
        date: date(w, args, "date", "error.date_bad")?,
        amount: amount(w, &args["amount"])?,
        id: old.as_ref().map_or_else(|| take(&mut w.now.next.fees), |o| o.id),
        member: m.id,
        kind,
        note: coop::note(&s(args, "note")),
        sample: old.as_ref().is_some_and(|o| o.sample),
        ver: 1,
    };
    let fields = |f: &Fee| json!({ "date": f.date, "kind": f.kind, "amount": f.amount, "note": f.note });
    let vars = json!({ "name": m.name, "kind": f.kind, "money": f.amount });
    match &old {
        Some(o) => {
            let (before, after) = differing(fields(o), fields(&f));
            w.log("fee_edit", Some(m.id), vars, before, after, f.sample);
        }
        None => w.log("fee_add", Some(m.id), vars, None, full(fields(&f)), m.sample),
    }
    let id = f.id;
    w.now.fees.insert(id, f);
    Ok(id)
}

pub fn fees_delete(w: &mut Work, ids: &[i64]) -> Rpc {
    for id in ids {
        let f = w.now.fees.remove(id).ok_or_else(|| user("error.gone"))?;
        let name = w.name(f.member);
        w.log("fee_delete", Some(f.member), json!({ "name": name, "kind": f.kind, "money": f.amount }), full(json!({ "date": f.date, "kind": f.kind, "amount": f.amount, "note": f.note })), None, f.sample);
    }
    Ok(json!({ "n": ids.len() }))
}
