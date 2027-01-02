//! Card uses as the screen and the tools read them.
use crate::book::{Book, Card, File, PROOFS, Project, Request, STATES, Split, Why};
use crate::{dates, rules};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

const OFFERS: usize = 5;
const FOUND: usize = 20;
/// Days before a refund its original is looked for.
const BACK: i64 = 90;

fn dot(p: &Project) -> Value {
    json!({ "id": p.id, "name": p.name, "color": p.color })
}

pub fn whys(all: &[Why]) -> Vec<Value> {
    all.iter().map(Why::json).collect()
}

/// The kinds of proof that are there, and those that are needed and missing.
pub fn proofs(book: &Book, card: &Card) -> Vec<Value> {
    let have = |k: &str| {
        card.files
            .iter()
            .filter_map(|f| book.files.get(f))
            .any(|f| f.kind == k)
    };
    PROOFS
        .iter()
        .filter(|k| have(k) || card.needs.contains(k))
        .map(|k| json!({ "kind": k, "have": have(k) }))
        .collect()
}

pub fn projects_of<'a>(book: &'a Book, card: &Card) -> Vec<&'a Project> {
    let mut out: Vec<&Project> = vec![];
    for p in card.splits.iter().filter_map(|s| book.project(s.project)) {
        if !out.iter().any(|o| o.id == p.id) {
            out.push(p);
        }
    }
    out
}

/// The amount a list shows and adds up. Among the canceled ones both rows of a pair stand with their own.
pub fn shown(card: &Card) -> i64 {
    if card.place == "canceled" {
        card.amount
    } else {
        card.left
    }
}

fn pair(card: &Card) -> Option<i64> {
    if card.place == "canceled" {
        card.original.or(card.refunds.first().copied())
    } else {
        None
    }
}

pub fn row(book: &Book, card: &Card) -> Value {
    let first = |of: fn(&Split) -> &str| {
        card.splits
            .iter()
            .map(of)
            .find(|v| !v.is_empty())
            .unwrap_or_default()
    };
    let mut purposes: Vec<&str> = vec![];
    for p in card.splits.iter().filter_map(|s| book.purpose(s.purpose)) {
        if !purposes.contains(&p.name.as_str()) {
            purposes.push(&p.name);
        }
    }
    let done = card.splits.iter().filter(|s| s.state == "settled").count();
    let part =
        (done > 0 && card.state != "done").then(|| json!({ "n": card.splits.len(), "done": done }));
    let offer = book
        .suggestions
        .get(&card.id)
        .filter(|_| card.splits.len() == 1 && !card.locked())
        .and_then(|g| {
            let line = &card.splits[0];
            let purpose = book
                .purpose(g.purpose)
                .filter(|_| line.purpose.is_none())
                .map(|p| json!({ "id": p.id, "name": p.name }));
            let project = book
                .project(g.project)
                .filter(|p| line.project.is_none() && p.open)
                .map(dot);
            (purpose.is_some() || project.is_some()).then(
                || json!({ "purpose": purpose, "project": project, "why": g.why, "by": g.by }),
            )
        });
    let doc_number = card
        .files
        .iter()
        .filter_map(|f| book.files.get(f))
        .filter(|f| f.kind == "decision")
        .map(|f| f.doc_number.as_str())
        .find(|n| !n.is_empty());
    json!({ "id": card.id, "rev": card.rev, "state": card.state, "answered": card.answered, "part": part, "day": card.day, "time": card.time, "shop": card.shop, "kind": card.kind,
        "issuer": card.issuer, "last": card.last(), "amount": card.amount, "left": shown(card), "refund": if card.place == "canceled" { 0 } else { card.left - card.amount }, "currency": card.currency,
        "purposes": purposes, "projects": projects_of(book, card).into_iter().map(dot).collect::<Vec<_>>(), "user": first(|s| &s.user), "posted": card.splits.iter().find_map(|s| s.posted.clone()),
        "approval": card.approval, "doc_number": doc_number.unwrap_or_default(), "note": first(|s| &s.note), "proofs": proofs(book, card), "suggestion": offer, "pair": pair(card), "locked": card.locked(), "original": card.original })
}

pub fn split(line: &Split) -> Value {
    json!({ "id": line.id, "purpose": line.purpose, "project": line.project, "user": line.user, "user_ref": line.user_ref, "posted": line.posted, "note": line.note, "amount": line.amount,
        "supply": line.supply, "vat": line.vat, "claim": line.claimed(), "claim_own": line.claim.is_some(), "nondeduct": line.nondeduct, "state": line.state })
}

fn short(card: &Card) -> Value {
    json!({ "id": card.id, "shop": card.shop, "day": card.day, "amount": card.amount, "currency": card.currency })
}

