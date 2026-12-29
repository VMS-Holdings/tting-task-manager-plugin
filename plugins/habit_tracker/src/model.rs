//! What a habit and a day of it are. The database, the screen, the tools and the reader all speak these.
use crate::day;
use chrono::NaiveDate;
use serde_json::{Value, json};

pub const NAME_MAX: usize = 40;
pub const MOTTO_MAX: usize = 60;
pub const UNIT_MAX: usize = 10;
pub const NOTE_MAX: usize = 200;
pub const TEXT_MAX: usize = 2000;
/// Hundredths.
pub const GOAL_MAX: i64 = 100_000 * 100;
pub const AMOUNT_MAX: i64 = 1_000_000 * 100;
/// Days back that can be written.
pub const BACK: i64 = 90;
pub const EMOJI: [&str; 20] = ["💧", "📖", "🚶", "🏃", "🧘", "💪", "🌱", "🍎", "🥗", "💊", "😴", "⏰", "✍️", "🎧", "🎨", "🧹", "💰", "🗣️", "🙏", "⭐"];
/// `custom` has its own word in `unit_name`.
pub const UNITS: [&str; 8] = ["times", "cups", "ml", "min", "hours", "km", "pages", "custom"];
/// Units that are always whole.
pub const WHOLE: [&str; 3] = ["times", "cups", "pages"];
pub const SLOTS: [&str; 4] = ["morning", "afternoon", "evening", "any"];

#[derive(Debug, Clone, PartialEq)]
pub enum Freq {
    /// One bit for each weekday, Monday is 1.
    Days(u8),
    Weekly(i64),
    /// Every `n` days. `base` is None until the habit is saved.
    Interval { n: i64, base: Option<NaiveDate> },
}

pub const DAILY: Freq = Freq::Days(0b111_1111);

impl Freq {
    pub fn per_week(&self) -> bool {
        matches!(self, Freq::Weekly(_))
    }

    /// `{type:"days",days:[0..6]}`, `{type:"weekly",n}` or `{type:"interval",n}`. 0 is Monday.
    pub fn json(&self) -> Value {
        match self {
            Freq::Days(bits) => json!({ "type": "days", "days": (0..7).filter(|n| bits >> n & 1 == 1).collect::<Vec<u8>>() }),
            Freq::Weekly(n) => json!({ "type": "weekly", "n": n }),
            Freq::Interval { n, .. } => json!({ "type": "interval", "n": n }),
        }
    }

    /// Nothing when it is not one: no weekday, 7 times a week, every day as an interval.
    pub fn read(v: &Value) -> Option<Self> {
        match v["type"].as_str()? {
            "days" => {
                let days = v["days"].as_array()?.iter().map(|d| d.as_u64().filter(|d| *d < 7)).collect::<Option<Vec<u64>>>()?;
                let bits = days.iter().fold(0, |bits, d| bits | 1 << d);
                (bits > 0).then_some(Freq::Days(bits))
            }
            "weekly" => v["n"].as_i64().filter(|n| (1..=6).contains(n)).map(Freq::Weekly),
            "interval" => v["n"].as_i64().filter(|n| (2..=30).contains(n)).map(|n| Freq::Interval { n, base: None }),
            _ => None,
        }
    }
}

/// What a person sets.
#[derive(Debug, Clone, PartialEq)]
pub struct Set {
    pub name: String,
    pub emoji: String,
    pub motto: String,
    /// False: done or not.
    pub counts: bool,
    pub goal: i64,
    pub unit: String,
    pub unit_name: String,
    pub step: i64,
    pub freq: Freq,
    pub start: NaiveDate,
    pub slot: String,
    /// `HH:MM`
    pub reminders: Vec<String>,
}

impl Set {
    pub fn json(&self) -> Value {
        json!({
            "name": self.name, "emoji": self.emoji, "motto": self.motto, "kind": if self.counts { "amount" } else { "check" },
            "goal": num(self.goal), "unit": self.unit, "unit_name": self.unit_name, "step": num(self.step), "freq": self.freq.json(),
            "start": day::write(self.start), "slot": self.slot, "reminders": self.reminders,
        })
    }

