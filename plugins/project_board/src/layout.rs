//! Puts the tasks of a plan on days, and keeps tasks from waiting for each other in a circle.
use crate::day::{Day, Off};
use std::collections::HashMap;

pub struct Piece<'a> {
    pub days: i64,
    /// Places in the same list.
    pub before: Vec<usize>,
    /// One person does one task at a time. None: nobody has it yet, and it waits for nobody.
    pub person: Option<&'a str>,
}

/// First and last day of every piece. The one that can begin first goes first, then the one with the most work behind it.
pub fn place(pieces: &[Piece], start: Day, off: &Off) -> Vec<(Day, Day)> {
    let weight = weights(pieces);
    let mut out: Vec<Option<(Day, Day)>> = vec![None; pieces.len()];
    let mut free: HashMap<&str, Day> = HashMap::new();
    for _ in pieces {
        let earliest = |p: &Piece| -> Option<Day> {
            let mut from = off.work(start);
            for b in &p.before {
                from = from.max(off.next(out[*b]?.1));
            }
            Some(p.person.and_then(|who| free.get(who)).map_or(from, |d| from.max(*d)))
        };
        let ready = pieces.iter().enumerate().filter(|(i, _)| out[*i].is_none()).filter_map(|(i, p)| Some((earliest(p)?, -weight[i], i)));
        let Some((from, _, i)) = ready.min() else { break };
        let to = off.end(from, pieces[i].days);
        out[i] = Some((from, to));
        if let Some(who) = pieces[i].person {
            free.insert(who, off.next(to));
        }
    }
    let first = off.work(start);
    out.into_iter().map(|d| d.unwrap_or((first, first))).collect()
}

/// Days of the longest line of tasks that begins with each, itself included.
fn weights(pieces: &[Piece]) -> Vec<i64> {
    let mut out: Vec<i64> = pieces.iter().map(|p| p.days).collect();
    for _ in pieces {
        let mut still = true;
        for (i, p) in pieces.iter().enumerate() {
            for b in &p.before {
                let through = pieces[*b].days + out[i];
                if through > out[*b] {
                    (out[*b], still) = (through, false);
                }
            }
        }
        if still {
            break;
        }
    }
    out
}

fn reaches(before: &[Vec<usize>], from: usize, to: usize) -> bool {
    let (mut seen, mut left) = (vec![false; before.len()], vec![from]);
    while let Some(i) = left.pop() {
        if i == to {
            return true;
        }
        if !std::mem::replace(&mut seen[i], true) {
            left.extend(&before[i]);
        }
    }
    false
}

/// A task and the one it waits for, where that one waits for the task too. The one furthest down the list comes first.
pub fn circle(before: &[Vec<usize>]) -> Option<(usize, usize)> {
    let edges = before.iter().enumerate().flat_map(|(i, all)| all.iter().map(move |b| (*b, i)));
    edges.filter(|(b, i)| reaches(before, *b, *i)).max().map(|(b, i)| (i, b))
}

/// Takes out what makes circles, the tasks furthest down the list first.
pub fn untangle(before: &mut [Vec<usize>]) {
    while let Some((i, b)) = circle(before) {
        before[i].retain(|x| *x != b);
    }
}
