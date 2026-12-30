//! A made-up cooperative to look around in. Its days are counted back from today.
use crate::acts;
use crate::coop::{Change, Deposit, Fee, Kind, Member, Part, Refund, Setup, currency_of, take};
use crate::day;
use crate::rpc::{Rpc, user};
use crate::store::Work;
use serde_json::json;

const UNIT: i64 = 10_000;
/// Who (by their place in the names), how many days ago, what and how many shares.
const CHANGES: [(usize, u64, Kind, i64); 16] = [
    (0, 700, Kind::Join, 10),
    (1, 610, Kind::Join, 5),
    (2, 320, Kind::Join, 5),
    (3, 480, Kind::Join, 20),
    (4, 660, Kind::Join, 3),
    (4, 30, Kind::Leave, 0),
    (5, 290, Kind::Join, 10),
    (5, 100, Kind::Add, 5),
    (6, 250, Kind::Join, 8),
    (7, 205, Kind::Join, 10),
    (7, 75, Kind::Reduce, 4),
    (8, 150, Kind::Join, 6),
    (8, 20, Kind::Add, 2),
    (9, 115, Kind::Join, 10),
    (10, 60, Kind::Join, 12),
    (11, 20, Kind::Join, 5),
];
/// What a deposit's name is taken from.
enum From {
    Name(usize),
    Text(&'static str),
}
const DEPOSITS: [(u64, From, i64); 16] = [
    (700, From::Name(0), 100_000),
    (660, From::Name(4), 30_000),
    (610, From::Name(1), 50_000),
    (478, From::Name(3), 150_000),
    (290, From::Name(5), 100_000),
    (250, From::Name(6), 80_000),
    (205, From::Name(7), 100_000),
    (150, From::Name(8), 60_000),
    (115, From::Name(9), 50_000),
    (100, From::Name(5), 50_000),
    (60, From::Name(10), 150_000),
    (45, From::Text("sample.spouse"), 50_000),
    (33, From::Name(2), 50_000),
    (18, From::Text("sample.combined"), 70_000),
    (9, From::Name(6), 15_000),
    (5, From::Text("sample.shop"), 50_000),
];

pub fn load(w: &mut Work) -> Rpc {
    if !w.now.can_sample() {
        return Err(user("error.sample_busy"));
    }
    let (texts, lang, today) = (w.texts.clone(), w.lang.clone(), w.today.clone());
    let t = |key: &str| texts.t(&lang, key, &[]);
    let ago = |days: u64| day::before(&today, days);
    if let Some(own) = w.now.setup.take().filter(|s| !s.sample) {
        w.now.own_setup = Some(own);
    }
    w.now.setup = Some(Setup { kind: "social".into(), unit: UNIT, currency: currency_of(&lang).into(), sample: true });
    let mut who = vec![];
    for (i, name) in t("sample.names").split('|').map(str::trim).enumerate() {
        let id = take(&mut w.now.next.members);
        let phone4 = match i {
            1 => "4821",
            2 => "0937",
            _ => "",
        };
        let m = Member {
            id,
            no: (i + 1).to_string(),
            name: name.into(),
            phone4: phone4.into(),
            due: (i == 9).then(|| day::after(&today, 60)),
            note: if i == 3 { t("sample.spouse_note") } else { String::new() },
            sample: true,
            ver: 1,
            ..Member::default()
        };
        w.now.members.insert(id, m);
        who.push((id, name.to_string()));
    }
    for (i, days, kind, shares) in CHANGES {
        let id = take(&mut w.now.next.changes);
        w.now.changes.insert(id, Change { id, member: who[i].0, date: ago(days), kind, shares, sample: true, ver: 1 });
    }
    for (days, from, amount) in DEPOSITS {
        let name = match from {
            From::Name(i) => who[i].1.clone(),
            From::Text(key) => t(key),
        };
        let id = take(&mut w.now.next.deposits);
        let mut d = Deposit { id, date: ago(days), name, amount, sample: true, ver: 1, ..Deposit::default() };
        if days == 5 {
            d.by = Some("person".into());
            d.parts = vec![Part { kind: "other".into(), member: None, amount, note: t("sample.shop_note") }];
        }
        w.now.deposits.insert(id, d);
    }
    let id = take(&mut w.now.next.refunds);
    w.now.refunds.insert(id, Refund { id, member: who[4].0, date: ago(28), paid: 30_000, closed: 30_000, note: String::new(), batch: String::new(), sample: true, ver: 1 });
    for i in [0, 5] {
        let id = take(&mut w.now.next.fees);
        w.now.fees.insert(id, Fee { id, member: who[i].0, date: ago(40), kind: "fee".into(), amount: 10_000, note: String::new(), sample: true, ver: 1 });
    }
    w.fresh = true;
    w.log("sample_load", None, json!({}), None, None, true);
    Ok(json!({}))
}

/// Only the sample goes. The person's own deposits linked to made-up members go back on hold.
pub fn clear(w: &mut Work) -> Rpc {
    let made_up: Vec<i64> = w.now.members.values().filter(|m| m.sample).map(|m| m.id).collect();
    for id in &made_up {
        acts::remove_member(&mut w.now, *id);
    }
    w.now.deposits.retain(|_, d| !d.sample);
    w.now.changes.retain(|_, c| !c.sample);
    w.now.refunds.retain(|_, r| !r.sample);
    w.now.fees.retain(|_, f| !f.sample);
    let empty = w.now.can_sample();
    if let Some(s) = w.now.setup.as_mut().filter(|s| s.sample) {
        if empty {
            w.now.setup = w.now.own_setup.take();
        } else {
            s.sample = false;
            w.now.own_setup = None;
        }
    }
    w.scrub = made_up;
    w.fresh = true;
    w.log("sample_clear", None, json!({}), None, None, false);
    Ok(json!({}))
}
