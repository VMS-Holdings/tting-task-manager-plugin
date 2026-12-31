//! What the numbers mean, in sentences: which option is better and why a voyage moved away from its estimate. The model writes them
//! from the figures the code worked out. A text with a number that is not among those figures is not used.
use crate::ask;
use plugin_kit::App;
use plugin_kit::rpc::Rpc;
use plugin_kit::serde_json::{Value, json};
use std::cmp::Ordering;

const TEXT_MOST: usize = 2000;

// ---------- numbers

/// Exactly `d` decimals, half away from zero, written as the screen writes them in `lang`.
pub fn num(lang: &str, x: f64, d: usize) -> String {
    if !x.is_finite() {
        return "—".into();
    }
    let m = 10f64.powi(d as i32);
    let r = (x.abs() * m * (1.0 + f64::EPSILON)).round() / m;
    let plain = format!("{r:.d$}");
    let (whole, rest) = plain.split_once('.').unwrap_or((&plain, ""));
    let (group, dec, least) = match lang {
        "es" => (".", ",", 5),
        "pt-BR" => (".", ",", 4),
        "fr" => ("\u{202f}", ",", 4),
        _ => (",", ".", 4),
    };
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 && whole.len() >= least {
            out.push_str(group);
        }
        out.push(c);
    }
    let sign = if x < 0.0 && r != 0.0 { "−" } else { "" };
    if rest.is_empty() { format!("{sign}{out}") } else { format!("{sign}{out}{dec}{rest}") }
}

/// A number written in a text, with every way it can be meant: `55.000` is 55 and 55,000.
pub struct Written {
    pub start: usize,
    pub end: usize,
    /// The likeliest first, each with its decimals.
    pub values: Vec<(f64, i32)>,
}

fn meanings(s: &str) -> Vec<(f64, i32)> {
    let read = |dec: Option<char>| -> Option<(f64, i32)> {
        let clean: String = s.chars().filter(|c| c.is_ascii_digit() || Some(*c) == dec).map(|c| if c.is_ascii_digit() { c } else { '.' }).collect();
        Some((clean.parse().ok()?, clean.split_once('.').map_or(0, |(_, r)| r.len() as i32)))
    };
    let marks: Vec<(usize, char)> = s.char_indices().filter(|(_, c)| !c.is_ascii_digit()).collect();
    let point = |c: char| marks.iter().filter(|m| m.1 == c).count();
    let Some(&(at, last)) = marks.last() else { return read(None).into_iter().collect() };
    if last != '.' && last != ',' {
        return read(None).into_iter().collect();
    }
    let three = s.len() - at - last.len_utf8() == 3;
    match (point(last), marks.iter().any(|m| m.1 != last)) {
        (1, true) => read(Some(last)).into_iter().collect(),
        (1, false) if three && last == ',' => [read(None), read(Some(','))].into_iter().flatten().collect(),
        (1, false) if three => [read(Some('.')), read(None)].into_iter().flatten().collect(),
        (1, false) => read(Some(last)).into_iter().collect(),
        _ => read(None).into_iter().collect(),
    }
}

/// Every number in `cs`, with positions counted in characters.
pub fn numbers(cs: &[char]) -> Vec<Written> {
    let digit = |i: usize| cs.get(i).is_some_and(char::is_ascii_digit);
    let mut out: Vec<Written> = vec![];
    let mut i = 0;
    while i < cs.len() {
        if !digit(i) {
            i += 1;
            continue;
        }
        let start = i;
        while digit(i) || (cs.get(i).is_some_and(|c| ['.', ',', '\'', '’', '\u{a0}', '\u{202f}'].contains(c)) && digit(i + 1)) {
            i += 1;
        }
        let mut values = meanings(&cs[start..i].iter().collect::<String>());
        let mut end = i;
        // 5만 5천, 5.5万, 55k
        let unit = |at: usize| match cs.get(at) {
            Some('만' | '万' | '萬') => 1e4,
            Some('천' | '千') => 1e3,
            _ => 1.0,
        };
        if unit(i) > 1.0 {
            let mut v = values.first().map_or(0.0, |v| v.0) * unit(i);
            end = i + 1;
            if unit(i) == 1e4 {
                let from = end + usize::from(cs.get(end) == Some(&' '));
                let mut to = from;
                while digit(to) {
                    to += 1;
                }
                let more: f64 = cs[from.min(cs.len())..to.min(cs.len())].iter().collect::<String>().parse().unwrap_or(0.0);
                if more > 0.0 && unit(to) == 1e3 {
                    v += more * 1e3;
                    end = to + 1;
                }
            }
            values = vec![(v, 0)];
        } else if cs.get(i).is_some_and(|c| c.eq_ignore_ascii_case(&'k')) {
            let more: Vec<_> = values.iter().map(|v| (v.0 * 1e3, 0)).collect();
            values.extend(more);
        }
        // 55 000, but only as another way to read it.
        if let Some(before) = out.last_mut()
            && start == before.end + 1
            && cs[before.end] == ' '
            && i - start == 3
            && before.end - before.start <= 3
            && let (Some(a), Some(b)) = (before.values.first().copied(), values.first().copied())
        {
            before.values.push((a.0 * 1e3 + b.0, 0));
        }
        out.push(Written { start, end, values });
        i = end;
    }
    out
}

