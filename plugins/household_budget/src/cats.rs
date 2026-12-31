pub const EXPENSE: [&str; 11] =
    ["food", "grocery", "transport", "home", "shopping", "health", "culture", "education", "social", "family", "other"];
pub const INCOME: [&str; 5] = ["salary", "side", "allowance", "interest", "other_income"];
pub const METHODS: [&str; 3] = ["cash", "card", "bank"];

pub fn of(kind: &str) -> &'static [&'static str] {
    if kind == "income" { &INCOME } else { &EXPENSE }
}

pub fn kind(category: &str) -> &'static str {
    if INCOME.contains(&category) { "income" } else { "expense" }
}

pub fn other(kind: &str) -> &'static str {
    if kind == "income" { "other_income" } else { "other" }
}

/// The place in the list, for ties.
pub fn rank(id: &str) -> usize {
    EXPENSE.iter().chain(&INCOME).position(|c| *c == id).unwrap_or(usize::MAX)
}
