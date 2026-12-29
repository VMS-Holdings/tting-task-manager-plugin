//! One account, holding or loan: what it holds, how its boxes are read and written, and where it is kept.
use crate::dec::{self, Dec, HUNDRED};
use crate::money::{self, CURRENCIES, TOP, places};
use crate::rpc::{Out, s, user};
use crate::{day, db};
use chrono::NaiveDate;
use rusqlite::{Connection, Row};
use serde_json::{Map, Value, json};

pub const NAME: usize = 40;
pub const PLACE: usize = 30;
const MEMO: usize = 200;
pub const QTY_PLACES: u32 = 8;
pub const PRICE_PLACES: u32 = 6;
pub const RATE_PLACES: u32 = 3;
pub const BOXES: [&str; 8] = ["amount", "qty", "avg", "price", "cost", "value", "rate", "end_date"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Cash,
    Invest,
    Other,
    Loan,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Cash, Kind::Invest, Kind::Other, Kind::Loan];

    pub fn id(self) -> &'static str {
        match self {
            Kind::Cash => "cash",
            Kind::Invest => "invest",
            Kind::Other => "other",
            Kind::Loan => "loan",
        }
    }

    pub fn read(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.id() == s)
    }

    fn has_rate(self) -> bool {
        [Kind::Cash, Kind::Loan].contains(&self)
    }

    fn has_end(self) -> bool {
        self != Kind::Other
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Units,
    Total,
}

impl Mode {
    pub fn id(self) -> &'static str {
        if self == Mode::Units { "units" } else { "total" }
    }

    pub fn read(s: &str) -> Option<Mode> {
        [Mode::Units, Mode::Total].into_iter().find(|m| m.id() == s)
    }
}

/// The numbers of an item, as a record keeps them too. `amount`, `cost` and `value` are in the smallest unit of its currency.
#[derive(Clone, Debug, Default, PartialEq, Hash)]
pub struct Vals {
    pub mode: Option<Mode>,
    pub amount: Option<i64>,
    pub qty: Option<Dec>,
    pub avg: Option<Dec>,
    pub price: Option<Dec>,
    pub cost: Option<i64>,
    pub value: Option<i64>,
}

/// `None` when it is more than an amount can be.
pub fn product(a: Dec, b: Dec, places: u32) -> Option<i64> {
    a.checked_mul(b).and_then(|d| dec::minor(d, places)).filter(|n| *n <= TOP)
}

impl Vals {
    /// What it is worth now, when the person told.
    pub fn market(&self, places: u32) -> Option<i64> {
        match self.mode {
            Some(Mode::Units) => product(self.qty?, self.price?, places),
            Some(Mode::Total) => self.value,
            None => self.amount,
        }
    }

    pub fn cost(&self, places: u32) -> Option<i64> {
        match self.mode {
            Some(Mode::Units) => product(self.qty?, self.avg?, places),
            Some(Mode::Total) => self.cost,
            None => None,
        }
    }

    /// What it adds to the sums: an investment without a price now counts with its cost.
    pub fn worth(&self, places: u32) -> i64 {
        self.market(places).or(self.cost(places)).unwrap_or(0)
    }
}

#[derive(Clone, Debug, PartialEq, Hash)]
pub struct Item {
    pub id: i64,
    pub kind: Kind,
    pub name: String,
    pub place: String,
    pub memo: String,
    pub cur: String,
    pub vals: Vals,
    pub rate: Option<Dec>,
    pub end_date: Option<NaiveDate>,
    pub checked_on: NaiveDate,
    pub existing: bool,
    pub closed_on: Option<NaiveDate>,
    pub closed_value: Option<i64>,
    pub sample: bool,
}

impl Item {
    pub fn places(&self) -> u32 {
        places(&self.cur)
    }

    pub fn worth(&self) -> i64 {
        self.vals.worth(self.places())
    }

    pub fn open(&self) -> bool {
        self.closed_on.is_none()
    }

