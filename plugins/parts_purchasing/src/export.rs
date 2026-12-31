//! Papers to print and tables to open elsewhere, for the downloads folder.
use crate::letters::count;
use crate::words::{Dec, with_commas};
use crate::{books, files, outside};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, Env, db};
use std::collections::BTreeMap;
use std::fmt::Write;

/// `(key, Korean, English)` of a paper.
const WORDS: &[(&str, &str, &str)] = &[
    ("quote_request", "견적 요청서", "Request for Quotation"),
    ("order", "발주서", "Purchase Order"),
    ("receipts", "인수 보고서", "Receiving Report"),
    ("no", "번호", "No."),
    ("date", "날짜", "Date"),
    ("ordered_on", "발주일", "Order date"),
    ("to", "받는 곳", "To"),
    ("from", "보내는 곳", "From"),
    ("ship", "배", "Vessel"),
    ("title", "제목", "Subject"),
    ("reply_by", "회신 기한", "Reply by"),
    ("needed", "필요한 날", "Needed by"),
    ("due", "납품 예정일", "Delivery date"),
    ("port", "납품 항구", "Port of delivery"),
    ("call", "입항 / 출항", "ETA / ETD"),
    ("terms", "인도 조건", "Delivery terms"),
    ("payment", "결제 조건", "Payment terms"),
    ("address", "배송지", "Deliver to"),
    ("contact", "담당", "Contact"),
    ("part", "부품번호", "Part no."),
    ("item", "품목", "Description"),
    ("qty", "수량", "Qty"),
    ("unit", "단위", "Unit"),
    ("price", "단가", "Unit price"),
    ("discount", "할인", "Discount"),
    ("amount", "금액", "Amount"),
    ("days", "납기", "Lead time"),
    ("subtotal", "줄 합계", "Subtotal"),
    ("packing", "포장비", "Packing"),
    ("freight", "운임", "Freight"),
    ("extra", "추가 비용", "Other charge"),
    ("total", "합계", "Total"),
    ("note", "안내", "Remarks"),
    ("hazard", "유해 물질 있음", "Contains hazardous material"),
    ("period", "기간", "Period"),
    ("asked", "요청", "Expected"),
    ("received", "받음", "Received"),
    ("returned", "반품", "Returned"),
    ("missing", "미수", "Missing"),
    ("damaged", "파손", "Damaged"),
    ("signature", "서명", "Signature"),
    ("all", "전체", "All"),
];

struct Paper<'a> {
    lang: &'a str,
    html: String,
}

