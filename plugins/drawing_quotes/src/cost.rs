//! The arithmetic of a cost and a price. Nothing here knows the storage. Each amount of a line is rounded down once, and sums add up
//! the rounded lines, so that what the screen shows always adds up.
use crate::num::{self, Frac, NM, add};
use plugin_kit::rpc::{Out, user};
use plugin_kit::serde_json::{Map, Value};

pub type Fields = Map<String, Value>;
/// The amount for one quantity, or what is not filled in: rate, price, size, area or amount.
pub type Cell = Result<i64, &'static str>;

const MOST_MADE: i64 = 100_000_000;
const HOUR_CS: i64 = 360_000;
pub const FULL_BP: i64 = 10_000;
pub const MARGIN_MOST_BP: i64 = 9_500;
pub const MARKUP_MOST_BP: i64 = 100_000;

fn whole(v: &Fields, k: &str) -> Option<Frac> {
    v.get(k).and_then(num::int).map(Frac::whole)
}

fn millionths(v: &Fields, k: &str) -> Option<Frac> {
    let n = num::stored(v.get(k)?.as_f64()?, NM as f64)?;
    Some(Frac::new(n.into(), NM.into()))
}

/// An amount typed in 1/10000 of the usual unit, in the smallest unit.
fn smallest(e4: Frac, digits: u32) -> Out<Frac> {
    e4.times(Frac::new(10_i128.pow(digits), 10_000))
}

/// How many have to be made so that `quantity` are good.
pub fn make(quantity: i64, yield_bp: i64) -> Out<i64> {
    let n = Frac::new(i128::from(quantity) * i128::from(FULL_BP), yield_bp.into()).ceil()?;
    if n > MOST_MADE { Err(num::too_large()) } else { Ok(n) }
}

#[derive(Debug, Default, PartialEq)]
pub struct Stuff {
    pub amounts: Vec<Cell>,
    /// Bars or sheets for each quantity.
    pub counts: Option<Vec<i64>>,
    /// Parts out of one bar or sheet.
    pub pieces: Option<i64>,
    /// Of one part, in kg.
    pub weight: Option<f64>,
    pub warn: Option<&'static str>,
}

pub fn material(method: &str, per: &str, v: &Fields, makes: &[i64], digits: u32) -> Out<Stuff> {
    match method {
        "block" => block(per, v, makes, digits),
        "bar" => pieces(bar_pieces(v)?, "bar_short", whole(v, "bar_e4"), makes, digits),
        "sheet" => pieces(sheet_pieces(v)?, "sheet_small", whole(v, "sheet_e4"), makes, digits),
        _ => {
            let each = whole(v, "piece_e4");
            let amounts = makes.iter().map(|m| each.map_or(Ok(Err("amount")), |e| Ok(Ok(smallest(e.times(Frac::whole(*m))?, digits)?.floor()?)))).collect::<Out<_>>()?;
            Ok(Stuff { amounts, ..Stuff::default() })
        }
    }
}

fn block(per: &str, v: &Fields, makes: &[i64], digits: u32) -> Out<Stuff> {
    let allowance = millionths(v, "allowance").unwrap_or(Frac::whole(0));
    let (Some(x), Some(y), Some(z)) = (millionths(v, "x"), millionths(v, "y"), millionths(v, "z")) else {
        return Ok(Stuff { amounts: vec![Err("size"); makes.len()], ..Stuff::default() });
    };
    let cm3 = x.plus(allowance)?.times(y.plus(allowance)?)?.times(z.plus(allowance)?)?.times(Frac::new(1, 1000))?;
    let kg = millionths(v, "density").map(|d| cm3.times(d)?.times(Frac::new(1, 1000))).transpose()?;
    let used = if per == "cm3" { Some(cm3) } else { kg };
    let amounts = match used.zip(whole(v, "price_e4")) {
        None => vec![Err("price"); makes.len()],
        Some((used, price)) => {
            let each = smallest(used.times(price)?, digits)?;
            makes.iter().map(|m| Ok(Ok(each.times(Frac::whole(*m))?.floor()?))).collect::<Out<_>>()?
        }
    };
    Ok(Stuff { amounts, weight: kg.map(|k| (k.float() * 1e4).round() / 1e4), ..Stuff::default() })
}

