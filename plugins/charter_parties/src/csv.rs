//! The table of charters as a file for a spreadsheet.
use crate::doc::text;
use crate::num::comma;
use crate::{clock, due, files, list};
use plugin_kit::App;
use plugin_kit::rpc::Rpc;
use plugin_kit::serde_json::{Value, json};

/// A cell that no spreadsheet takes for a formula.
fn cell(v: &str) -> String {
    let v = if v.starts_with(['=', '+', '-', '@', '\t', '\r']) && crate::num::dec(v).is_none() { format!("'{v}") } else { v.to_string() };
    if v.contains(['"', ',', '\n', '\r', ';']) { format!("\"{}\"", v.replace('"', "\"\"")) } else { v }
}

fn value(app: &App, r: &Value, col: &str) -> String {
    let t = |key: String| app.t(&key, &[]);
    match col {
        "kind" => format!("{} · {}", t(format!("kind.{}", text(r, "kind"))), t(format!("side.{}_{}", text(r, "kind"), text(r, "side")))),
        "status" => t(format!("status.{}", text(r, "status"))),
        "title" if text(r, "title").is_empty() => text(r, "vessel").into(),
        "term" => [text(r, "from"), text(r, "to")].iter().filter(|d| !d.is_empty()).copied().collect::<Vec<_>>().join(" ~ "),
        "rate" => r["rate"].as_str().map_or_else(String::new, |n| {
            let unit = match text(r, "rate_unit") {
                "day" => "per_day",
                "month" => "per_month",
                other => other,
            };
            format!("{} {} / {}", text(r, "currency"), comma(n), t(format!("unit.{unit}")))
        }),
        "next" => r["next"].as_object().map_or_else(String::new, |_| format!("{} {}", text(&r["next"], "date"), due::named(|k, v| app.t(k, v), text(&r["next"], "what"), &r["next"]["vars"]))),
        col => text(r, col).into(),
    }
}

pub fn save(app: &App, args: &Value) -> Rpc {
    let rows = list::every(app, args)?;
    let mut cols: Vec<&str> = args["cols"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|c| list::COLS.contains(c)).collect();
    if cols.is_empty() {
        cols = list::COLS.to_vec();
    }
    let line = |cells: Vec<String>| cells.iter().map(|v| cell(v)).collect::<Vec<_>>().join(",") + "\r\n";
    let mut out = String::from("\u{feff}");
    out += &line(cols.iter().map(|c| app.t(&format!("col.{c}"), &[])).collect());
    for r in &rows {
        out += &line(cols.iter().map(|c| value(app, r, c)).collect());
    }
    let mut made = files::export(&app.env(), &format!("charter-parties-{}.csv", clock::show_day(clock::today())), out.as_bytes())?;
    made["n"] = json!(rows.len());
    Ok(made)
}
