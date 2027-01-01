//! Finds what an assistant names: products by number, options by SKU, shops, suppliers and shipping ways by name.
use super::tell;
use crate::app::App;
use crate::pool::{self, Pool, Product, Sku, Supplier};
use crate::rpc::{Out, s};
use crate::sell::{self, Channel, Way};
use crate::util::{clip, today};
use rusqlite::Connection;
use serde_json::{Value, json};

pub struct Desk {
    pub c: Connection,
    pub goods: Pool,
    pub shops: Vec<Channel>,
    pub suppliers: Vec<Supplier>,
    pub ways: Vec<(String, Way)>,
}

fn known<'a>(what: &str, name: &str, all: impl Iterator<Item = &'a str>) -> crate::rpc::Fault {
    let all = all.collect::<Vec<_>>().join(", ");
    tell(if all.is_empty() { format!("There is no {what} yet. The user adds one in Shop.") } else { format!("No {what} is called `{name}`. There are: {all}") })
}

/// The one with this id, or the only one with this name.
pub fn pick<'a, T>(what: &str, name: &str, all: &'a [T], id: impl Fn(&T) -> &str, names: impl Fn(&T) -> Vec<String>) -> Out<&'a T> {
    let want = name.trim().to_lowercase();
    if let Some(x) = all.iter().find(|x| id(x) == name) {
        return Ok(x);
    }
    let found: Vec<&T> = all.iter().filter(|x| names(x).iter().any(|n| !n.is_empty() && n.to_lowercase() == want)).collect();
    match found[..] {
        [one] => Ok(one),
        [] => {
            let list: Vec<String> = all.iter().filter_map(|x| names(x).into_iter().next()).collect();
            Err(known(what, name, list.iter().map(String::as_str)))
        }
        _ => Err(tell(format!("More than one {what} is called `{name}`. Use the id: {}", found.iter().map(|x| id(x)).collect::<Vec<_>>().join(", ")))),
    }
}

pub fn way_name(say: impl Fn(&str) -> String, w: &Way) -> String {
    if w.name.is_empty() && !w.code.is_empty() { say(&format!("way.{}", w.code)) } else { w.name.clone() }
}

impl Desk {
    pub fn open(app: &App) -> Out<Self> {
        let c = app.db()?;
        let goods = Pool::load(&c, app.fx(&c)?)?;
        let gone = crate::db::all(&c, "SELECT id FROM channels WHERE gone = 1", [], |r| r.get::<_, String>(0))?;
        let shops = sell::channels(&c)?.into_iter().filter(|x| !gone.contains(&x.id)).collect();
        let ways = sell::ways(&c)?.into_iter().map(|w| (way_name(|k| app.t(k, &[]), &w), w)).collect();
        let suppliers = pool::suppliers(&c)?;
        Ok(Desk { c, goods, shops, suppliers, ways })
    }

    pub fn product(&self, id: &str) -> Out<&Product> {
        let id = id.trim();
        self.goods.products.iter().find(|p| p.no.eq_ignore_ascii_case(id) || p.id == id).ok_or_else(|| tell(format!("No product `{id}`. Take the number, such as P000117, from shop_products.")))
    }

    pub fn products(&self, ids: &[String]) -> Out<Vec<&Product>> {
        ids.iter().map(|id| self.product(id)).collect()
    }

    pub fn sku(&self, code: &str) -> Out<(&Product, &Sku)> {
        let code = code.trim();
        let mut all = self.goods.products.iter().flat_map(|p| p.skus.iter().map(move |k| (p, k)));
        all.find(|(_, k)| k.code.eq_ignore_ascii_case(code) || k.id == code).ok_or_else(|| tell(format!("No option has the SKU `{code}`. Take it from shop_products.")))
    }

    pub fn shop(&self, name: &str) -> Out<&Channel> {
        pick("shop", name, &self.shops, |x| &x.id, |x| vec![x.name.clone(), x.kind.clone()])
    }

    pub fn supplier(&self, name: &str) -> Out<&Supplier> {
        pick("supplier", name, &self.suppliers, |x| &x.id, |x| vec![x.name.clone(), x.no.clone()])
    }

    pub fn way(&self, name: &str) -> Out<&Way> {
        pick("shipping way", name, &self.ways, |x| &x.1.id, |x| vec![x.0.clone(), x.1.code.clone()]).map(|x| &x.1)
    }

    /// A shop's name; an old order may be from one that was removed.
    pub fn shop_name(&self, id: &str) -> String {
        self.shops.iter().find(|x| x.id == id).map(|x| x.name.clone()).unwrap_or_else(|| sell::channel(&self.c, id).map(|x| x.name).unwrap_or_default())
    }

    /// Order lines by id, or every line of an order by its number.
    pub fn lines(&self, ids: &[String]) -> Out<Vec<Value>> {
        let all = sell::order_rows(&self.c, &self.goods, "2000-01-01", &today(), None)?;
        let mut out: Vec<Value> = vec![];
        for id in ids {
            let id = id.trim();
            let mut found: Vec<&Value> = all.iter().filter(|r| r["id"] == json!(id)).collect();
            if found.is_empty() {
                found = all.iter().filter(|r| s(r, "no").trim_start_matches('#') == id.trim_start_matches('#')).collect();
                if found.iter().any(|r| r["channel_id"] != found[0]["channel_id"]) {
                    return Err(tell(format!("More than one shop has an order `{id}`. Use the line ids from shop_orders.")));
                }
            }
            if found.is_empty() {
                return Err(tell(format!("No order line `{id}`. Take the `id` from shop_orders.")));
            }
            for r in found {
                if !out.contains(r) {
                    out.push(r.clone());
                }
            }
        }
        Ok(out)
    }

    pub fn listings(&self, app: &App, ids: &[String]) -> Out<Vec<Value>> {
        let all = sell::listing_rows(&self.c, &self.goods, &app.pricing(&self.c)?)?;
        ids.iter()
            .map(|id| all.iter().find(|r| r["id"] == json!(id.trim())).cloned().ok_or_else(|| tell(format!("No listing `{id}`. Take the `id` from shop_listings."))))
            .collect()
    }

    pub fn buys(&self, ids: &[String]) -> Out<Vec<Value>> {
        let all = sell::buy_rows(&self.c, &self.goods)?;
        let mut out: Vec<Value> = vec![];
        for id in ids {
            let id = id.trim();
            let found = all.iter().find(|r| r["id"] == json!(id) || s(r, "no").eq_ignore_ascii_case(id));
            let found = found.ok_or_else(|| tell(format!("No purchase `{id}`. Take the `no` from shop_buys.")))?;
            if !out.contains(found) {
                out.push(found.clone());
            }
        }
        Ok(out)
    }
}

/// `우산 네이비 × 2`.
pub fn what(r: &Value) -> String {
    let pick = |a: &str, b: &str| if s(r, a).is_empty() { s(r, b) } else { s(r, a) };
    let name = [pick("name", "given"), pick("option", "given_option")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ");
    format!("{} × {}", clip(&name, 80), r["qty"].as_i64().unwrap_or(1))
}

pub fn named(p: &Product) -> String {
    format!("{} ({})", clip(&p.name, 80), p.no)
}

/// The rows of a card: what is changed, by the shop or supplier it is changed in.
pub fn grouped(lines: Vec<(String, String)>) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = vec![];
    for (of, line) in lines {
        match out.iter_mut().find(|x| x.0 == of) {
            Some(x) => x.1.push(line),
            None => out.push((of, vec![line])),
        }
    }
    out
}