fn bar_pieces(v: &Fields) -> Out<Option<i64>> {
    let none = Frac::whole(0);
    let or_none = |k| millionths(v, k).unwrap_or(none);
    let (Some(bar), Some(part)) = (millionths(v, "bar_length"), millionths(v, "part_length")) else { return Ok(None) };
    let each = part.plus(or_none("kerf"))?.plus(or_none("facing"))?;
    Ok(Some(bar.less(or_none("grip"))?.over(each)?.floor()?.max(0)))
}

fn sheet_pieces(v: &Fields) -> Out<Option<i64>> {
    let gap = millionths(v, "gap").unwrap_or(Frac::whole(0));
    let sorted = |a: &str, b: &str| -> Out<Option<(Frac, Frac)>> {
        let Some((a, b)) = millionths(v, a).zip(millionths(v, b)) else { return Ok(None) };
        let long = a.max(b)?;
        Ok(Some((long, if long == a { b } else { a })))
    };
    let (Some(sheet), Some(part)) = (sorted("sheet_l", "sheet_w")?, sorted("part_l", "part_w")?) else { return Ok(None) };
    let along = sheet.0.over(part.0.plus(gap)?)?.floor()?;
    let across = sheet.1.over(part.1.plus(gap)?)?.floor()?;
    Ok(Some(Frac::whole(along).times(Frac::whole(across))?.floor()?))
}

/// Parts out of whole bars or sheets. When not even one comes out, one bar or sheet is counted and the line says why.
fn pieces(found: Option<i64>, small: &'static str, price: Option<Frac>, makes: &[i64], digits: u32) -> Out<Stuff> {
    let Some(found) = found else { return Ok(Stuff { amounts: vec![Err("size"); makes.len()], ..Stuff::default() }) };
    let counts: Vec<i64> = makes.iter().map(|m| if found == 0 { Ok(1) } else { Frac::new((*m).into(), found.into()).ceil() }).collect::<Out<_>>()?;
    let amounts = counts.iter().map(|n| price.map_or(Ok(Err("price")), |p| Ok(Ok(smallest(p.times(Frac::whole(*n))?, digits)?.floor()?)))).collect::<Out<_>>()?;
    Ok(Stuff { amounts, counts: Some(counts), pieces: Some(found), weight: None, warn: (found == 0).then_some(small) })
}

/// `makes` goes with `quantities`. `area` is in 1/1000 mm².
pub fn operation(place: &str, v: &Fields, area: Option<i64>, quantities: &[i64], makes: &[i64], digits: u32) -> Out<Vec<Cell>> {
    if place == "outside" {
        return quantities.iter().map(|q| outside(v, area, *q, digits)).collect();
    }
    makes.iter().map(|m| inside(v, *m, digits)).collect()
}

fn inside(v: &Fields, made: i64, digits: u32) -> Out<Cell> {
    let none = Frac::whole(0);
    let (setup, run) = (whole(v, "setup_cs"), whole(v, "run_cs"));
    let (setup_rate, run_rate) = (whole(v, "setup_rate_e4"), whole(v, "run_rate_e4"));
    if setup.is_none() && run.is_none() {
        return Ok(Err(if setup_rate.is_none() && run_rate.is_none() { "rate" } else { "amount" }));
    }
    let (setup, run) = (setup.unwrap_or(none), run.unwrap_or(none));
    if (setup != none && setup_rate.is_none()) || (run != none && run_rate.is_none()) {
        return Ok(Err("rate"));
    }
    let share = |k, usual| whole(v, k).unwrap_or(Frac::whole(usual)).over(Frac::whole(FULL_BP));
    let busy = run.times(Frac::whole(made))?.over(share("efficiency_bp", FULL_BP)?)?;
    let people = share("attended_bp", FULL_BP)?.times(whole(v, "labor_rate_e4").unwrap_or(none))?.times(whole(v, "crew").unwrap_or(Frac::whole(1)))?;
    let sum = setup.times(setup_rate.unwrap_or(none))?.plus(busy.times(run_rate.unwrap_or(none))?)?.plus(busy.times(people)?)?;
    Ok(Ok(smallest(sum.over(Frac::whole(HOUR_CS))?, digits)?.floor()?))
}

