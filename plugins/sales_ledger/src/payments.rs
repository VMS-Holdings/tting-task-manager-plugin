use crate::check::{Wrong, ids, int, over};
use crate::cx::Cx;
use crate::rpc::{Out, Rpc, s, user};
use crate::{customers, db, money, owed, sales};
use rusqlite::params;
use serde_json::{Value, json};

const METHODS: [&str; 5] = ["bank", "cash", "card", "other", "adjust"];

pub fn get(cx: &Cx, args: &Value) -> Rpc {
    let sql = "SELECT p.id, p.customer_id, c.name, p.date, p.amount, p.method, p.sale_id, p.payer, p.memo, p.sample
               FROM payments p JOIN customers c ON c.id = p.customer_id WHERE p.id = ?1";
    let found = db::one(cx.c, sql, [int(&args["id"])], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "customer_id": r.get::<_, i64>(1)?, "customer": r.get::<_, String>(2)?, "date": r.get::<_, String>(3)?,
            "amount": r.get::<_, i64>(4)?, "method": r.get::<_, String>(5)?, "sale_id": r.get::<_, Option<i64>>(6)?, "payer": r.get::<_, String>(7)?,
            "memo": r.get::<_, String>(8)?, "sample": r.get::<_, bool>(9)? }))
    })?;
    found.ok_or_else(|| user("error.gone"))
}

/// The payment being changed laid under what was given, and what it took off this customer's balance so far.
fn with_old(cx: &Cx, args: &Value) -> Out<(Value, i64)> {
    if args["id"].is_null() {
        return Ok((args.clone(), 0));
    }
    let old = get(cx, args)?;
    let now = over(old.clone(), args);
    let had = if now["customer_id"] == old["customer_id"] { int(&old["amount"]).unwrap_or(0) } else { 0 };
    Ok((now, had))
}

pub fn check(cx: &Cx, args: &Value) -> Rpc {
    let (now, had) = with_old(cx, args)?;
    let (id, customer_id, amount) = (int(&now["id"]), int(&now["customer_id"]).unwrap_or(0), int(&now["amount"]).unwrap_or(0));
    let book = owed::book(cx, customer_id, id)?;
    let after = book.balance - amount;
    let same = "SELECT count(*) FROM payments WHERE customer_id = ?1 AND date = ?2 AND amount = ?3 AND id IS NOT ?4";
    let same = db::count(cx.c, same, params![customer_id, s(&now, "date"), amount, id])? > 0;
    Ok(json!({ "balance": book.balance - had, "after": after, "prepaid": ((-after).max(0) - book.prepaid).max(0), "open": book.open_json(), "same": same }))
}

pub fn save(cx: &Cx, args: &Value) -> Rpc {
    let (now, had) = with_old(cx, args)?;
    let id = int(&now["id"]);
    let mut wrong = Wrong::default();
    let customer = match int(&now["customer_id"]) {
        Some(id) => Some(customers::find(cx, id)?.ok_or_else(|| user("error.gone"))?),
        None => None,
    };
    let date = s(&now, "date");
    customers::check_date(cx, &date, customer.as_ref(), &mut wrong);
    let amount = int(&now["amount"]).unwrap_or(0);
    if amount == 0 {
        wrong.say("amount", "bad.amount");
    } else if amount.abs() > money::TOP {
        wrong.say("amount", "bad.too_big");
    }
    let method = Some(s(&now, "method")).filter(|m| !m.is_empty()).unwrap_or("bank".into());
    if !METHODS.contains(&method.as_str()) {
        wrong.say("method", "bad.method");
    }
    let (payer, memo) = (s(&now, "payer"), s(&now, "memo"));
    wrong.long("payer", &payer, 40);
    wrong.long("memo", &memo, 200);
    let sale_id = int(&now["sale_id"]);
    let Some(customer) = customer else {
        wrong.say("customer_id", "bad.customer");
        return wrong.out();
    };
    if let Some(sale_id) = sale_id
        && sales::load(cx, sale_id)?.customer_id != customer.id
    {
        wrong.say("sale_id", "bad.sale");
    }
    if !wrong.none() {
        return wrong.out();
    }
    let before = owed::balance(cx, customer.id)?;
    let put = [
        ("date", json!(date)),
        ("customer_id", json!(customer.id)),
        ("amount", json!(amount)),
        ("method", json!(method)),
        ("sale_id", json!(sale_id)),
        ("payer", json!(payer)),
        ("memo", json!(memo)),
    ];
    let id = customers::write(cx, "payments", id, &put)?;
    db::bump(cx.c)?;
    Ok(json!({ "id": id, "before": before, "after": before + had - amount }))
}

pub fn delete_check(cx: &Cx, args: &Value) -> Rpc {
    let mut changes: Vec<(i64, i64)> = vec![];
    for id in ids(args) {
        let p = get(cx, &json!({ "id": id }))?;
        let (who, amount) = (int(&p["customer_id"]).unwrap_or(0), int(&p["amount"]).unwrap_or(0));
        match changes.iter_mut().find(|(had, _)| *had == who) {
            Some((_, change)) => *change += amount,
            None => changes.push((who, amount)),
        }
    }
    Ok(json!({ "customers": owed::shift(cx, &changes)? }))
}

pub fn delete(cx: &Cx, args: &Value) -> Rpc {
    sales::remove(cx, "payments", args)
}