pub fn file(book: &Book, f: &File) -> Value {
    json!({ "id": f.id, "rev": f.rev, "kind": f.kind, "name": f.name, "mime": f.mime, "pages": f.pages, "picture": f.path.is_some() && f.pages > 0, "doc_number": f.doc_number, "doc_state": f.doc_state,
        "day": f.day, "time": f.time, "shop": f.shop, "amount": f.amount, "currency": f.currency, "approval": f.approval, "turn": f.turn, "reading": f.reading, "locked": book.is_locked(f),
        "cards": f.cards.iter().filter_map(|c| book.card(*c)).map(short).collect::<Vec<_>>(), "sample": f.sample })
}

/// A request with what is still missing of what it asked for.
pub fn request(book: &Book, r: &Request) -> Value {
    let card = book.card(r.card);
    let own = |w: &&Value| w["code"] == "custom";
    let custom = r
        .reasons
        .iter()
        .filter(own)
        .filter_map(|w| w["vars"]["text"].as_str())
        .collect::<Vec<_>>()
        .join(" · ");
    let reasons: Vec<&Value> = r.reasons.iter().filter(|w| !own(w)).collect();
    let still: Vec<&Value> = reasons
        .iter()
        .filter(|kept| card.is_some_and(|c| c.whys.iter().any(|w| w.is(kept))))
        .copied()
        .collect();
    // What a person wrote cannot be looked up: the answer is what shows that it is there.
    let ready =
        r.state != "solved" && still.is_empty() && (!reasons.is_empty() || r.state == "answered");
    let days = dates::day(&r.due).map_or(0, |d| (d - dates::today()).num_days());
    json!({ "id": r.id, "rev": r.rev, "card": card.map(short), "whys": reasons, "custom": custom, "who": r.who, "who_ref": r.who_ref, "due": r.due, "days": days, "text": r.text, "answer": r.answer,
        "state": r.state, "can_solve": ready, "still": still, "sample": r.sample })
}

pub fn detail(book: &Book, card: &Card) -> Value {
    let mut out = row(book, card);
    let of = |id: &i64| book.card(*id);
    let more = json!({ "status": card.status, "abroad": card.abroad, "number": card.number, "biz_number": card.biz_number, "tax_type": card.tax_type, "trade": card.trade, "supply": card.supply, "vat": card.vat,
        "left": card.left, "refund": card.left - card.amount, "left_supply": card.left_vat.map(|v| card.left - v), "left_vat": card.left_vat, "whys": whys(&card.whys), "splits": card.splits.iter().map(split).collect::<Vec<_>>(),
        "needs": card.needs, "files": card.files.iter().filter_map(|f| book.files.get(f)).map(|f| file(book, f)).collect::<Vec<_>>(),
        "refunds": card.refunds.iter().filter_map(of).map(|r| json!({ "id": r.id, "day": r.day, "time": r.time, "amount": r.amount })).collect::<Vec<_>>(),
        "original_card": card.original.as_ref().and_then(of).map(|o| json!({ "id": o.id, "shop": o.shop, "day": o.day, "amount": o.amount, "left": o.left })),
        "request": card.request.and_then(|r| book.request(r)).map(|r| request(book, r)), "sum": card.splits.iter().map(|s| s.amount).sum::<i64>(), "diff": card.diff(), "sample": card.sample, "place": card.place });
    if let (Some(out), Value::Object(more)) = (out.as_object_mut(), more) {
        out.extend(more);
    }
    out
}

pub fn one(book: &Book, args: &Value) -> Rpc {
    let card = args["id"]
        .as_i64()
        .and_then(|id| book.card(id))
        .ok_or_else(|| user("error.gone"))?;
    Ok(detail(book, card))
}

