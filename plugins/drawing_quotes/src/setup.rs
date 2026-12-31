//! What a new part starts with: the defaults, the list of materials and the process templates.
use crate::check::{self, choice, count_of, json_col, name_of, obj, text_of};
use crate::cost::check_rate;
use crate::lines::{self, INSIDE, OUTSIDE};
use crate::num::{self, CURRENCIES, int, mm};
use crate::rules;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, Row};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{App, Env, db};

pub const UNITS: [&str; 2] = ["mm", "in"];
/// Settings of their own, since reading a drawing changes them too: `asked` once the person has said how to read.
const SWITCHES: [&str; 2] = ["read_at_once", "asked"];
const MOST_PROCESSES: i64 = 100;
const MOST_MATERIALS: i64 = 500;
const MOST_PRICES: usize = 20;
const INCH_NM: i64 = 25_400_000;

/// Fills an empty storage once, in the language of the person.
pub fn ready(app: &App) -> Out<()> {
    if db::setting(&app.db()?, "seeded")?.is_null() {
        app.write(|c| seed(c, &app.env()).map(|()| Value::Null))?;
    }
    Ok(())
}

pub fn seed(c: &Connection, env: &Env) -> Out<()> {
    if !db::setting(c, "seeded")?.is_null() {
        return Ok(());
    }
    let t = |key: &str| env.texts.t(&env.lang, key, &[]);
    db::put_setting(c, "words", &json!({ "all": t("seed.price_all") }))?;
    db::put_setting(c, "defaults", &first_defaults(&env.lang))?;
    for (key, family, density) in [("al6061", "aluminium", 2.7), ("al7075", "aluminium", 2.81), ("s45c", "steel", 7.85), ("sus304", "stainless", 8.0), ("brass", "brass", 8.5), ("pom", "plastic", 1.41)] {
        c.execute("INSERT INTO materials (name, family, density) VALUES (?1, ?2, ?3)", (t(&format!("seed.material.{key}")), t(&format!("seed.family.{family}")), density))?;
    }
    for (key, operations) in [("mill", &["program", "mill"][..]), ("lathe", &["lathe"]), ("sheet", &["laser", "bend"])] {
        let ops: Vec<Value> = operations.iter().map(|o| json!({ "name": t(&format!("seed.operation.{o}")), "place": INSIDE, "setup_unit": if *o == "program" { "h" } else { "m" }, "run_unit": "m" })).collect();
        let prices = json!([{ "name": t("seed.price_all"), "scope": "all", "mode": "margin", "bp": 0 }]);
        c.execute("INSERT INTO processes (name, operations, prices) VALUES (?1, ?2, ?3)", (t(&format!("seed.process.{key}")), json!(ops).to_string(), prices.to_string()))?;
    }
    rules::seed(c, env)?;
    db::put_setting(c, "seeded", &json!(true))?;
    Ok(())
}

fn first_defaults(lang: &str) -> Value {
    let currency = match lang {
        "ko" => "KRW",
        "ja" => "JPY",
        "zh-Hans" => "CNY",
        "es" | "fr" => "EUR",
        "pt-BR" => "BRL",
        _ => "USD",
    };
    let inch = lang == "en";
    json!({ "currency": currency, "drawing_unit": if inch { "in" } else { "mm" }, "quantities": [1, 10, 50],
        "allowance": if inch { mm(Some(INCH_NM / 4)) } else { json!(6) }, "kerf": if inch { mm(Some(INCH_NM / 8)) } else { json!(3) } })
}

/// The name of the price line that is always there.
pub fn all_name(c: &Connection) -> Out<String> {
    Ok(db::setting(c, "words")?["all"].as_str().unwrap_or("All").to_string())
}

pub fn defaults(c: &Connection) -> Out<Value> {
    let mut out = of_new_part(c)?;
    for k in SWITCHES {
        out[k] = json!(db::setting(c, k)? == true);
    }
    Ok(out)
}

pub fn of_new_part(c: &Connection) -> Rpc {
    let kept = db::setting(c, "defaults")?;
    if kept.is_null() { Ok(first_defaults(db::setting(c, "lang")?.as_str().unwrap_or("en"))) } else { Ok(kept) }
}

