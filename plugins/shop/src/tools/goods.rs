//! Collected products, the product pool, suppliers and what is on sale in the shops.
use super::desk::{Desk, grouped, named};
use super::{Act, Done, Edit, Plan, Say, money, one_of, schema, tell, text, texts};
use crate::app::App;
use crate::collect;
use crate::jobs;
use crate::pool::{self, Offer, Product};
use crate::rpc::{Out, ids, list, must, num, opt, s, yes};
use crate::sell::{self, Channel, in_shop};
use serde_json::{Value, json};
use std::sync::Arc;

fn amount(about: &str) -> Value {
    json!({ "type": "number", "exclusiveMinimum": 0, "description": about })
}

fn fee(about: &str) -> Value {
    json!({ "type": "number", "minimum": 0, "description": about })
}

fn count(least: i64, about: &str) -> Value {
    json!({ "type": "integer", "minimum": least, "description": about })
}

pub const FIND: Edit = Edit {
    name: "edit_shop_find",
    about: "Changes the collected products: the ones found at suppliers that may go in the product pool.",
    acts: &[
        Act::new("add", "Adds a product you found. With `url` and no `price`, the page is read and tells the rest.", &[], &["url", "name", "supplier", "price", "currency", "no", "min_quantity", "stock", "options", "images"]).outside(),
        Act::new("keep", "Puts collected products in the product pool. One that is the same as a product in the pool (`same`) becomes one more supplier of it.", &["ids"], &["alone"]),
        Act::new("drop", "Takes products off the list. `restore` brings them back.", &["ids"], &[]),
        Act::new("restore", "Brings dropped products back.", &["ids"], &[]),
        Act::new("collect", "Looks for new products now, in every source that is on or in one.", &[], &["source"]),
    ],
    props: || {
        json!({
            "ids": texts("The `id` of collected products, from shop_finds."),
            "alone": { "type": "boolean", "description": "Makes a new product even when the pool has the same one." },
            "source": text("Name of one source, from shop_setup."),
            "url": text("Address of the product page."), "name": text("Name as the supplier writes it."), "supplier": text("Name or number of a registered supplier. Default: the supplier known for that site."),
            "price": amount("Buying price of one piece."), "currency": text("ISO 4217. Default: the supplier's currency."), "no": text("The supplier's product number. Default: the address."),
            "min_quantity": count(1, "The least the supplier sells."), "stock": count(0, "The supplier's stock."), "options": texts("Names of the options."), "images": texts("Addresses of pictures."),
        })
    },
    plan: find,
};

fn finds(d: &Desk, ids: &[String], state: &str) -> Out<()> {
    let rows = collect::find_rows(&d.c, &d.goods)?;
    for id in ids {
        let r = rows.iter().find(|r| r["id"] == json!(id)).ok_or_else(|| tell(format!("No collected product `{id}`. Take the `id` from shop_finds.")))?;
        if r["state"] != state {
            return Err(tell(format!("`{}` is {}, not {state}.", s(r, "name"), s(r, "state"))));
        }
    }
    Ok(())
}