    /// Every day, any time, done or not, from `start`.
    pub fn plain(name: &str, start: NaiveDate) -> Self {
        Set {
            name: name.into(),
            emoji: "⭐".into(),
            motto: String::new(),
            counts: false,
            goal: 100,
            unit: "times".into(),
            unit_name: String::new(),
            step: 100,
            freq: DAILY,
            start,
            slot: "any".into(),
            reminders: vec![],
        }
    }
}

/// How much one press adds when the person does not say.
pub fn default_step(unit: &str, goal: i64) -> i64 {
    if matches!(unit, "times" | "cups") { goal.min(100) } else { goal }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Habit {
    pub id: i64,
    pub set: Set,
    pub archived: bool,
    pub sample: bool,
    pub ver: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mark {
    #[default]
    None,
    Missed,
    Skipped,
}

impl Mark {
    pub fn as_str(self) -> &'static str {
        match self {
            Mark::None => "",
            Mark::Missed => "missed",
            Mark::Skipped => "skipped",
        }
    }

    pub fn of(s: &str) -> Self {
        match s {
            "missed" => Mark::Missed,
            "skipped" => Mark::Skipped,
            _ => Mark::None,
        }
    }
}

/// A line read from what a person wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Add,
    Total,
    Done,
    Missed,
    Skipped,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Action::Add => "add",
            Action::Total => "total",
            Action::Done => "done",
            Action::Missed => "missed",
            Action::Skipped => "skipped",
        }
    }

    pub fn of(s: &str) -> Option<Self> {
        [Action::Add, Action::Total, Action::Done, Action::Missed, Action::Skipped].into_iter().find(|a| a.as_str() == s)
    }
}

/// A record found in a text, not checked against what is saved.
#[derive(Debug, Clone, PartialEq)]
pub struct FoundRow {
    pub habit_id: i64,
    pub date: NaiveDate,
    pub action: Action,
    /// None with `Add` or `Total`: the person has to fill it.
    pub amount: Option<i64>,
    pub note: String,
    pub quote: String,
    /// Fields the reader decided by itself: `habit`, `date`, `amount`.
    pub guess: Vec<&'static str>,
    /// Fields the person has to look at: `amount`.
    pub check: Vec<&'static str>,
    /// Written after midnight without a day: offer the day before.
    pub offer_yesterday: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FoundHabit {
    pub set: Set,
    pub quote: String,
    /// Names of the fields of `Set::json` the reader decided by itself.
    pub guess: Vec<&'static str>,
    /// What the text says was done of it already.
    pub did: Vec<Did>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Did {
    pub date: NaiveDate,
    /// In the unit of the habit.
    pub amount: Option<i64>,
    pub guess: Vec<&'static str>,
    pub check: Vec<&'static str>,
    pub offer_yesterday: bool,
}

/// Something of the text that no habit fits.
#[derive(Debug, Clone, PartialEq)]
pub struct Loose {
    pub quote: String,
    /// What a habit made of it would be called.
    pub name: String,
    /// None: only wished for.
    pub action: Option<Action>,
    pub date: NaiveDate,
    /// In `unit`.
    pub amount: Option<i64>,
    /// One of `UNITS`, or empty when the text has none.
    pub unit: String,
    pub unit_name: String,
    pub guess: Vec<&'static str>,
    pub check: Vec<&'static str>,
    pub offer_yesterday: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Found {
    pub by_rules: bool,
    pub rows: Vec<FoundRow>,
    pub habits: Vec<FoundHabit>,
    pub unmatched: Vec<Loose>,
    /// More than 30 records: the rest was left out.
    pub more: bool,
}

/// Hundredths as a number.
pub fn num(hundredths: i64) -> Value {
    if hundredths % 100 == 0 { json!(hundredths / 100) } else { json!(hundredths as f64 / 100.0) }
}

/// A number with at most two decimals, as hundredths.
pub fn hundredths(v: &Value) -> Option<i64> {
    let x = v.as_f64().filter(|x| x.is_finite() && x.abs() < 1e12)? * 100.0;
    ((x - x.round()).abs() < 1e-6 * x.abs().max(1.0)).then_some(x.round() as i64)
}

/// One line without extra spaces, at most `max` letters.
pub fn clip(s: &str, max: usize) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect::<String>().trim_end().to_string()
}