/// The name a card goes by in the list of cards to choose from.
pub fn card_name(card: &Card) -> String {
    [card.issuer.as_str(), card.last()]
        .iter()
        .filter(|p| !p.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether a card use fits everything that is asked for, but its state.
fn fits(book: &Book, card: &Card, q: &Value) -> bool {
    let given = |k: &str| Some(s(q, k)).filter(|v| !v.is_empty());
    let is = |k: &str, v: &str| given(k).is_none_or(|g| g == v);
    let any = |k: &str, of: fn(&Split) -> Option<i64>| {
        q[k].as_i64().is_none_or(|id| {
            if card.splits.is_empty() {
                id == 0
            } else {
                card.splits.iter().any(|s| of(s).unwrap_or(0) == id)
            }
        })
    };
    let find = rules::shop(&s(q, "text"));
    let text = || {
        card.shop_key.contains(&find)
            || card.last().contains(&find)
            || rules::shop(&card_name(card)).contains(&find)
            || card.approval.to_lowercase().contains(&find)
            || card
                .splits
                .iter()
                .any(|s| rules::shop(&s.user).contains(&find))
    };
    let files = || card.files.iter().filter_map(|f| book.files.get(f));
    let amount = shown(card);
    given("from").is_none_or(|d| card.day >= d)
        && given("to").is_none_or(|d| card.day <= d)
        && (find.is_empty() || text())
        && is("card", &card_name(card))
        && given("user").is_none_or(|u| card.splits.iter().any(|s| s.user == u))
        && any("purpose", |s| s.purpose)
        && any("project", |s| s.project)
        && is("currency", &card.currency)
        && q["abroad"].as_bool().is_none_or(|a| a == card.abroad)
        && is("kind", &card.kind)
        && given("doc_number").is_none_or(|n| files().any(|f| f.doc_number.contains(&n)))
        && given("proof").is_none_or(|p| (p == "with") != card.files.is_empty())
        && q["nondeduct"]
            .as_bool()
            .is_none_or(|n| card.splits.iter().any(|s| s.nondeduct == n))
        && q["min"].as_i64().is_none_or(|n| amount >= n)
        && q["max"].as_i64().is_none_or(|n| amount <= n)
}

/// The card uses of a place that fit, the latest first, pairs together, with how many there are of each state.
pub fn find<'a>(book: &'a Book, q: &Value) -> (Vec<&'a Card>, Value) {
    let place = if s(q, "place").is_empty() {
        "list".to_string()
    } else {
        s(q, "place")
    };
    let mut found: Vec<&Card> = book
        .cards
        .iter()
        .filter(|c| c.place == place && c.listed() && fits(book, c, q))
        .collect();
    // A pair stands where its later row does.
    let key = |c: &Card| {
        let root = pair(c)
            .and_then(|p| book.card(p))
            .filter(|p| p.when() > c.when())
            .unwrap_or(c);
        let (day, time) = root.when();
        (
            day.to_string(),
            time.to_string(),
            pair(c).map_or(c.id, |p| p.max(c.id)),
            c.day.clone(),
            c.time.clone(),
            c.id,
        )
    };
    found.sort_by_cached_key(|c| Reverse(key(c)));
    let mut counts = json!({ "all": found.len() });
    for state in STATES {
        counts[state] = json!(found.iter().filter(|c| c.state == state).count());
    }
    let state = s(q, "state");
    if !state.is_empty() {
        found.retain(|c| c.state == state);
    }
    (found, counts)
}

pub fn sums(cards: &[&Card]) -> Vec<Value> {
    let mut sums: BTreeMap<&str, [i64; 4]> = BTreeMap::new();
    for card in cards {
        let sum = sums.entry(&card.currency).or_default();
        let claims: Vec<i64> = card
            .splits
            .iter()
            .filter(|s| s.purpose.is_some())
            .map(Split::claimed)
            .collect();
        sum[0] += shown(card);
        sum[1] += 1;
        sum[2] += claims.iter().sum::<i64>();
        sum[3] += i64::from(!claims.is_empty());
    }
    let mut out: Vec<_> = sums.into_iter().collect();
    out.sort_by_key(|(_, s)| Reverse(s[1]));
    out.into_iter().map(|(currency, s)| json!({ "currency": currency, "amount": s[0], "n": s[1], "claim": s[2], "claim_n": s[3] })).collect()
}

pub fn list(book: &Book, q: &Value) -> Rpc {
    let (found, counts) = find(book, q);
    let size = q["size"].as_u64().map_or(15, |n| n.clamp(1, 200)) as usize;
    let pages = found.len().div_ceil(size).max(1);
    let page = q["page"].as_u64().map_or(1, |n| n.clamp(1, pages as u64)) as usize;
    let rows: Vec<Value> = found
        .iter()
        .skip((page - 1) * size)
        .take(size)
        .map(|c| row(book, c))
        .collect();
    Ok(
        json!({ "total": found.len(), "page": page, "pages": pages, "counts": counts, "sums": sums(&found), "rows": rows, "ids": found.iter().map(|c| c.id).collect::<Vec<_>>() }),
    )
}

/// What the lines would come to. Nothing is stored.
pub fn count(book: &Book, args: &Value) -> Rpc {
    let card = args["id"]
        .as_i64()
        .and_then(|id| book.card(id))
        .ok_or_else(|| user("error.gone"))?;
    let lines: Vec<(String, i64, bool, Option<i64>)> = match args["people"].as_array() {
        Some(people) => {
            if !rules::LINES.contains(&people.len()) {
                return Err(user("bad.lines"));
            }
            let shares =
                rules::shares(card.left, people.len()).ok_or_else(|| user("bad.too_small"))?;
            people
                .iter()
                .zip(shares)
                .map(|(p, amount)| {
                    (
                        p.as_str().unwrap_or_default().trim().to_string(),
                        amount,
                        false,
                        None,
                    )
                })
                .collect()
        }
        None => args["splits"]
            .as_array()
            .into_iter()
            .flatten()
            .take(20)
            .map(|l| {
                (
                    s(l, "user"),
                    l["amount"].as_i64().unwrap_or(0),
                    l["nondeduct"] == true,
                    l["claim"].as_i64(),
                )
            })
            .collect(),
    };
    let taxes = rules::taxes(
        card.left_vat,
        card.left,
        &lines.iter().map(|l| (l.1, l.2)).collect::<Vec<_>>(),
    );
    let sum: i64 = lines.iter().map(|l| l.1).sum();
    let splits: Vec<Value> = lines.iter().zip(taxes).map(|((user, amount, _, claim), (supply, vat))| json!({ "user": user, "amount": amount, "supply": supply, "vat": vat, "claim": rules::claim(*claim, *amount) })).collect();
    Ok(json!({ "splits": splits, "sum": sum, "left": card.left, "diff": card.left - sum }))
}

/// What was written the last time for the same purpose. The day and the amount are of each use.
pub fn last(book: &Book, args: &Value) -> Out<Value> {
    let (id, purpose) = (args["id"].as_i64(), args["purpose"].as_i64());
    let found = book
        .cards
        .iter()
        .filter(|c| Some(c.id) != id && c.place == "list")
        .flat_map(|c| c.splits.iter().map(move |s| (c, s)))
        .filter(|(_, s)| s.purpose.is_some() && s.purpose == purpose)
        .max_by_key(|(c, s)| (c.when(), c.id, Reverse(s.id)));
    let found = found.map(|(_, s)| json!({ "project": book.project(s.project).filter(|p| p.open).map(|p| p.id), "user": s.user, "user_ref": s.user_ref, "note": s.note }));
    Ok(json!({ "found": found }))
}

/// The card uses a refund may belong to: same card and shop, no later than the refund, with enough left. The nearest first.
pub fn originals(book: &Book, args: &Value) -> Rpc {
    let refund = args["id"]
        .as_i64()
        .and_then(|id| book.card(id))
        .ok_or_else(|| user("error.gone"))?;
    let find = rules::shop(&s(args, "text"));
    let from = dates::day(&refund.day)
        .map(|d| dates::iso(dates::plus(d, -BACK)))
        .unwrap_or_default();
    let mut found: Vec<&Card> = book
        .cards
        .iter()
        .filter(|c| {
            c.amount > 0
                && c.id != refund.id
                && c.place == "list"
                && c.currency == refund.currency
                && !c.locked()
        })
        .filter(|c| {
            if find.is_empty() {
                rules::same_card(&c.number, &refund.number)
                    && c.shop_key == refund.shop_key
                    && c.day >= from
                    && before(c, refund)
                    && c.left >= -refund.amount
            } else {
                c.shop_key.contains(&find)
                    || c.approval.to_lowercase().contains(&find)
                    || c.last().contains(&find)
                    || c.amount.to_string() == find.replace(',', "")
            }
        })
        .collect();
    found.sort_by_key(|c| Reverse((c.when(), c.id)));
    found.truncate(if find.is_empty() { OFFERS } else { FOUND });
    let cards: Vec<Value> = found.iter().map(|c| json!({ "id": c.id, "day": c.day, "time": c.time, "shop": c.shop, "amount": c.amount, "left": c.left, "currency": c.currency })).collect();
    Ok(json!({ "cards": cards }))
}

/// Not later than the refund. Without a time only the days are compared.
pub fn before(original: &Card, refund: &Card) -> bool {
    match (&original.time, &refund.time) {
        (Some(_), Some(_)) => original.when() <= refund.when(),
        _ => original.day <= refund.day,
    }
}

/// The people named in lines, the most frequent first.
pub fn people(book: &Book) -> Vec<String> {
    let mut n: HashMap<&str, usize> = HashMap::new();
    book.cards
        .iter()
        .flat_map(|c| &c.splits)
        .filter(|s| !s.user.is_empty())
        .for_each(|s| *n.entry(&s.user).or_default() += 1);
    let mut out: Vec<_> = n.into_iter().collect();
    out.sort_by_key(|(name, n)| (Reverse(*n), *name));
    out.into_iter().map(|(name, _)| name.to_string()).collect()
}
