//! The paper that goes with goods: a piece of HTML the screen shows as it is, the same piece as a file to print, and a text to paste.
use crate::check::{ids, int, over};
use crate::cx::Cx;
use crate::rpc::{Out, Rpc, s, user};
use crate::sales::{self, Line, Sale, Sums};
use crate::{customers, day, files, money, owed, prefs};
use serde_json::{Value, json};

const CSS: &str = include_str!("../ui/statement.css");
/// White paper and black ink, whatever the app looks like. Printed pages cannot measure themselves, so there the wide form is set.
const PAPER: &str = ":root{--panel:#fff;--ink:#111;--ink2:#555;--line:#bbb;color-scheme:light}
body{margin:0;background:#fff;color:#111;font:14px/1.5 system-ui,-apple-system,'Segoe UI','Apple SD Gothic Neo','Malgun Gothic','Hiragino Sans','Yu Gothic','PingFang SC','Microsoft YaHei',sans-serif}
main{max-width:186mm;margin:0 auto;padding:16px}
@page{size:A4;margin:12mm}
@media print{main{max-width:none;padding:0}.st{container-type:normal}}
";

pub fn esc(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// A page of its own that needs no other file.
pub fn paper(cx: &Cx, title: &str, html: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{}</title>\n<style>\n{PAPER}{CSS}</style>\n</head>\n<body>\n<main>{html}</main>\n</body>\n</html>\n",
        esc(&cx.lang),
        esc(title)
    )
}

fn pair(cx: &Cx, key: &str, value: &str) -> String {
    format!("<div><dt>{}</dt><dd>{}</dd></div>", esc(&cx.t(key, &[])), esc(value))
}

pub fn head(cx: &Cx, title: &str, facts: &[(&str, &str)]) -> String {
    let facts: String = facts.iter().map(|(k, v)| pair(cx, k, v)).collect();
    format!("<div class=\"st-head\"><h2>{}</h2><dl>{facts}</dl></div>", esc(title))
}

/// One of the two sides. Lines left empty are not shown.
pub fn party(cx: &Cx, side: &str, who: &Value, fields: &[&str]) -> String {
    let lines: String = fields.iter().map(|f| (f, s(who, f))).filter(|(_, v)| !v.is_empty()).map(|(f, v)| pair(cx, &format!("statement.{f}"), &v)).collect();
    format!("<section><h3>{}</h3><p>{}</p><dl>{lines}</dl></section>", esc(&cx.t(side, &[])), esc(&s(who, "name")))
}

pub fn us(cx: &Cx, us: &Value) -> String {
    let fields = ["reg_no", "owner", "address", "phone"];
    if s(us, "name").is_empty() && fields.iter().all(|f| s(us, f).is_empty()) { String::new() } else { party(cx, "statement.from", us, &fields) }
}

struct Paper {
    number: String,
    date: String,
    to: Value,
    us: Value,
    show: Value,
    sales: Vec<(Sale, Vec<Line>)>,
    sums: Sums,
    /// The balance before, for one sale.
    before: Option<i64>,
    /// What is owed today, for several.
    owed: i64,
}

impl Paper {
    fn many(&self) -> bool {
        self.sales.len() > 1
    }

    fn shows(&self, what: &str) -> bool {
        self.show[what] != json!(false)
    }

    fn account(&self) -> Option<String> {
        Some(s(&self.us, "account")).filter(|a| !a.is_empty() && self.shows("account"))
    }

    fn html(&self, cx: &Cx) -> String {
        let t = |key: &str| esc(&cx.t(&format!("statement.{key}"), &[]));
        let included = |sale: &Sale| sale.tax_mode == "included";
        let all_included = self.sales.iter().all(|(sale, _)| included(sale));
        let price = if all_included { "price_included" } else { "price" };
        let notes = self.shows("note") && self.sales.iter().flat_map(|(_, l)| l).any(|l| !l.note.is_empty());
        let specs = self.sales.iter().flat_map(|(_, l)| l).any(|l| !l.spec.is_empty());

        let mut columns = vec![("item", "st-item"), ("spec", "st-spec"), ("qty", "st-num"), ("unit", "st-unit"), (price, "st-num"), ("supply", "st-num"), ("tax", "st-num"), ("note", "st-note")];
        columns.retain(|(k, _)| (*k != "note" || notes) && (*k != "spec" || specs));
        if self.many() {
            columns.insert(0, ("date", "st-day"));
        }
        let heads: String = columns.iter().map(|(k, class)| format!("<th class=\"{class}\">{}</th>", t(k))).collect();
        let mut body = String::new();
        for (sale, lines) in &self.sales {
            for l in lines {
                let cells = columns.iter().map(|(k, class)| {
                    let text = match *k {
                        "date" => esc(&sale.date),
                        "item" => esc(&l.name),
                        "spec" => esc(&l.spec),
                        "qty" => money::qty(l.qty, &cx.lang),
                        "unit" => esc(&l.unit),
                        "supply" => cx.bare(l.sums.supply),
                        "tax" => cx.bare(l.sums.tax),
                        "note" => esc(&l.note),
                        // On a paper of several, one sale may count tax in and another not.
                        _ if included(sale) && !all_included => format!("{}<small>{}</small>", cx.price(l.price), esc(&cx.t("tax.included", &[]))),
                        _ => cx.price(l.price),
                    };
                    let class = if text.is_empty() { format!("{class} st-none") } else { class.to_string() };
                    format!("<td class=\"{}\" data-label=\"{}\">{text}</td>", class.trim(), t(k))
                });
                body += &format!("<tr>{}</tr>", cells.collect::<String>());
            }
        }
        let wide = columns.iter().take_while(|(k, _)| *k != "supply").count();
        let rest = if notes { "<td class=\"st-none\"></td>" } else { "" };
        let foot = format!(
            "<tr class=\"st-total\"><td colspan=\"{wide}\">{}</td><td class=\"st-num\" data-label=\"{}\">{}</td><td class=\"st-num\" data-label=\"{}\">{}</td>{rest}</tr>",
            t("total"),
            t("supply"),
            cx.bare(self.sums.supply),
            t("tax"),
            cx.bare(self.sums.tax)
        );

        let mut facts = vec![];
        if self.shows("balance") {
            match self.before {
                Some(before) => facts.extend([("before", cx.show(before)), ("this", cx.show(self.sums.total)), ("after", cx.show(before + self.sums.total))]),
                None => facts.push(("owed", cx.show(self.owed))),
            }
        }
        let due = &self.sales[0].0.due;
        if self.shows("due") && self.sums.total > 0 && self.sales.iter().all(|(sale, _)| sale.due == *due) {
            facts.push(("due", due.clone()));
        }
        facts.extend(self.account().map(|a| ("account", a)));
        let mut memos: Vec<&str> = self.sales.iter().map(|(sale, _)| sale.memo.as_str()).filter(|m| !m.is_empty()).collect();
        memos.dedup();
        let memo = if memos.is_empty() { String::new() } else { format!("<dl class=\"st-memo\">{}</dl>", pair(cx, "statement.memo", &memos.join("\n"))) };
        let facts: String = facts.iter().map(|(k, v)| pair(cx, &format!("statement.{k}"), v)).collect();
        format!(
            "<div class=\"st\">{}<div class=\"st-who\">{}{}</div><p class=\"st-sum\"><span>{}</span> <b>{}</b></p><table class=\"st-lines\"><thead><tr>{heads}</tr></thead><tbody>{body}</tbody><tfoot>{foot}</tfoot></table><dl class=\"st-facts\">{facts}</dl>{memo}<p class=\"st-sign\">{}</p></div>",
            head(cx, &cx.t("statement.title", &[]), &[("statement.number", &self.number), ("statement.date", &self.date)]),
            party(cx, "statement.to", &self.to, &["reg_no", "owner", "address"]),
            us(cx, &self.us),
            t("sum"),
            cx.show(self.sums.total),
            t("sign")
        )
    }

    fn text(&self, cx: &Cx) -> String {
        let t = |key: &str| cx.t(&format!("statement.{key}"), &[]);
        let mut out = vec![format!("{} {}", t("title"), self.number), format!("{}: {}", t("date"), self.date), format!("{}: {}", t("to"), s(&self.to, "name")), String::new()];
        for (sale, lines) in &self.sales {
            for l in lines {
                let included = sale.tax_mode == "included" && !l.no_tax;
                let vars = [
                    ("name", l.name.clone()),
                    ("qty", money::qty(l.qty, &cx.lang)),
                    ("unit", l.unit.clone()),
                    ("price", cx.price(l.price)),
                    ("amount", cx.bare(if included { l.sums.total } else { l.sums.supply })),
                ];
                let line = cx.t("statement.line", &vars).replace("  ", " ");
                let tax = if included { format!(" ({})", cx.t("tax.included", &[])) } else { String::new() };
                let date = if self.many() { format!("{} ", sale.date) } else { String::new() };
                out.push(format!("{date}{line}{tax}"));
            }
        }
        out.push(String::new());
        out.extend([("supply", self.sums.supply), ("tax", self.sums.tax), ("total", self.sums.total)].map(|(k, n)| format!("{}: {}", t(k), cx.show(n))));
        out.extend(self.account().map(|a| format!("{}: {a}", t("account"))));
        out.join("\n")
    }
}

fn read(cx: &Cx, args: &Value) -> Out<Paper> {
    let ids = ids(args);
    if ids.len() > 50 {
        return Err(user("sales.bundle_many"));
    }
    let mut found = ids.iter().map(|id| sales::load(cx, *id)).collect::<Out<Vec<Sale>>>()?;
    found.sort_by(|a, b| (&a.date, a.seq).cmp(&(&b.date, b.seq)));
    let (first, last) = found.first().zip(found.last()).ok_or_else(|| user("error.gone"))?;
    if found.iter().any(|sale| sale.customer_id != first.customer_id) {
        return Err(user("error.same_customer"));
    }
    let who = customers::find(cx, first.customer_id)?.ok_or_else(|| user("error.gone"))?;
    let kept = prefs::get(cx.c)?;
    let many = found.len() > 1;
    let number = if many { cx.t("statement.numbers", &[("number", first.number()), ("n", (found.len() - 1).to_string())]) } else { first.number() };
    let date = if first.date == last.date { first.date.clone() } else { format!("{} ~ {}", first.date, last.date) };
    let before = if many { None } else { Some(sales::before(cx, first)?) };
    let mut sums = Sums::default();
    found.iter().for_each(|sale| sums.add(&sale.sums));
    let sales = found.into_iter().map(|sale| Ok((sale.clone(), sales::lines(cx, sale.id)?))).collect::<Out<Vec<_>>>()?;
    Ok(Paper {
        number,
        date,
        to: json!({ "name": who.name, "reg_no": who.reg_no, "owner": who.owner, "address": who.address }),
        us: kept.us,
        show: kept.show,
        sales,
        sums,
        before,
        owed: owed::balance(cx, who.id)?,
    })
}

pub fn show(cx: &Cx, args: &Value) -> Rpc {
    let paper = read(cx, args)?;
    Ok(json!({ "html": paper.html(cx), "text": paper.text(cx), "number": paper.number, "customer": paper.to["name"], "date": paper.sales.last().map(|(sale, _)| &sale.date),
        "total": paper.sums.total, "count": paper.sales.len() }))
}

pub fn file(cx: &Cx, args: &Value) -> Rpc {
    let made = read(cx, args)?;
    let stem = format!("{}_{}_{}", cx.t("statement.file", &[]), s(&made.to, "name"), made.number);
    files::make(cx, &stem, "html", paper(cx, &stem, &made.html(cx)))
}

/// What the settings being typed would look like.
pub fn sample(cx: &Cx, args: &Value) -> Rpc {
    let kept = prefs::get(cx.c)?;
    let t = |key: &str| cx.t(&format!("statement.{key}"), &[]);
    let mode = args["tax_mode"].as_str().filter(|m| prefs::MODES.contains(m)).unwrap_or(&kept.tax_mode).to_string();
    let (price, qty) = (if cx.places() == 0 { 10_000 } else { 1_000 } * money::PRICE, 10 * money::QTY);
    let sums = sales::sum(qty, price, &mode, int(&args["tax_rate"]).unwrap_or(kept.tax_rate).clamp(0, money::WHOLE), false);
    let line = Line { item_id: None, name: t("sample_item"), spec: String::new(), unit: String::new(), qty, price, no_tax: false, note: t("sample_note"), sums: sums.clone() };
    let date = day::write(cx.today);
    let sale = Sale {
        id: 0,
        due: day::write(day::due(cx.today, &kept.term.kind, kept.term.days)),
        date: date.clone(),
        seq: 1,
        customer_id: 0,
        customer: String::new(),
        tax_mode: mode,
        tax_rate: kept.tax_rate,
        memo: String::new(),
        origin_id: None,
        is_return: false,
        sums: sums.clone(),
        sample: false,
    };
    let paper = Paper {
        number: sale.number(),
        date,
        to: json!({ "name": t("sample_customer") }),
        us: over(kept.us, &args["us"]),
        show: over(kept.show, &args["show"]),
        sales: vec![(sale, vec![line])],
        sums,
        before: Some(price / money::PRICE * 5),
        owed: 0,
    };
    Ok(json!({ "html": paper.html(cx) }))
}