    pub fn mode(&self) -> Option<&'static str> {
        self.vals.mode.map(Mode::id)
    }

    /// The boxes of an item as a person of this language reads and types them. A box its kind does not have is empty.
    pub fn boxes(&self, lang: &str) -> Value {
        let (v, p) = (&self.vals, self.places());
        let bare = |n: Option<i64>| n.map_or(String::new(), |n| money::bare(n, &self.cur, lang));
        let dec = |d: Option<Dec>, least| d.map_or(String::new(), |d| money::write(d, least, lang));
        json!({ "amount": bare(v.amount), "qty": dec(v.qty, 0), "avg": dec(v.avg, p), "price": dec(v.price, p), "cost": bare(v.cost), "value": bare(v.value),
            "rate": dec(self.rate, 0), "end_date": self.end_date.map(day::write).unwrap_or_default() })
    }

    /// Everything a waiting preview was made from, to tell whether it is still so.
    pub fn plain(&self) -> Value {
        let v = &self.vals;
        json!([self.name, self.place, self.mode(), v.amount, dec::text(v.qty), dec::text(v.avg), dec::text(v.price), v.cost, v.value, dec::text(self.rate), self.end_date.map(day::write)])
    }

    /// Whether the values were written again, not only the name or how many there are.
    pub fn told_anew(&self, was: &Vals) -> bool {
        let now = &self.vals;
        let told = |v: &Vals| (v.amount, v.price, v.value);
        told(now) != told(was) || (now.market(self.places()).is_none() && (now.avg, now.cost) != (was.avg, was.cost))
    }
}

/// What is wrong with one box: the box, the locale key of the reason, and what the text needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Bad(pub &'static str, pub &'static str, pub Value);

pub fn bad(field: &'static str, key: &'static str) -> Bad {
    Bad(field, key, json!({}))
}

impl Bad {
    pub fn why(&self) -> Value {
        json!({ "key": self.1, "vars": self.2 })
    }
}

pub fn told(bads: &[Bad]) -> Value {
    Value::Object(bads.iter().rev().map(|b| (b.0.to_string(), b.why())).collect::<Map<_, _>>())
}

pub fn clip(text: &str, most: usize) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect::<String>().trim_end().to_string()
}

/// How names and places are compared: small letters and digits only.
pub fn same(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// A number of the smallest unit, from what a person typed.
pub fn read_amount(text: &str, cur: &str, lang: &str) -> Result<i64, &'static str> {
    let (d, unit) = money::typed(text, lang).ok_or("bad.amount")?;
    if d > dec::major(TOP, places(cur)) {
        return Err("bad.amount_top");
    }
    dec::exact(d, places(cur)).filter(|_| unit.is_none_or(|u| u == cur)).ok_or("bad.amount")
}

pub fn read_price(text: &str, cur: &str, lang: &str) -> Result<Dec, &'static str> {
    let (d, _) = money::typed(text, lang).filter(|x| x.1.is_none_or(|u| u == cur)).ok_or("bad.number")?;
    if d > dec::major(TOP, places(cur)) { Err("bad.amount_top") } else { Ok(dec::round(d, PRICE_PLACES)) }
}

pub fn read_qty(text: &str, lang: &str) -> Result<Dec, &'static str> {
    let d = money::typed(text, lang).filter(|x| x.1.is_none()).map(|x| dec::round(x.0, QTY_PLACES));
    d.filter(|d| *d > Dec::ZERO && *d <= Dec::from(TOP)).ok_or("bad.qty")
}