fn figures(v: &Value, out: &mut Vec<f64>) {
    match v {
        Value::String(s) => out.extend(numbers(&s.chars().collect::<Vec<_>>()).iter().flat_map(|w| w.values.iter().map(|x| x.0))),
        Value::Array(a) => a.iter().for_each(|x| figures(x, out)),
        Value::Object(o) => o.values().for_each(|x| figures(x, out)),
        _ => {}
    }
}

/// Whether every number of the text is one of the figures, or one of them with fewer decimals.
fn borne_out(text: &str, given: &Value) -> bool {
    let mut have = vec![];
    figures(given, &mut have);
    let same = |(x, d): (f64, i32)| {
        let m = 10f64.powi(d);
        have.iter().any(|h| ((h * m * (1.0 + f64::EPSILON)).round() / m - x).abs() < 1e-9 * x.max(1.0))
    };
    numbers(&text.chars().collect::<Vec<_>>()).iter().all(|w| w.values.iter().copied().any(same))
}

// ---------- the model

fn language(lang: &str) -> &'static str {
    match lang {
        "ko" => "Korean, in the polite 해요 style",
        "ja" => "Japanese, in the です・ます style",
        "zh-Hans" => "Simplified Chinese",
        "es" => "Spanish",
        "fr" => "French",
        "pt-BR" => "Brazilian Portuguese",
        _ => "English",
    }
}

const RULES: &str = "Write plain text of 3 to 5 short sentences, without a list, a heading or bold.
Copy every number exactly as it is written in the input. Never add, subtract, round or convert, never give a number, a percentage, a date or a count that is not in the input, and write counts of things in words.
Do not promise anything about the future and do not invent reasons the input does not show.";

fn write(app: &App, task: &str, given: &Value) -> Option<String> {
    let system = format!("{task}\n{RULES}\nThe language of the text: {}.", language(&app.env().lang));
    let schema = ask::object(json!({ "text": { "type": "string" } }));
    let answer = ask::words(app, &system, given, &schema).map_err(|e| eprintln!("model: {e}")).ok()?;
    let text = answer["text"].as_str()?.trim().to_string();
    let fits = !text.is_empty() && text.chars().count() <= TEXT_MOST && borne_out(&text, given);
    if !fits {
        eprintln!("model: the text has a number that was not given, or no fitting length");
    }
    fits.then_some(text)
}

// ---------- which option

/// `이` or `가` after a Korean name, by its last sound. Other languages take the name as it is.
fn subject(lang: &str, name: &str) -> String {
    if lang != "ko" {
        return name.into();
    }
    match name.chars().last() {
        Some(c @ '가'..='힣') => format!("{name}{}", if (c as u32 - '가' as u32).is_multiple_of(28) { "가" } else { "이" }),
        _ => format!("{name} 쪽이"),
    }
}

fn columns(compared: &Value) -> Vec<&Value> {
    compared["columns"].as_array().into_iter().flatten().collect()
}

/// The name of the option, with the estimate it is of when they come from several.
fn name_of(all: &[&Value], c: &Value) -> String {
    let own = c["name"].as_str().unwrap_or_default();
    if all.iter().all(|x| x["estimate"] == c["estimate"]) { own.into() } else { format!("{} {own}", c["estimate"].as_str().unwrap_or_default()) }
}

/// What makes `a` earn more or less than `b`: the change of the profit by item.
fn parts(a: &Value, b: &Value) -> Vec<(&'static str, f64)> {
    let n = |c: &Value, k: &str| c[k].as_f64().unwrap_or(0.0);
    let revenue = |c: &Value| n(c, "profit") + n(c, "opex") + n(c, "hire");
    let rest = |c: &Value| n(c, "opex") - n(c, "bunker");
    vec![("revenue", revenue(a) - revenue(b)), ("bunker", n(b, "bunker") - n(a, "bunker")), ("opex_rest", rest(b) - rest(a)), ("hire", n(b, "hire") - n(a, "hire"))]
}