pub fn save_defaults(c: &Connection, args: &Value) -> Rpc {
    let mut now = defaults(c)?;
    for (k, v) in obj(args)? {
        now[k] = match k.as_str() {
            "currency" => json!(currency(v)?),
            "drawing_unit" => json!(choice(v, &UNITS)?),
            "quantities" => json!(check::quantities(v)?),
            "read_at_once" => {
                let on = json!(v.as_bool().ok_or_else(|| user("error.failed"))?);
                db::put_setting(c, k, &on)?;
                on
            }
            "allowance" | "kerf" => lines::value(k, v)?,
            _ => return Err(user("error.failed")),
        };
    }
    db::put_setting(c, "defaults", &now)?;
    db::bump(c)?;
    Ok(json!({ "defaults": now }))
}

pub fn currency(v: &Value) -> Out<String> {
    choice(v, &CURRENCIES.map(|(c, _)| c))
}

pub struct Stock {
    pub id: i64,
    pub rev: i64,
    pub name: String,
    pub family: String,
    pub density: Option<f64>,
    pub price_e4: Option<i64>,
    pub per: String,
    pub currency: String,
    pub sample: bool,
}

impl Stock {
    fn read(r: &Row) -> plugin_kit::rusqlite::Result<Self> {
        Ok(Stock { id: r.get("id")?, rev: r.get("rev")?, name: r.get("name")?, family: r.get("family")?, density: r.get("density")?, price_e4: r.get("price_e4")?, per: r.get("per")?, currency: r.get("currency")?, sample: r.get("sample")? })
    }

    pub fn json(&self) -> Value {
        json!({ "id": self.id, "rev": self.rev, "name": self.name, "family": self.family, "density": self.density, "price_e4": self.price_e4, "per": self.per, "currency": self.currency, "sample": self.sample })
    }

    /// What a material line takes from the list.
    pub fn fields(&self, currency: &str) -> Map<String, Value> {
        let mut out = Map::new();
        if let Some(d) = self.density {
            out.insert("density".into(), json!(d));
        }
        if let Some(p) = self.price_e4.filter(|_| self.currency == currency) {
            out.insert("price_e4".into(), json!(p));
        }
        out
    }
}

pub fn stocks(c: &Connection) -> Out<Vec<Stock>> {
    Ok(db::all(c, "SELECT * FROM materials ORDER BY sample, id", [], Stock::read)?)
}

pub fn stock(c: &Connection, id: i64) -> Out<Option<Stock>> {
    Ok(db::one(c, "SELECT * FROM materials WHERE id = ?1", [id], Stock::read)?)
}

pub fn stock_named(c: &Connection, name: &str, sample: bool) -> Out<Option<Stock>> {
    Ok(db::one(c, "SELECT * FROM materials WHERE name = ?1 COLLATE NOCASE AND sample = ?2", (name, sample), Stock::read)?)
}

/// `{conflict}` when it was changed since `rev`, `{gone}` when it is no longer there.
fn meets(args: &Value, rev: Option<i64>, now: impl FnOnce() -> Value) -> Option<Value> {
    match rev {
        None => Some(json!({ "gone": true })),
        Some(rev) if int(&args["rev"]) != Some(rev) => {
            let all = now();
            let sent: Map<String, Value> = args.as_object().into_iter().flatten().filter(|(k, _)| !matches!(k.as_str(), "id" | "rev")).map(|(k, _)| (k.clone(), all[k].clone())).collect();
            Some(json!({ "conflict": { "rev": rev, "now": sent } }))
        }
        Some(_) => None,
    }
}

fn free_name(c: &Connection, table: &str, name: &str, id: Option<i64>, sample: bool) -> Out<()> {
    let sql = format!("SELECT count(*) FROM {table} WHERE name = ?1 COLLATE NOCASE AND sample = ?2 AND id IS NOT ?3");
    if db::count(c, &sql, (name, sample, id))? > 0 { Err(user("error.name_taken")) } else { Ok(()) }
}

