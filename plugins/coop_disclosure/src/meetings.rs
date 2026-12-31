//! Pairs the minutes with the list of activities.
use crate::store::Meeting;

#[derive(Debug, Clone, PartialEq)]
pub struct Pair {
    pub kind: String,
    pub day: String,
    pub minutes: Option<i64>,
    pub activity: Option<i64>,
    pub state: &'static str,
    pub fields: Vec<&'static str>,
}

impl Pair {
    pub fn open(&self) -> bool {
        !matches!(self.state, "same" | "waived")
    }
}

/// Only what both have written down can differ.
fn differ(a: &Meeting, b: &Meeting) -> Vec<&'static str> {
    let mut out = vec![];
    let tight = |s: &str| s.split_whitespace().collect::<String>();
    if !a.place.is_empty() && !b.place.is_empty() && tight(&a.place) != tight(&b.place) {
        out.push("place");
    }
    if a.total.zip(b.total).is_some_and(|(x, y)| x != y) {
        out.push("total");
    }
    if a.present.zip(b.present).is_some_and(|(x, y)| x != y) {
        out.push("present");
    }
    out
}

pub fn pairs(all: &[Meeting], no_board: bool) -> Vec<Pair> {
    let mut out = vec![];
    for kind in ["general", "delegates", "board", "other"] {
        if kind == "board" && no_board {
            continue;
        }
        let of = |side: &str| all.iter().filter(|m| m.kind == kind && m.side == side).collect::<Vec<_>>();
        let (mut minutes, mut activity) = (of("minutes"), of("activity"));
        // On one day the same time comes first, then the order they were written in.
        for by_time in [true, false] {
            minutes.retain(|m| {
                let Some(at) = activity.iter().position(|a| a.day == m.day && (!by_time || (a.time == m.time && !a.time.is_empty()))) else { return true };
                let a = activity.remove(at);
                let fields = differ(m, a);
                let state = if fields.is_empty() { "same" } else { "content" };
                out.push(Pair { kind: kind.into(), day: m.day.clone(), minutes: Some(m.id), activity: Some(a.id), state, fields });
                false
            });
        }
        if let ([m], [a]) = (&minutes[..], &activity[..]) && a.waived.is_empty() {
            out.push(Pair { kind: kind.into(), day: a.day.clone(), minutes: Some(m.id), activity: Some(a.id), state: "day", fields: vec![] });
            continue;
        }
        out.extend(minutes.iter().map(|m| Pair { kind: kind.into(), day: m.day.clone(), minutes: Some(m.id), activity: None, state: "no_activity", fields: vec![] }));
        out.extend(activity.iter().map(|a| {
            let state = if a.waived.is_empty() { "no_minutes" } else { "waived" };
            Pair { kind: kind.into(), day: a.day.clone(), minutes: None, activity: Some(a.id), state, fields: vec![] }
        }));
    }
    out.sort_by(|a, b| (&a.day, a.activity).cmp(&(&b.day, b.activity)));
    out
}
