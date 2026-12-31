//! A view as a file for a spreadsheet.
use super::{csv, money, plain};
use crate::cx::{self, Cx, How};
use crate::fields::{self, Field, Type};
use crate::store;
use plugin_kit::App;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;

const MOST: usize = 20_000;

/// The records an export has, in the order of the view.
pub fn rows(cx: &Cx, c: &Connection, args: &Value) -> Out<Vec<Value>> {
    let only: Option<HashSet<i64>> = args["ids"].as_array().map(|ids| ids.iter().filter_map(Value::as_i64).collect());
    let mut asked = json!({ "size": MOST, "page": 0 });
    for key in ["kind", "q", "filter", "sort"] {
        asked[key] = args[key].clone();
    }
    let mut rows = vec![];
    loop {
        let mut page = store::run(cx, c, "list", &asked)?;
        let got = page["rows"].as_array_mut().map(std::mem::take).unwrap_or_default();
        let more = got.len() == MOST;
        rows.extend(got.into_iter().filter(|r| only.as_ref().is_none_or(|ids| r["id"].as_i64().is_some_and(|id| ids.contains(&id)))));
        if !more {
            return Ok(rows);
        }
        asked["page"] = json!(asked["page"].as_i64().unwrap_or(0) + 1);
    }
}

pub fn columns(kind: &str, args: &Value) -> Vec<&'static Field> {
    let given: Vec<&Field> = args["columns"].as_array().into_iter().flatten().filter_map(|k| fields::get(kind, k.as_str()?)).collect();
    if given.is_empty() { fields::of(kind).iter().collect() } else { given }
}

/// `export`.
pub fn export(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let cx = Cx::new(app, How::Person);
    let rows = rows(&cx, &c, args)?;
    if rows.is_empty() {
        return Err(user("error.nothing"));
    }
    write(&cx, &c, args, &rows)
}

pub fn write(cx: &Cx, c: &Connection, args: &Value, rows: &[Value]) -> Rpc {
    let kind = args["kind"].as_str().unwrap_or_default();
    let columns = columns(kind, args);
    let currency = store::currency(cx, c);
    let head: Vec<String> = columns.iter().map(|f| cx.t(&format!("field.{}", f.key), &[])).collect();
    let line = |r: &Value| columns.iter().map(|f| cell(cx, c, r, f, &currency)).collect::<Vec<_>>();
    let table: Vec<Vec<String>> = std::iter::once(head).chain(rows.iter().map(line)).collect();
    let name = format!("{} {}.csv", plain::clip(&cx.t(&format!("kind.{kind}"), &[]).replace(['/', '\\', ':'], " "), 60), cx::iso(cx.today()));
    let dir = cx.env.data.join("out");
    fs::create_dir_all(&dir).and_then(|()| fs::write(dir.join(&name), csv::write(&table))).map_err(|e| {
        eprintln!("export: {e}");
        user("error.storage")
    })?;
    Ok(json!({ "file": format!("out/{name}"), "name": name, "n": rows.len() }))
}

/// Numbers and days in the form every spreadsheet reads, choices and stages by name.
fn cell(cx: &Cx, c: &Connection, r: &Value, f: &Field, currency: &str) -> String {
    // Without a company the first contact of a deal stands there.
    let firm = if r["primary"]["kind"] == "company" { &r["primary"] } else { &Value::Null };
    let value = match f.key {
        "name" => &r["name"],
        "company" => &firm["name"],
        "company_text" if !firm.is_null() => &firm["name"],
        "contact" => &r["contact"]["name"],
        "created" => &r["created_at"],
        "next_activity" => &r["calc"]["next"],
        // The chance that counts, also when it is that of the stage.
        "prob" | "weighted" | "stage_days" | "stuck" | "last_activity" | "last_contact" | "quiet_days" | "activities_n" | "contacts_n" | "people_n" | "deals_n" => &r["calc"][f.key],
        key => &r["v"][key],
    };
    let moment = |ms: i64| cx::local(ms).format("%Y-%m-%d %H:%M").to_string();
    if value.is_null() {
        return String::new();
    }
    match f.ty {
        Type::Money => value.as_i64().map(|n| money::plain(n, currency)).unwrap_or_default(),
        Type::Moment if value.is_object() => {
            let day = [&value["date"], &value["time"]].iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(" ");
            if day.is_empty() { value["at"].as_i64().map(moment).unwrap_or_default() } else { day }
        }
        Type::Moment => value.as_i64().map(moment).unwrap_or_default(),
        Type::Int | Type::Percent => value.to_string(),
        Type::Date => value.as_str().unwrap_or_default().into(),
        Type::Choice(_) | Type::Stage | Type::Flag => csv::safe(&store::value_text(cx, c, r["kind"].as_str().unwrap_or_default(), f.key, value)),
        _ => csv::safe(value.as_str().unwrap_or_default()),
    }
}