fn find(app: &Arc<App>, act: &str, args: &Value, _: &Say) -> Out<Plan> {
    let (args, list) = (args.clone(), ids(args));
    match act {
        "add" => Plan::now(move |app| Ok(Done::new("Added to the collected products.", collect::find_add(app, &args)?))),
        "keep" => {
            finds(&Desk::open(app)?, &list, "new")?;
            Plan::now(move |app| {
                let mut r = app.call("collect.find_keep", &json!({ "ids": list, "alone": if yes(&args, "alone") { list.clone() } else { vec![] } }))?;
                let d = Desk::open(app)?;
                let made: Vec<Value> = r["products"].as_array().into_iter().flatten().filter_map(|id| d.goods.get(id.as_str()?)).map(|p| json!({ "no": p.no, "name": p.name })).collect();
                r["products"] = json!(made);
                Ok(Done::new("In the product pool.", r))
            })
        }
        "collect" => {
            let one = match opt(&args, "source") {
                None => None,
                Some(name) => {
                    let all = collect::source_rows(&app.db()?)?;
                    let of = all.iter().find(|r| r["id"] == json!(name) || s(r, "name").to_lowercase() == name.to_lowercase());
                    Some(of.map(|r| s(r, "id")).ok_or_else(|| tell(format!("No source is called `{name}`. There are: {}", all.iter().map(|r| s(r, "name")).collect::<Vec<_>>().join(", "))))?)
                }
            };
            Plan::now(move |app| {
                let r = match one {
                    Some(id) => app.call("collect.source_run", &json!({ "ids": [id] }))?,
                    None => app.clone().within(|app| jobs::run(app, "collect.new"))?,
                };
                let said = format!("{} new products.", r["n"].as_i64().unwrap_or(0));
                Ok(Done::of(r, said))
            })
        }
        _ => {
            let (from, to) = if act == "drop" { ("new", "dropped") } else { ("dropped", "new") };
            finds(&Desk::open(app)?, &list, from)?;
            Plan::now(move |app| {
                app.call("collect.find_state", &json!({ "ids": list, "state": to }))?;
                Ok(Done::new(if to == "new" { "Back on the list." } else { "Off the list." }, json!({ "n": list.len() })))
            })
        }
    }
}

pub const PRODUCT: Edit = Edit {
    name: "edit_shop_product",
    about: "Changes a product in the pool. What the shops show does not change: edit_shop_listing does that.",
    acts: &[
        Act::new("update", "Changes the words, or what one supplier asks for it.", &["product"], &["name", "description", "category", "brand", "origin", "supplier", "price", "min_quantity", "local_fee", "intl_fee"]).outside(),
        Act::new("options", "Changes options by their SKU, or adds one without a SKU. `stock` is what is in our warehouse now.", &["product", "options"], &[]),
        Act::new("drop_options", "Removes options.", &["product", "skus"], &[]).asks(),
        Act::new("add_supplier", "Adds one more supplier of the product, after the ones there are.", &["product", "supplier", "price"], &["url", "supplier_no", "min_quantity", "local_fee", "intl_fee"]),
        Act::new("order_suppliers", "Sets which supplier is bought from first. `suppliers` names every supplier of the product.", &["product", "suppliers"], &[]),
        Act::new("drop_supplier", "Takes a supplier off the product.", &["product", "supplier"], &[]).asks(),
        Act::new("way", "Sets the shipping way of every order of the product. Without `way` the rules choose again.", &["product"], &["way"]),
        Act::new("reread", "Reads price and stock from the suppliers again.", &["products"], &[]),
        Act::new("remove", "Removes products from the pool. Past orders stay.", &["products"], &[]).asks(),
    ],
    props: || {
        json!({
            "product": text("Product number such as P000117."), "products": texts("Product numbers."),
            "name": text("Name buyers see."), "description": text("Plain text. A blank line starts a paragraph."), "category": text("Category."), "brand": text("Brand."), "origin": text("Country of origin."),
            "supplier": text("Name of a supplier, from shop_setup. For `update`, default: the one bought from now."), "suppliers": texts("Supplier names, the first one first."),
            "price": amount("What the supplier asks for one piece, in the supplier's currency."), "min_quantity": count(1, "The least the supplier sells."),
            "local_fee": fee("Shipping inside the supplier's country for one piece, in its currency."), "intl_fee": fee("International shipping and duty for one piece, in the base currency."),
            "url": text("Address of the product at the supplier."), "supplier_no": text("The supplier's product number."),
            "options": { "type": "array", "minItems": 1, "maxItems": 100, "items": schema(json!({
                "sku": text("SKU of an option there is. Without it a new option is added."), "name": text("Name of the option."), "stock": count(0, "Pieces in our warehouse."), "extra": fee("Added to the supplier's price for this option, in its currency.") }), &[]) },
            "skus": texts("SKUs of options."), "way": text("Name of a shipping way, from shop_setup."),
        })
    },
    plan: product,
};

/// The options as they are, for a save that must name them all.
fn all_skus(p: &Product) -> Vec<Value> {
    p.skus.iter().map(|k| json!({ "id": k.id, "code": k.code, "name": k.name })).collect()
}

