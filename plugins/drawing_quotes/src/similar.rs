//! Past work that is like a part, by size, material, process and customer, and the searches that were saved.
use crate::check::{self, name_of};
use crate::cost::{FULL_BP, match_bp};
use crate::num::int;
use crate::parts::{self, PAST, Part};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::{self, Connection, Row, params_from_iter};
use plugin_kit::serde_json::{Value, json};

const PAGE: usize = 20;
const MOST_SEARCHES: i64 = 30;
const SIZES: [(&str, &str); 5] = [("s", "dim_s"), ("m", "dim_m"), ("l", "dim_l"), ("volume", "volume"), ("area", "area")];
pub const USUAL_PCT: i64 = 5;

pub struct Criteria {
    /// Allowed difference in %, by the order of `SIZES`. `None`: not compared.
    pub pct: [Option<i64>; 5],
    kept: [i64; 5],
    /// exact, family or nothing.
    pub material: String,
    /// `None`: the part's own.
    pub process: Option<i64>,
    pub process_any: bool,
    customer: String,
    no_exact: bool,
    no_import: bool,
}

impl Criteria {
    pub fn usual(pct: i64) -> Self {
        let on = Some(pct);
        Criteria { pct: [on, on, on, None, None], kept: [pct; 5], material: "family".into(), process: None, process_any: false, customer: String::new(), no_exact: false, no_import: false }
    }

    pub fn read(v: &Value) -> Out<Self> {
        if v.is_null() {
            return Ok(Criteria::usual(USUAL_PCT));
        }
        let mut out = Criteria::usual(USUAL_PCT);
        for (i, (k, _)) in SIZES.iter().enumerate() {
            let pct = if v[*k]["pct"].is_null() { USUAL_PCT } else { int(&v[*k]["pct"]).filter(|p| (1..=25).contains(p)).ok_or_else(|| user("error.bad_rate"))? };
            out.kept[i] = pct;
            out.pct[i] = (v[*k]["on"] == true).then_some(pct);
        }
        out.material = check::choice(&json!(s(v, "material")), &["exact", "family", ""])?;
        out.process = int(&v["process"]);
        out.process_any = v["process_any"] == true;
        out.customer = check::text_of(&v["customer"], 120)?;
        out.no_exact = v["no_exact"] == true;
        out.no_import = v["no_import"] == true;
        Ok(out)
    }

    pub fn json(&self) -> Value {
        let mut out = json!({ "material": self.material, "process": self.process, "process_any": self.process_any, "customer": self.customer, "no_exact": self.no_exact, "no_import": self.no_import });
        for (i, (k, _)) in SIZES.iter().enumerate() {
            out[*k] = json!({ "on": self.pct[i].is_some(), "pct": self.kept[i] });
        }
        out
    }
}

/// A past part that is like the one in question.
#[derive(Clone)]
pub struct Found {
    pub id: i64,
    pub number: String,
    pub revision: String,
    pub name: String,
    pub file: Option<i64>,
    pub match_bp: Option<i64>,
    pub actual: bool,
    pub outcome: String,
    pub material: String,
    pub process: String,
    pub customer: String,
    pub at: i64,
    /// Passes the filters besides size.
    fits: bool,
}

impl Found {
    pub fn json(&self) -> Value {
        json!({ "id": self.id, "number": self.number, "revision": self.revision, "name": self.name, "file": self.file, "match_bp": self.match_bp, "exact": self.match_bp == Some(FULL_BP), "actual": self.actual,
            "outcome": self.outcome, "material": self.material, "process": self.process, "customer": self.customer, "at": self.at })
    }
}

fn sizes(p: &Part) -> [Option<i64>; 5] {
    let d = p.sorted();
    [d.map(|d| d[0]), d.map(|d| d[1]), d.map(|d| d[2]), p.volume, p.area]
}

/// What cannot be compared because the part does not say it.
fn off(p: &Part, cr: &Criteria) -> Value {
    let mut out = json!({});
    for ((k, _), v) in SIZES.iter().zip(sizes(p)) {
        if v.is_none() {
            out[*k] = json!("empty");
        }
    }
    if if cr.material == "exact" { p.material.is_empty() } else { p.family.is_empty() } {
        out["material"] = json!("empty");
    }
    if cr.process.is_none() && p.process.is_empty() {
        out["process"] = json!("empty");
    }
    out
}

