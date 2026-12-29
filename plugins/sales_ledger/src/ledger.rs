use crate::check::int;
use crate::cx::Cx;
use crate::rpc::{Out, Rpc, opt, user};
use crate::statement::{self, esc};
use crate::{customers, db, files, owed};
use serde_json::{Value, json};

pub fn has_carry(args: &Value) -> bool {
    opt(args, "from").is_some()
}

/// Everything of one customer in the order it counts: by day, sales by number before payments.
fn all(cx: &Cx, id: i64) -> Out<Vec<Value>> {
    let sql = "SELECT s.id, s.date, s.seq, s.total, s.is_return, s.memo, l.name, (SELECT count(*) - 1 FROM sale_lines WHERE sale_id = s.id)
               FROM sales s LEFT JOIN sale_lines l ON l.sale_id = s.id AND l.pos = 0 WHERE s.customer_id = ?1 ORDER BY s.date, s.seq";
    let mut out = db::all(cx.c, sql, [id], |r| {
        let (date, total): (String, i64) = (r.get(1)?, r.get(3)?);
        Ok(json!({ "kind": if total < 0 || r.get(4)? { "return" } else { "sale" }, "id": r.get::<_, i64>(0)?, "number": format!("{date}-{}", r.get::<_, i64>(2)?),
            "date": date, "title": r.get::<_, Option<String>>(6)?.unwrap_or_default(), "more": r.get::<_, i64>(7)?, "memo": r.get::<_, String>(5)?,
            "method": null, "sale": total, "paid": 0 }))
    })?;
    out.extend(db::all(cx.c, "SELECT id, date, amount, method, payer, memo FROM payments WHERE customer_id = ?1 ORDER BY date, id", [id], |r| {
        let (amount, method): (i64, String) = (r.get(2)?, r.get(3)?);
        let kind = if method == "adjust" { "adjust" } else if amount < 0 { "refund" } else { "payment" };
        Ok(json!({ "kind": kind, "id": r.get::<_, i64>(0)?, "number": "", "date": r.get::<_, String>(1)?, "title": r.get::<_, String>(4)?, "more": 0,
            "memo": r.get::<_, String>(5)?, "method": method, "sale": 0, "paid": amount }))
    })?);
    out.sort_by(|a, b| a["date"].as_str().cmp(&b["date"].as_str()));
    Ok(out)
}

pub fn show(cx: &Cx, args: &Value) -> Rpc {
    let id = int(&args["customer_id"]).unwrap_or(0);
    let books = owed::books(cx, Some(id), None)?;
    let customer = customers::shown(cx, Some(id), &books)?.pop().ok_or_else(|| user("error.gone"))?;
    let (from, to) = (opt(args, "from").unwrap_or_default(), opt(args, "to").unwrap_or("9999".into()));
    let mut deals = all(cx, id)?;
    let opening = int(&customer["opening"]).unwrap_or(0);
    if opening != 0 {
        deals.insert(0, json!({ "kind": "opening", "id": null, "number": "", "date": customer["opening_date"], "title": "", "more": 0, "memo": "", "method": null, "sale": 0, "paid": 0 }));
    }
    let (mut balance, mut carry, mut sale, mut paid, mut rows) = (0, 0, 0, 0, vec![]);
    for mut row in deals {
        let date = row["date"].as_str().unwrap_or_default();
        if date > to.as_str() {
            break;
        }
        let before = date < from.as_str();
        let (up, down) = (int(&row["sale"]).unwrap_or(0), int(&row["paid"]).unwrap_or(0));
        balance += if row["kind"] == json!("opening") { opening } else { up - down };
        if before {
            carry = balance;
        } else {
            (sale, paid) = (sale + up, paid + down);
            row["balance"] = json!(balance);
            rows.push(row);
        }
    }
    let room = int(&customer["limit"]).map(|limit| (limit - books[&id].balance).max(0));
    Ok(json!({ "customer": customer, "room": room, "open": books[&id].open_json(), "carry": carry, "rows": rows, "sale": sale, "paid": paid, "end": balance }))
}

