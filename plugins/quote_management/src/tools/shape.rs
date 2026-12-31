//! From what the assistant sends to the forms the screen saves, so that both go through the same rules.
use super::words::{Kind, find, find_all, find_or_none};
use crate::store::typed;
use crate::{docs, pays, people, recurring};
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::tell;
use plugin_kit::{Env, db};

pub struct Shape<'a> {
    pub c: &'a Connection,
    pub env: &'a Env,
}

/// An object argument, with only the keys there are.
pub fn part<'a>(args: &'a Value, name: &str, known: &[&str]) -> Out<&'a Map<String, Value>> {
    let given = args[name].as_object().ok_or_else(|| tell(format!("`{name}` is needed: an object with any of {}", known.join(", "))))?;
    match given.keys().find(|k| !known.contains(&k.as_str())) {
        Some(other) => Err(tell(format!("`{name}` has no `{other}`. It can hold: {}", known.join(", ")))),
        None => Ok(given),
    }
}

/// `"5%"` or an amount.
fn discount(v: &Value) -> (&'static str, String) {
    let text = typed(v);
    match text.trim().strip_suffix('%') {
        Some(n) => ("percent", n.trim().to_string()),
        None => ("amount", if text.is_empty() { "0".into() } else { text }),
    }
}

fn has_discount(of: &Value) -> bool {
    !matches!(typed(&of["discount"]).as_str(), "" | "0")
}

const LINE: &[&str] = &["name", "item", "detail", "qty", "unit", "price", "discount", "tax", "heading"];
const DOC: &[&str] = &[
    "customer", "date", "lines", "number", "ref", "staff", "price_list", "tax_mode", "discount", "discount_when", "shipping", "adjust_name", "adjust", "tax", "bill_to", "ship_to", "notes", "terms_text", "fields", "expires", "due", "terms", "order_no", "from",
];

pub fn doc_keys(kind: &str) -> Vec<&'static str> {
    let none: &[&str] = match kind {
        "quote" => &["due", "terms", "order_no", "from"],
        "delivery" => &["expires", "due", "terms", "order_no"],
        _ => &["expires"],
    };
    DOC.iter().filter(|k| !none.contains(k)).copied().collect()
}