fn offer_from<'a>(d: &Desk, p: &'a Product, name: Option<String>) -> Out<&'a Offer> {
    let Some(name) = name else {
        return d.goods.offer(p).ok_or_else(|| tell("The product has no supplier. Use `add_supplier`."));
    };
    let v = d.supplier(&name)?;
    p.offers.iter().find(|o| o.supplier_id == v.id).ok_or_else(|| tell(format!("{} is not a supplier of {}. Use `add_supplier`.", v.name, p.no)))
}

fn option_name(say: &Say, name: &str) -> String {
    if name.is_empty() { say.t("pool.basic") } else { name.into() }
}

fn product(app: &Arc<App>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let d = Desk::open(app)?;
    let args = args.clone();
    if ["reread", "remove"].contains(&act) {
        let all = d.products(&list(&args, "products"))?;
        let ids: Vec<String> = all.iter().map(|p| p.id.clone()).collect();
        if act == "reread" {
            return Plan::now(move |app| {
                let r = app.call("pool.reread", &json!({ "ids": ids }))?;
                let none = r["read"] == 0 && r["failed"] == 0;
                Ok(Done::of(r, if none { "Nothing was read: these suppliers are kept by hand." } else { "Read again." }))
            });
        }
        for p in &all {
            pool::removable(&d.c, &p.id).map_err(|e| tell(format!("{}: {}", named(p), super::plain(app, &e.1))))?;
        }
        let rows = vec![(say.t("stock.goods"), all.iter().map(|p| named(p)).collect()), (say.t("card.note"), vec![say.t("pool.remove_text")])];
        return Plan::ask(say.t("card.remove"), rows, move |app| Ok(Done::new("Removed.", app.call("pool.remove", &json!({ "ids": ids }))?)));
    }
    let p = d.product(&must(&args, "product")?)?;
    let (id, no, skus) = (p.id.clone(), p.no.clone(), all_skus(p));
    let about = (say.t("stock.goods"), vec![named(p)]);
    match act {
        "update" => {
            let buying = ["price", "min_quantity", "local_fee", "intl_fee"].iter().any(|k| args[*k].is_number());
            if opt(&args, "supplier").is_some() && !buying {
                return Err(tell("`supplier` goes with `price`, `min_quantity`, `local_fee` or `intl_fee`."));
            }
            let offer = if buying { Some(offer_from(&d, p, opt(&args, "supplier"))?.id.clone()) } else { None };
            Plan::now(move |app| {
                let mut words = args.clone();
                words["id"] = json!(no);
                pool::describe(app, &words)?;
                if let Some(offer) = offer {
                    let offer = json!({ "id": offer, "price": args["price"], "moq": args["min_quantity"], "local": args["local_fee"], "intl": args["intl_fee"] });
                    app.call("pool.save", &json!({ "id": id, "skus": skus, "offer": offer }))?;
                }
                Ok(Done::new("Saved.", json!({ "no": no })))
            })
        }
        "options" => {
            let mut skus = skus;
            for o in args["options"].as_array().into_iter().flatten() {
                let at = match opt(o, "sku") {
                    Some(code) => skus.iter().position(|k| s(k, "code").eq_ignore_ascii_case(&code)).ok_or_else(|| tell(format!("{no} has no option with the SKU `{code}`.")))?,
                    None => {
                        skus.push(json!({ "name": must(o, "name").map_err(|_| tell("A new option needs a `name`."))? }));
                        skus.len() - 1
                    }
                };
                for k in ["name", "stock", "extra"] {
                    if !o[k].is_null() {
                        skus[at][k] = o[k].clone();
                    }
                }
            }
            let mut names: Vec<String> = skus.iter().map(|k| s(k, "name").to_lowercase()).collect();
            names.sort();
            if names.windows(2).any(|w| w[0] == w[1]) {
                return Err(tell("Two options would have the same name."));
            }
            let offer = offer_from(&d, p, None)?.id.clone();
            Plan::now(move |app| {
                app.call("pool.save", &json!({ "id": id, "skus": skus, "offer": { "id": offer } }))?;
                let d = Desk::open(app)?;
                let now: Vec<Value> = d.product(&no)?.skus.iter().map(|k| json!({ "sku": k.code, "name": k.name, "stock": k.stock })).collect();
                Ok(Done::new("Saved.", json!({ "no": no, "options": now })))
            })
        }
        "drop_options" => {
            let codes = list(&args, "skus");
            if let Some(code) = codes.iter().find(|x| !p.skus.iter().any(|k| k.code.eq_ignore_ascii_case(x))) {
                return Err(tell(format!("{no} has no option with the SKU `{code}`.")));
            }
            let (off, left): (Vec<_>, Vec<_>) = p.skus.iter().partition(|k| codes.iter().any(|x| k.code.eq_ignore_ascii_case(x)));
            if left.is_empty() {
                return Err(tell("One option has to stay. Use `remove` for the whole product."));
            }
            let open = sell::order_rows(&d.c, &d.goods, "2000-01-01", &crate::util::today(), None)?;
            if let Some(k) = off.iter().find(|k| open.iter().any(|r| r["sku_id"] == json!(k.id) && ["buy", "bought", "ship"].contains(&s(r, "state").as_str()))) {
                return Err(tell(format!("Orders of {} are not finished.", k.code)));
            }
            let rows = vec![about, (say.t("pool.option"), off.iter().map(|k| format!("{} ({})", option_name(say, &k.name), k.code)).collect())];
            let left: Vec<Value> = skus.into_iter().filter(|k| left.iter().any(|x| k["id"] == json!(x.id))).collect();
            let offer = offer_from(&d, p, None)?.id.clone();
            Plan::ask(say.t("card.drop_options"), rows, move |app| {
                app.call("pool.save", &json!({ "id": id, "skus": left, "offer": { "id": offer } }))?;
                Ok(Done::new("Removed.", json!({ "no": no })))
            })
        }
        "add_supplier" => {
            let v = d.supplier(&must(&args, "supplier")?)?;
            if p.offers.iter().any(|o| o.supplier_id == v.id) {
                return Err(tell(format!("{} is a supplier of {no} already. Use `update`.", v.name)));
            }
            let or = |k: &str, own: f64| args[k].as_f64().unwrap_or(own);
            let offer = json!({ "supplier_id": v.id, "price": args["price"], "url": args["url"], "no": args["supplier_no"], "moq": args["min_quantity"], "local": or("local_fee", v.local), "intl": or("intl_fee", v.intl) });
            Plan::now(move |app| {
                app.call("pool.save", &json!({ "id": id, "skus": skus, "offer": offer }))?;
                Ok(Done::new("Added.", json!({ "no": no })))
            })
        }
        "order_suppliers" | "drop_supplier" => {
            let order: Vec<String> = if act == "drop_supplier" {
                let off = offer_from(&d, p, opt(&args, "supplier"))?.id.clone();
                p.offers.iter().map(|o| o.id.clone()).filter(|o| *o != off).collect()
            } else {
                let order = list(&args, "suppliers").into_iter().map(|n| offer_from(&d, p, Some(n)).map(|o| o.id.clone())).collect::<Out<Vec<_>>>()?;
                if let Some(o) = p.offers.iter().find(|o| !order.contains(&o.id)) {
                    let name = d.goods.suppliers.get(&o.supplier_id).map(|v| v.name.clone()).unwrap_or_default();
                    return Err(tell(format!("`suppliers` leaves out {name}. Name every supplier of the product.")));
                }
                order
            };
            let work = move |app: &Arc<App>| {
                app.call("pool.offers_save", &json!({ "id": id, "offers": order }))?;
                Ok(Done::new("Saved.", json!({ "no": no })))
            };
            if act == "order_suppliers" {
                return Plan::now(work);
            }
            if p.offers.len() < 2 {
                return Err(tell("It is the only supplier of the product. Add another one first."));
            }
            Plan::ask(say.t("card.drop_offer"), vec![about, (say.t("pool.supplier"), vec![d.supplier(&must(&args, "supplier")?)?.name.clone()])], work)
        }
        _ => {
            let way = opt(&args, "way").map(|w| d.way(&w).map(|w| w.id.clone())).transpose()?;
            Plan::now(move |app| {
                app.call("sell.product_way", &json!({ "product_id": id, "way_id": way }))?;
                Ok(Done::new("Saved.", json!({ "no": no })))
            })
        }
    }
}

