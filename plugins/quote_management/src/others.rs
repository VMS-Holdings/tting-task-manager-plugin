//! Names other plugins already hold: companies, staff and items. They are offered beside the person's own and saved only when taken.
use crate::bank::names::{letters, payer_key};
use crate::{dates, people, store};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, Env, db};
use std::collections::HashSet;

const OFFERED: usize = 20;
const LONGEST_NAME: usize = 200;

struct Source {
    what: &'static str,
    plugin: &'static str,
    method: &'static str,
    /// The key of the list in the answer.
    list: &'static str,
    table: &'static str,
    /// The column a taken row is known by when it has no id of the other plugin.
    name: &'static str,
}

const COMPANIES: Source = Source { what: "company", plugin: "customer_management", method: "customer_management_companies", list: "companies", table: "customers", name: "display" };
const STAFF: Source = Source { what: "staff", plugin: "hr_records", method: "hr_records_own_staff", list: "people", table: "staff", name: "name" };
const ITEMS: Source = Source { what: "item", plugin: "inventory", method: "inventory_own_items", list: "items", table: "items", name: "name" };

fn id_of(v: &Value) -> Option<String> {
    let id = v.as_str().map(String::from).or_else(|| v.as_i64().map(|n| n.to_string()))?;
    (!id.is_empty() && id.len() <= 200).then_some(id)
}

fn words(v: &Value) -> String {
    v.as_str().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LONGEST_NAME).collect()
}

impl Source {
    fn key(&self, name: &str) -> String {
        if self.what == "company" { payer_key(name) } else { letters(name) }
    }

    /// The other plugin's rows. None when it is not there, does not answer in time or answers something else.
    fn ask(&self, app: &App, q: &str) -> Option<Vec<Value>> {
        let args = match self.what {
            "staff" => json!({}),
            "item" => json!({ "text": q, "limit": 50 }),
            _ => json!({ "q": q, "limit": 50 }),
        };
        let answer = app.host.plugin(self.plugin, self.method, args).map_err(|e| eprintln!("{} not read: {e}", self.plugin)).ok()?;
        // A tool answers in `result`, a call from before tools at the top.
        let rows = answer["result"][self.list].as_array().or_else(|| answer[self.list].as_array());
        if rows.is_none() {
            eprintln!("{} answered without `{}`", self.plugin, self.list);
        }
        rows.cloned()
    }

    /// Ids and names that are not offered again.
    fn known(&self, c: &Connection) -> Out<(HashSet<String>, HashSet<String>)> {
        let ids = db::all(c, &format!("SELECT source_id FROM {} WHERE source_plugin = ?1 AND source_id IS NOT NULL", self.table), [self.plugin], |r| r.get(0))?;
        let names = db::all(c, &format!("SELECT {} FROM {}", self.name, self.table), [], |r| r.get::<_, String>(0))?;
        Ok((ids.into_iter().collect(), names.iter().map(|n| self.key(n)).collect()))
    }

    fn offer(&self, app: &App, a: &Value, row: impl Fn(&Value) -> Option<Value>) -> Rpc {
        let q = s(a, "q");
        let Some(rows) = self.ask(app, &q) else { return Ok(json!({ "rows": [] })) };
        let (ids, names) = self.known(&app.db()?)?;
        let wanted: Vec<String> = q.split_whitespace().map(letters).collect();
        let mut seen = HashSet::new();
        let fits = |r: &Value| {
            let (id, name) = (r["id"].as_str().unwrap_or_default(), self.key(r["name"].as_str().unwrap_or_default()));
            let found = letters(&format!("{}{}", words(&r["name"]), words(&r["sku"])));
            !ids.contains(id) && !names.contains(&name) && wanted.iter().all(|w| found.contains(w)) && seen.insert(id.to_string())
        };
        let rows: Vec<Value> = rows
            .iter()
            .filter_map(|v| {
                let mut out = row(v)?;
                out["id"] = json!(id_of(&v["id"])?);
                out["from"] = json!(self.plugin);
                (out["name"] != "").then_some(out)
            })
            .filter(fits)
            .take(OFFERED)
            .collect();
        Ok(json!({ "rows": rows }))
    }
}

pub fn companies(app: &App, a: &Value) -> Rpc {
    COMPANIES.offer(app, a, |v| Some(json!({ "name": words(&v["name"]) })))
}

/// Who left is not offered.
pub fn staff(app: &App, a: &Value) -> Rpc {
    let today = dates::text(dates::today());
    STAFF.offer(app, a, |v| v["left"].as_str().is_none_or(|left| left >= today.as_str()).then(|| json!({ "name": words(&v["name"]) })))
}

pub fn items(app: &App, a: &Value) -> Rpc {
    // `detail` tells items of one name apart.
    ITEMS.offer(app, a, |v| Some(json!({ "name": format!("{} {}", words(&v["name"]), words(&v["detail"])).trim(), "sku": words(&v["sku"]) })))
}

/// The id a save gave. What is wrong with a name is said as one reason.
fn saved(answer: &Value) -> Out<i64> {
    answer["id"].as_i64().filter(|_| answer["ok"] == true).ok_or_else(|| user(answer["problems"][0]["key"].as_str().unwrap_or("error.failed")))
}

/// `others.take`. An item without a price is not saved: the form asks for the price.
pub fn take(app: &App, a: &Value) -> Rpc {
    store::change(app, a, take_in)
}

fn take_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let source = [COMPANIES, STAFF, ITEMS].into_iter().find(|x| a["what"] == x.what).ok_or_else(|| user("error.gone"))?;
    let (name, from) = (words(&a["name"]), id_of(&a["id"]).ok_or_else(|| user("error.gone"))?);
    if name.is_empty() {
        return Err(user("bad.need"));
    }
    if let Some(id) = db::one(c, &format!("SELECT id FROM {} WHERE source_plugin = ?1 AND source_id = ?2", source.table), (source.plugin, &from), |r| r.get::<_, i64>(0))? {
        return Ok(json!({ "id": id }));
    }
    let id = match source.what {
        "company" => saved(&people::customer_in(c, env, &json!({ "customer": { "kind": "company", "name": "", "company": name, "display": name, "ship_same": true, "source": { "from": source.plugin, "id": from } } }))?)?,
        "staff" => match db::one(c, "SELECT id FROM staff WHERE name = ?1", [&name], |r| r.get::<_, i64>(0))? {
            Some(id) => id,
            None => saved(&store::list_save_in(c, env, &json!({ "what": "staff", "name": name }))?)?,
        },
        _ => {
            let price = store::typed(&a["price"]);
            if price.is_empty() {
                return Ok(json!({ "id": null, "name": name, "sku": words(&a["sku"]) }));
            }
            saved(&people::item_in(c, env, &json!({ "item": { "kind": "goods", "name": name, "sku": words(&a["sku"]), "price": price, "source": { "from": source.plugin, "id": from } } }))?)?
        }
    };
    if source.what == "staff" {
        c.execute("UPDATE staff SET source_plugin = ?2, source_id = ?3 WHERE id = ?1", (id, source.plugin, &from))?;
    }
    Ok(json!({ "id": id }))
}