/// Reads `{kind, name, place, memo, currency, mode, boxes, existing}`. `was` is the item it changes: its kind and currency stay.
/// What could be read comes back along with what is wrong, so a screen can show sums while a person types.
pub fn read(v: &Value, was: Option<&Item>, lang: &str, today: NaiveDate) -> (Item, Vec<Bad>) {
    let mut bads = vec![];
    let text = |k: &str| s(&v["boxes"], k);
    let kind = was.map(|w| w.kind).or_else(|| Kind::read(&s(v, "kind"))).unwrap_or_else(|| {
        bads.push(bad("kind", "bad.kind"));
        Kind::Cash
    });
    let cur = was.map(|w| w.cur.clone()).or_else(|| Some(s(v, "currency")).filter(|c| CURRENCIES.contains(&c.as_str()))).unwrap_or_else(|| {
        bads.push(bad("currency", "bad.currency"));
        "USD".into()
    });
    let name = clip(&s(v, "name"), NAME);
    if name.is_empty() {
        bads.push(bad("name", "bad.name"));
    }
    let mut vals = Vals::default();
    if kind == Kind::Invest {
        let mode = Mode::read(&s(v, "mode")).unwrap_or(if text("qty").is_empty() { Mode::Total } else { Mode::Units });
        vals.mode = Some(mode);
        read_invest(&mut vals, &text, &cur, lang, &mut bads);
    } else {
        vals.amount = read_amount(&text("amount"), &cur, lang).map_err(|key| bads.push(bad("amount", key))).ok();
    }
    let mut rate = None;
    if kind.has_rate() && !text("rate").is_empty() {
        rate = money::typed(&text("rate").replace(['%', '％'], ""), lang).filter(|x| x.1.is_none() && x.0 <= HUNDRED).map(|x| dec::round(x.0, RATE_PLACES));
        if rate.is_none() {
            bads.push(bad("rate", "bad.rate"));
        }
    }
    let mut end_date = None;
    if kind.has_end() && !text("end_date").is_empty() {
        end_date = day::read(&text("end_date"));
        if end_date.is_none() {
            bads.push(bad("end_date", "bad.date"));
        }
    }
    let item = Item {
        id: was.map_or(0, |w| w.id),
        kind,
        name,
        place: clip(&s(v, "place"), PLACE),
        memo: match &v["memo"] {
            Value::String(m) => m.trim().chars().take(MEMO).collect(),
            _ => was.map(|w| w.memo.clone()).unwrap_or_default(),
        },
        cur,
        vals,
        rate,
        end_date,
        checked_on: was.map_or(today, |w| w.checked_on),
        existing: was.map_or(v["existing"] == true, |w| w.existing),
        closed_on: None,
        closed_value: None,
        sample: was.is_some_and(|w| w.sample),
    };
    (item, bads)
}

fn read_invest(vals: &mut Vals, text: &impl Fn(&str) -> String, cur: &str, lang: &str, bads: &mut Vec<Bad>) {
    if vals.mode == Some(Mode::Units) {
        vals.qty = read_qty(&text("qty"), lang).map_err(|key| bads.push(bad("qty", key))).ok();
        let mut one = |k: &'static str| if text(k).is_empty() { None } else { read_price(&text(k), cur, lang).map_err(|key| bads.push(bad(k, key))).ok() };
        (vals.avg, vals.price) = (one("avg"), one("price"));
        if text("avg").is_empty() && text("price").is_empty() {
            bads.push(bad("price", "bad.unit_price"));
        }
        for (k, unit) in [("avg", vals.avg), ("price", vals.price)] {
            if let (Some(q), Some(u)) = (vals.qty, unit)
                && product(q, u, places(cur)).is_none()
            {
                bads.push(bad(k, "bad.amount_top"));
            }
        }
    } else {
        let mut one = |k: &'static str| if text(k).is_empty() { None } else { read_amount(&text(k), cur, lang).map_err(|key| bads.push(bad(k, key))).ok() };
        (vals.cost, vals.value) = (one("cost"), one("value"));
        if text("cost").is_empty() && text("value").is_empty() {
            bads.push(bad("value", "bad.worth"));
        }
    }
}

// ---------- the table ----------

const COLUMNS: &str = "id, kind, name, place, memo, currency, mode, amount, qty, avg, price, cost, value, rate, end_date, checked_on, existing, closed_on, closed_value, sample";

