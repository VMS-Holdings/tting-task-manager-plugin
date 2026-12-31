//! The accounts before and after they were approved, held against each other line by line.
use crate::matching::plain;
use crate::store::{self, Acc, Undo, number};
use crate::util::id;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};

pub struct Line<'a> {
    pub code: &'static str,
    pub before: Option<&'a Acc>,
    pub after: Option<&'a Acc>,
}

pub struct Diff<'a> {
    pub lines: Vec<Line<'a>>,
    /// A name that is there twice in one section, so that the order decided.
    pub doubled: bool,
}

/// Empty while one side has nothing: one list alone has no differences.
pub fn diff(all: &[Acc]) -> Diff<'_> {
    let (before, after): (Vec<&Acc>, Vec<&Acc>) = all.iter().partition(|a| a.before);
    if before.is_empty() || after.is_empty() {
        return Diff { lines: vec![], doubled: false };
    }
    let key = |a: &Acc| (plain(&a.section), plain(&a.item));
    let by_id: HashMap<i64, &Acc> = before.iter().map(|a| (a.id, *a)).collect();
    let mut used: HashSet<i64> = HashSet::new();
    let mut with: HashMap<i64, &Acc> = HashMap::new();
    for a in &after {
        if let Some(b) = a.pair.and_then(|p| by_id.get(&p)).filter(|b| used.insert(b.id)) {
            with.insert(a.id, b);
        }
    }
    let mut free: HashMap<_, VecDeque<&Acc>> = HashMap::new();
    for b in before.iter().filter(|b| !used.contains(&b.id)) {
        free.entry(key(b)).or_default().push_back(b);
    }
    for a in after.iter() {
        if !with.contains_key(&a.id)
            && let Some(b) = free.get_mut(&key(a)).and_then(VecDeque::pop_front)
        {
            used.insert(b.id);
            with.insert(a.id, b);
        }
    }
    let twice = |side: &[&Acc]| {
        let mut seen = HashSet::new();
        side.iter().any(|a| !seen.insert(key(a)))
    };
    let mut lines: Vec<Line> = after
        .iter()
        .map(|a| match with.get(&a.id) {
            Some(b) => Line { code: if a.amount == b.amount { "same" } else { "changed" }, before: Some(b), after: Some(a) },
            None => Line { code: "added", before: None, after: Some(a) },
        })
        .chain(before.iter().filter(|b| !used.contains(&b.id)).map(|b| Line { code: "gone", before: Some(b), after: None }))
        .collect();
    lines.sort_by_key(|l| ["changed", "added", "gone", "same"].iter().position(|c| *c == l.code));
    Diff { lines, doubled: twice(&before) || twice(&after) }
}

impl Line<'_> {
    pub fn change(&self) -> Option<i64> {
        self.before.zip(self.after).map(|(b, a)| a.amount - b.amount)
    }

    pub fn json(&self) -> Value {
        let shown = self.after.or(self.before);
        let was = self.before.zip(self.after).filter(|(b, a)| b.item != a.item).map(|(b, _)| &b.item);
        json!({ "code": self.code, "section": shown.map(|a| &a.section), "item": shown.map(|a| &a.item), "was_item": was, "before": self.before.map(|b| b.amount),
            "after": self.after.map(|a| a.amount), "change": self.change(), "before_id": self.before.map(|b| b.id), "after_id": self.after.map(|a| a.id) })
    }
}

pub fn list(c: &Connection, meeting: i64) -> Rpc {
    let m = store::meeting(c, meeting)?;
    let all = store::accounts(c, m.id)?;
    let d = diff(&all);
    let side = |before: bool| all.iter().filter(|a| a.before == before).map(Acc::json).collect::<Vec<_>>();
    Ok(json!({ "before": side(true), "after": side(false), "diff": d.lines.iter().map(Line::json).collect::<Vec<_>>(), "doubled": d.doubled }))
}

/// Says that a line of the approved accounts is one of before under a new name, or takes that back.
pub fn pair(c: &Connection, args: &Value) -> Rpc {
    let m = store::draft(c, id(args, "meeting")?)?;
    let all = store::accounts(c, m.id)?;
    let find = |of: i64, before: bool| -> Out<&Acc> { all.iter().find(|a| a.id == of && a.before == before).ok_or_else(|| user("error.gone")) };
    let after = find(id(args, "after")?, false)?;
    let before = if args["before"].is_null() { None } else { Some(find(id(args, "before")?, true)?.id) };
    let mut undo = Undo::new(c, m.id);
    if let Some(b) = before {
        for other in all.iter().filter(|a| a.pair == Some(b) && a.id != after.id) {
            undo.update("accounts", other.id, &[("pair", number(None)), ("v", number(Some(other.v + 1)))])?;
        }
    }
    undo.update("accounts", after.id, &[("pair", number(before)), ("v", number(Some(after.v + 1)))])?;
    Ok(json!({ "undo": undo.done()? }))
}
