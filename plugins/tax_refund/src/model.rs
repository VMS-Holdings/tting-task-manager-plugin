//! What the person wrote, as the calculation reads it. The same names are used in the database, on the screen and in the tools.
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

/// The most won one box takes.
pub const TOP: i64 = 10_000_000_000;
/// `person` of what was spent for oneself.
pub const ME: i64 = 0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tri {
    Yes,
    No,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PayKind {
    #[default]
    Annual,
    Month,
    Total,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeldKind {
    #[default]
    Month,
    Total,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sme {
    #[default]
    None,
    /// 15 to 34 years old: 90%.
    Youth,
    /// 60 and over, disabled, back after a career break: 70%.
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    #[default]
    Spouse,
    Child,
    Parent,
    Sibling,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Born {
    #[default]
    No,
    First,
    Second,
    Third,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Married {
    /// Not registered in 2026.
    No,
    ThisYear,
    /// 2024 or 2025, and the credit was taken then.
    Before,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Me,
    #[default]
    School,
    Univ,
}

macro_rules! cats {
    ($($name:ident $key:literal),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Cat { $($name),* }
        impl Cat {
            pub const ALL: &[Cat] = &[$(Cat::$name),*];
            pub fn key(self) -> &'static str { match self { $(Cat::$name => $key),* } }
        }
    };
}
cats! {
    CardCredit "card_credit", CardDebit "card_debit", CardMarket "card_market", CardTransit "card_transit", CardCulture "card_culture",
    Insurance "insurance", InsuranceDisabled "insurance_disabled", Medical "medical", Glasses "glasses", Postpartum "postpartum",
    Tuition "tuition", Academy "academy", Uniform "uniform", Rent "rent", HousingSub "housing_sub", JeonseLoan "jeonse_loan",
    Mortgage "mortgage", PensionSaving "pension_saving", Irp "irp", PublicPension "public_pension",
    Donation "donation", Religious "religious", Hometown "hometown",
}

impl Cat {
    pub fn read(key: &str) -> Option<Cat> {
        Cat::ALL.iter().copied().find(|c| c.key() == key)
    }

    /// Counts only what was paid for oneself: no `person` is asked.
    pub fn only_me(self) -> bool {
        use Cat::*;
        matches!(self, Rent | HousingSub | JeonseLoan | Mortgage | PensionSaving | Irp | PublicPension | Hometown)
    }

    /// Counts only the months with a job.
    pub fn by_month(self) -> bool {
        use Cat::*;
        !matches!(self, PensionSaving | Irp | PublicPension | Donation | Religious | Hometown)
    }

    /// The group it is listed under.
    pub fn area(self) -> &'static str {
        use Cat::*;
        match self {
            CardCredit | CardDebit | CardMarket | CardTransit | CardCulture => "card",
            Medical | Glasses | Postpartum => "medical",
            Tuition | Academy | Uniform => "education",
            Insurance | InsuranceDisabled => "insurance",
            Rent | JeonseLoan | Mortgage => "home",
            HousingSub | PensionSaving | Irp | PublicPension => "saving",
            Donation | Religious | Hometown => "donation",
        }
    }
}
pub const AREAS: [&str; 7] = ["card", "medical", "education", "insurance", "home", "saving", "donation"];

#[derive(Clone, PartialEq, Hash, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Job {
    pub name: String,
    pub from: i64,
    pub to: i64,
    pub pay_kind: PayKind,
    pub pay: i64,
    pub bonus: Option<i64>,
    pub held_kind: HeldKind,
    pub pension: Option<i64>,
    pub health: Option<i64>,
    pub employment: Option<i64>,
    pub income_tax: Option<i64>,
    pub local_tax: Option<i64>,
    pub bonus_tax: Option<i64>,
    pub sme: Sme,
    /// Papers the person has at hand, by the keys of `doc.*`.
    pub docs: Vec<String>,
}
impl Default for Job {
    fn default() -> Self {
        Job { name: String::new(), from: 1, to: 12, pay_kind: PayKind::Annual, pay: 0, bonus: None, held_kind: HeldKind::Month, pension: None, health: None, employment: None, income_tax: None, local_tax: None, bonus_tax: None, sme: Sme::None, docs: vec![] }
    }
}

#[derive(Clone, PartialEq, Hash, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Side {
    pub name: String,
    pub month: i64,
    pub gross: i64,
}

#[derive(Clone, PartialEq, Hash, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Person {
    pub relation: Relation,
    pub name: String,
    pub birth_year: Option<i64>,
    pub disabled: bool,
    /// Yearly income at or under 1,000,000 won.
    pub low_income: Tri,
    /// Someone else already takes the deduction for this person.
    pub claimed: Tri,
    pub born: Born,
    pub docs: Vec<String>,
}

#[derive(Clone, PartialEq, Hash, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Spend {
    pub category: Cat,
    pub title: String,
    pub amount: i64,
    pub refunded: i64,
    pub from: i64,
    pub to: i64,
    /// `ME` or the id of a family record. That record may be gone.
    pub person: i64,
    pub stage: Stage,
    /// Of `mortgage`, in 10,000 won: 2000, 1800, 800 or 600.
    pub cap: i64,
    pub docs: Vec<String>,
}
impl Default for Spend {
    fn default() -> Self {
        Spend { category: Cat::CardCredit, title: String::new(), amount: 0, refunded: 0, from: 1, to: 12, person: ME, stage: Stage::School, cap: 600, docs: vec![] }
    }
}