pub fn safe(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// What was received and returned of each line of an order.
type Got = BTreeMap<i64, (Dec, Dec)>;

const STYLE: &str = "@page{size:A4;margin:16mm 14mm}*{box-sizing:border-box}body{margin:0 auto;max-width:182mm;padding:8mm 0;color:#1c2733;font:10pt/1.5 -apple-system,'Segoe UI','Apple SD Gothic Neo','Malgun Gothic','Noto Sans KR',sans-serif}
h1{margin:0 0 6mm;font-size:18pt}h2{margin:6mm 0 2mm;font-size:11pt}dl{display:grid;grid-template-columns:auto 1fr auto 1fr;gap:1mm 5mm;margin:0 0 6mm}dt{color:#5a6775}dd{margin:0;overflow-wrap:anywhere}
table{width:100%;border-collapse:collapse;margin-bottom:4mm}th,td{padding:1.6mm 2mm;border-bottom:1px solid #cfd6dd;text-align:left;vertical-align:top;overflow-wrap:anywhere}thead{display:table-header-group}thead th{border-bottom:1.5px solid #1c2733;font-weight:600}tr{break-inside:avoid}
.n{text-align:right;white-space:nowrap}.s{display:block;color:#5a6775;font-size:9pt}.sum{width:auto;min-width:75mm;margin-left:auto}.sum tr:last-child td{border-top:1.5px solid #1c2733;font-weight:600}.note{white-space:pre-wrap}.sign{margin-top:14mm;text-align:right}@media print{body{padding:0}}";

impl<'a> Paper<'a> {
    fn new(lang: &'a str, title: &str, number: &str) -> Self {
        let mut p = Paper {
            lang,
            html: String::new(),
        };
        let title = p.w(title);
        let _ = write!(
            p.html,
            "<!doctype html><html lang=\"{lang}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{} {}</title><style>{STYLE}</style></head><body><h1>{title}</h1>",
            safe(number),
            title
        );
        p
    }

    fn w(&self, key: &str) -> &'static str {
        WORDS
            .iter()
            .find(|w| w.0 == key)
            .map_or("", |w| if self.lang == "ko" { w.1 } else { w.2 })
    }

    /// What is empty is left out.
    fn facts(&mut self, rows: &[(&str, String)]) {
        self.html.push_str("<dl>");
        for (k, v) in rows.iter().filter(|r| !r.1.trim().is_empty()) {
            let _ = write!(self.html, "<dt>{}</dt><dd>{}</dd>", self.w(k), safe(v));
        }
        self.html.push_str("</dl>");
    }

    /// Cells are HTML already. A heading with a `>` in front stands on the right.
    fn table(&mut self, heads: &[&str], rows: &[Vec<String>]) {
        let right: Vec<bool> = heads.iter().map(|h| h.starts_with('>')).collect();
        let class = |i: usize| if right[i] { " class=\"n\"" } else { "" };
        self.html.push_str("<table><thead><tr>");
        for (i, h) in heads.iter().enumerate() {
            let _ = write!(
                self.html,
                "<th{}>{}</th>",
                class(i),
                self.w(h.trim_start_matches('>'))
            );
        }
        self.html.push_str("</tr></thead><tbody>");
        for row in rows {
            self.html.push_str("<tr>");
            for (i, cell) in row.iter().enumerate() {
                let _ = write!(self.html, "<td{}>{cell}</td>", class(i));
            }
            self.html.push_str("</tr>");
        }
        self.html.push_str("</tbody></table>");
    }

    fn sum(&mut self, rows: &[(String, String)]) {
        self.html.push_str("<table class=\"sum\"><tbody>");
        for (k, v) in rows {
            let _ = write!(
                self.html,
                "<tr><td>{}</td><td class=\"n\">{}</td></tr>",
                safe(k),
                safe(v)
            );
        }
        self.html.push_str("</tbody></table>");
    }

    /// The name of a line and under it what tells it apart.
    fn item(&self, l: &Value) -> String {
        let more: Vec<String> = ["spec", "maker", "gear", "model", "serial"]
            .iter()
            .map(|k| s(l, k))
            .filter(|t| !t.is_empty())
            .collect();
        let hazard = if l["hazard"] == true {
            format!("<span class=\"s\">{}</span>", self.w("hazard"))
        } else {
            String::new()
        };
        let more = if more.is_empty() {
            String::new()
        } else {
            format!("<span class=\"s\">{}</span>", safe(&more.join(", ")))
        };
        format!("{}{more}{hazard}", safe(&s(l, "name")))
    }

    fn done(mut self) -> String {
        self.html.push_str("</body></html>");
        self.html
    }
}

fn list(v: &Value, k: &str) -> Vec<Value> {
    v[k].as_array().cloned().unwrap_or_default()
}

fn pair(a: &str, b: &str) -> String {
    if a.is_empty() && b.is_empty() {
        String::new()
    } else {
        [a, b]
            .map(|t| if t.is_empty() { "-" } else { t })
            .join(" / ")
    }
}

fn off(l: &Value) -> String {
    let (one, pct) = (s(l, "discount"), s(l, "discount_pct"));
    if !pct.is_empty() {
        format!("{pct}%")
    } else {
        one
    }
}

fn company(prefs: &Value) -> String {
    [s(prefs, "company"), s(prefs, "address")]
        .into_iter()
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// `asked`: for one supplier, named on the paper.
fn quote_request(lang: &str, d: &Value, asked: Option<&Value>, prefs: &Value) -> String {
    let mut p = Paper::new(lang, "quote_request", &s(d, "number"));
    let to = asked
        .map(|a| {
            [s(&a["supplier"], "name"), s(&a["supplier"], "contact")]
                .into_iter()
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    p.facts(&[
        ("no", s(d, "number")),
        ("date", s(d, "date")),
        ("to", to),
        ("from", company(prefs)),
        ("ship", s(&d["ship"], "name")),
        ("title", s(d, "title")),
        ("reply_by", s(d, "reply_by")),
        ("needed", s(d, "needed")),
        ("port", s(d, "port")),
        ("call", pair(&s(d, "eta"), &s(d, "etd"))),
        (
            "terms",
            format!("{} {}", s(d, "terms"), s(d, "terms_place")),
        ),
    ]);
    // The last three are for the supplier to fill in.
    let rows: Vec<Vec<String>> = list(d, "lines")
        .iter()
        .map(|l| {
            vec![
                count(&l["no"]),
                safe(&s(l, "number")),
                p.item(l),
                count(&l["qty"]),
                safe(&s(l, "unit")),
                String::new(),
                String::new(),
                String::new(),
            ]
        })
        .collect();
    p.table(
        &[
            "no", "part", "item", ">qty", "unit", ">price", ">amount", ">days",
        ],
        &rows,
    );
    note(&mut p, &s(d, "memo"));
    p.done()
}

fn note(p: &mut Paper, text: &str) {
    if !text.is_empty() {
        let _ = write!(
            p.html,
            "<h2>{}</h2><p class=\"note\">{}</p>",
            p.w("note"),
            safe(text)
        );
    }
}

fn order(lang: &str, d: &Value, prefs: &Value) -> String {
    let mut p = Paper::new(lang, "order", &s(d, "number"));
    let to = [s(&d["supplier"], "name"), s(&d["supplier"], "contact")]
        .into_iter()
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    p.facts(&[
        ("no", s(d, "number")),
        ("ordered_on", s(d, "date")),
        ("to", to),
        ("from", company(prefs)),
        ("ship", s(&d["ship"], "name")),
        ("title", s(d, "title")),
        ("due", s(d, "due")),
        ("payment", s(d, "payment")),
        ("contact", s(d, "contact")),
        ("address", s(d, "address")),
        ("port", s(d, "port")),
        ("call", pair(&s(d, "eta"), &s(d, "etd"))),
        (
            "terms",
            format!("{} {}", s(d, "terms"), s(d, "terms_place")),
        ),
    ]);
    let money = |t: &str| with_commas(t);
    let row = |l: &Value| {
        let discount = off(l);
        let discount = if discount.ends_with('%') {
            discount
        } else {
            money(&discount)
        };
        vec![
            count(&l["no"]),
            safe(&s(l, "number")),
            p.item(l),
            count(&l["qty"]),
            safe(&s(l, "unit")),
            money(&s(l, "price")),
            discount,
            money(&s(l, "amount")),
        ]
    };
    let rows: Vec<Vec<String>> = list(d, "lines").iter().map(row).collect();
    p.table(
        &[
            "no",
            "part",
            "item",
            ">qty",
            "unit",
            ">price",
            ">discount",
            ">amount",
        ],
        &rows,
    );
    let sum = &d["sum"];
    let mut rows = vec![(p.w("subtotal").to_string(), money(&s(sum, "subtotal")))];
    let some = |k: &str| Some(s(sum, k)).filter(|v| Dec::of(v).is_some_and(|d| d.0 != 0));
    if let Some(v) = some("discount_amount") {
        let pct = s(sum, "discount_pct");
        rows.push((
            if pct.is_empty() {
                p.w("discount").into()
            } else {
                format!("{} {pct}%", p.w("discount"))
            },
            format!("-{}", money(&v)),
        ));
    }
    for k in ["packing", "freight"] {
        rows.extend(some(k).map(|v| (p.w(k).to_string(), money(&v))));
    }
    for e in list(sum, "extras") {
        let name = s(&e, "name");
        rows.push((
            if name.is_empty() {
                p.w("extra").into()
            } else {
                name
            },
            money(&s(&e, "amount")),
        ));
    }
    rows.push((
        format!("{} ({})", p.w("total"), s(sum, "currency")),
        money(&s(sum, "total")),
    ));
    p.sum(&rows);
    let sign = p.w("signature");
    let _ = write!(p.html, "<p class=\"sign\">{sign} ____________________</p>");
    p.done()
}

fn receipts(lang: &str, all: &[Value], ship: &str, period: &str, prefs: &Value) -> String {
    let mut p = Paper::new(lang, "receipts", period);
    let ship = if ship.is_empty() {
        p.w("all").to_string()
    } else {
        ship.into()
    };
    p.facts(&[
        ("from", company(prefs)),
        ("ship", ship),
        ("period", period.into()),
    ]);
    let mut totals: BTreeMap<String, Dec> = BTreeMap::new();
    for d in all {
        let currency = s(d, "currency");
        let head = [
            s(d, "date"),
            s(&d["order"], "number"),
            s(&d["ship"], "name"),
            s(&d["supplier"], "name"),
        ]
        .join(", ");
        let _ = write!(p.html, "<h2>{}</h2>", safe(&head));
        let row = |l: &Value| {
            let mut out = vec![safe(&s(l, "number")), p.item(l)];
            out.extend(
                ["asked", "received", "returned", "missing", "damaged"].map(|k| count(&l[k])),
            );
            out.extend([safe(&s(l, "unit")), with_commas(&s(l, "amount"))]);
            out
        };
        let rows: Vec<Vec<String>> = list(d, "lines").iter().map(row).collect();
        p.table(
            &[
                "part",
                "item",
                ">asked",
                ">received",
                ">returned",
                ">missing",
                ">damaged",
                "unit",
                ">amount",
            ],
            &rows,
        );
        note(&mut p, &s(d, "memo"));
        let sum = totals.entry(currency).or_default();
        sum.0 += Dec::of(&s(d, "total")).unwrap_or_default().0;
    }
    // Amounts of two currencies never go into one sum.
    let rows: Vec<(String, String)> = totals
        .iter()
        .map(|(c, sum)| (format!("{} ({c})", p.w("total")), with_commas(&sum.text())))
        .collect();
    p.sum(&rows);
    p.done()
}

// ---------- tables ----------
pub enum Cell {
    Text(String),
    Number(String),
}

impl Cell {
    fn of(v: &Value) -> Cell {
        if v.is_number() {
            Cell::Number(v.to_string())
        } else {
            Cell::Text(v.as_str().unwrap_or_default().into())
        }
    }
}

/// With a mark in front, so that no spreadsheet runs a text as a formula. Numbers stay numbers.
pub fn guarded(c: &Cell) -> String {
    match c {
        Cell::Number(n) => n.clone(),
        Cell::Text(t) if t.starts_with(['=', '+', '-', '@', '\t', '\r']) => format!("'{t}"),
        Cell::Text(t) => t.clone(),
    }
}

/// UTF-8 with its mark, which spreadsheets need, and the names of the columns in the language of the app.
fn csv_of(env: &Env, columns: &[&str], rows: &[Vec<Cell>]) -> Out<Vec<u8>> {
    let failed = |e: csv::Error| {
        eprintln!("csv: {e}");
        user("error.failed")
    };
    let mut w = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(b"\xEF\xBB\xBF".to_vec());
    w.write_record(
        columns
            .iter()
            .map(|c| env.texts.t(&env.lang, &format!("csv.{c}"), &[])),
    )
    .map_err(failed)?;
    for r in rows {
        w.write_record(r.iter().map(guarded)).map_err(failed)?;
    }
    w.into_inner().map_err(|_| user("error.failed"))
}

const ORDER_COLUMNS: [&str; 18] = [
    "order_number",
    "order_date",
    "ship",
    "supplier",
    "currency",
    "line_no",
    "number",
    "name",
    "unit",
    "ordered",
    "received",
    "returned",
    "price",
    "discount",
    "amount",
    "freight",
    "extra",
    "total",
];

/// `got`: what a line received and sent back in these deliveries. None takes what the order counts.
fn order_rows(d: &Value, got: Option<&Got>, rows: &mut Vec<Vec<Cell>>) {
    let sum = &d["sum"];
    let dec = |v: String| Dec::of(&v).unwrap_or_default().0;
    // With the discount taken off here, the amounts of the lines, freight and this make the total.
    let extra = dec(s(sum, "packing"))
        + list(sum, "extras")
            .iter()
            .map(|e| dec(s(e, "amount")))
            .sum::<i128>()
        - dec(s(sum, "discount_amount"));
    for (i, l) in list(d, "lines").iter().enumerate() {
        let own = |k: &str| l[k].to_string();
        let (received, returned) = got.map_or_else(
            || (own("received"), own("returned")),
            |g| {
                let g = g
                    .get(&l["id"].as_i64().unwrap_or_default())
                    .copied()
                    .unwrap_or_default();
                (g.0.text(), g.1.text())
            },
        );
        let once = |t: String| Cell::Number(if i == 0 { t } else { String::new() });
        rows.push(vec![
            Cell::of(&d["number"]),
            Cell::of(&d["date"]),
            Cell::of(&d["ship"]["name"]),
            Cell::of(&d["supplier"]["name"]),
            Cell::of(&sum["currency"]),
            Cell::of(&l["no"]),
            Cell::of(&l["number"]),
            Cell::of(&l["name"]),
            Cell::of(&l["unit"]),
            Cell::of(&l["qty"]),
            Cell::Number(received),
            Cell::Number(returned),
            Cell::Number(s(l, "price")),
            Cell::Number(off(l)),
            Cell::Number(s(l, "amount")),
            once(s(sum, "freight")),
            once(Dec(extra).text()),
            once(s(sum, "total")),
        ]);
    }
}

/// Ids given, or those the query finds. The ship and both days can be left open.
fn ids(c: &Connection, args: &Value, sql: &str) -> Out<Vec<i64>> {
    if let Some(ids) = args["ids"].as_array().filter(|i| !i.is_empty()) {
        return Ok(ids.iter().filter_map(Value::as_i64).collect());
    }
    let day = |k: &str| args[k].as_str().filter(|d| !d.is_empty()).map(String::from);
    Ok(db::all(
        c,
        sql,
        params![args["ship"].as_i64(), day("from"), day("to")],
        |r| r.get(0),
    )?)
}

const ORDERS: &str = "SELECT o.id FROM orders o JOIN cases c ON c.id = o.case_id WHERE o.state IN ('sent', 'confirmed', 'changed') AND (?1 IS NULL OR c.ship_id = ?1)
    AND (?2 IS NULL OR o.date >= ?2) AND (?3 IS NULL OR o.date <= ?3) ORDER BY o.date, o.id";
const RECEIPTS: &str = "SELECT d.id FROM deliveries d JOIN orders o ON o.id = d.order_id JOIN cases c ON c.id = o.case_id WHERE d.state = 'confirmed' AND (?1 IS NULL OR c.ship_id = ?1)
    AND (?2 IS NULL OR d.date >= ?2) AND (?3 IS NULL OR d.date <= ?3) ORDER BY d.date, d.id";

const STOCK_COLUMNS: [&str; 19] = [
    "ship",
    "name",
    "number",
    "number_kind",
    "spec",
    "maker",
    "gear",
    "model",
    "serial",
    "unit",
    "class",
    "weight",
    "qty",
    "min",
    "max",
    "lead_days",
    "place",
    "coming",
    "memo",
];

/// One row for each part and ship, in the columns the import reads.
fn stock(env: &Env, c: &Connection, args: &Value) -> Out<Vec<Vec<Cell>>> {
    let wanted = args["ids"].as_array().filter(|i| !i.is_empty());
    let (mut rows, mut offset) = (vec![], 0);
    let ships = list(
        &books::run(env, c, "frame", &json!({ "ship": null }))?,
        "ships",
    );
    loop {
        let page = books::run(
            env,
            c,
            "stock.list",
            &json!({ "ship": args["ship"], "text": "", "low": false, "weight": null, "place": null, "gear": null, "sort": "name", "dir": "asc", "offset": offset }),
        )?;
        let found = list(&page, "rows");
        offset += found.len();
        for r in found
            .iter()
            .filter(|r| wanted.is_none_or(|w| w.contains(&r["part_id"])))
        {
            let part = books::run(
                env,
                c,
                "part.get",
                &json!({ "id": r["part_id"], "ship": args["ship"] }),
            )?;
            let text = |k: &str| Cell::of(&part[k]);
            let code = |k: &str| {
                Cell::Text(
                    Some(s(&part, k))
                        .filter(|v| !v.is_empty())
                        .map(|v| env.texts.t(&env.lang, &format!("enum.{k}.{v}"), &[]))
                        .unwrap_or_default(),
                )
            };
            let on: Vec<Value> = list(&part, "stock")
                .into_iter()
                .filter(|x| args["ship"].is_null() || x["ship"]["id"] == args["ship"])
                .collect();
            for x in if on.is_empty() { vec![Value::Null] } else { on } {
                let places = ships
                    .iter()
                    .find(|h| h["id"] == x["ship"]["id"])
                    .map(|h| list(h, "places"))
                    .unwrap_or_default();
                let place = places
                    .iter()
                    .find(|p| p["id"] == x["place_id"])
                    .map(|p| p["name"].clone())
                    .unwrap_or_default();
                let own = |k: &str, all: &str| {
                    if x[k].is_null() {
                        Cell::of(&part[all])
                    } else {
                        Cell::of(&x[k])
                    }
                };
                rows.push(vec![
                    Cell::of(&x["ship"]["name"]),
                    text("name"),
                    text("number"),
                    code("number_kind"),
                    text("spec"),
                    text("maker"),
                    text("gear"),
                    text("model"),
                    text("serial"),
                    text("unit"),
                    code("class"),
                    code("weight"),
                    Cell::of(&x["qty"]),
                    own("use_min", "min"),
                    own("use_max", "max"),
                    text("lead_days"),
                    Cell::of(&place),
                    Cell::of(&x["coming"]),
                    text("memo"),
                ]);
            }
        }
        if found.is_empty() || page["more"] != true {
            return Ok(rows);
        }
    }
}

const LINE_COLUMNS: [&str; 11] = [
    "name",
    "number",
    "number_kind",
    "spec",
    "maker",
    "gear",
    "model",
    "serial",
    "qty",
    "unit",
    "memo",
];

fn line_rows(env: &Env, d: &Value) -> Vec<Vec<Cell>> {
    let cell = |l: &Value, k: &str| {
        if k == "number_kind" {
            Cell::Text(
                env.texts
                    .t(&env.lang, &format!("enum.number_kind.{}", s(l, k)), &[]),
            )
        } else {
            Cell::of(&l[k])
        }
    };
    list(d, "lines")
        .iter()
        .map(|l| LINE_COLUMNS.iter().map(|k| cell(l, k)).collect())
        .collect()
}

pub fn run(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    let c = app.db()?;
    let nothing = || user("error.nothing_to_export");
    let get = |method: &str, id: &Value| books::run(&env, &c, method, &json!({ "id": id }));
    let prefs = || {
        Ok::<Value, plugin_kit::rpc::Fault>(
            books::run(&env, &c, "frame", &json!({ "ship": null }))?["prefs"].clone(),
        )
    };
    let lang = if (args["lang"].is_null() && env.lang == "ko") || args["lang"] == "ko" {
        "ko"
    } else {
        "en"
    };
    let (what, html) = (s(args, "what"), args["format"] == "html");
    let period = [s(args, "from"), s(args, "to")]
        .into_iter()
        .filter(|d| !d.is_empty())
        .collect::<Vec<_>>()
        .join(" ~ ");
    let day = outside::today().to_string();
    let word = |k: &str| env.texts.t(&env.lang, &format!("csv.file_{k}"), &[]);
    let since = if period.is_empty() {
        day
    } else {
        period.clone()
    };
    let (name, bytes) = match (what.as_str(), html) {
        ("quote_request", true) => {
            let d = get("quotes.get", &args["id"])?;
            let asked = list(&d, "asked")
                .into_iter()
                .find(|a| !args["asked_id"].is_null() && a["id"] == args["asked_id"]);
            if asked.is_none() && !args["asked_id"].is_null() {
                return Err(user("error.gone"));
            }
            let of = asked
                .as_ref()
                .map(|a| format!(" {}", s(&a["supplier"], "name")))
                .unwrap_or_default();
            (
                format!("{}{of}.html", s(&d, "number")),
                quote_request(lang, &d, asked.as_ref(), &prefs()?).into_bytes(),
            )
        }
        ("order", true) => {
            let d = get("orders.get", &args["id"])?;
            (
                format!("{}.html", s(&d, "number")),
                order(lang, &d, &prefs()?).into_bytes(),
            )
        }
        ("quote_request" | "lines", false) => {
            let method = match (what.as_str(), s(args, "kind").as_str()) {
                ("quote_request", _) | (_, "quote_request") => "quotes.get",
                (_, "request") => "requests.get",
                (_, "order") => "orders.get",
                _ => return Err(user("error.failed")),
            };
            let d = get(method, &args["id"])?;
            (
                format!("{}.csv", s(&d, "number")),
                csv_of(&env, &LINE_COLUMNS, &line_rows(&env, &d))?,
            )
        }
        ("order" | "orders", false) => {
            let all = if what == "order" {
                vec![args["id"].as_i64().unwrap_or_default()]
            } else {
                ids(&c, args, ORDERS)?
            };
            let (mut rows, mut number) = (vec![], String::new());
            for id in &all {
                let d = get("orders.get", &json!(id))?;
                number = s(&d, "number");
                order_rows(&d, None, &mut rows);
            }
            if rows.is_empty() {
                return Err(nothing());
            }
            (
                if what == "order" {
                    format!("{number}.csv")
                } else {
                    format!("{} {since}.csv", word("orders"))
                },
                csv_of(&env, &ORDER_COLUMNS, &rows)?,
            )
        }
        ("receipts", _) => {
            let mut all = vec![];
            for id in ids(&c, args, RECEIPTS)? {
                all.push(get("deliveries.get", &json!(id))?);
            }
            // What is only noted as arrived has not been counted.
            all.retain(|d| d["state"] == "confirmed");
            if all.is_empty() {
                return Err(nothing());
            }
            let name = format!("{} {since}", word("receipts"));
            if html {
                let ship = if args["ship"].is_null() {
                    String::new()
                } else {
                    s(&all[0]["ship"], "name")
                };
                (
                    format!("{name}.html"),
                    receipts(lang, &all, &ship, &since, &prefs()?).into_bytes(),
                )
            } else {
                let mut orders: Vec<(i64, Got)> = vec![];
                for d in &all {
                    let id = d["order"]["id"].as_i64().unwrap_or_default();
                    let at = orders.iter().position(|o| o.0 == id).unwrap_or_else(|| {
                        orders.push((id, BTreeMap::new()));
                        orders.len() - 1
                    });
                    for l in list(d, "lines") {
                        let of = orders[at]
                            .1
                            .entry(l["order_line_id"].as_i64().unwrap_or_default())
                            .or_default();
                        of.0.0 += Dec::of(&l["received"].to_string()).unwrap_or_default().0;
                        of.1.0 += Dec::of(&l["returned"].to_string()).unwrap_or_default().0;
                    }
                }
                let mut rows = vec![];
                for (id, got) in &orders {
                    order_rows(&get("orders.get", &json!(id))?, Some(got), &mut rows);
                }
                (format!("{name}.csv"), csv_of(&env, &ORDER_COLUMNS, &rows)?)
            }
        }
        ("stock", false) => {
            let rows = stock(&env, &c, args)?;
            if rows.is_empty() {
                return Err(nothing());
            }
            (
                format!("{} {since}.csv", word("stock")),
                csv_of(&env, &STOCK_COLUMNS, &rows)?,
            )
        }
        _ => return Err(user("error.failed")),
    };
    files::hand(&env, &name, &bytes)
}