fn outside(v: &Fields, area: Option<i64>, quantity: i64, digits: u32) -> Out<Cell> {
    let q = Frac::whole(quantity);
    let mut most = whole(v, "min_e4");
    let mut take = |x: Frac| -> Out<()> {
        most = Some(most.map_or(Ok(x), |m| m.max(x))?);
        Ok(())
    };
    if let Some(piece) = whole(v, "piece_e4") {
        take(piece.times(q)?)?;
    }
    if let Some(rate) = whole(v, "area_rate_e4") {
        let area = if rate == Frac::whole(0) { Some(0) } else { area };
        let Some(area) = area else { return Ok(Err("area")) };
        take(rate.times(Frac::new(area.into(), 100_000))?.times(q)?)?;
    }
    most.map_or(Ok(Err("price")), |m| Ok(Ok(smallest(m, digits)?.floor()?)))
}

/// What a price line adds to the cost of its part of the table.
pub fn added(cost: i64, mode: &str, bp: i64) -> Out<i64> {
    let rate = if mode == "margin" { Frac::new(bp.into(), (FULL_BP - bp).into()) } else { Frac::new(bp.into(), FULL_BP.into()) };
    Frac::whole(cost).times(rate)?.floor()
}

pub fn check_rate(mode: &str, bp: i64) -> Out<i64> {
    let most = if mode == "margin" { MARGIN_MOST_BP } else { MARKUP_MOST_BP };
    if (0..=most).contains(&bp) { Ok(bp) } else { Err(user("error.bad_rate")) }
}

/// The price of one, rounded down to `places` decimals, in 1/10000 of the usual unit.
pub fn unit_price(total: i64, quantity: i64, digits: u32, places: u32) -> Out<i64> {
    let steps = Frac::whole(total).times(Frac::new(10_i128.pow(places), 10_i128.pow(digits)))?.over(Frac::whole(quantity))?.floor()?;
    Frac::whole(steps).times(Frac::whole(10_i64.pow(4 - places)))?.floor()
}

pub fn total_of(unit_e4: i64, quantity: i64, digits: u32) -> Out<i64> {
    smallest(Frac::whole(unit_e4).times(Frac::whole(quantity))?, digits)?.floor()
}

/// In 1/100 %, `None` of nothing.
pub fn share(part: i64, of: i64) -> Out<Option<i64>> {
    if of == 0 { Ok(None) } else { Frac::new(i128::from(part) * i128::from(FULL_BP), of.into()).round().map(Some) }
}

/// What is cut away of a block, in 1/100 %. Sides in nm, the volume in 1/1000 mm³.
pub fn removal(volume: i64, sides: [i64; 3]) -> Out<i64> {
    let kept = Frac::new(volume.into(), 1000).over(box_mm3(sides)?)?;
    Frac::whole(1).less(kept)?.times(Frac::whole(FULL_BP))?.round()
}

pub fn volume_after(removal_bp: i64, sides: [i64; 3]) -> Out<i64> {
    let mm3 = box_mm3(sides)?.times(Frac::new((FULL_BP - removal_bp).into(), FULL_BP.into()))?;
    mm3.times(Frac::whole(1000))?.round_wide()
}

pub fn holds(volume: i64, sides: [i64; 3]) -> Out<bool> {
    Ok(box_mm3(sides)?.less(Frac::new(volume.into(), 1000))?.float() >= 0.0)
}

fn box_mm3(sides: [i64; 3]) -> Out<Frac> {
    sides.iter().try_fold(Frac::whole(1), |a, s| a.times(Frac::new((*s).into(), NM.into())))
}

/// One line of the price table, with its rate for each quantity.
pub struct Rates {
    pub scope: String,
    pub mode: String,
    pub bp: Vec<i64>,
}

/// The cost of each kind for each quantity.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sums {
    pub material: Vec<i64>,
    pub inside: Vec<i64>,
    pub outside: Vec<i64>,
    pub total: Vec<i64>,
}

impl Sums {
    pub fn new(n: usize) -> Self {
        Sums { material: vec![0; n], inside: vec![0; n], outside: vec![0; n], total: vec![0; n] }
    }