/// What a row is, in words: `Sale`, `Money in · Bank`.
pub fn what(cx: &Cx, row: &Value) -> String {
    let kind = row["kind"].as_str().unwrap_or_default();
    let kind = if kind == "opening" && int(&row["balance"]).is_some_and(|b| b < 0) { "opening_prepaid" } else { kind };
    let name = cx.t(&format!("ledger.{kind}"), &[]);
    match row["method"].as_str().filter(|m| *m != "adjust") {
        Some(method) => format!("{name} · {}", cx.t(&format!("method.{method}"), &[])),
        None => name,
    }
}

/// `Cups and 1 more`, or who paid.
pub fn title(cx: &Cx, row: &Value) -> String {
    let title = row["title"].as_str().unwrap_or_default().to_string();
    match int(&row["more"]).unwrap_or(0) {
        0 => title,
        n => cx.t("sales.and_more", &[("name", title), ("n", n.to_string())]),
    }
}

pub fn file(cx: &Cx, args: &Value) -> Rpc {
    let shown = show(cx, args)?;
    let name = shown["customer"]["name"].as_str().unwrap_or_default();
    let num = |v: &Value| match int(v) {
        None | Some(0) => String::new(),
        Some(n) => cx.bare(n),
    };
    let total = |v: &Value| cx.bare(int(v).unwrap_or(0));
    let row = |class: &str, date: &str, what: &str, sale: &str, paid: &str, balance: &str| {
        let cell = |key: &str, class: &str, text: &str| format!("<td class=\"{class}\" data-label=\"{}\">{text}</td>", esc(&cx.t(key, &[])));
        format!(
            "<tr class=\"{class}\">{}{}{}{}{}</tr>",
            cell("ledger.date", "st-day", &esc(date)),
            cell("ledger.what", "st-item", what),
            cell("ledger.sale", "st-num", sale),
            cell("ledger.payment", "st-num", paid),
            cell("ledger.balance", "st-num", balance)
        )
    };
    let mut body = String::new();
    if has_carry(args) {
        body += &row("", "", &esc(&cx.t("ledger.carry", &[])), "", "", &total(&shown["carry"]));
    }
    for r in shown["rows"].as_array().into_iter().flatten() {
        let more = [r["number"].as_str().unwrap_or_default().to_string(), title(cx, r), r["memo"].as_str().unwrap_or_default().to_string()];
        let more: Vec<String> = more.iter().filter(|m| !m.is_empty()).map(|m| esc(m)).collect();
        let words = format!("{}<small>{}</small>", esc(&what(cx, r)), more.join(" · "));
        body += &row("", r["date"].as_str().unwrap_or_default(), &words, &num(&r["sale"]), &num(&r["paid"]), &total(&r["balance"]));
    }
    let sum = row("st-total", "", &esc(&cx.t("ledger.sum", &[])), &total(&shown["sale"]), &total(&shown["paid"]), &total(&shown["end"]));
    let heads: String = [("ledger.date", ""), ("ledger.what", ""), ("ledger.sale", "st-num"), ("ledger.payment", "st-num"), ("ledger.balance", "st-num")]
        .iter()
        .map(|(k, class)| format!("<th class=\"{class}\">{}</th>", esc(&cx.t(k, &[]))))
        .collect();
    let first = shown["rows"][0]["date"].as_str().map(String::from);
    let last = opt(args, "to").unwrap_or(crate::day::write(cx.today));
    let period = match opt(args, "from").or(first) {
        Some(from) => format!("{from} ~ {last}"),
        None => cx.t("statement.until", &[("date", last)]),
    };
    let title = cx.t("statement.ledger_title", &[]);
    let html = format!(
        "<div class=\"st\">{}<div class=\"st-who\">{}{}</div><table class=\"st-lines\"><thead><tr>{heads}</tr></thead><tbody>{body}</tbody><tfoot>{sum}</tfoot></table></div>",
        statement::head(cx, &title, &[("statement.period", &period)]),
        statement::party(cx, "statement.to", &shown["customer"], &["reg_no", "owner", "address"]),
        statement::us(cx, &crate::prefs::get(cx.c)?.us),
    );
    files::make(cx, &format!("{title}_{name}_{}", crate::day::write(cx.today)), "html", statement::paper(cx, &title, &html))
}