pub fn dec_at(r: &Row<'_>, n: &str) -> rusqlite::Result<Option<Dec>> {
    Ok(r.get::<_, Option<String>>(n)?.and_then(|t| dec::read(&t)))
}

pub fn vals_of(r: &Row<'_>) -> rusqlite::Result<Vals> {
    Ok(Vals {
        mode: r.get::<_, Option<String>>("mode")?.and_then(|m| Mode::read(&m)),
        amount: r.get("amount")?,
        qty: dec_at(r, "qty")?,
        avg: dec_at(r, "avg")?,
        price: dec_at(r, "price")?,
        cost: r.get("cost")?,
        value: r.get("value")?,
    })
}

fn row(r: &Row<'_>) -> rusqlite::Result<Item> {
    let date = |k: &str| r.get::<_, Option<String>>(k).map(|d| d.and_then(|d| day::read(&d)));
    Ok(Item {
        id: r.get("id")?,
        kind: Kind::read(&r.get::<_, String>("kind")?).unwrap_or(Kind::Other),
        name: r.get("name")?,
        place: r.get("place")?,
        memo: r.get("memo")?,
        cur: r.get("currency")?,
        vals: vals_of(r)?,
        rate: dec_at(r, "rate")?,
        end_date: date("end_date")?,
        checked_on: date("checked_on")?.unwrap_or_default(),
        existing: r.get("existing")?,
        closed_on: date("closed_on")?,
        closed_value: r.get("closed_value")?,
        sample: r.get("sample")?,
    })
}

/// Every item, the closed ones too.
pub fn all(c: &Connection) -> Out<Vec<Item>> {
    Ok(db::all(c, &format!("SELECT {COLUMNS} FROM items ORDER BY id"), [], row)?)
}

pub fn get(c: &Connection, id: i64) -> Out<Option<Item>> {
    Ok(db::one(c, &format!("SELECT {COLUMNS} FROM items WHERE id = ?1"), [id], row)?)
}

/// An item that is still there and not closed.
pub fn open(c: &Connection, id: i64) -> Out<Item> {
    get(c, id)?.filter(Item::open).ok_or_else(|| user("error.gone"))
}

pub fn count(c: &Connection) -> Out<i64> {
    Ok(db::count(c, "SELECT count(*) FROM items", [])?)
}

/// Writes an item: a new one when its id is 0. Gives its id.
pub fn put(c: &Connection, i: &Item) -> Out<i64> {
    let (v, now) = (&i.vals, day::now_ms());
    c.execute(
        "INSERT INTO items (id, kind, name, place, memo, currency, mode, amount, qty, avg, price, cost, value, rate, end_date, checked_on, existing, closed_on, closed_value, sample, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?21)
         ON CONFLICT (id) DO UPDATE SET name = excluded.name, place = excluded.place, memo = excluded.memo, mode = excluded.mode, amount = excluded.amount, qty = excluded.qty, avg = excluded.avg,
         price = excluded.price, cost = excluded.cost, value = excluded.value, rate = excluded.rate, end_date = excluded.end_date, checked_on = excluded.checked_on, existing = excluded.existing,
         closed_on = excluded.closed_on, closed_value = excluded.closed_value, sample = excluded.sample, updated_at = excluded.updated_at",
        rusqlite::params![
            (i.id > 0).then_some(i.id), i.kind.id(), i.name, i.place, i.memo, i.cur, i.mode(), v.amount, dec::text(v.qty), dec::text(v.avg), dec::text(v.price), v.cost, v.value,
            dec::text(i.rate), i.end_date.map(day::write), day::write(i.checked_on), i.existing, i.closed_on.map(day::write), i.closed_value, i.sample, now
        ],
    )?;
    Ok(if i.id > 0 { i.id } else { c.last_insert_rowid() })
}

/// Marks an item as no longer there. `kept` are its values just before, which come back when it is opened again.
pub fn closed(mut i: Item, kept: Vals, today: NaiveDate) -> Item {
    i.vals = kept;
    i.closed_value = Some(i.worth());
    i.closed_on = Some(today);
    i
}