pub fn save_stock(c: &Connection, args: &Value) -> Rpc {
    let id = int(&args["id"]);
    let old = id.map(|id| stock(c, id)).transpose()?.flatten();
    if id.is_some() && let Some(no) = meets(args, old.as_ref().map(|o| o.rev), || old.as_ref().map_or(Value::Null, Stock::json)) {
        return Ok(no);
    }
    let sample = old.as_ref().is_some_and(|o| o.sample);
    let name = name_of(&args["name"], 200)?;
    free_name(c, "materials", &name, id, sample)?;
    let family = text_of(&args["family"], 80)?;
    let density = lines::optional("density", &args["density"])?.as_f64();
    let price = lines::optional("price_e4", &args["price_e4"])?.as_i64();
    let per = if args["per"].is_null() { "kg".into() } else { choice(&args["per"], &["kg", "cm3"])? };
    let old_money = old.as_ref().map(|o| (o.currency.as_str(), o.price_e4.is_some()));
    let (currency, empties) = money_in(c, &args["currency"], old_money, price.is_some())?;
    let price = price.filter(|_| !empties);
    let id = match id {
        Some(id) => {
            c.execute("UPDATE materials SET name = ?2, family = ?3, density = ?4, price_e4 = ?5, per = ?6, currency = ?7, rev = rev + 1 WHERE id = ?1", (id, name, family, density, price, per, currency))?;
            id
        }
        None => {
            count_of(c, "SELECT count(*) FROM materials", MOST_MATERIALS)?;
            c.execute("INSERT INTO materials (name, family, density, price_e4, per, currency) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", (name, family, density, price, per, currency))?;
            c.last_insert_rowid()
        }
    };
    materials_now(c, id)
}

/// A material a drawing named that the list does not have yet.
pub fn add_stock(c: &Connection, name: &str, sample: bool) -> Out<Stock> {
    count_of(c, "SELECT count(*) FROM materials", MOST_MATERIALS)?;
    c.execute("INSERT INTO materials (name, sample) VALUES (?1, ?2)", (name, sample))?;
    stock(c, c.last_insert_rowid())?.ok_or_else(|| user("error.storage"))
}

fn materials_now(c: &Connection, id: i64) -> Rpc {
    db::bump(c)?;
    Ok(json!({ "id": id, "materials": stocks(c)?.iter().map(Stock::json).collect::<Vec<_>>() }))
}