    /// What is not filled in counts as 0.
    pub fn take(&mut self, kind: &str, amounts: &[Cell]) -> Out<()> {
        let sum = match kind {
            "material" => &mut self.material,
            "outside" => &mut self.outside,
            _ => &mut self.inside,
        };
        for (i, a) in amounts.iter().enumerate() {
            let v = a.unwrap_or(0);
            sum[i] = add(sum[i], v)?;
            self.total[i] = add(self.total[i], v)?;
        }
        Ok(())
    }

    fn of(&self, scope: &str) -> &[i64] {
        match scope {
            "material" => &self.material,
            "inside" => &self.inside,
            "outside" => &self.outside,
            _ => &self.total,
        }
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Price {
    pub total: Vec<i64>,
    pub unit_e4: Vec<i64>,
    pub unit_own: Vec<bool>,
    pub profit: Vec<i64>,
    pub markup_bp: Vec<Option<i64>>,
    pub margin_bp: Vec<Option<i64>>,
    pub below: Vec<bool>,
}

pub struct Priced<'a> {
    pub quantities: &'a [i64],
    pub sums: &'a Sums,
    pub lines: &'a [Rates],
    /// Unit prices the person wrote.
    pub own: &'a [Option<i64>],
    pub digits: u32,
    pub places: u32,
    /// Of a confirmed part the total is unit price × quantity: the unit price is what a quote says.
    pub confirmed: bool,
}

/// What each line adds, and the prices.
pub fn price(p: &Priced) -> Out<(Vec<Vec<i64>>, Price)> {
    let added: Vec<Vec<i64>> = p.lines.iter().map(|l| p.sums.of(&l.scope).iter().zip(&l.bp).map(|(c, bp)| added(*c, &l.mode, *bp)).collect()).collect::<Out<_>>()?;
    let mut out = Price::default();
    for (i, q) in p.quantities.iter().enumerate() {
        let cost = p.sums.total[i];
        let sum = added.iter().try_fold(cost, |a, l| add(a, l[i]))?;
        let unit = p.own[i].map_or_else(|| unit_price(sum, *q, p.digits, p.places), Ok)?;
        let total = if p.own[i].is_some() || p.confirmed { total_of(unit, *q, p.digits)? } else { sum };
        let profit = total - cost;
        out.total.push(total);
        out.unit_e4.push(unit);
        out.unit_own.push(p.own[i].is_some());
        out.profit.push(profit);
        out.markup_bp.push(share(profit, cost)?);
        out.margin_bp.push(share(profit, total)?);
        out.below.push(p.own[i].is_some() && profit < 0);
    }
    Ok((added, out))
}

/// How alike two parts are in 1/100 %, from pairs of now and then. 100 % only when all are the same.
pub fn match_bp(pairs: &[(i64, i64)]) -> i64 {
    if pairs.iter().all(|(now, then)| now == then) {
        return FULL_BP;
    }
    let mean = pairs.iter().map(|(now, then)| (now - then).abs() as f64 / *now as f64).sum::<f64>() / pairs.len() as f64;
    ((1.0 - mean) * FULL_BP as f64).round().clamp(0.0, (FULL_BP - 1) as f64) as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugin_kit::serde_json::json;

    fn f(v: Value) -> Fields {
        v.as_object().unwrap().clone()
    }

    fn won(n: i64) -> i64 {
        n * 10_000
    }

    fn makes(yield_bp: i64, q: &[i64]) -> Vec<i64> {
        q.iter().map(|q| make(*q, yield_bp).unwrap()).collect()
    }

    fn inside_of(v: Value, yield_bp: i64, q: &[i64], digits: u32) -> Vec<Cell> {
        operation("inside", &f(v), None, q, &makes(yield_bp, q), digits).unwrap()
    }

    #[test]
    fn makes_enough_for_the_yield() {
        assert_eq!(makes(9500, &[1, 5, 10, 50]), [2, 6, 11, 53]);
        assert_eq!(makes(10_000, &[1, 5, 10, 1_000_000]), [1, 5, 10, 1_000_000]);
        assert_eq!(make(10, 100).unwrap(), 1000);
        assert_eq!(make(1_000_000, 100).unwrap(), MOST_MADE);
        assert_eq!(make(1_000_000, 99).unwrap_err().1, "error.too_large");
    }

    #[test]
    fn costs_the_time_of_an_operation() {
        let at = |rate: i64| json!({ "setup_cs": 1_140_000, "run_cs": 84_000, "setup_rate_e4": rate, "run_rate_e4": rate });
        assert_eq!(inside_of(at(650_000), 9500, &[1, 5, 10], 2), [Ok(23_616), Ok(29_683), Ok(37_266)]);
        assert_eq!(inside_of(at(won(60_000)), 9500, &[1, 10, 50], 0), [Ok(218_000), Ok(344_000), Ok(932_000)]);
        let mut half = at(won(60_000));
        half["efficiency_bp"] = json!(5000);
        half["attended_bp"] = json!(5000);
        half["labor_rate_e4"] = json!(won(30_000));
        half["crew"] = json!(2);
        // 190 min + 28 min of work that takes 56, half of it watched by two people.
        assert_eq!(inside_of(half, 9500, &[1], 0), [Ok(190_000 + 56_000 + 28_000)]);
    }

    #[test]
    fn no_time_is_free_and_no_rate_is_missing() {
        assert_eq!(inside_of(json!({ "setup_cs": 0, "run_cs": 0 }), 10_000, &[1], 0), [Ok(0)]);
        assert_eq!(inside_of(json!({ "setup_cs": 6000, "run_cs": 0, "run_rate_e4": 1 }), 10_000, &[1], 0), [Err("rate")]);
        assert_eq!(inside_of(json!({ "setup_cs": 0, "run_cs": 6000, "setup_rate_e4": 1 }), 10_000, &[1], 0), [Err("rate")]);
        assert_eq!(inside_of(json!({}), 10_000, &[1], 0), [Err("rate")]);
        assert_eq!(inside_of(json!({ "setup_rate_e4": 1 }), 10_000, &[1], 0), [Err("amount")]);
    }

    #[test]
    fn costs_a_block() {
        let v = json!({ "x": 116, "y": 90, "z": 70, "allowance": 6, "density": 2.7, "price_e4": won(9000) });
        let s = material("block", "kg", &f(v.clone()), &makes(9500, &[1, 10, 50]), 0).unwrap();
        assert_eq!((s.amounts, s.weight), (vec![Ok(43_259), Ok(237_926), Ok(1_146_375)], Some(2.4033)));
        let s = material("block", "cm3", &f(v.clone()), &[1], 0).unwrap();
        assert_eq!(s.amounts, [Ok(8_011_008)]);
        for (gone, why) in [("x", "size"), ("price_e4", "price"), ("density", "price")] {
            let mut v = v.clone();
            v[gone] = Value::Null;
            assert_eq!(material("block", "kg", &f(v), &[1], 0).unwrap().amounts, [Err(why)]);
        }
        let inches = json!({ "x": 117.478302, "y": 90.123457, "z": 70.987654, "allowance": 6.35, "density": 2.712, "price_e4": 123_457 });
        assert!(material("block", "kg", &f(inches), &[MOST_MADE], 2).unwrap().amounts[0].is_ok());
    }

    #[test]
    fn counts_whole_bars() {
        let v = json!({ "bar_length": 3000, "grip": 100, "part_length": 116, "kerf": 3, "facing": 2, "bar_e4": 1_020_500 });
        let s = material("bar", "kg", &f(v.clone()), &makes(9500, &[1, 10, 50]), 2).unwrap();
        assert_eq!((s.pieces, s.counts), (Some(23), Some(vec![1, 1, 3])));
        // 22 out of one bar.
        let v22 = json!({ "bar_length": 2662, "part_length": 116, "kerf": 3, "facing": 2, "bar_e4": 1_020_500 });
        assert_eq!(material("bar", "kg", &f(v22), &[1, 10, 25], 2).unwrap().amounts, [Ok(10_205), Ok(10_205), Ok(20_410)]);
        let mut long = v.clone();
        long["part_length"] = json!(2900);
        let s = material("bar", "kg", &f(long), &[1, 10], 2).unwrap();
        assert_eq!((s.pieces, s.warn, s.amounts), (Some(0), Some("bar_short"), vec![Ok(10_205), Ok(10_205)]));
        let mut unpriced = v;
        unpriced["bar_e4"] = Value::Null;
        let s = material("bar", "kg", &f(unpriced), &[1], 2).unwrap();
        assert_eq!((s.amounts, s.pieces), (vec![Err("price")], Some(23)));
    }

    #[test]
    fn counts_whole_sheets() {
        let sheet = |l: f64, w: f64, a: f64, b: f64, gap: f64| material("sheet", "kg", &f(json!({ "sheet_l": l, "sheet_w": w, "part_l": a, "part_w": b, "gap": gap, "sheet_e4": won(50_000) })), &[1, 82], 0).unwrap();
        let inch = 25.4;
        let s = sheet(96.0 * inch, 48.0 * inch, 10.0 * inch, 5.0 * inch, 0.125 * inch);
        assert_eq!((s.pieces, s.amounts), (Some(81), vec![Ok(50_000), Ok(100_000)]));
        assert_eq!(sheet(2438.0, 1219.0, 116.0, 90.0, 3.0).pieces, Some(260));
        assert_eq!(sheet(1219.0, 2438.0, 90.0, 116.0, 3.0).pieces, Some(260));
        let s = sheet(100.0, 100.0, 116.0, 90.0, 3.0);
        assert_eq!((s.pieces, s.warn, s.amounts), (Some(0), Some("sheet_small"), vec![Ok(50_000), Ok(50_000)]));
    }

    #[test]
    fn a_price_for_each_piece_can_be_nothing() {
        assert_eq!(material("direct", "kg", &f(json!({ "piece_e4": 0 })), &[2], 0).unwrap().amounts, [Ok(0)]);
        assert_eq!(material("direct", "kg", &f(json!({})), &[2], 0).unwrap().amounts, [Err("amount")]);
    }

    #[test]
    fn takes_the_larger_price_of_outside_work() {
        let at = |v: Value, area, q: &[i64], digits| operation("outside", &f(v), area, q, q, digits).unwrap();
        assert_eq!(at(json!({ "min_e4": 2_000_000, "piece_e4": 22_500 }), None, &[10, 100], 2), [Ok(20_000), Ok(22_500)]);
        assert_eq!(at(json!({ "min_e4": won(150_000), "piece_e4": won(2500) }), None, &[50, 60], 0), [Ok(150_000), Ok(150_000)]);
        // 500 cm² at 20 each.
        assert_eq!(at(json!({ "min_e4": won(15_000), "area_rate_e4": won(20) }), Some(50_000_000), &[1, 2], 0), [Ok(15_000), Ok(20_000)]);
        assert_eq!(at(json!({ "area_rate_e4": won(20) }), None, &[1], 0), [Err("area")]);
        assert_eq!(at(json!({ "min_e4": won(5), "area_rate_e4": 0 }), None, &[1], 0), [Ok(5)]);
        assert_eq!(at(json!({}), None, &[1], 0), [Err("price")]);
    }

    #[test]
    fn adds_margin_and_markup() {
        assert_eq!(added(10_205, "margin", 3000).unwrap(), 4373);
        assert_eq!(added(32_284, "markup", 4000).unwrap(), 12_913);
        assert_eq!(added(498_259, "margin", 2500).unwrap(), 166_086);
        assert_eq!(added(100, "margin", 9500).unwrap(), 1900);
        assert_eq!(added(0, "margin", 9500).unwrap(), 0);
        assert!(check_rate("margin", 9501).is_err() && check_rate("margin", -1).is_err() && check_rate("markup", 100_001).is_err());
        assert_eq!((check_rate("margin", 9500), check_rate("markup", 100_000)), (Ok(9500), Ok(100_000)));
    }

    fn priced(costs: &[i64], q: &[i64], bp: i64, own: &[Option<i64>], confirmed: bool) -> Price {
        let mut sums = Sums::new(q.len());
        sums.take("inside", &costs.iter().map(|c| Ok(*c)).collect::<Vec<_>>()).unwrap();
        let lines = [Rates { scope: "all".into(), mode: "margin".into(), bp: vec![bp; q.len()] }];
        price(&Priced { quantities: q, sums: &sums, lines: &lines, own, digits: 0, places: 0, confirmed }).unwrap().1
    }

    #[test]
    fn prices_each_quantity() {
        let p = priced(&[498_259, 818_926, 2_315_375], &[1, 10, 50], 2500, &[None; 3], false);
        assert_eq!(p.total, [664_345, 1_091_901, 3_087_166]);
        assert_eq!(p.unit_e4, [won(664_345), won(109_190), won(61_743)]);
        let p = priced(&[818_926], &[10], 2500, &[None], true);
        assert_eq!((p.total, p.profit), (vec![1_091_900], vec![272_974]));
    }

    #[test]
    fn a_written_unit_price_decides_the_total() {
        let p = priced(&[818_926], &[10], 2500, &[Some(won(110_000))], false);
        assert_eq!((p.total[0], p.profit[0], p.below[0]), (1_100_000, 281_074, false));
        let p = priced(&[818_926], &[10], 2500, &[Some(0)], false);
        assert_eq!((p.total[0], p.margin_bp[0], p.below[0]), (0, None, true));
        assert_eq!(priced(&[0], &[10], 2500, &[None], false).markup_bp[0], None);
    }

    #[test]
    fn says_profit_in_percent() {
        assert_eq!(share(17_286, 42_489).unwrap(), Some(4068));
        assert_eq!(share(17_286, 59_775).unwrap(), Some(2892));
        assert_eq!(share(-5, 1000).unwrap(), Some(-50));
    }

    #[test]
    fn adds_lines_of_every_scope_from_the_cost() {
        let mut sums = Sums::new(1);
        sums.take("material", &[Ok(10_205)]).unwrap();
        sums.take("inside", &[Ok(32_284), ]).unwrap();
        sums.take("outside", &[Err("price")]).unwrap();
        let rate = |scope: &str, mode: &str, bp| Rates { scope: scope.into(), mode: mode.into(), bp: vec![bp] };
        let lines = [rate("material", "margin", 3000), rate("inside", "markup", 4000)];
        let (added, p) = price(&Priced { quantities: &[1], sums: &sums, lines: &lines, own: &[None], digits: 2, places: 2, confirmed: false }).unwrap();
        assert_eq!((added, p.total[0]), (vec![vec![4373], vec![12_913]], 59_775));
    }

    #[test]
    fn keeps_the_decimals_of_a_unit_price() {
        assert_eq!(unit_price(10_000, 3, 2, 2).unwrap(), 333_300);
        assert_eq!(unit_price(10_000, 3, 2, 4).unwrap(), 333_333);
        assert_eq!(unit_price(100, 3, 0, 2).unwrap(), 333_300);
        assert_eq!(total_of(333_333, 3, 2).unwrap(), 9999);
    }

    #[test]
    fn knows_how_much_is_cut_away() {
        let sides = [116 * NM, 90 * NM, 70 * NM];
        assert_eq!(removal(124_488_000, sides).unwrap(), 8297);
        assert_eq!(removal(volume_after(8297, sides).unwrap(), sides).unwrap(), 8297);
        assert!(holds(730_800_000, sides).unwrap() && !holds(730_800_001, sides).unwrap());
    }

    #[test]
    fn matches_like_the_original() {
        let nm = |a: [i64; 3], b: [i64; 3]| a.into_iter().zip(b).collect::<Vec<_>>();
        assert_eq!(match_bp(&nm([70, 90, 116], [70, 90, 118])), 9943);
        assert_eq!(match_bp(&nm([70, 90, 116], [72, 88, 110])), 9658);
        assert_eq!(match_bp(&[(48_521, 46_302), (1, 1), (1, 1), (1, 1)]), 9886);
        assert_eq!(match_bp(&nm([70, 90, 116], [70, 90, 116])), 10_000);
        assert_eq!(match_bp(&[(1_000_000, 1_000_001)]), 9999);
    }

    #[test]
    fn refuses_what_the_screen_could_not_show() {
        let v = f(json!({ "min_e4": num::TOP }));
        assert!(operation("outside", &v, None, &[1], &[1], 2).is_ok());
        let v = f(json!({ "piece_e4": num::TOP }));
        assert_eq!(operation("outside", &v, None, &[1_000_000], &[1], 2).unwrap_err().1, "error.too_large");
    }
}
