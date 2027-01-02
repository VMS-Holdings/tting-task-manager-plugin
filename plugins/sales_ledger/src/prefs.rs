use crate::check::{Wrong, int, over};
use crate::cx::Cx;
use crate::rpc::{Out, Rpc, s};
use crate::{db, money};
use rusqlite::Connection;
use serde_json::{Value, json};

pub const MODES: [&str; 3] = ["excluded", "included", "none"];
const US: [(&str, usize); 6] = [("name", 80), ("reg_no", 40), ("owner", 40), ("address", 200), ("phone", 40), ("account", 120)];
const SHOW: [&str; 4] = ["balance", "account", "due", "note"];

#[derive(Clone)]
pub struct Term {
    pub kind: String,
    pub days: i64,
}

impl Term {
    pub fn json(&self) -> Value {
        json!({ "kind": self.kind, "days": self.days })
    }

    /// Notes what is wrong under `term`.
    pub fn read(v: &Value, wrong: &mut Wrong) -> Option<Self> {
        let days = int(&v["days"]).unwrap_or(-1);
        match v["kind"].as_str() {
            Some("next_month_end") => Some(Term { kind: "next_month_end".into(), days: 0 }),
            Some("days") if (0..=365).contains(&days) => Some(Term { kind: "days".into(), days }),
            _ => {
                wrong.say("term", "bad.term_days");
                None
            }
        }
    }
}

pub struct Prefs {
    pub us: Value,
    pub tax_rate: i64,
    pub tax_mode: String,
    pub term: Term,
    pub show: Value,
}

impl Prefs {
    pub fn json(&self) -> Value {
        json!({ "us": self.us, "tax_rate": self.tax_rate, "tax_mode": self.tax_mode, "term": self.term.json(), "show": self.show })
    }
}

pub fn get(c: &Connection) -> Out<Prefs> {
    let blank: Value = US.iter().map(|(k, _)| (k.to_string(), json!(""))).collect::<serde_json::Map<_, _>>().into();
    let shown: Value = SHOW.iter().map(|k| (k.to_string(), json!(true))).collect::<serde_json::Map<_, _>>().into();
    Ok(Prefs {
        us: over(blank, &db::setting(c, "us")?),
        tax_rate: db::setting(c, "tax_rate")?.as_i64().unwrap_or(1000),
        tax_mode: db::setting(c, "tax_mode")?.as_str().unwrap_or("excluded").into(),
        term: Term::read(&db::setting(c, "term")?, &mut Wrong::default()).unwrap_or(Term { kind: "days".into(), days: 30 }),
        show: over(shown, &db::setting(c, "show")?),
    })
}

pub fn save(cx: &Cx, args: &Value) -> Rpc {
    let (now, mut wrong) = (get(cx.c)?, Wrong::default());
    let mut put: Vec<(&str, Value)> = vec![];
    if args["us"].is_object() {
        let mut us = now.us.clone();
        for (k, most) in US.iter().filter(|(k, _)| args["us"].get(k).is_some()) {
            let text = s(&args["us"], k);
            wrong.long(format!("us.{k}"), &text, *most);
            us[*k] = json!(text);
        }
        put.push(("us", us));
    }
    if args["show"].is_object() {
        let mut show = now.show.clone();
        for k in SHOW.iter().filter(|k| args["show"][**k].is_boolean()) {
            show[*k] = args["show"][*k].clone();
        }
        put.push(("show", show));
    }
    if let Some(v) = args.get("currency") {
        match money::CURRENCIES.iter().find(|c| v.as_str() == Some(c)) {
            Some(cur) if *cur != cx.cur && !currency_open(cx.c)? => wrong.say("currency", "bad.currency"),
            Some(cur) => put.push(("currency", json!(cur))),
            None => wrong.say("currency", "bad.required"),
        }
    }
    if let Some(v) = args.get("tax_rate") {
        match int(v).filter(|r| (0..=3000).contains(r)) {
            Some(r) => put.push(("tax_rate", json!(r))),
            None => wrong.say("tax_rate", "bad.tax_rate"),
        }
    }
    if let Some(v) = args.get("tax_mode") {
        match v.as_str().filter(|m| MODES.contains(m)) {
            Some(m) => put.push(("tax_mode", json!(m))),
            None => wrong.say("tax_mode", "bad.required"),
        }
    }
    if let Some(term) = args.get("term").and_then(|v| Term::read(v, &mut wrong)) {
        put.push(("term", term.json()));
    }
    if !wrong.none() {
        return wrong.out();
    }
    for (k, v) in &put {
        if *k == "currency" && *v != json!(cx.cur) {
            // Nothing of them is left in the ledger, and taking one back would bring its amounts up in this currency.
            cx.c.execute("DELETE FROM drafts WHERE state = 'applied'", [])?;
        }
        db::put_setting(cx.c, k, v)?;
    }
    db::bump(cx.c)?;
    Ok(json!({}))
}

/// An amount written down means another amount in another currency.
pub fn currency_open(c: &Connection) -> Out<bool> {
    let used = "SELECT EXISTS (SELECT 1 FROM sales) OR EXISTS (SELECT 1 FROM payments) OR EXISTS (SELECT 1 FROM items WHERE price IS NOT NULL)
                OR EXISTS (SELECT 1 FROM customers WHERE credit_limit IS NOT NULL OR opening IS NOT NULL)
                OR EXISTS (SELECT 1 FROM drafts d, json_tree(d.body) t WHERE d.state = 'ready' AND t.key IN ('amount', 'price', 'text_sum', 'read') AND t.type = 'integer')";
    Ok(db::count(c, used, [])? == 0)
}

/// The currency of the whole ledger: the one chosen, else the one of the language.
pub fn currency(c: &Connection, lang: &str) -> Out<String> {
    let chosen = db::setting(c, "currency")?;
    Ok(chosen.as_str().map_or_else(|| money::of_lang(lang).to_string(), String::from))
}