const COLUMNS: &str = "p.id, p.number, p.revision, p.name, p.has_actual, p.outcome, p.material, p.family, p.process, p.customer, coalesce(p.confirmed_at, p.created_at) AS at,
    p.dim_s, p.dim_m, p.dim_l, p.volume, p.area";

fn found(r: &Row, now: &[(usize, i64)], fits: bool) -> rusqlite::Result<Found> {
    let then = |i: usize| r.get::<_, Option<i64>>(SIZES[i].1);
    let mut pairs = vec![];
    for (i, now) in now {
        if let Some(then) = then(*i)? {
            pairs.push((*now, then));
        }
    }
    let whole = !pairs.is_empty() && pairs.len() == now.len();
    Ok(Found { id: r.get("id")?, number: r.get("number")?, revision: r.get("revision")?, name: r.get("name")?, file: None, match_bp: whole.then(|| match_bp(&pairs)), actual: r.get("has_actual")?, outcome: r.get("outcome")?,
        material: r.get("material")?, process: r.get("process")?, customer: r.get("customer")?, at: r.get("at")?, fits })
}

/// Everything of the right size, the most alike first. A made-up part is compared with made-up ones only, a person's with theirs.
fn near(c: &Connection, p: &Part, cr: &Criteria) -> Out<Vec<Found>> {
    let now: Vec<(usize, i64)> = sizes(p).into_iter().enumerate().filter(|(i, _)| cr.pct[*i].is_some()).filter_map(|(i, v)| Some((i, v?))).collect();
    if now.is_empty() {
        return Ok(vec![]);
    }
    let mut sql = format!("SELECT {COLUMNS}, p.source, p.process_id, EXISTS (SELECT 1 FROM operations o WHERE o.part_id = p.id AND p.source = 'import' AND o.name = ?1 COLLATE NOCASE) AS does
        FROM parts p WHERE {PAST} AND p.sample = {} AND p.id <> {}", i64::from(p.sample), p.id);
    let process = match cr.process.filter(|id| p.process_id != Some(*id)) {
        Some(id) => crate::setup::process(c, id)?.map(|t| t.name).unwrap_or_default(),
        None => p.process.clone(),
    };
    let mut bounds = vec![];
    for (i, v) in &now {
        let (v, pct) = (i128::from(*v), i128::from(cr.pct[*i].unwrap_or(0)));
        sql += &format!(" AND p.{} BETWEEN {} AND {}", SIZES[*i].1, -(-v * (100 - pct)).div_euclid(100), v * (100 + pct) / 100);
    }
    bounds.push(process.clone());
    let wanted = cr.process.or(p.process_id);
    let mut all = db::all(c, &sql, params_from_iter(bounds), |r| {
        let same = |k: &str, to: &str| Ok::<_, rusqlite::Error>(check::same(&r.get::<_, String>(k)?, to));
        let material = match cr.material.as_str() {
            "exact" if !p.material.is_empty() => same("material", &p.material)?,
            "family" if !p.family.is_empty() => same("family", &p.family)?,
            _ => true,
        };
        let by_id = wanted.is_some() && r.get::<_, Option<i64>>("process_id")? == wanted;
        let process = cr.process_any || process.is_empty() || by_id || same("process", &process)? || r.get("does")?;
        let customer = cr.customer.is_empty() || same("customer", &cr.customer)?;
        let own = !cr.no_import || r.get::<_, String>("source")? != "import";
        found(r, &now, material && process && customer && own)
    })?;
    all.retain(|f| !(cr.no_exact && f.match_bp == Some(FULL_BP)));
    all.sort_by_key(|f| (std::cmp::Reverse(f.match_bp), !f.actual, std::cmp::Reverse(f.at), f.id));
    Ok(all)
}

fn with_files(c: &Connection, all: &mut [Found]) -> Out<()> {
    for f in all {
        f.file = db::one(c, "SELECT id FROM files WHERE part_id = ?1 ORDER BY is_main DESC, id LIMIT 1", [f.id], |r| r.get(0))?;
    }
    Ok(())
}

pub fn best(c: &Connection, p: &Part, cr: &Criteria, most: usize) -> Out<Vec<Found>> {
    let mut all = near(c, p, cr)?;
    all.retain(|f| f.fits);
    all.truncate(most);
    with_files(c, &mut all)?;
    Ok(all)
}

/// One past part by its id, compared by its three sides.
pub fn one(c: &Connection, p: &Part, id: i64) -> Out<Found> {
    let now: Vec<(usize, i64)> = sizes(p).into_iter().take(3).enumerate().filter_map(|(i, v)| Some((i, v?))).collect();
    let sql = format!("SELECT {COLUMNS} FROM parts p WHERE p.id = ?1 AND p.id <> ?2 AND p.sample = ?3 AND {PAST}");
    let mut all = vec![db::one(c, &sql, (id, p.id, p.sample), |r| found(r, &now, true))?.ok_or_else(|| user("error.gone"))?];
    with_files(c, &mut all)?;
    all.pop().ok_or_else(|| user("error.gone"))
}

pub fn search(c: &Connection, args: &Value) -> Rpc {
    let p = parts::must(c, check::id(args, "part")?)?;
    let mut cr = Criteria::read(&args["criteria"])?;
    if args["criteria"].is_null() {
        cr.process = p.process_id;
    }
    let all = near(c, &p, &cr)?;
    let loose = all.len();
    let mut fits: Vec<Found> = all.into_iter().filter(|f| f.fits).collect();
    let total = fits.len();
    let offset = usize::try_from(int(&args["offset"]).unwrap_or(0)).unwrap_or(0);
    fits = fits.into_iter().skip(offset).take(PAGE).collect();
    with_files(c, &mut fits)?;
    Ok(json!({ "total": total, "loose": loose, "off": off(&p, &cr), "criteria": cr.json(), "items": fits.iter().map(Found::json).collect::<Vec<_>>() }))
}

/// With the usual criteria. Null when the size is not known.
pub fn count(c: &Connection, p: &Part) -> Rpc {
    if p.sorted().is_none() {
        return Ok(Value::Null);
    }
    Ok(json!(near(c, p, &Criteria::usual(USUAL_PCT))?.iter().filter(|f| f.fits).count()))
}

pub fn searches(c: &Connection) -> Out<Vec<Value>> {
    Ok(db::all(c, "SELECT id, name, criteria FROM searches ORDER BY name COLLATE NOCASE", [], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "criteria": check::json_col(r, "criteria")? })))?)
}

