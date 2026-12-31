//! Every item of the disclosure: which sources it is held against and how it is calculated.

pub const APPROVED: &str = "approved";
pub const BOOK: &str = "book";
pub const ROSTER: &str = "roster";
pub const RESULT: &str = "result";
pub const ONLY: &str = "only";

const AB: &[&str] = &[APPROVED, BOOK];
const MONEY_TOP: i64 = 1_000_000_000_000_000;
const COUNT_TOP: i64 = 10_000_000;

#[derive(Clone, Debug)]
pub struct Item {
    pub key: String,
    pub group: &'static str,
    pub money: bool,
    pub sides: &'static [&'static str],
    pub need: bool,
    pub parts: &'static [(&'static str, i64)],
    /// A difference is only something to look at: the value of the results stands.
    pub check: bool,
}

/// In the order of the screen.
type Line = (&'static str, bool, &'static [(&'static str, i64)]);
const CLOSING: &[Line] = &[
    ("assets", false, &[("debt", 1), ("equity", 1)]),
    ("debt", true, &[]),
    ("equity", true, &[]),
    ("sales", false, &[]),
    ("cogs", false, &[]),
    ("gross", false, &[("sales", 1), ("cogs", -1)]),
    ("sga", false, &[]),
    ("operating", false, &[("gross", 1), ("sga", -1)]),
    ("nonop_income", false, &[]),
    ("nonop_cost", false, &[]),
    ("pretax", false, &[("operating", 1), ("nonop_income", 1), ("nonop_cost", -1)]),
    ("tax", false, &[]),
    ("net", false, &[("pretax", 1), ("tax", -1)]),
    ("carried", false, &[]),
    ("retained", false, &[("carried", 1), ("net", 1)]),
    ("reserve", true, &[]),
    ("reserve_put", true, &[]),
];
pub const MEMBERS: [&str; 5] = ["members_producer", "members_consumer", "members_staff", "members_volunteer", "members_backer"];
const MEMBERS_SUM: &[(&str, i64)] =
    &[("members_producer", 1), ("members_consumer", 1), ("members_staff", 1), ("members_volunteer", 1), ("members_backer", 1)];
pub const STAFF: [&str; 7] = ["staff_total", "staff_male", "staff_female", "staff_regular", "staff_temp", "staff_vulnerable", "staff_other"];
const MINUS: &[&str] = &["equity", "assets", "sales", "gross", "operating", "pretax", "tax", "net", "carried", "retained"];

pub const KINDS: [&str; 5] = ["general", "general_union", "social", "social_union", "mixed_union"];
pub fn is_general(kind: &str) -> bool {
    matches!(kind, "general" | "general_union")
}
pub fn is_union(kind: &str) -> bool {
    matches!(kind, "general_union" | "social_union" | "mixed_union")
}

fn item(key: &str, group: &'static str, money: bool, sides: &'static [&'static str], need: bool, parts: &'static [(&'static str, i64)]) -> Item {
    Item { key: key.into(), group, money, sides, need, parts, check: false }
}

/// The items every filing of this kind has. Those of its businesses come from `business::items`.
pub fn list(kind: &str, dividend: bool) -> Vec<Item> {
    let mut all: Vec<Item> = CLOSING.iter().map(|(key, need, parts)| item(key, "closing", true, AB, *need, parts)).collect();
    if is_general(kind) || dividend {
        all.push(item("dividend", "closing", true, AB, false, &[]));
    }
    all.push(item("capital", "people", true, &[APPROVED, BOOK, ROSTER], true, &[]));
    if !is_union(kind) {
        all.extend(MEMBERS.iter().map(|key| item(key, "people", false, &[APPROVED, ROSTER], false, &[])));
    }
    all.push(item("members_total", "people", false, &[APPROVED, ROSTER], true, if is_union(kind) { &[] } else { MEMBERS_SUM }));
    if kind == "general_union" {
        all.push(item("members_all", "people", false, &[ONLY], false, &[]));
    }
    all.extend(STAFF.iter().map(|key| item(key, "staff", false, &[ONLY], true, &[])));
    all
}

/// Whether a value may stand in this place. The words are keys of `error`.
pub fn fits(it: &Item, side: &str, value: i64) -> Result<(), &'static str> {
    if !it.sides.contains(&side) {
        return Err("error.side");
    }
    if value < 0 && !MINUS.contains(&it.key.as_str()) {
        return Err("error.negative");
    }
    let top = if it.money || it.key.starts_with("biz.") { MONEY_TOP } else { COUNT_TOP };
    if value.unsigned_abs() > top as u64 { Err("error.too_big") } else { Ok(()) }
}
