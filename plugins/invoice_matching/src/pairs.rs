//! Which line of the order a line of the invoice stands for. What a person chose is never changed here.
use crate::model::{Invoice, Line, Order, OrderLine};
use crate::num::Dec;
use crate::words::{self, Alike};
use crate::world::Earlier;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

/// Pairs the lines nobody chose by hand. `known`: what a person paired before for this supplier, by the text of both lines.
pub fn pair(v: &mut Invoice, order: Option<&Order>, earlier: &Earlier, known: &HashMap<String, String>) {
    let Some(o) = order else {
        for l in &mut v.lines {
            (l.order_line, l.hand, l.maybe_line) = (None, false, None);
        }
        return;
    };
    for l in &mut v.lines {
        if l.order_line.is_some_and(|id| !l.hand || o.line(id).is_none()) {
            (l.order_line, l.hand) = (None, false);
        }
        l.maybe_line = l.maybe_line.filter(|id| o.line(*id).is_some());
    }
    let mut taken: HashSet<i64> = v.lines.iter().filter_map(|l| l.order_line).collect();
    let left = |x: &OrderLine| x.qty.and_then(|q| q.sub(earlier.lines.get(&x.id).copied().unwrap_or_default().qty));
    // Of several that fit alike: enough is left, the same quantity, the first.
    let best = |l: &Line, fit: Vec<&OrderLine>| -> Option<i64> {
        let enough = |x: &OrderLine| left(x).zip(l.qty).is_none_or(|(n, q)| n >= q.abs());
        let alike = |x: &OrderLine| x.qty.zip(l.qty).is_some_and(|(a, b): (Dec, Dec)| a == b.abs());
        fit.into_iter().enumerate().min_by_key(|(n, x)| (Reverse(enough(x)), Reverse(alike(x)), *n)).map(|(_, x)| x.id)
    };
    for step in 1..=4 {
        for i in 0..v.lines.len() {
            let l = &v.lines[i];
            if l.hand || l.order_line.is_some() {
                continue;
            }
            let free = || o.lines.iter().filter(|x| !taken.contains(&x.id));
            let (part, text) = (words::part_key(&l.part_no), words::text_key(&l.text));
            let fit: Vec<&OrderLine> = match step {
                1 if !part.is_empty() => free().filter(|x| words::part_key(&x.part_no) == part).collect(),
                2 => known.get(&text).map(|to| free().filter(|x| words::text_key(&x.text) == *to).collect()).unwrap_or_default(),
                3 if !text.is_empty() => free().filter(|x| words::text_key(&x.text) == text && words::same_unit(&x.unit, &l.unit)).collect(),
                4 => alike(l, free().collect()),
                _ => vec![],
            };
            if let Some(id) = best(l, fit) {
                taken.insert(id);
                v.lines[i].order_line = Some(id);
            }
        }
    }
    for l in v.lines.iter_mut().filter(|l| l.order_line.is_some()) {
        l.maybe_line = None;
        l.maybe_why.clear();
    }
}

/// The lines with the most alike text, when it is alike enough and clearly more so than any other.
fn alike<'a>(l: &Line, free: Vec<&'a OrderLine>) -> Vec<&'a OrderLine> {
    let own = words::words(&l.text);
    let mut texts: Vec<(Alike, String)> = vec![];
    let free: Vec<&OrderLine> = free.into_iter().filter(|x| words::same_unit(&x.unit, &l.unit)).collect();
    for x in &free {
        let key = words::text_key(&x.text);
        if texts.iter().all(|(_, t)| *t != key) {
            texts.push((Alike::of(&own, &words::words(&x.text)), key));
        }
    }
    texts.sort_by(|a, b| b.0.cmp(a.0));
    match texts.as_slice() {
        [(top, key), rest @ ..] if !own.is_empty() && top.enough() && rest.first().is_none_or(|(next, _)| top.above(*next)) => free.into_iter().filter(|x| words::text_key(&x.text) == *key).collect(),
        _ => vec![],
    }
}