/// The best option against the base, or against the next best when it is the base, and the biggest reason.
pub fn sentence(app: &App, compared: &Value) -> String {
    let lang = app.env().lang;
    let all = columns(compared);
    if compared["currency_mixed"] == true {
        return app.t("words.mixed", &[]);
    }
    let profit = |c: &Value| c["profit"].as_f64();
    let mut ranked: Vec<&Value> = all.iter().copied().filter(|c| profit(c).is_some()).collect();
    ranked.sort_by(|a, b| profit(b).partial_cmp(&profit(a)).unwrap_or(Ordering::Equal));
    let [best, next, ..] = ranked[..] else { return String::new() };
    // The base is the column without differences.
    let other = ranked.iter().copied().find(|c| c["gaps"].is_null()).filter(|c| c["id"] != best["id"]).unwrap_or(next);
    let gap = profit(best).unwrap_or(0.0) - profit(other).unwrap_or(0.0);
    let two = |x: f64| num(&lang, x.abs(), 2);
    let (a, b) = (name_of(&all, best), name_of(&all, other));
    if gap < 0.005 {
        return app.t("words.same", &[("a", a), ("b", b)]);
    }
    let first = app.t("words.better", &[("a", subject(&lang, &a)), ("b", b), ("n", two(gap))]);
    let why = parts(best, other).into_iter().max_by(|x, y| x.1.partial_cmp(&y.1).unwrap_or(Ordering::Equal)).filter(|p| p.1 >= 0.005);
    let Some((key, n)) = why else { return first };
    let name = app.t(&if key == "opex_rest" { "words.opex_rest".to_string() } else { format!("pnl.{key}") }, &[]);
    let said = app.t(if key == "revenue" { "words.more" } else { "words.less" }, &[("a", subject(&lang, &name)), ("n", two(n))]);
    format!("{first} {said}")
}

