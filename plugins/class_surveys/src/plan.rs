//! What can be done in one visit, and which of the coming ports does it best.
use crate::dates::{self, Day, add};
use crate::rpc::{Rpc, user};
use crate::store::{Item, Port};
use crate::view::Book;
use serde_json::{Value, json};

const MONTHS: i32 = 12;

#[derive(Debug, PartialEq)]
pub struct Group {
    /// Something in it is late: the next port is the time.
    pub now: bool,
    pub from: Day,
    pub to: Option<Day>,
    pub items: Vec<i64>,
}

#[derive(Debug, PartialEq)]
pub struct Stay {
    pub port: i64,
    pub can: Vec<i64>,
    pub miss: Vec<i64>,
}

/// Open, not asked for yet, and to be done within the year.
pub fn todo<'b>(b: &'b Book, vessel: Option<i64>) -> Vec<&'b Item> {
    let end = add(b.today, MONTHS);
    let mut list = b.left(vessel);
    list.retain(|i| {
        i.handled == "open"
            && i.due.is_some()
            && b.open_booking(i.id).is_none()
            && i.opens.is_none_or(|o| o <= end)
    });
    list.sort_by_key(|i| (i.due, i.id));
    list
}

/// Two windows with a rest between them count as the second one, which is the last chance.
fn opens(i: &Item) -> Option<Day> {
    i.gap.map(|g| g.1).or(i.opens)
}

pub fn groups(today: Day, items: &[&Item]) -> Vec<Group> {
    let end = add(today, MONTHS);
    let from = |i: &Item| opens(i).unwrap_or(today).max(today);
    let (late, mut rest): (Vec<&Item>, Vec<&Item>) =
        items.iter().partition(|i| i.due.is_some_and(|d| d < today));
    rest.retain(|i| i.due.is_some() && from(i) <= end);
    rest.sort_by_key(|i| (i.due, from(i), i.id));
    let ids = |list: &[&Item]| list.iter().map(|i| i.id).collect::<Vec<_>>();
    let mut out = vec![];
    if !late.is_empty() {
        let (with, after): (Vec<&Item>, Vec<&Item>) =
            rest.into_iter().partition(|i| from(i) <= today);
        rest = after;
        out.push(Group {
            now: true,
            from: today,
            to: with.first().and_then(|i| i.due),
            items: [ids(&late), ids(&with)].concat(),
        });
    }
    while let Some(to) = rest.first().and_then(|i| i.due) {
        let (with, after): (Vec<&Item>, Vec<&Item>) = rest.into_iter().partition(|i| from(i) <= to);
        rest = after;
        out.push(Group {
            now: false,
            from: with.iter().map(|i| from(i)).max().unwrap_or(today),
            to: Some(to),
            items: ids(&with),
        });
    }
    out
}

fn fits(i: &Item, from: Day, to: Day) -> bool {
    let open = i.opens.is_none_or(|o| o <= to) && i.due.is_none_or(|d| from <= d);
    open && !i.gap.is_some_and(|(a, b)| a < from && to < b)
}

/// The best first: the fewest missed, the most done, the earliest.
pub fn stays(today: Day, items: &[&Item], ports: &[&Port]) -> Vec<Stay> {
    let late = |i: &Item| i.due.is_some_and(|d| d < today);
    let mut out: Vec<(Stay, Day)> = ports
        .iter()
        .filter(|p| p.depart >= today)
        .map(|p| {
            let from = p.arrive.max(today);
            let pick = |f: &dyn Fn(&Item) -> bool| {
                items
                    .iter()
                    .filter(|i| f(i))
                    .map(|i| i.id)
                    .collect::<Vec<_>>()
            };
            let can = pick(&|i| late(i) || fits(i, from, p.depart));
            let miss = pick(&|i| !late(i) && i.due.is_some_and(|d| d < p.arrive));
            (
                Stay {
                    port: p.id,
                    can,
                    miss,
                },
                p.arrive,
            )
        })
        .collect();
    out.sort_by_key(|(s, arrive)| {
        (
            s.miss.len(),
            std::cmp::Reverse(s.can.len()),
            *arrive,
            s.port,
        )
    });
    out.into_iter().map(|(s, _)| s).collect()
}

/// An annual survey whose year the intermediate one can be done in as well, though the plan counts on the year after.
fn or_mid(b: &Book, i: &Item) -> bool {
    i.kind == "annual"
        && b.items.values().any(|m| {
            m.is_mid()
                && m.cert == i.cert
                && m.handled == "open"
                && m.opens == i.opens
                && m.gap.map(|g| g.0) == i.due
        })
}

pub fn json(b: &Book, vessel: Option<i64>) -> Rpc {
    let owner = match vessel {
        Some(id) => b.vessel_json(b.vessels.get(&id).ok_or_else(|| user("error.gone"))?),
        None => json!({ "id": "company", "name": b.owner_name(None), "note": "" }),
    };
    let items = todo(b, vessel);
    let rows = |ids: &[i64]| -> Vec<Value> {
        ids.iter()
            .map(|id| {
                let i = &b.items[id];
                let mut out = b.item_json(i);
                if or_mid(b, i) {
                    out["or_mid"] = json!(true);
                }
                out
            })
            .collect()
    };
    let groups: Vec<Value> = groups(b.today, &items)
        .iter()
        .map(|g| json!({ "now": g.now, "from": dates::write(g.from), "to": g.to.map(dates::write), "items": rows(&g.items) }))
        .collect();
    let ports = vessel_ports(b, vessel);
    let stays = stays(b.today, &items, &ports);
    // A port where nothing can be done is no recommendation, even as the only one.
    let pick = stays.iter().find(|s| !s.can.is_empty()).map(|s| s.port);
    let ports: Vec<Value> = stays
        .iter()
        .filter_map(|s| {
            let p = ports.iter().find(|p| p.id == s.port)?;
            Some(json!({ "id": p.id, "port": p.port, "arrive": dates::write(p.arrive), "depart": dates::write(p.depart), "can": rows(&s.can), "miss": rows(&s.miss) }))
        })
        .collect();
    Ok(json!({ "vessel": owner, "groups": groups, "ports": ports, "pick": pick }))
}

pub fn vessel_ports<'b>(b: &'b Book, vessel: Option<i64>) -> Vec<&'b Port> {
    b.ports
        .iter()
        .filter(|p| Some(p.vessel) == vessel)
        .collect()
}

/// The soonest good chance to have several done at once: the port, the day, and the surveys.
pub fn chance<'b>(b: &'b Book, vessel: i64, days: i64) -> Option<(&'b Port, Vec<i64>)> {
    let ports: Vec<&Port> = vessel_ports(b, Some(vessel))
        .into_iter()
        .filter(|p| p.arrive >= b.today && dates::left(b.today, p.arrive) <= days)
        .collect();
    let best = stays(b.today, &todo(b, Some(vessel)), &ports)
        .into_iter()
        .find(|s| s.can.len() > 1)?;
    let port = ports.into_iter().find(|p| p.id == best.port)?;
    Some((port, best.can))
}