pub const SUPPLIER: Edit = Edit {
    name: "edit_shop_supplier",
    about: "Changes the suppliers products are bought from. The key of a supplier that is read by API is entered by the user in Shop.",
    acts: &[
        Act::new("add", "Registers a supplier.", &["name", "currency"], &["local_fee", "intl_fee", "ships", "takes", "phone"]),
        Act::new("update", "Changes a supplier. What is left out stays.", &["supplier"], &["name", "currency", "local_fee", "intl_fee", "ships", "takes", "phone"]),
        Act::new("remove", "Removes a supplier no product uses.", &["supplier"], &[]).asks(),
    ],
    props: || {
        json!({
            "supplier": text("Name or number of the supplier, from shop_setup."), "name": text("Name."), "currency": text("ISO 4217 code of the currency it is paid in."),
            "local_fee": fee("Usual shipping inside its country for one piece, in its currency."), "intl_fee": fee("Usual international shipping and duty for one piece, in the base currency."),
            "ships": one_of(&["direct", "ours"], "direct: sends to the buyer itself. ours: sends to our warehouse."), "takes": one_of(&["sheet", "site"], "How it takes orders. sheet: an order sheet. site: on its own site."), "phone": text("Phone number."),
        })
    },
    plan: supplier,
};

fn supplier(app: &Arc<App>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let d = Desk::open(app)?;
    let old = opt(args, "supplier").map(|x| d.supplier(&x).cloned()).transpose()?;
    if let ("remove", Some(v)) = (act, &old) {
        let using = d.goods.products.iter().filter(|p| p.offers.iter().any(|o| o.supplier_id == v.id)).count();
        if using > 0 {
            return Err(tell(format!("{using} products are bought from {}.", v.name)));
        }
        let id = v.id.clone();
        return Plan::ask(say.t("card.drop_supplier"), vec![(say.t("pool.supplier"), vec![format!("{} ({})", v.name, v.no)])], move |app| {
            Ok(Done::new("Removed.", app.call("pool.supplier_remove", &json!({ "id": id }))?))
        });
    }
    let word = |k: &str, own: Option<&String>| json!(opt(args, k).or(own.cloned()));
    let sum = |k: &str, own: Option<f64>| json!(args[k].as_f64().or(own));
    let v = old.as_ref();
    let save = json!({
        "id": v.map(|v| &v.id), "name": word("name", v.map(|v| &v.name)), "cur": opt(args, "currency").map(|c| c.to_uppercase()).or(v.map(|v| v.cur.clone())),
        "way": v.map_or("page", |v| v.way.as_str()), "local": sum("local_fee", v.map(|v| v.local)), "intl": sum("intl_fee", v.map(|v| v.intl)),
        "send": word("ships", v.map(|v| &v.send)), "how": word("takes", v.map(|v| &v.how)), "tel": word("phone", v.map(|v| &v.tel)),
    });
    if v.is_none() && d.suppliers.iter().any(|x| x.name.to_lowercase() == s(&save, "name").to_lowercase()) {
        return Err(tell(format!("There is a supplier called `{}` already.", s(&save, "name"))));
    }
    Plan::now(move |app| {
        app.call("pool.supplier_save", &save)?;
        Ok(Done::new("Saved.", json!({ "name": save["name"] })))
    })
}