/// `by` is "cargo" or "vessel", as `compare::table` takes it.
pub fn compare(app: &App, compared: &Value, by: &str) -> Rpc {
    let lang = app.env().lang;
    let all = columns(compared);
    let two = |v: &Value| v.as_f64().map(|x| num(&lang, x, 2));
    let (equal, means) = if by == "vessel" {
        ("freight_rate_for_equal_profit", "the freight rate for a ton at which an option would earn as much as the base. Compare it only with `rate` of the same option, never with a hire")
    } else {
        ("hire_a_day_for_equal_profit", "the hire a day at which an option would earn as much as the base. It is a hire, not a freight rate, so never compare it with `rate`; `hire` is the hire of the whole voyage")
    };
    let row = |c: &&Value| {
        let mut o = json!({ "option": name_of(&all, c), "best": c["best"], "base": c["gaps"].is_null() });
        for k in ["vessel", "speed", "cargo", "ports", "kind", "currency", "reach_note"] {
            o[k] = c[k].clone();
        }
        for k in ["qty", "rate", "days", "sea", "port", "bunker", "opex", "hire", "daily", "profit"] {
            o[k] = json!(two(&c[k]));
        }
        o[equal] = json!(two(&c["reach"]));
        if let Some(g) = c["gaps"].as_object() {
            o["difference_from_base"] = g.iter().map(|(k, v)| (k.clone(), json!(two(v)))).collect::<plugin_kit::serde_json::Map<_, _>>().into();
        }
        o
    };
    let fallback = sentence(app, compared);
    let given = json!({ "options": all.iter().map(row).collect::<Vec<_>>(), "currencies_differ": compared["currency_mixed"], "in_short": fallback });
    let task = format!("You help the chartering desk of a tramp shipping company choose between voyage estimates.
The input is a table of options that are already worked out: `best` earns the most, `base` is the one the others are measured against, `daily` is the operating profit a day before hire, and `{equal}` is {means}.
Never write the names of these fields: say what they mean.
Say which option earns the most and by how much, what makes the biggest differences, and one or two things to check before fixing it.");
    let text = if all.len() > 1 { write(app, &task, &given) } else { None };
    Ok(match text {
        Some(text) => json!({ "text": text, "by": "ai" }),
        None => json!({ "text": fallback, "by": "rule" }),
    })
}

// ---------- why a voyage moved

fn title(app: &App, r: &Value) -> String {
    let name = app.t(&format!("pnl.{}", r["key"].as_str().unwrap_or_default()), &[]);
    match r["name"].as_str() {
        Some(own) if !own.is_empty() => format!("{name} ({own})"),
        _ => name,
    }
}

fn moved(app: &App, view: &Value) -> String {
    let lang = app.env().lang;
    let two = |x: f64| num(&lang, x.abs(), 2);
    let pnl: Vec<&Value> = view["voyage"]["pnl"].as_array().into_iter().flatten().collect();
    let gap = |r: &Value| r["gap"].as_f64().unwrap_or(0.0);
    let mut rows: Vec<&Value> = pnl.iter().copied().filter(|r| r["group"] != "total" && gap(r).abs() >= 0.005).collect();
    rows.sort_by(|a, b| gap(b).abs().partial_cmp(&gap(a).abs()).unwrap_or(Ordering::Equal));
    let whole = pnl.iter().find(|r| r["key"] == "profit").map_or(0.0, |r| gap(r));
    let mut out = vec![match whole {
        x if x >= 0.005 => app.t("words.profit_up", &[("n", two(x))]),
        x if x <= -0.005 => app.t("words.profit_down", &[("n", two(x))]),
        _ => app.t("words.profit_same", &[]),
    }];
    for r in rows.iter().take(3) {
        let key = match (r["group"] == "in", gap(r) > 0.0) {
            (true, true) => "words.earned_more",
            (true, false) => "words.earned_less",
            (false, true) => "words.cost_more",
            (false, false) => "words.cost_less",
        };
        let mut said = app.t(key, &[("a", title(app, r)), ("n", two(gap(r)))]);
        if let (Some(q), Some(p)) = (r["qty_gap"].as_f64(), r["price_gap"].as_f64())
            && q.abs() >= 0.005
            && p.abs() >= 0.005
        {
            said = format!("{said} {}", app.t("words.split", &[("q", num(&lang, q, 2)), ("p", num(&lang, p, 2))]));
        }
        out.push(said);
    }
    out.join(" ")
}

pub fn why(app: &App, view: &Value) -> Rpc {
    let lang = app.env().lang;
    let two = |v: &Value| v.as_f64().map(|x| num(&lang, x, 2));
    let head = &view["voyage"];
    let row = |r: &Value| {
        json!({ "item": title(app, r), "group": r["group"], "estimate": two(&r["plan"]), "expected_final": two(&r["final"]), "difference": two(&r["gap"]),
            "difference_from_quantity_or_days": two(&r["qty_gap"]), "difference_from_price": two(&r["price_gap"]), "not_in_the_estimate": r["is_new"] })
    };
    let pnl: Vec<Value> = head["pnl"].as_array().into_iter().flatten().flat_map(|r| std::iter::once(row(r)).chain(r["rows"].as_array().into_iter().flatten().map(row))).collect();
    let stay = |calc: &Value, id: &str, k: &str| calc["legs"][id][k].as_f64();
    let legs: Vec<Value> = view["body"]["legs"].as_array().into_iter().flatten().filter_map(|l| {
        let id = l["id"].as_str()?;
        let days = |k: &str| {
            let (a, b) = (stay(&head["before"], id, k)?, stay(&view["calc"], id, k)?);
            Some(json!({ "estimate": num(&lang, a, 2), "expected_final": num(&lang, b, 2), "difference": num(&lang, b - a, 2) }))
        };
        Some(json!({ "port": l["port"], "type": l["type"], "days_in_port": days("stay"), "days_at_sea": days("sea") }))
    }).collect();
    let off: Vec<Value> = head["offhires"].as_array().into_iter().flatten().map(|o| json!({ "reason": o["reason"], "days": two(&o["days"]), "amount": two(&o["amount"]) })).collect();
    let fallback = moved(app, view);
    let given = json!({ "items": pnl, "calls": legs, "off_hire": off, "note": view["body"]["note"], "currency": view["body"]["currency"], "in_short": fallback });
    let task = "You write the short explanation in the report of a voyage of a tramp ship: why the expected final profit differs from the estimate.
The input is already worked out: `items` compares the estimate with the expected final result, `calls` the days at each port, `off_hire` the times hire was not paid with the person's own reasons, and `note` is what the person wrote.
Start with how much the profit changed, then name the largest causes with their amounts and what lies behind them.";
    Ok(match write(app, task, &given) {
        Some(text) => json!({ "text": text, "by": "ai" }),
        None => json!({ "text": fallback, "by": "rule" }),
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use plugin_kit::serde_json::from_str;
    use std::sync::Arc;

    /// Views and answers as the server gives them, for the tests of the files around it.
    pub fn stub() -> Value {
        from_str(include_str!("edges.json")).unwrap()
    }

    pub fn view(doc: &str) -> Value {
        stub()["views"][doc].clone()
    }

    fn app(lang: &str) -> Arc<App> {
        App::test(crate::app::This, env!("CARGO_MANIFEST_DIR"), lang)
    }

    fn says(app: &App, text: &str) {
        let text = text.to_string();
        app.host.stand_in(move |_, _| Ok(json!({ "value": { "text": text } })));
    }

    #[test]
    fn writes_numbers_as_the_screen_does() {
        assert_eq!(num("ko", 139435.645, 2), "139,435.65");
        assert_eq!(num("en", -0.001, 2), "0.00");
        assert_eq!(num("en", -1234.5, 0), "−1,235");
        assert_eq!((num("es", 5976.4, 2), num("es", 15976.4, 2), num("pt-BR", 5976.4, 2)), ("5976,40".into(), "15.976,40".into(), "5.976,40".into()));
        assert_eq!(num("fr", 1234567.0, 0), "1\u{202f}234\u{202f}567");
        assert_eq!(num("en", f64::NAN, 2), "—");
    }

    #[test]
    fn reads_numbers_in_every_way_they_are_meant() {
        let first = |s: &str| numbers(&s.chars().collect::<Vec<_>>())[0].values[0].0;
        let any = |s: &str, x: f64| numbers(&s.chars().collect::<Vec<_>>())[0].values.iter().any(|v| v.0 == x);
        assert_eq!((first("55,000 MT"), first("14.50"), first("1,234,567.8"), first("1.234.567,8")), (55000.0, 14.5, 1234567.8, 1234567.8));
        assert_eq!((first("5만 5천 톤"), first("5.5万"), first("3만 톤"), first("5만5천")), (55000.0, 55000.0, 30000.0, 55000.0));
        assert!(any("55.000 MT", 55000.0) && any("55k", 55000.0) && any("55 000 MT", 55000.0));
        assert!(any("14,5", 14.5));
    }

    #[test]
    fn says_which_option_is_better_and_why() {
        let mut c = stub()["compare"].clone();
        assert_eq!(sentence(&app("ko"), &c), "2안이 1안보다 24,460.08 더 남아요. 연료비가 42,892.65 적어요.");
        assert!(sentence(&app("en"), &c).contains("24,460.08"));
        c["columns"][1]["profit"] = c["columns"][0]["profit"].clone();
        assert!(sentence(&app("ko"), &c).contains("같"));
        c["currency_mixed"] = json!(true);
        assert!(!sentence(&app("ko"), &c).contains("24,460"));
        assert_eq!(sentence(&app("ko"), &json!({ "columns": [] })), "");
        assert_eq!((subject("ko", "느린 배"), subject("ko", "Plan B")), ("느린 배가".into(), "Plan B 쪽이".into()));
    }

    #[test]
    fn does_not_use_a_text_with_a_number_that_was_not_given() {
        let (app, c) = (app("ko"), stub()["compare"].clone());
        says(&app, "2안이 24,460.08 더 남아요. 연료비를 42,893 아꼈어요.");
        assert_eq!(compare(&app, &c, "cargo").unwrap()["by"], "ai");
        for wrong in ["2안이 24,461.08 더 남아요.", "2안이 25,000 더 남아요.", "이익이 17% 커요.", ""] {
            says(&app, wrong);
            let got = compare(&app, &c, "cargo").unwrap();
            assert_eq!((&got["by"], &got["text"]), (&json!("rule"), &json!(sentence(&app, &c))), "{wrong}");
        }
        app.host.stand_in(|_, _| Err("no model".into()));
        assert_eq!(compare(&app, &c, "cargo").unwrap()["by"], "rule");
    }

    #[test]
    fn explains_the_three_largest_differences() {
        let (app, v) = (app("ko"), view("voyage:1"));
        app.host.stand_in(|_, _| Err("no model".into()));
        let got = why(&app, &v).unwrap();
        let text = got["text"].as_str().unwrap();
        assert_eq!(got["by"], "rule");
        for part in ["19,112.30", "13,860.00", "7,300.00", "5,775.00"] {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert!(!text.contains("3,667.29"), "only three: {text}");
        says(&app, "적하항에서 1.20일 더 머물러 용선료가 13,860.00 늘었어요.");
        assert_eq!(why(&app, &v).unwrap()["by"], "ai", "the days in port are given too");
    }
}