#[derive(Clone, PartialEq, Hash, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Todo {
    pub text: String,
    /// `YYYY-MM-DD`.
    pub due: Option<String>,
    pub category: Option<Cat>,
    pub amount: Option<i64>,
    pub done: bool,
    /// The spending written down for it.
    pub spend: Option<i64>,
}

#[derive(Clone, PartialEq, Hash, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Me {
    pub birth_year: Option<i64>,
    pub disabled: Tri,
    pub no_home: Tri,
    pub householder: Tri,
    pub rent_home_ok: Tri,
    pub mortgage_home_ok: Tri,
    pub married: Married,
    pub single_parent: Tri,
    pub woman: Tri,
    /// 3.3% income of 36,000,000 won or more in 2025.
    pub side_big: Tri,
    pub side_expense: Option<i64>,
    /// In tenths of a percent.
    pub side_rate: i64,
    pub docs: Vec<String>,
    /// Claims the person said no to: `rent`, `parent`, `sme`.
    pub nope: Vec<String>,
}
impl Default for Me {
    fn default() -> Self {
        Me { birth_year: None, disabled: Tri::Unknown, no_home: Tri::Unknown, householder: Tri::Unknown, rent_home_ok: Tri::Unknown, mortgage_home_ok: Tri::Unknown, married: Married::Unknown, single_parent: Tri::Unknown, woman: Tri::Unknown, side_big: Tri::Unknown, side_expense: None, side_rate: 641, docs: vec![], nope: vec![] }
    }
}

/// One saved record. `v` counts its changes.
#[derive(Clone, PartialEq, Hash, Debug)]
pub struct Rec<T> {
    pub id: i64,
    pub v: i64,
    pub sample: bool,
    pub body: T,
}
impl<T: Serialize> Rec<T> {
    /// The body with `id`, `v` and `sample` beside its own fields.
    pub fn json(&self) -> Value {
        let mut out = to(&self.body);
        out["id"] = self.id.into();
        out["v"] = self.v.into();
        out["sample"] = self.sample.into();
        out
    }
}

/// Everything the tax is worked out from.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Data {
    pub me: Me,
    pub jobs: Vec<Rec<Job>>,
    pub sides: Vec<Rec<Side>>,
    pub family: Vec<Rec<Person>>,
    pub spends: Vec<Rec<Spend>>,
}

pub fn to<T: Serialize>(body: &T) -> Value {
    serde_json::to_value(body).unwrap_or_default()
}

/// Reads a body that was checked before it was saved.
pub fn of<T: DeserializeOwned + Default>(body: &Value) -> T {
    serde_json::from_value(body.clone()).unwrap_or_default()
}

/// A sentence for the screen: a locale key and what goes in it. Money is `{"won": n}`, another text is `{"t": key}`.
#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Note {
    pub key: &'static str,
    pub vars: Value,
}
pub fn note(key: &'static str, vars: Value) -> Note {
    Note { key, vars }
}
pub fn won(n: i64) -> Value {
    serde_json::json!({ "won": n })
}