pub const LISTING: Edit = Edit {
    name: "edit_shop_listing",
    about: "Changes what the shops sell. Shops joined by API change at once. For the others a file is made, saved on the user's computer and named in `saved_files`: the user uploads it in the shop, then `uploaded` says so here.",
    acts: &[
        Act::new("send", "Puts products on sale in shops, or sends one again that a shop did not take or that ended.", &["items"], &[]).asks(),
        Act::new("price", "Changes the price in the shops. Without a price the calculated one (`calc`) is used.", &["prices"], &[]).asks(),
        Act::new("halt", "Stops selling for now.", &["ids"], &[]).asks(),
        Act::new("resume", "Sells again.", &["ids"], &[]).asks(),
        Act::new("recheck", "Asks the shops joined by API whether the products are there and on sale.", &["ids"], &[]),
        Act::new("file", "Makes the file of new and changed products of a shop that is not joined by API.", &["shop"], &["ids"]),
        Act::new("uploaded", "Notes that the user uploaded the file. `no` is the number the shop gave, for one listing.", &["ids"], &["no"]),
    ],
    props: || {
        json!({
            "ids": texts("The `id` of listings, from shop_listings."), "shop": text("Name of a shop, from shop_setup."), "no": text("The shop's product number."),
            "items": { "type": "array", "minItems": 1, "maxItems": 100, "items": schema(json!({ "product": text("Product number such as P000117."), "shop": text("Name of a shop."), "price": amount("Price in the base currency. Default: the calculated one.") }), &["product", "shop"]) },
            "prices": { "type": "array", "minItems": 1, "maxItems": 200, "items": schema(json!({ "id": text("The `id` of a listing."), "price": amount("New price in the base currency. Default: the calculated one.") }), &["id"]) },
        })
    },
    plan: listing,
};