fn searches_now(c: &Connection) -> Rpc {
    db::bump(c)?;
    Ok(json!({ "searches": searches(c)? }))
}

fn free(c: &Connection, name: &str, id: Option<i64>) -> Out<()> {
    if db::count(c, "SELECT count(*) FROM searches WHERE name = ?1 AND id IS NOT ?2", (name, id))? > 0 { Err(user("error.name_taken")) } else { Ok(()) }
}

pub fn add_search(c: &Connection, args: &Value) -> Rpc {
    let name = name_of(&args["name"], 80)?;
    check::count_of(c, "SELECT count(*) FROM searches", MOST_SEARCHES)?;
    free(c, &name, None)?;
    c.execute("INSERT INTO searches (name, criteria) VALUES (?1, ?2)", (name, Criteria::read(&args["criteria"])?.json().to_string()))?;
    searches_now(c)
}

pub fn change_search(c: &Connection, args: &Value) -> Rpc {
    let id = check::id(args, "id")?;
    if db::count(c, "SELECT count(*) FROM searches WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    if !args["name"].is_null() {
        let name = name_of(&args["name"], 80)?;
        free(c, &name, Some(id))?;
        c.execute("UPDATE searches SET name = ?2 WHERE id = ?1", (id, name))?;
    }
    if !args["criteria"].is_null() {
        c.execute("UPDATE searches SET criteria = ?2 WHERE id = ?1", (id, Criteria::read(&args["criteria"])?.json().to_string()))?;
    }
    searches_now(c)
}

pub fn delete_search(c: &Connection, id: i64) -> Rpc {
    if c.execute("DELETE FROM searches WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    searches_now(c)
}