impl Shape<'_> {
    /// The content of a new document, from another one or for a customer.
    pub fn blank(&self, kind: &str, given: &Value) -> Rpc {
        let mut a = json!({ "kind": kind });
        let from = &given["from"];
        if !from.is_null() && from != "" {
            let ids = find_all(self.c, Kind::AnyDoc, from).map_err(|e| tell(e.1.replace("ids", "from")))?;
            let kinds = ids.iter().map(|id| Ok(db::one(self.c, "SELECT kind FROM docs WHERE id = ?1", [id], |r| r.get::<_, String>(0))?.unwrap_or_default())).collect::<Out<Vec<_>>>()?;
            let deliveries = kinds.iter().all(|k| k == "delivery");
            match (kind, &ids[..]) {
                ("invoice", _) if deliveries => a["deliveries"] = json!(ids),
                ("invoice", [one]) if kinds[0] == "quote" => a["from"] = json!(one),
                ("delivery", [one]) if !deliveries => a["from"] = json!(one),
                ("invoice", _) => return Err(tell("`from` of an invoice is one quote, or delivery notes only")),
                _ => return Err(tell("`from` of a delivery note is one quote or one invoice")),
            }
        } else {
            let needed = find(self.c, Kind::Customer, &given["customer"], "customer")?;
            a["customer"] = json!(needed);
        }
        let mut doc = docs::blank_in(self.c, self.env, &a)?;
        if let Some(o) = doc.as_object_mut() {
            o.remove("billed");
        }
        Ok(doc)
    }

    /// Puts what was sent into a document and leaves the rest.
    pub fn doc(&self, kind: &str, mut doc: Value, args: &Value, name: &str) -> Rpc {
        let given = part(args, name, &doc_keys(kind))?;
        for (key, v) in given {
            match key.as_str() {
                "customer" => doc["customer"] = json!(find(self.c, Kind::Customer, v, "customer")?),
                "staff" => doc["staff"] = json!(find_or_none(self.c, Kind::Staff, v, "staff")?),
                "number" => (doc["number"], doc["number_auto"]) = (json!(typed(v)), json!(typed(v).is_empty())),
                "expires" => doc["due"] = json!(typed(v)),
                "due" => (doc["due"], doc["terms"]) = (json!(typed(v)), json!("own")),
                "discount" => {
                    let (by, n) = discount(v);
                    (doc["discount_kind"], doc["discount"]) = (json!(by), json!(n));
                }
                "tax" => doc["tax_own"] = json!(typed(v)),
                "bill_to" | "ship_to" => {}
                "fields" => {
                    for (name, value) in v.as_object().ok_or_else(|| tell("`fields` is an object: { \"<name>\": \"<value>\" }"))? {
                        doc["fields"][name] = json!(typed(value));
                    }
                }
                "from" | "lines" | "price_list" => {}
                key => doc[key] = json!(typed(v)),
            }
        }
        if given.contains_key("price_list") {
            let list = find_or_none(self.c, Kind::PriceList, &given["price_list"], "price_list")?;
            doc = docs::prices_in(self.c, self.env, &json!({ "doc": doc, "price_list": list }))?["doc"].clone();
        }
        if given.contains_key("customer") {
            // The new customer's address and price list come first, so that what was sent is not lost under them.
            doc = docs::calc_in(self.c, self.env, &json!({ "doc": doc }))?["doc"].clone();
        }
        if let Some(lines) = given.get("lines") {
            let lines = lines.as_array().filter(|l| !l.is_empty() && l.len() <= 200).ok_or_else(|| tell("`lines` needs 1 to 200 entries, each with `name`, `qty` and `price`"))?;
            doc["lines"] = json!(lines.iter().enumerate().map(|(n, l)| self.line(&doc, n, l)).collect::<Out<Vec<Value>>>()?);
        }
        if doc["lines"].as_array().into_iter().flatten().any(has_discount) {
            if has_discount(&doc) && (doc["discount_place"] == "doc" || given.contains_key("discount")) {
                return Err(tell("A document has a discount on its lines or on the whole, not both. For one on the whole also send `lines` without `discount`; for discounts on lines send `discount`: \"0\" with them"));
            }
            doc["discount_place"] = json!("line");
        } else if has_discount(&doc) && given.contains_key("discount") {
            doc["discount_place"] = json!("doc");
        }
        for key in ["bill_to", "ship_to"] {
            if let Some(v) = given.get(key) {
                doc["who"][key] = json!(typed(v));
            }
        }
        Ok(doc)
    }

    fn line(&self, doc: &Value, n: usize, l: &Value) -> Rpc {
        let at = |key: &str| format!("lines[{n}].{key}");
        let given = l.as_object().ok_or_else(|| tell(format!("`lines[{n}]` is an object with any of {}", LINE.join(", "))))?;
        if let Some(other) = given.keys().find(|k| !LINE.contains(&k.as_str())) {
            return Err(tell(format!("`lines[{n}]` has no `{other}`. It can hold: {}", LINE.join(", "))));
        }
        let name = typed(&l["name"]);
        if l["heading"] == true {
            return Ok(json!({ "part": true, "name": name }));
        }
        let mut item = find_or_none(self.c, Kind::Item, &l["item"], &at("item"))?;
        if item.is_none() && !name.is_empty() {
            let same = db::all(self.c, "SELECT id FROM items WHERE name = ?1 COLLATE NOCASE AND hidden = 0", [&name], |r| r.get::<_, i64>(0))?;
            item = Some(same).filter(|s| s.len() == 1).map(|s| s[0]);
        }
        let qty = Some(typed(&l["qty"])).filter(|q| !q.is_empty()).unwrap_or_else(|| "1".into());
        let mut out = match item {
            Some(id) => docs::pick_in(self.c, self.env, &json!({ "customer": doc["customer"], "price_list": doc["price_list"], "items": [{ "id": id, "qty": qty }] }))?["lines"][0].clone(),
            None => json!({ "part": false, "item": null, "name": "", "detail": "", "unit": "", "price": "", "price_own": true, "discount_kind": "percent", "discount": "0", "tax": doc["default_tax"] }),
        };
        out["qty"] = json!(qty);
        for key in ["name", "detail", "unit"] {
            if given.contains_key(key) {
                out[key] = json!(typed(&l[key]));
            }
        }
        if !typed(&l["price"]).is_empty() {
            (out["price"], out["price_own"]) = (json!(typed(&l["price"])), json!(true));
        } else if item.is_none() {
            return Err(tell(format!("`{}` is needed: {} is no saved item with a price. Ask the user for the price, do not make one up", at("price"), if name.is_empty() { "this" } else { &name })));
        }
        if given.contains_key("discount") {
            let (by, n) = discount(&l["discount"]);
            (out["discount_kind"], out["discount"]) = (json!(by), json!(n));
        }
        if given.contains_key("tax") {
            out["tax"] = if typed(&l["tax"]) == "none" { Value::Null } else { json!(find_or_none(self.c, Kind::Tax, &l["tax"], &at("tax"))?) };
        }
        Ok(out)
    }

    pub fn recurring(&self, id: Option<i64>, args: &Value) -> Out<(Value, bool)> {
        let given = part(args, "recurring", &["name", "every", "unit", "start", "until", "then", "make_missed", "invoice"])?;
        let mut form = match id {
            Some(id) => recurring::get_in(self.c, self.env, &json!({ "id": id }))?,
            None => json!({ "id": null, "rev": 0, "name": "", "customer": null, "every": "1", "unit": "month", "start": "", "until": "", "then_do": "draft" }),
        };
        for (key, v) in given {
            match key.as_str() {
                "name" | "every" | "unit" | "start" | "until" => form[key] = json!(typed(v)),
                "then" if matches!(v.as_str(), Some("draft" | "sent")) => form["then_do"] = v.clone(),
                "then" => return Err(tell("`recurring.then` is draft or sent. Mailing is turned on with `mail_each`, which the user approves")),
                _ => {}
            }
        }
        if id.is_none() && !given.contains_key("invoice") {
            return Err(tell("`recurring.invoice` is needed, with `customer` and `lines`"));
        }
        if let Some(invoice) = given.get("invoice") {
            let doc = if form["doc"].is_object() { form["doc"].take() } else { self.blank("invoice", invoice)? };
            form["doc"] = self.doc("invoice", doc, &json!({ "invoice": invoice }), "invoice")?;
            form["customer"] = form["doc"]["customer"].clone();
        }
        Ok((form, given.get("make_missed") == Some(&json!(true))))
    }

    /// The form of a payment, and whether its invoice was a draft.
    pub fn payment(&self, id: Option<i64>, given: &Value, at: &str) -> Out<(Value, bool)> {
        const KEYS: &[&str] = &["customer", "invoice", "amount", "invoices", "date", "method", "fee", "withheld", "ref", "memo", "payer", "number", "mark_sent"];
        let wrapped = json!({ at: given });
        let keys = part(&wrapped, at, KEYS)?;
        let invoice = find_or_none(self.c, Kind::Invoice, &given["invoice"], &format!("{at}.invoice"))?;
        let amount = typed(&given["amount"]);
        let mut customer = find_or_none(self.c, Kind::Customer, &given["customer"], &format!("{at}.customer"))?;
        if let Some(id) = invoice {
            let whose = db::count(self.c, "SELECT customer_id FROM docs WHERE id = ?1", [id])?;
            if customer.is_some_and(|k| k != whose) {
                return Err(tell(format!("`{at}`: the invoice is of another customer. Leave out `customer` or `invoice`")));
            }
            customer = Some(whose);
        }
        let mut draft = false;
        let mut form = match id {
            Some(id) => {
                let mut kept = pays::get_in(self.c, self.env, &json!({ "id": id }))?;
                let mut allocs = Map::new();
                for x in kept["allocs"].as_array().into_iter().flatten() {
                    let key = x["invoice"].to_string();
                    let sum = allocs.get(&key).and_then(Value::as_i64).unwrap_or(0) + x["amount"].as_i64().unwrap_or(0);
                    allocs.insert(key, json!(sum));
                }
                let digits = crate::store::currency(self.c)?.1;
                kept["allocs"] = allocs.into_iter().map(|(k, v)| (k, json!(crate::money::text(v.as_i64().unwrap_or(0), digits)))).collect::<Map<_, _>>().into();
                if let Some(k) = customer {
                    kept["customer"] = json!(k);
                }
                kept
            }
            None => {
                if customer.is_none() {
                    return Err(tell(format!("`{at}` needs `invoice` or `customer`")));
                }
                if invoice.is_none() && amount.is_empty() {
                    return Err(tell(format!("`{at}.amount` is needed when there is no `invoice`")));
                }
                let blank = pays::blank_in(self.c, self.env, &json!({ "customer": customer, "invoice": invoice }))?;
                draft = blank["draft"] == true;
                blank["payment"].clone()
            }
        };
        let full = form["allocs"].clone();
        for (key, v) in keys {
            match key.as_str() {
                "amount" if amount.is_empty() => {}
                "amount" | "date" | "fee" | "withheld" | "ref" | "memo" | "payer" => form[key] = json!(typed(v)),
                "method" => form["method"] = json!(find_or_none(self.c, Kind::Method, v, &format!("{at}.method"))?),
                "number" => (form["number"], form["number_auto"]) = (json!(typed(v)), json!(typed(v).is_empty())),
                _ => {}
            }
        }
        let calc = |form: &Value, how: &str| pays::calc_in(self.c, self.env, &json!({ "payment": form, "how": how, "touched": false }));
        if let Some(own) = given["invoices"].as_array() {
            let mut allocs = Map::new();
            let open = calc(&form, "line")?["open"].clone();
            for (n, one) in own.iter().enumerate() {
                let id = find(self.c, Kind::Invoice, &one["invoice"], &format!("{at}.invoices[{n}].invoice"))?;
                let mut part = typed(&one["amount"]);
                if part.is_empty() {
                    let left = open.as_array().into_iter().flatten().find(|o| o["id"] == id).and_then(|o| o["left"].as_i64()).ok_or_else(|| tell(format!("`{at}.invoices[{n}]`: that invoice has nothing left, or is of another customer")))?;
                    part = crate::money::text(left, crate::store::currency(self.c)?.1);
                }
                allocs.insert(id.to_string(), json!(part));
            }
            form["allocs"] = Value::Object(allocs);
        } else if let Some(invoice) = invoice {
            let digits = crate::store::currency(self.c)?.1;
            let number = |v: &Value| if typed(v).is_empty() { Ok(0) } else { crate::money::parse(&typed(v), digits) };
            let left = number(&full[invoice.to_string()])?;
            let left = if left > 0 { left } else { db::count(self.c, "SELECT total - paid - lost FROM docs WHERE id = ?1", [invoice])? };
            let withheld = number(&form["withheld"])?;
            if amount.is_empty() && id.is_none() && withheld > 0 {
                form["amount"] = json!(crate::money::text(left - withheld, digits));
            }
            let worth = number(&form["amount"])? + withheld;
            form["allocs"] = json!({ invoice.to_string(): crate::money::text(worth.min(left).max(0), digits) });
        } else if id.is_none() {
            form["allocs"] = json!({});
            form["allocs"] = calc(&form, "auto")?["payment"]["allocs"].clone();
        }
        if draft && given["mark_sent"] != true {
            return Err(tell(format!("`{at}`: the invoice is still a draft. If it was sent, send `mark_sent`: true with it")));
        }
        Ok((form, draft))
    }

    pub fn customer(&self, id: Option<i64>, args: &Value) -> Rpc {
        const KEYS: &[&str] = &["company", "name", "kind", "display", "tax_no", "email", "phone", "mobile", "bill_to", "ship_to", "contacts", "terms", "tax", "price_list", "payers", "memo", "fields"];
        let given = part(args, "customer", KEYS)?;
        let mut form = match id {
            Some(id) => people::customer_form(self.c, id)?,
            None => json!({ "id": null, "rev": 0, "kind": if typed(&args["customer"]["company"]).is_empty() { "person" } else { "company" }, "ship_same": true, "fields": {} }),
        };
        let shown = [&form["company"], &form["name"]].iter().any(|v| **v == form["display"]);
        for (key, v) in given {
            match key.as_str() {
                "tax" => form["tax"] = json!(find_or_none(self.c, Kind::Tax, v, "customer.tax")?),
                "price_list" => form["price_list"] = json!(find_or_none(self.c, Kind::PriceList, v, "customer.price_list")?),
                "contacts" | "payers" if v.is_array() => form[key] = v.clone(),
                "contacts" | "payers" => return Err(tell(format!("`customer.{key}` is a list"))),
                "ship_to" => (form["ship_to"], form["ship_same"]) = (json!(typed(v)), json!(typed(v).is_empty())),
                "fields" => merge(&mut form["fields"], v)?,
                key => form[key] = json!(typed(v)),
            }
        }
        // The shown name follows the company or person it was taken from.
        if !given.contains_key("display") && shown && (given.contains_key("company") || given.contains_key("name")) {
            form["display"] = json!("");
        }
        Ok(form)
    }

    pub fn item(&self, id: Option<i64>, args: &Value) -> Rpc {
        let given = part(args, "item", &["name", "price", "kind", "sku", "unit", "detail", "tax", "fields"])?;
        let mut form = match id {
            Some(id) => people::item_get_in(self.c, self.env, &json!({ "id": id }))?,
            None => json!({ "id": null, "rev": 0, "kind": "goods", "fields": {} }),
        };
        for (key, v) in given {
            match key.as_str() {
                "tax" => form["tax"] = json!(find_or_none(self.c, Kind::Tax, v, "item.tax")?),
                "fields" => merge(&mut form["fields"], v)?,
                key => form[key] = json!(typed(v)),
            }
        }
        Ok(form)
    }

    pub fn price_list(&self, id: Option<i64>, args: &Value) -> Rpc {
        let given = part(args, "price_list", &["name", "percent", "prices"])?;
        let mut form = match id {
            Some(id) => people::price_get_in(self.c, self.env, &json!({ "id": id }))?,
            None => json!({ "id": null, "rev": 0 }),
        };
        if given.contains_key("percent") && given.contains_key("prices") {
            return Err(tell("`price_list` has `percent` or `prices`, not both"));
        }
        if let Some(v) = given.get("name") {
            form["name"] = json!(typed(v));
        }
        if let Some(v) = given.get("percent") {
            (form["mode"], form["percent"]) = (json!("percent"), json!(typed(v)));
        } else if let Some(v) = given.get("prices") {
            let rows = v.as_array().ok_or_else(|| tell("`price_list.prices` is a list of { item, price }"))?;
            let prices = rows.iter().enumerate().map(|(n, r)| Ok(json!({ "item": find(self.c, Kind::Item, &r["item"], &format!("price_list.prices[{n}].item"))?, "price": typed(&r["price"]) }))).collect::<Out<Vec<Value>>>()?;
            (form["mode"], form["items"]) = (json!("items"), json!(prices));
        } else if id.is_none() {
            return Err(tell("`price_list` needs `percent` or `prices`"));
        }
        Ok(form)
    }
}

fn merge(fields: &mut Value, given: &Value) -> Out<()> {
    for (name, v) in given.as_object().ok_or_else(|| tell("`fields` is an object: { \"<name>\": \"<value>\" }"))? {
        fields[name] = json!(typed(v));
    }
    Ok(())
}