/// The price as the shop shows it, in both currencies when they differ.
fn price(d: &Desk, say: &Say, ch: &Channel, v: f64) -> Out<String> {
    if ch.cur == say.base {
        return Ok(say.money(v));
    }
    let there = in_shop(&d.goods.fx, v, &ch.cur).ok_or_else(|| tell(format!("There is no exchange rate for {}.", ch.cur)))?;
    Ok(format!("{} ({})", money(&say.lang, there, &ch.cur), say.money(v)))
}

fn shop_label(say: &Say, ch: &Channel) -> String {
    if ch.api() { ch.name.clone() } else { say.with("card.by_file", "name", &ch.name) }
}

/// The files of the shops that take one, for these listings.
fn goods_files(app: &Arc<App>, rows: &[(String, String)], done: &mut Done) -> Out<()> {
    let mut shops: Vec<&String> = rows.iter().map(|r| &r.0).collect();
    shops.sort();
    shops.dedup();
    for ch in shops {
        let ids: Vec<&String> = rows.iter().filter(|r| r.0 == *ch).map(|r| &r.1).collect();
        let r = app.call("sell.goods_file", &json!({ "channel_id": ch, "ids": ids }))?;
        done.files.extend(list(&r, "files"));
    }
    Ok(())
}

fn send(app: &Arc<App>, args: &Value, say: &Say) -> Out<Plan> {
    let d = Desk::open(app)?;
    let listed = sell::listing_rows(&d.c, &d.goods, &app.pricing(&d.c)?)?;
    let pricing = app.pricing(&d.c)?;
    let (mut new, mut again, mut files, mut lines) = (vec![], vec![], vec![], vec![]);
    for i in args["items"].as_array().into_iter().flatten() {
        let (p, ch) = (d.product(&s(i, "product"))?, d.shop(&s(i, "shop"))?);
        if !ch.on {
            return Err(tell(format!("{} is turned off. The user turns it on in Shop.", ch.name)));
        }
        if p.img != "ok" {
            return Err(tell(format!("The user has to confirm in Shop, Product pool, that the pictures of {} may be used.", named(p))));
        }
        let cost = d.goods.cost(p, None);
        let calc = cost.map(|x| crate::calc::price_for(x, &pricing, ch.fee));
        let old = listed.iter().find(|r| r["product_id"] == json!(p.id) && r["channel_id"] == json!(ch.id));
        if old.is_some_and(|r| ch.api() && ["on", "halt"].contains(&s(r, "state").as_str())) {
            return Err(tell(format!("{} is in {} already. Use `price`, `halt` or `resume`.", named(p), ch.name)));
        }
        let kept = old.and_then(|r| r["price"].as_f64());
        let to = args_price(i).or(kept).or(calc).ok_or_else(|| tell(format!("The cost of {} is not known. Give `price`.", named(p))))?;
        match old {
            Some(r) => again.push((s(r, "id"), (kept != Some(to)).then_some(to))),
            None => new.push(json!({ "product_id": p.id, "channel_id": ch.id, "price": to })),
        }
        if !ch.api() {
            files.push((ch.id.clone(), p.id.clone()));
        }
        let net = cost.map(|x| say.with("card.net", "v", &say.money(crate::calc::margin(to, x, ch.fee))));
        lines.push((shop_label(say, ch), [Some(named(p)), Some(price(&d, say, ch, to)?), net].into_iter().flatten().collect::<Vec<_>>().join(" · ")));
    }
    let mut rows = grouped(lines);
    if !files.is_empty() {
        rows.push((say.t("card.note"), vec![say.t("card.file_note")]));
    }
    Plan::ask(say.t("card.list"), rows, move |app| {
        let mut data = json!({});
        if !new.is_empty() {
            data["new"] = app.call("sell.list_add", &json!({ "items": new }))?;
        }
        if !again.is_empty() {
            for (id, to) in again.iter().filter_map(|x| Some((&x.0, x.1?))) {
                app.call("sell.price_set", &json!({ "id": id, "price": to }))?;
            }
            data["again"] = app.call("sell.list_send", &json!({ "ids": again.iter().map(|x| &x.0).collect::<Vec<_>>() }))?;
        }
        if data["new"]["running"] == true || data["again"]["running"] == true {
            data["running"] = json!(true);
        }
        let mut done = Done::of(data, "Sent. `failed` and `error` tell what a shop did not take.");
        if !done.running() && !files.is_empty() {
            let d = Desk::open(app)?;
            let all = sell::listing_rows(&d.c, &d.goods, &app.pricing(&d.c)?)?;
            let made: Vec<(String, String)> = files.iter().filter_map(|(ch, p)| all.iter().find(|r| r["channel_id"] == json!(ch) && r["product_id"] == json!(p)).map(|r| (ch.clone(), s(r, "id")))).collect();
            goods_files(app, &made, &mut done)?;
        }
        Ok(done)
    })
}