pub fn delete_stock(c: &Connection, id: i64) -> Rpc {
    if c.execute("DELETE FROM materials WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    materials_now(c, id)
}

fn default_currency(c: &Connection) -> Out<String> {
    Ok(defaults(c)?["currency"].as_str().unwrap_or("USD").to_string())
}

pub struct Process {
    pub id: i64,
    pub rev: i64,
    pub name: String,
    pub yield_bp: i64,
    pub operations: Vec<Value>,
    pub prices: Vec<Value>,
    pub currency: String,
    pub sample: bool,
}

impl Process {
    fn read(r: &Row) -> plugin_kit::rusqlite::Result<Self> {
        let list = |k| Ok::<_, plugin_kit::rusqlite::Error>(json_col(r, k)?.as_array().cloned().unwrap_or_default());
        Ok(Process { id: r.get("id")?, rev: r.get("rev")?, name: r.get("name")?, yield_bp: r.get("yield_bp")?, operations: list("operations")?, prices: list("prices")?, currency: r.get("currency")?, sample: r.get("sample")? })
    }

    pub fn json(&self) -> Value {
        let operations: Vec<Value> = self.operations.iter().map(whole_operation).collect();
        json!({ "id": self.id, "rev": self.rev, "name": self.name, "yield_bp": self.yield_bp, "operations": operations, "prices": self.prices, "currency": self.currency, "sample": self.sample })
    }

    /// The fields of the operation of that name, without prices of another currency.
    pub fn operation(&self, name: &str, place: &str, currency: &str) -> Option<Map<String, Value>> {
        let found = self.operations.iter().find(|o| o["place"] == place && check::same(o["name"].as_str().unwrap_or_default(), name))?;
        Some(self.fields(found, currency))
    }

    pub fn fields(&self, operation: &Value, currency: &str) -> Map<String, Value> {
        let place = operation["place"].as_str().unwrap_or(INSIDE);
        let all = lines::fields_of(place).iter().filter(|k| !k.ends_with("_e4") || self.currency == currency);
        all.filter(|k| !operation[**k].is_null()).map(|k| (k.to_string(), operation[*k].clone())).collect()
    }
}

/// With every field of its kind, so that the screen finds an empty one.
fn whole_operation(o: &Value) -> Value {
    let mut out = o.clone();
    for k in lines::fields_of(o["place"].as_str().unwrap_or(INSIDE)) {
        if out[*k].is_null() {
            out[*k] = Value::Null;
        }
    }
    out
}

pub fn processes(c: &Connection) -> Out<Vec<Process>> {
    Ok(db::all(c, "SELECT * FROM processes ORDER BY sample, id", [], Process::read)?)
}

pub fn process(c: &Connection, id: i64) -> Out<Option<Process>> {
    Ok(db::one(c, "SELECT * FROM processes WHERE id = ?1", [id], Process::read)?)
}

fn clean_operation(o: &Value) -> Out<Value> {
    let place = choice(&o["place"], &[INSIDE, OUTSIDE])?;
    let unit = |k: &str| if o[k].is_null() { Ok("m".to_string()) } else { choice(&o[k], &lines::TIME_UNITS) };
    let mut out = json!({ "name": name_of(&o["name"], lines::NAME)?, "place": place, "setup_unit": unit("setup_unit")?, "run_unit": unit("run_unit")? });
    for k in lines::fields_of(&place) {
        out[*k] = lines::optional(k, &o[*k])?;
    }
    Ok(out)
}

fn clean_price(p: &Value) -> Out<Value> {
    let mode = choice(&p["mode"], &lines::MODES)?;
    let bp = check_rate(&mode, int(&p["bp"]).ok_or_else(|| user("error.bad_rate"))?)?;
    Ok(json!({ "name": name_of(&p["name"], lines::NAME)?, "scope": choice(&p["scope"], &lines::SCOPES)?, "mode": mode, "bp": bp }))
}

fn list(v: &Value, most: usize) -> Out<&[Value]> {
    let all = v.as_array().map(Vec::as_slice).unwrap_or_default();
    if all.len() > most { Err(user("error.too_many")) } else { Ok(all) }
}

fn has_money(operations: &[Value]) -> bool {
    operations.iter().filter_map(Value::as_object).flatten().any(|(k, v)| k.ends_with("_e4") && !v.is_null())
}

/// The currency amounts are saved in, and whether they go because another one was chosen. Amounts that are there keep theirs, whatever
/// the default is now. `old`: the currency and whether there were amounts. `filled`: whether there are any now.
fn money_in(c: &Connection, chosen: &Value, old: Option<(&str, bool)>, filled: bool) -> Out<(String, bool)> {
    let kept = old.map(|(k, _)| k).filter(|k| !k.is_empty());
    let had = old.is_some_and(|(_, had)| had);
    let chosen = if chosen.is_null() || *chosen == "" { None } else { Some(currency(chosen)?) };
    if let Some(to) = chosen {
        let empties = had && kept.is_some_and(|k| k != to);
        return Ok((to, empties));
    }
    match kept {
        Some(k) if filled || !had => Ok((k.into(), false)),
        _ if filled => Ok((default_currency(c)?, false)),
        _ => Ok((String::new(), false)),
    }
}

pub fn save_process(c: &Connection, args: &Value) -> Rpc {
    let id = int(&args["id"]);
    let old = id.map(|id| process(c, id)).transpose()?.flatten();
    if id.is_some() && let Some(no) = meets(args, old.as_ref().map(|o| o.rev), || old.as_ref().map_or(Value::Null, Process::json)) {
        return Ok(no);
    }
    let sample = old.as_ref().is_some_and(|o| o.sample);
    let name = name_of(&args["name"], 200)?;
    free_name(c, "processes", &name, id, sample)?;
    let yield_bp = if args["yield_bp"].is_null() { 10_000 } else { check::yield_bp(&args["yield_bp"])? };
    let mut operations = list(&args["operations"], lines::MOST_LINES as usize)?.iter().map(clean_operation).collect::<Out<Vec<_>>>()?;
    let prices = list(&args["prices"], MOST_PRICES)?.iter().map(clean_price).collect::<Out<Vec<_>>>()?;
    let old_money = old.as_ref().map(|o| (o.currency.as_str(), has_money(&o.operations)));
    let (currency, empties) = money_in(c, &args["currency"], old_money, has_money(&operations))?;
    if empties {
        for (_, v) in operations.iter_mut().filter_map(Value::as_object_mut).flatten().filter(|(k, _)| k.ends_with("_e4")) {
            *v = Value::Null;
        }
    }
    let id = match id {
        Some(id) => {
            c.execute("UPDATE processes SET name = ?2, yield_bp = ?3, operations = ?4, prices = ?5, currency = ?6, rev = rev + 1 WHERE id = ?1", (id, name, yield_bp, json!(operations).to_string(), json!(prices).to_string(), currency))?;
            id
        }
        None => {
            count_of(c, "SELECT count(*) FROM processes", MOST_PROCESSES)?;
            c.execute("INSERT INTO processes (name, yield_bp, operations, prices, currency) VALUES (?1, ?2, ?3, ?4, ?5)", (name, yield_bp, json!(operations).to_string(), json!(prices).to_string(), currency))?;
            c.last_insert_rowid()
        }
    };
    processes_now(c, id)
}

fn processes_now(c: &Connection, id: i64) -> Rpc {
    db::bump(c)?;
    Ok(json!({ "id": id, "processes": processes(c)?.iter().map(Process::json).collect::<Vec<_>>() }))
}

pub fn delete_process(c: &Connection, id: i64) -> Rpc {
    if c.execute("DELETE FROM processes WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    processes_now(c, id)
}

/// Keeps what an operation line costs for every later part. Times are of one part and stay out.
pub fn keep_operation(c: &Connection, process_id: Option<i64>, currency: &str, name: &str, place: &str, fields: &Map<String, Value>) -> Rpc {
    let mut p = process_id.map(|id| process(c, id)).transpose()?.flatten().ok_or_else(|| user("error.no_process"))?;
    if p.currency != currency && has_money(&p.operations) {
        return Err(user("error.other_currency"));
    }
    let at = p.operations.iter().position(|o| o["place"] == place && check::same(o["name"].as_str().unwrap_or_default(), name));
    let at = match at {
        Some(at) => at,
        None if p.operations.len() >= lines::MOST_LINES as usize => return Err(user("error.too_many")),
        None => {
            p.operations.push(json!({ "name": name, "place": place, "setup_unit": "m", "run_unit": "m" }));
            p.operations.len() - 1
        }
    };
    for (k, v) in fields.iter().filter(|(k, _)| !k.ends_with("_cs")) {
        p.operations[at][k.as_str()] = v.clone();
    }
    c.execute("UPDATE processes SET operations = ?2, currency = ?3, rev = rev + 1 WHERE id = ?1", (p.id, json!(p.operations).to_string(), currency))?;
    db::bump(c)?;
    Ok(json!({ "ok": true, "name": p.name }))
}

pub fn keep_material(c: &Connection, id: Option<i64>, currency: &str, per: &str, fields: &Map<String, Value>) -> Rpc {
    let s = id.map(|id| stock(c, id)).transpose()?.flatten().ok_or_else(|| user("error.no_material"))?;
    let price = fields.get("price_e4").and_then(num::int).ok_or_else(|| user("error.nothing"))?;
    let density = fields.get("density").and_then(Value::as_f64).or(s.density);
    c.execute("UPDATE materials SET price_e4 = ?2, density = ?3, per = ?4, currency = ?5, rev = rev + 1 WHERE id = ?1", (s.id, price, density, per, currency))?;
    db::bump(c)?;
    Ok(json!({ "ok": true, "name": s.name }))
}

