//! Made-up accounts and four months of records, so a first look is not an empty page.
use crate::app::Ctx;
use crate::dec::{self, Dec};
use crate::items::{self, Item, Kind, Mode, Vals};
use crate::money::{self, places};
use crate::records::{self, put_rate};
use crate::rpc::{Out, user};
use crate::sums::Rates;
use crate::{day, db};
use chrono::Duration;
use rusqlite::Connection;
use serde_json::{Value, json};

const DAYS: [i64; 4] = [122, 91, 61, 30];
const CHECKING: [i64; 4] = [1_900_000, 2_350_000, 2_050_000, 2_480_000];
const STOCK_A: [i64; 4] = [57_000, 61_000, 59_500, 66_000];
const STOCK_B: [i64; 4] = [149_000, 141_000, 133_000, 126_000];
/// In cents, whatever the base currency is.
const ETF: [i64; 4] = [43_200, 44_050, 43_600, 45_500];
const PENSION: [(i64, i64); 4] = [(4_800_000, 4_950_000), (5_100_000, 5_330_000), (5_400_000, 5_620_000), (5_700_000, 6_120_000)];
const LOAN: [i64; 4] = [47_200_000, 46_800_000, 46_400_000, 46_000_000];
const DEPOSIT: i64 = 20_000_000;
const HOUSING: i64 = 80_000_000;
const DEPOSIT_END: i64 = 23;
const LOAN_END: i64 = 442;

/// Sample amounts are written in won and turned into the smallest unit of the base currency.
fn of_won(won: i64, base: &str) -> i64 {
    match base {
        "KRW" => won,
        "CNY" | "BRL" => won / 2,
        _ => won / 10,
    }
}

/// The foreign currency of the sample, its rate in the text, and its rates in the records.
fn foreign(base: &str) -> (&'static str, Dec, [Dec; 4]) {
    if base == "KRW" {
        return ("USD", Dec::from(1400), [1360, 1370, 1390, 1380].map(Dec::from));
    }
    let (cur, rate) = match base {
        "JPY" => ("USD", Dec::from(150)),
        "EUR" => ("USD", Dec::new(9, 1)),
        "GBP" => ("USD", Dec::new(8, 1)),
        "CNY" => ("USD", Dec::from(7)),
        "BRL" => ("USD", Dec::from(5)),
        _ => ("EUR", Dec::new(11, 1)),
    };
    (cur, rate, [970, 980, 990, 985].map(|k| dec::round(rate * Dec::new(k, 3), 4)))
}

fn units(qty: i64, avg: Dec, price: Dec) -> Vals {
    Vals { mode: Some(Mode::Units), qty: Some(Dec::from(qty)), avg: Some(avg), price: Some(price), ..Vals::default() }
}

fn amount(n: i64) -> Vals {
    Vals { amount: Some(n), ..Vals::default() }
}

/// The items as they were on the `n`th record.
fn items_at(ctx: &Ctx, base: &str, n: usize) -> Vec<Item> {
    let t = |key: &str| ctx.texts.t(&ctx.lang, &format!("sample.{key}"), &[]);
    let won = |x: i64| of_won(x, base);
    let each = |x: i64| dec::major(won(x), places(base));
    let (cur, ..) = foreign(base);
    let end = |days: i64| Some(ctx.today + Duration::days(days));
    let one = |kind: Kind, name: &str, place: Option<&str>, vals: Vals| Item {
        id: 0, kind, name: t(name), place: place.map(t).unwrap_or_default(), memo: String::new(), cur: base.into(), vals, rate: None, end_date: None,
        checked_on: day::ago(ctx.today, DAYS[3]), existing: false, closed_on: None, closed_value: None, sample: true,
    };
    let (bank, broker) = (Some("bank"), Some("broker"));
    let total = |(cost, value): (i64, i64)| Vals { mode: Some(Mode::Total), cost: Some(won(cost)), value: Some(won(value)), ..Vals::default() };
    vec![
        one(Kind::Cash, "checking", bank, amount(won(CHECKING[n]))),
        Item { rate: Some(Dec::new(32, 1)), end_date: end(DEPOSIT_END), ..one(Kind::Cash, "deposit", bank, amount(won(DEPOSIT))) },
        one(Kind::Invest, "stock_a", broker, units(20, each(58_000), each(STOCK_A[n]))),
        one(Kind::Invest, "stock_b", broker, units(12, each(145_000), each(STOCK_B[n]))),
        Item { cur: cur.into(), ..one(Kind::Invest, etf_name(base), broker, units(8, Dec::from(410), Dec::new(ETF[n], 2))) },
        one(Kind::Invest, "pension", None, total(PENSION[n])),
        one(Kind::Other, "housing", None, amount(won(HOUSING))),
        Item { rate: Some(Dec::new(42, 1)), end_date: end(LOAN_END), ..one(Kind::Loan, "loan", None, amount(won(LOAN[n]))) },
    ]
}

fn etf_name(base: &str) -> &'static str {
    if base == "USD" { "etf_eu" } else { "etf_us" }
}