fn args_price(v: &Value) -> Option<f64> {
    Some(num(v, "price")).filter(|x| *x > 0.0)
}

fn prices(app: &Arc<App>, args: &Value, say: &Say) -> Out<Plan> {
    let d = Desk::open(app)?;
    let asked: Vec<(String, Option<f64>)> = args["prices"].as_array().into_iter().flatten().map(|i| (s(i, "id"), args_price(i))).collect();
    let found = d.listings(app, &asked.iter().map(|x| x.0.clone()).collect::<Vec<_>>())?;
    let (mut by_hand, mut by_calc, mut files, mut lines, mut all) = (vec![], vec![], vec![], vec![], vec![]);
    for (r, (id, to)) in found.iter().zip(asked) {
        let p = d.goods.find(&s(r, "product_id"))?;
        let ch = d.shop(&s(r, "channel_id"))?;
        if s(r, "state") == "off" || (ch.api() && s(r, "no").is_empty()) {
            return Err(tell(format!("{} is not on sale in {}. Use `send`.", named(p), ch.name)));
        }
        let new = to.or(r["calc"].as_f64()).ok_or_else(|| tell(format!("The cost of {} is not known. Give `price`.", named(p))))?;
        let was = r["sent_price"].as_f64().or(r["price"].as_f64()).unwrap_or(new);
        match to {
            Some(v) => by_hand.push((id.clone(), v)),
            None => by_calc.push(id.clone()),
        }
        all.push(id.clone());
        if !ch.api() {
            files.push((ch.id.clone(), id));
        }
        let step = |a: String, b: String| if a == b { a } else { format!("{a} → {b}") };
        let mut line = vec![named(p), step(price(&d, say, ch, was)?, price(&d, say, ch, new)?)];
        if let Some(cost) = r["cost"].as_f64() {
            let net = |v: f64| say.money(crate::calc::margin(v, cost, ch.fee));
            line.push(say.with("card.net", "v", &step(net(was), net(new))));
        }
        lines.push((shop_label(say, ch), line.join(" · ")));
    }
    let mut rows = grouped(lines);
    if !files.is_empty() {
        rows.push((say.t("card.note"), vec![say.t("card.file_note")]));
    }
    Plan::ask(say.t("card.price"), rows, move |app| {
        for (id, v) in &by_hand {
            app.call("sell.price_set", &json!({ "id": id, "price": v }))?;
        }
        if !by_calc.is_empty() {
            app.call("sell.price_calc", &json!({ "ids": by_calc }))?;
        }
        let mut done = Done::of(app.call("sell.price_send", &json!({ "ids": all }))?, "Sent. `failed` and `error` tell what a shop did not take.");
        if !done.running() {
            goods_files(app, &files, &mut done)?;
        }
        Ok(done)
    })
}

