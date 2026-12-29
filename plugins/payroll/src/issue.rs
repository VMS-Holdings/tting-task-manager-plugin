//! What a person should look at before paying. The code finds it; nothing here changes an amount.
use crate::book::Book;
use crate::calc::{self, Sheet};
use crate::item::Kind;
use crate::ledger::Ledger;
use crate::say::{Say, Var};
use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub id: String,
    pub kind: &'static str,
    pub staff: Option<i64>,
    pub item: Option<i64>,
    /// The ledger cannot be closed with it.
    pub blocks: bool,
    pub seen: bool,
    /// The values it is about.
    pub stamp: String,
    /// For the text under `issue.<text>`.
    pub text: String,
    pub vars: Vec<(&'static str, Var)>,
}

impl Issue {
    /// A person can say that it is fine.
    pub fn passes(&self) -> bool {
        ["missing", "jump", "min_wage", "midmonth"].contains(&self.kind)
    }

    pub fn words(&self, say: &Say) -> String {
        let vars: Vec<(&str, String)> = self
            .vars
            .iter()
            .map(|(k, v)| {
                // Days, items and lists of insurances are kept as keys until someone reads them.
                let text = match v {
                    Var::Text(s) if *k == "day" => say.day(s),
                    Var::Text(s) if *k == "item" && s.starts_with("item.") => say.t(s, &[]),
                    v => say.var(v),
                };
                (*k, text)
            })
            .collect();
        say.t(&format!("issue.{}", self.text), &vars)
    }

    pub fn json(&self, say: &Say) -> Value {
        json!({ "id": self.id, "kind": self.kind, "staff": self.staff, "item": self.item, "blocks": self.blocks, "seen": self.seen, "passes": self.passes(), "text": self.words(say) })
    }
}

fn item_name(i: &crate::item::Item) -> Var {
    Var::Text(if i.name.is_empty() { format!("item.{}", i.code) } else { i.name.clone() })
}

/// A closed ledger has nothing to look at any more.
pub fn list(book: &Book, l: &Ledger, sheet: &Sheet, prev: Option<&Sheet>) -> Vec<Issue> {
    if l.closed() {
        return vec![];
    }
    let mut out: Vec<Issue> = vec![];
    let mut add = |kind: &'static str, text: &str, staff: Option<i64>, item: Option<i64>, stamp: String, vars: Vec<(&'static str, Var)>| {
        let id = format!("{kind}:{}:{}", staff.unwrap_or(0), item.unwrap_or(0));
        let seen = l.seen.get(&id) == Some(&stamp);
        out.push(Issue { id, kind, staff, item, blocks: ["no_terms", "negative"].contains(&kind), seen, stamp, text: text.into(), vars });
    };
    for x in &sheet.lines {
        let (who, name) = (Some(x.staff.id), ("name", Var::Text(x.staff.name.clone())));
        let was = prev.and_then(|p| p.line(x.staff.id));
        let Some(terms) = &x.terms else {
            add("no_terms", "no_terms", who, None, String::new(), vec![name]);
            continue;
        };
        if x.net < 0 {
            add("negative", "negative", who, None, x.net.to_string(), vec![name.clone(), ("won", Var::Won(x.net))]);
        }
        for i in sheet.items.iter().filter(|i| matches!(i.kind, Kind::Hours | Kind::Days)) {
            let before = was.and_then(|w| w.cell(i.id)).and_then(|c| c.value).unwrap_or(0);
            let now = x.cell(i.id);
            if before > 0 && now.is_some_and(|c| c.value.is_none() && c.set.is_none()) {
                let text = if i.kind == Kind::Hours { "missing_hours" } else { "missing_days" };
                add("missing", text, who, Some(i.id), before.to_string(), vec![name.clone(), ("item", item_name(i)), ("value", Var::Num(before))]);
            }
        }
        if let Some(w) = was.filter(|w| !w.part && !x.part && w.net > 0 && (x.net - w.net).abs() * 5 > w.net) {
            let text = if x.net > w.net { "jump_up" } else { "jump_down" };
            let pct = (x.net - w.net).abs() * 100 / w.net * 10_000;
            add("jump", text, who, None, format!("{}:{}", w.net, x.net), vec![name.clone(), ("from", Var::Won(w.net)), ("to", Var::Won(x.net)), ("pct", Var::Pct(pct))]);
        }
        let least = calc::min_wage(&sheet.month);
        if x.hourly > 0 && x.hourly < least {
            add("min_wage", "min_wage", who, None, format!("{}:{least}", x.hourly), vec![name.clone(), ("unit", Var::Won(x.hourly)), ("least", Var::Won(least))]);
        }
        let child: i64 = x.cells.iter().filter(|c| sheet.item(c.item).is_some_and(|i| i.free == "child")).map(|c| c.amount).sum();
        if child > 0 && terms.infants == 0 {
            add("child_taxed", "child_taxed", who, None, child.to_string(), vec![name.clone(), ("won", Var::Won(child))]);
        }
        if x.part {
            let came = x.staff.joined.starts_with(&sheet.month) && !x.staff.joined.ends_with("-01");
            let left = x.staff.left.as_ref().filter(|d| d.starts_with(&sheet.month));
            let text = match (came, left) {
                (true, Some(_)) => "mid_both",
                (true, None) if terms.pension || terms.health => "mid_joined_later",
                (true, None) => "mid_joined",
                _ => "mid_left",
            };
            let on = if came { x.staff.joined.clone() } else { left.cloned().unwrap_or_default() };
            add("midmonth", text, who, None, format!("{on}:{}", x.days.0), vec![name, ("day", Var::Text(on.clone())), ("n", Var::Num(x.days.0 * 100))]);
        }
    }
    if book.settings.check_times {
        for i in sheet.items.iter().filter(|i| calc::must_be_half_more(i) && !i.own && i.times < 150) {
            add("low_times", "low_times", None, Some(i.id), i.times.to_string(), vec![("item", item_name(i)), ("times", Var::Num(i.times))]);
        }
    }
    if let Some(text) = calc::rates_unsure(&sheet.rate, &sheet.month) {
        add("rates", text, None, None, String::new(), vec![]);
    }
    out
}