pub fn load(ctx: &Ctx, c: &Connection) -> Out<usize> {
    if items::count(c)? > 0 {
        return Err(user("error.not_empty"));
    }
    let base = records::base(c, &ctx.lang)?;
    records::keep_base(c, &base)?;
    let (cur, _, then) = foreign(&base);
    let mut ids = vec![];
    for i in items_at(ctx, &base, 3) {
        ids.push(items::put(c, &i)?);
    }
    for (n, days) in DAYS.into_iter().enumerate() {
        let of = items_at(ctx, &base, n);
        let vals: Vec<(i64, &Vals)> = ids.iter().copied().zip(of.iter().map(|i| &i.vals)).collect();
        records::write(c, day::ago(ctx.today, days), &Rates { base: base.clone(), of: [(cur.to_string(), then[n])].into() }.json(), &vals)?;
    }
    c.execute("DELETE FROM rates", [])?;
    put_rate(c, cur, Some(then[3]), day::ago(ctx.today, DAYS[3]), true)?;
    db::put_setting(c, "sample_tried", &Value::Null)?;
    db::put_setting(c, "sample_offer", &Value::Null)?;
    db::touch(c)?;
    Ok(ids.len())
}

/// Sample items, and the records that hold nothing else.
pub fn count(c: &Connection) -> Out<(i64, i64)> {
    let records = "SELECT count(*) FROM records r WHERE EXISTS (SELECT 1 FROM record_items x WHERE x.date = r.date)
        AND NOT EXISTS (SELECT 1 FROM record_items x JOIN items i ON i.id = x.item_id WHERE x.date = r.date AND i.sample = 0)";
    Ok((db::count(c, "SELECT count(*) FROM items WHERE sample = 1", [])?, db::count(c, records, [])?))
}

/// Removes the sample items, changed or not, from everything. What the person added stays.
pub fn clear(ctx: &Ctx, c: &Connection) -> Out<()> {
    let ids = db::all(c, "SELECT id FROM items WHERE sample = 1", [], |r| r.get::<_, i64>(0))?;
    records::forget(c, &ids, &ctx.lang, ctx.today)?;
    c.execute("DELETE FROM looks", [])?;
    c.execute("DELETE FROM rates WHERE sample = 1 AND currency NOT IN (SELECT currency FROM items)", [])?;
    db::put_setting(c, "sample_offer", &Value::Null)?;
    Ok(db::touch(c)?)
}

/// New values of the sample as if copied from two apps.
pub fn text(ctx: &Ctx, base: &str) -> String {
    let lang = &ctx.lang;
    let t = |key: &str| ctx.texts.t(lang, &format!("sample.{key}"), &[]);
    let won = |x: i64| money::show(of_won(x, base), base, lang);
    let bare = |x: i64| money::bare(of_won(x, base), base, lang);
    let num = |d: Dec| money::write(d, 0, lang);
    let (cur, rate, _) = foreign(base);
    let etf = Rates { base: base.into(), of: [(cur.to_string(), rate)].into() }.base(374_800, cur).unwrap_or(0);
    let end = |days: i64| day::write(ctx.today + Duration::days(days));
    let vars = [
        ("bank", t("bank")), ("broker", t("broker")), ("checking", t("checking")), ("deposit", t("deposit")), ("stock_a", t("stock_a")), ("stock_b", t("stock_b")), ("etf", t(etf_name(base))),
        ("settle", t("settle")), ("pension", t("pension")), ("housing", t("housing")), ("loan", t("loan")),
        ("checking_amount", won(3_250_000)), ("deposit_amount", won(DEPOSIT)), ("card_amount", won(684_000)), ("settle_amount", won(412_000)), ("housing_amount", won(HOUSING)), ("loan_amount", won(45_600_000)),
        ("a_avg", bare(62_000)), ("a_price", bare(71_500)), ("a_value", won(2_145_000)), ("a_gain", format!("+{}", num(Dec::new(1532, 2)))),
        ("b_avg", bare(145_000)), ("b_price", bare(118_000)), ("b_value", won(1_416_000)), ("b_gain", num(Dec::new(-1862, 2))),
        ("etf_currency", cur.into()), ("etf_avg", money::write(Dec::from(410), 2, lang)), ("etf_price", money::write(Dec::new(46_850, 2), 2, lang)),
        ("fx", money::show_dec(rate, base, 0, lang)), ("total", money::show(of_won(2_145_000 + 1_416_000, base) + etf, base, lang)),
        ("pension_cost", won(6_000_000)), ("pension_value", won(6_540_000)), ("deposit_rate", num(Dec::new(32, 1))), ("loan_rate", num(Dec::new(42, 1))),
        ("deposit_end", end(DEPOSIT_END)), ("loan_end", end(LOAN_END)),
    ];
    ctx.texts.t(lang, "sample.text", &vars)
}

pub fn state(c: &Connection) -> Out<Value> {
    let (items, records) = count(c)?;
    let tried = db::setting(c, "sample_tried")? == true;
    Ok(json!({ "items": items, "records": records, "try": items > 0 && !tried, "offer": items > 0 && db::setting(c, "sample_offer")? == "on" }))
}