fn listing(app: &Arc<App>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    match act {
        "send" => return send(app, args, say),
        "price" => return prices(app, args, say),
        _ => {}
    }
    let d = Desk::open(app)?;
    let list = ids(args);
    let rows = d.listings(app, &list)?;
    let shop = |r: &Value| d.shop(&s(r, "channel_id"));
    let name = |r: &Value| d.goods.get(&s(r, "product_id")).map(named).unwrap_or_default();
    match act {
        "halt" | "resume" => {
            let on = act == "resume";
            let (mut lines, mut files) = (vec![], vec![]);
            for r in &rows {
                let (state, ch) = (s(r, "state"), shop(r)?);
                let right = if on { state == "halt" || state == "off" || (state == "on" && r["back"] == true) } else { state == "on" };
                if !right {
                    return Err(tell(format!("{} in {} is `{state}`, so there is nothing to {act}.", name(r), ch.name)));
                }
                if on && s(r, "why") == "gone" {
                    return Err(tell(format!("{} was deleted in {}. Use `send`.", name(r), ch.name)));
                }
                if !ch.api() {
                    files.push((ch.id.clone(), s(r, "id")));
                }
                let price = if on { format!(" · {}", price(&d, say, ch, num(r, "price"))?) } else { String::new() };
                lines.push((shop_label(say, ch), name(r) + &price));
            }
            let mut rows = grouped(lines);
            if !files.is_empty() {
                rows.push((say.t("card.note"), vec![say.t("card.file_note")]));
            }
            let method = format!("sell.{act}");
            Plan::ask(say.t(&format!("card.{act}")), rows, move |app| {
                let mut done = Done::of(app.call(&method, &json!({ "ids": list }))?, if on { "On sale again." } else { "Paused." });
                if !done.running() {
                    goods_files(app, &files, &mut done)?;
                }
                Ok(done)
            })
        }
        "file" => {
            let ch = d.shop(&must(args, "shop")?)?;
            if ch.api() {
                return Err(tell(format!("{} is joined by API and needs no file.", ch.name)));
            }
            let ch = ch.id.clone();
            Plan::now(move |app| {
                let r = app.call("sell.goods_file", &json!({ "channel_id": ch, "ids": list }))?;
                Ok(Done { files: crate::rpc::list(&r, "files"), ..Done::new("The file is made. The user uploads it in the shop.", json!({ "n": r["n"], "pictures_not_confirmed": r["asked"] })) })
            })
        }
        _ => {
            let api = act == "recheck";
            for r in &rows {
                let ch = shop(r)?;
                if ch.api() != api {
                    return Err(tell(format!("`{act}` is for shops {}. {} is not one.", if api { "joined by API" } else { "that take a file" }, ch.name)));
                }
            }
            let no = opt(args, "no");
            if no.is_some() && rows.len() > 1 {
                return Err(tell("`no` goes with one listing."));
            }
            let method = format!("sell.{act}");
            Plan::now(move |app| Ok(Done::of(app.call(&method, &json!({ "ids": list, "no": no }))?, if api { "Asked the shops." } else { "Noted." })))
        }
    }
}
