//! The work of the changing tools, through the same functions as the screen. A card is made by doing the work and undoing it; when the
//! work is asked for again and what it touches is no longer what the card showed, it is undone as well.
use crate::app::{Act, App};
use crate::looks::{brief, card as card_json, name_of};
use crate::model::{self, Data, Expense, POLICIES};
use crate::rpc::{Fault, Out, Rpc};
use crate::state::View;
use crate::tools::{self, done, tell};
use crate::{db, expenses, limits, lines, money, receipts, reports, review, sample, setup};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Names written out on a card.
const NAMED: usize = 5;

/// Tool, action, and whether a person approves it.
type Which = (&'static str, &'static str, bool);

struct Done {
    said: String,
    result: Value,
    title: &'static str,
    rows: Vec<(String, String)>,
    /// What it touched, as it was before.
    seen: Value,
}

fn plain(said: impl Into<String>, result: Value) -> Done {
    Done { said: said.into(), result, title: "", rows: vec![], seen: Value::Null }
}

/// Up to five names, one on each line.
fn some_of(a: &Act<'_>, all: &[String]) -> String {
    let mut out: Vec<String> = all.iter().take(NAMED).cloned().collect();
    if all.len() > NAMED {
        out.push(a.env.t("card.more", &[("n", (all.len() - NAMED).to_string())]));
    }
    out.join("\n")
}

fn priced(a: &Act<'_>, shop: &str, n: i64, currency: &str) -> String {
    format!("{shop} {}", a.env.money_with(n, currency))
}

// ---------- running and showing ----------

fn stamp(which: Which, args: &Value, seen: &Value) -> String {
    let mut h = DefaultHasher::new();
    json!([which.0, args, seen]).to_string().hash(&mut h);
    format!("{:x}", h.finish())
}

/// Work that reads files, asks the network or a model, and so cannot stand in one transaction. None of it needs a card.
fn apart(app: &App, (tool, action, _): Which, args: &Value) -> Option<Rpc> {
    let receipt = || json!({ "job": args["receipt"], "line": args["line"], "expense": args["expense"], "make": action == "make_expense" });
    Some(match (tool, action) {
        (tools::EDIT_EXPENSE, "add") => add_expenses(app, args),
        (tools::EDIT_LINE, "add") => add_lines(app, args),
        (tools::EDIT_LINE, "convert") => lines::convert(app, "ai", args).and_then(|out| done(format!("{} expenses made, {} lines left as they were.", model::ids(&out, "ids").len(), out["skipped"]), out)),
        (tools::EDIT_RECEIPT, "attach") if args["line"].is_null() == args["expense"].is_null() => Err(tell("`attach` needs `line` or `expense`, one of the two. Nothing was changed.")),
        (tools::EDIT_RECEIPT, "attach") => receipts::answer(app, "ai", &receipt()).and_then(|v| done("The receipt is with its expense.", v)),
        (tools::EDIT_RECEIPT, "make_expense") => receipts::answer(app, "ai", &receipt()).and_then(|v| done("An expense was made from the receipt.", v)),
        (tools::EDIT_RECEIPT, "read_again") => {
            receipts::again(app, &receipt()).and_then(|_| done("It is being read. Look at expense_report_receipts in a moment.", json!({ "receipt": args["receipt"] })))
        }
        (tools::SAMPLE, "load") => {
            app.call_as("ai", "sample.load", &json!({})).and_then(|v| done(if v["added"] == true { "Sample added. It is made up." } else { "The sample is there already." }, v))
        }
        (tools::SAMPLE, "read_receipt") => receipts::sample(app, &json!({})).and_then(|v| done("The made-up receipt is being read. Look at expense_report_receipts in a moment.", v)),
        _ => return None,
    })
}

pub fn run(app: &App, which: Which, args: &Value, given: Option<&Value>) -> Rpc {
    if let Some(out) = apart(app, which, args) {
        return out;
    }
    let out = app.act("ai", |a| {
        let d = work(a, which, args)?;
        if d.result.get("conflict").is_some() {
            return Ok(d.result);
        }
        if which.2 && given != Some(&json!(stamp(which, args, &d.seen))) {
            return Err(tell("What this would change is no longer what the user approved, so nothing was done. Call it again to show a new card."));
        }
        Ok(json!({ "summary": d.said, "result": d.result }))
    })?;
    match out.get("conflict") {
        Some(c) => done("Nothing was changed: it changed since you read it. These are the values of now; look at them and call again with their rev.", json!({ "changed": false, "gone": c["gone"], "now": c["now"] })),
        None => Ok(out),
    }
}

pub fn card(app: &App, which: Which, args: &Value, lang: &str) -> Rpc {
    app.try_out("ai", lang, |a| {
        let d = work(a, which, args)?;
        if d.result.get("conflict").is_some() {
            return Err(tell("It changed since you read it. Read it again and use its new rev."));
        }
        let rows: Vec<Value> = d.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": a.env.t(d.title, &[]), "rows": rows, "stamp": stamp(which, args, &d.seen) }))
    })
}

fn work(a: &Act<'_>, (tool, action, asks): Which, args: &Value) -> Out<Done> {
    match (tool, action) {
        (tools::EDIT_EXPENSE, "delete") => delete_expenses(a, args),
        (tools::EDIT_EXPENSE, _) => edit_expense(a, action, args),
        (tools::EDIT_LINE, _) => delete_lines(a, args),
        (tools::EDIT_RECEIPT, "drop") => drop_receipt(a, args),
        (tools::EDIT_RECEIPT, _) => detach(a, args),
        (tools::EDIT_REPORT, "delete") => delete_reports(a, args),
        (tools::EDIT_REPORT, "detach_file") => detach_file(a, args),
        (tools::EDIT_REPORT, _) if asks => decide_report(a, action, args),
        (tools::EDIT_REPORT, _) => edit_report(a, action, args),
        (tools::EDIT_SHOP_RULE, "save") => save_shop_rule(a, args),
        (tools::EDIT_CATEGORY | tools::EDIT_FIELD, "order") => order(a, tool, args),
        (tools::SAMPLE, _) => clear_sample(a, args),
        (_, "delete") => delete_set_up(a, tool, args),
        _ => set_up(a, tool, action, args),
    }
}

// ---------- expenses, lines and receipts ----------

fn add_expenses(app: &App, args: &Value) -> Rpc {
    let rows = args["rows"].as_array().cloned().unwrap_or_default();
    let base = app.read(|a| Ok(a.data()?.base))?;
    let currency = |r: &Value| r["currency"].as_str().map_or_else(|| base.clone(), str::to_uppercase);
    let abroad = rows.iter().filter(|r| r["rate"].is_null() && currency(r) != base).filter_map(|r| Some((currency(r), r["date"].as_str()?.to_string())));
    let rates = crate::rates::of_days(app, abroad.collect::<Vec<_>>())?;
    let texts = app.env().texts;
    let out = app.act("ai", |a| {
        let mut ids = vec![];
        for (n, r) in rows.iter().enumerate() {
            let mut one = r.clone();
            if let Some(rate) = rates.get(&(currency(r), r["date"].as_str().unwrap_or_default().to_string())).filter(|_| r["rate"].is_null()) {
                one["rate"] = json!(rate);
            }
            let saved = expenses::save(a, &one).map_err(|Fault(_, key)| tell(format!("Row {}: {} ({key}). Nothing was added.", n + 1, texts.t("en", &key, &[]))))?;
            ids.push(saved["id"].clone());
        }
        let v = View::load(a)?;
        let added: Vec<Value> = ids.iter().filter_map(|id| v.d.expense(id.as_i64()?)).map(|e| brief(a, &v, e)).collect();
        Ok(json!({ "ids": ids, "added": added }))
    })?;
    done(format!("{} expenses added. Pictures of receipts can be attached on the screen.", rows.len()), out)
}

fn add_lines(app: &App, args: &Value) -> Rpc {
    let base = app.read(|a| Ok(a.data()?.base))?;
    let as_texts = args["rows"].as_array().into_iter().flatten().map(|r| {
        let mut r = r.clone();
        let digits = money::digits(&r["currency"].as_str().map_or_else(|| base.clone(), str::to_uppercase)).unwrap_or(2);
        for k in ["amount", "supply", "vat", "service"] {
            if let Some(n) = r[k].as_i64() {
                r[k] = json!(money::plain_text(n, digits));
            }
        }
        if let Some(on) = r["deductible"].as_bool() {
            r["deductible"] = json!(if on { "yes" } else { "no" });
        }
        r
    });
    let given = json!({ "to": "cards", "rows": as_texts.collect::<Vec<_>>() });
    let checked = lines::check(app, &given)?;
    if let Some(e) = checked["errors"].as_array().and_then(|e| e.first()) {
        let why = app.env().texts.t("en", e["key"].as_str().unwrap_or_default(), &[]);
        return Err(tell(format!("Row {}: {why} ({}). Nothing was added.", e["row"].as_i64().unwrap_or(0) + 1, e["field"].as_str().unwrap_or_default())));
    }
    let out = lines::save(app, "ai", &given)?;
    done(format!("{} card lines added, {} were there already.", out["added"], out["known"]), out)
}

fn edit_expense(a: &Act<'_>, action: &str, args: &Value) -> Out<Done> {
    let v = View::load(a)?;
    let d = &v.d;
    let line = |e: &Expense| format!("{} {}", e.date, priced(a, &e.shop, e.amount, &e.currency));
    let find = |k: &str| args[k].as_i64().and_then(|id| d.expense(id)).ok_or_else(|| tell(format!("No expense with the id in `{k}`. Nothing was changed.")));
    Ok(match action {
        "update" => {
            let mut all = args["fields"].clone();
            all["id"] = args["id"].clone();
            all["rev"] = args["rev"].clone();
            plain("Expense changed.", expenses::save(a, &all)?)
        }
        "update_many" => {
            let out = expenses::bulk(a, &json!({ "ids": args["ids"], "set": args["fields"] }))?;
            plain(format!("{} changed, {} left as they were.", out["changed"], out["skipped"]), out)
        }
        "split" => {
            let e = find("id")?;
            let out = expenses::split(a, args)?;
            let after = a.data()?;
            let parts: Vec<String> =
                model::ids(&out, "ids").iter().filter_map(|id| after.expense(*id)).map(|e| format!("{} {}", a.env.money_with(e.amount, &e.currency), after.category_name(e)).trim().to_string()).collect();
            let rows = vec![(a.env.t("card.now", &[]), line(e)), (a.env.t("card.rows", &[]), parts.join("\n"))];
            Done { title: "card.split", rows, seen: v.expense(e), ..plain("Expense split.", out) }
        }
        "merge" => {
            let (one, two) = (find("a")?, find("b")?);
            let out = expenses::pair(a, &json!({ "a": one.id, "b": two.id, "act": "merge", "take": args["take"] }))?;
            let after = a.data()?;
            let kept = out["id"].as_i64().and_then(|id| after.expense(id)).map(line).unwrap_or_default();
            let rows = vec![(a.env.t("card.now", &[]), format!("{}\n{}", line(one), line(two))), (a.env.t("card.keep", &[]), kept)];
            Done { title: "card.merge", rows, seen: json!([v.expense(one), v.expense(two)]), ..plain("Merged. The other one is in the trash.", out) }
        }
        "not_same" => plain("They no longer count as the same.", expenses::pair(a, &json!({ "a": args["a"], "b": args["b"], "act": "keep" }))?),
        _ => {
            let out = if action == "trash" { expenses::trash(a, args)? } else { expenses::restore(a, args)? };
            plain(format!("{} moved, {} left as they were.", out["n"], out["skipped"]), out)
        }
    })
}

fn delete_expenses(a: &Act<'_>, args: &Value) -> Out<Done> {
    let d = a.data()?;
    let t = |k: &str| a.env.t(k, &[]);
    let all: Vec<&Expense> = model::ids(args, "ids").iter().filter_map(|id| d.expense(*id)).filter(|e| e.trashed_at.is_some()).collect();
    if all.is_empty() {
        return Err(tell("None of these is in the trash. Move them there first."));
    }
    let rows = vec![
        (t("card.count"), all.len().to_string()),
        (t("card.expenses"), some_of(a, &all.iter().map(|e| priced(a, &e.shop, e.amount, &e.currency)).collect::<Vec<_>>())),
        (t("card.amount"), a.env.money_with(all.iter().map(|e| e.base).sum(), &d.base)),
    ];
    let seen = json!(all.iter().map(|e| json!([e.id, e.rev])).collect::<Vec<_>>());
    let out = expenses::purge(a, args)?;
    Ok(Done { title: "card.purge", rows, seen, ..plain(format!("{} deleted.", out["n"]), out) })
}

fn delete_lines(a: &Act<'_>, args: &Value) -> Out<Done> {
    let d = a.data()?;
    let t = |k: &str| a.env.t(k, &[]);
    let all: Vec<_> = model::ids(args, "ids").iter().filter_map(|id| d.line(*id)).filter(|l| !d.expenses.iter().any(|e| e.card_line == Some(l.id))).collect();
    if all.is_empty() {
        return Err(tell("None of these can be deleted: they are expenses already or do not exist."));
    }
    let rows = vec![(t("card.count"), all.len().to_string()), (t("tab.lines"), some_of(a, &all.iter().map(|l| priced(a, &l.shop, l.total, &l.currency)).collect::<Vec<_>>()))];
    let seen = json!(all.iter().map(|l| json!([l.id, l.rev, d.lines.iter().filter(|c| c.cancels == Some(l.id)).count()])).collect::<Vec<_>>());
    let out = lines::delete(a, args)?;
    Ok(Done { title: "card.delete_lines", rows, seen, ..plain(format!("{} deleted.", out["n"]), out) })
}

fn drop_receipt(a: &Act<'_>, args: &Value) -> Out<Done> {
    let job = receipts::jobs(a.c)?.into_iter().find(|j| j["id"] == args["receipt"]).ok_or_else(|| tell(format!("No receipt {}. Nothing was changed.", args["receipt"])))?;
    let base = a.data()?.base;
    let mut rows = vec![(a.env.t("card.file", &[]), if job["name"] == "sample" { a.env.t("read.sample_file", &[]) } else { job["name"].as_str().unwrap_or_default().into() })];
    if let Some(n) = job["amount"].as_i64() {
        let currency = job["currency"].as_str().filter(|c| !c.is_empty()).unwrap_or(&base);
        rows.push((a.env.t("card.read", &[]), priced(a, job["shop"].as_str().unwrap_or_default(), n, currency)));
    }
    let seen = json!([job["id"], job["state"], job["expense"]]);
    receipts::forget(a, &json!({ "job": args["receipt"] }))?;
    Ok(Done { title: "card.drop_receipt", rows, seen, ..plain("The receipt is off the list.", json!({ "receipt": args["receipt"] })) })
}

fn file_name(a: &Act<'_>, id: &Value) -> Out<String> {
    Ok(db::one(a.c, "SELECT name FROM files WHERE id = ?1", [id.as_str()], |r| r.get(0))?.unwrap_or_default())
}

fn detach(a: &Act<'_>, args: &Value) -> Out<Done> {
    let d = a.data()?;
    let e = args["expense"].as_i64().and_then(|id| d.expense(id)).filter(|e| e.receipts.iter().any(|f| args["file"] == f.as_str()));
    let e = e.ok_or_else(|| tell("This expense has no such file. Nothing was changed."))?;
    let rows = vec![(a.env.t("card.expenses", &[]), priced(a, &e.shop, e.amount, &e.currency)), (a.env.t("card.file", &[]), file_name(a, &args["file"])?)];
    let seen = json!([e.id, e.receipts]);
    Ok(Done { title: "card.detach_receipt", rows, seen, ..plain("The picture is off the expense.", receipts::detach(a, args)?) })
}

// ---------- reports ----------

fn edit_report(a: &Act<'_>, action: &str, args: &Value) -> Out<Done> {
    Ok(match action {
        "create" => {
            let out = reports::create(a, args)?;
            plain(format!("Draft {} made. {} expenses were left out.", out["id"], out["skipped"]), out)
        }
        "update" => {
            let known: Vec<String> = setup::fields(a.c)?.iter().map(|f| f["id"].to_string()).collect();
            if let Some(id) = args["extra"].as_object().into_iter().flat_map(Map::keys).find(|id| !known.contains(id)) {
                return Err(tell(format!("There is no extra field {id}. Ids are in expense_report_report_fields. Nothing was changed.")));
            }
            let mut all = args.clone();
            all["fields"] = args["extra"].clone();
            plain("Report changed.", reports::save(a, &all)?)
        }
        "comment" => plain("Comment added.", reports::comment(a, args)?),
        "mark_fine" => {
            review::fine(a, &json!({ "expense": args["expense"], "on": args["fine"] }))?;
            plain(if args["fine"] == true { "Marked as fine." } else { "The mark is gone." }, json!({ "expense": args["expense"], "fine": args["fine"] }))
        }
        _ => {
            let out = if action == "put" { reports::put(a, args)? } else { reports::take(a, args)? };
            plain(format!("{} moved, {} left as they were.", out["n"], out["skipped"]), out)
        }
    })
}

fn decide_report(a: &Act<'_>, action: &str, args: &Value) -> Out<Done> {
    let v = View::load(a)?;
    let d = &v.d;
    let ids = if action == "approve" { model::ids(args, "ids") } else { args["id"].as_i64().into_iter().collect() };
    let mut picked = ids.iter().map(|id| d.report(*id).ok_or_else(|| tell(format!("No report {id}. Nothing was done.")))).collect::<Out<Vec<_>>>()?;
    if action == "approve" {
        picked.retain(|r| r.state == "review");
        if picked.is_empty() {
            return Err(tell("None of these reports is in review."));
        }
    }
    let part = model::ids(args, "ids");
    let inside: Vec<&Expense> = picked.iter().flat_map(|r| d.of_report(r.id)).filter(|e| action != "return_part" || part.contains(&e.id)).collect();
    let (title, out) = match action {
        "submit" => {
            let blocks = picked.first().map(|r| reports::blocks(a, &v, r)).transpose()?.unwrap_or_default();
            if !blocks.is_empty() {
                return Err(tell(format!("The rules stop this report: {}", json!(blocks))));
            }
            ("card.submit", reports::submit(a, args)?)
        }
        "recall" => ("card.recall", reports::recall(a, args)?),
        "approve" => ("card.approve", reports::approve(a, args)?),
        "return" => ("card.return", reports::give_back(a, args)?),
        "return_part" => ("card.return_part", reports::give_back(a, args)?),
        _ => ("card.reopen", reports::reopen(a, args)?),
    };
    let t = |k: &str| a.env.t(k, &[]);
    let sums = limits::sums(&inside, &v.calcs);
    let broken = inside.iter().filter(|e| !v.calc(e.id).violations.is_empty()).count();
    let titles: Vec<String> = picked.iter().map(|r| r.title.clone()).collect();
    let mut rows = vec![(t("card.titles"), some_of(a, &titles))];
    if picked.len() > 1 {
        rows.insert(0, (t("card.count"), picked.len().to_string()));
    }
    if action == "return_part" {
        rows.push((t("card.expenses"), some_of(a, &inside.iter().map(|e| priced(a, &e.shop, e.amount, &e.currency)).collect::<Vec<_>>())));
    }
    rows.push((t("card.amount"), a.env.money_with(sums.total, &d.base)));
    if broken > 0 {
        rows.push((t("card.violations"), broken.to_string()));
    }
    if let Some(reason) = args["reason"].as_str() {
        rows.push((t("card.reason"), reason.trim().into()));
    }
    if let Some(on) = picked.first().and_then(|r| r.exported_on.clone()).filter(|_| action == "reopen") {
        rows.push((t("card.exported"), on));
    }
    let seen = json!([picked.iter().map(|r| json!([r.id, r.rev, r.state, r.title])).collect::<Vec<_>>(), inside.iter().map(|e| v.expense(e)).collect::<Vec<_>>()]);
    Ok(Done { title, rows, seen, ..plain("Done.", out) })
}

fn delete_reports(a: &Act<'_>, args: &Value) -> Out<Done> {
    let d = a.data()?;
    let t = |k: &str| a.env.t(k, &[]);
    let all: Vec<_> = model::ids(args, "ids").iter().filter_map(|id| d.report(*id)).filter(|r| r.state == "draft").collect();
    if all.is_empty() {
        return Err(tell("None of these is a draft."));
    }
    let sum: i64 = all.iter().flat_map(|r| d.of_report(r.id)).map(|e| e.base).sum();
    let rows =
        vec![(t("card.count"), all.len().to_string()), (t("card.titles"), some_of(a, &all.iter().map(|r| r.title.clone()).collect::<Vec<_>>())), (t("card.amount"), a.env.money_with(sum, &d.base))];
    let seen = json!(all.iter().map(|r| json!([r.id, r.rev, d.of_report(r.id).iter().map(|e| [e.id, e.rev]).collect::<Vec<_>>()])).collect::<Vec<_>>());
    let out = reports::delete(a, args)?;
    Ok(Done { title: "card.delete_reports", rows, seen, ..plain(format!("{} deleted.", out["n"]), out) })
}

fn detach_file(a: &Act<'_>, args: &Value) -> Out<Done> {
    let d = a.data()?;
    let r = d.need_report(&args["id"])?;
    if db::count(a.c, "SELECT COUNT(*) FROM report_files WHERE report = ?1 AND file = ?2", (r.id, args["file"].as_str()))? == 0 {
        return Err(tell("This report has no such file. Nothing was changed."));
    }
    let rows = vec![(a.env.t("card.titles", &[]), r.title.clone()), (a.env.t("card.file", &[]), file_name(a, &args["file"])?)];
    let seen = json!([r.id, r.title, args["file"]]);
    Ok(Done { title: "card.detach_file", rows, seen, ..plain("The file is off the report.", receipts::detach_report(a, args)?) })
}

// ---------- what a company sets once ----------

/// A value a card can show: the thing it belongs to, and the value.
type Shown = (String, Value);

/// Everything `set_up` can touch, by thing and field.
fn settings_map(a: &Act<'_>) -> Out<BTreeMap<(String, String), Shown>> {
    let d = a.data()?;
    let t = |k: String| a.env.t(&k, &[]);
    let mut out = BTreeMap::new();
    let mut put = |key: String, item: &str, field: &str, v: Value| {
        out.insert((key, field.to_string()), (item.to_string(), v));
    };
    for c in &d.categories {
        let (key, name) = (format!("category {}", c.id), d.full_name(c.id));
        for (k, v) in c.rules().as_object().into_iter().flatten() {
            put(key.clone(), &name, k, if k == "limit" { c.limit.map_or(Value::Null, |n| json!(a.env.money(n, &d.base))) } else { v.clone() });
        }
        put(key.clone(), &name, "name", json!(c.name));
        put(key.clone(), &name, "code", json!(c.code));
        put(key, &name, "on", json!(c.on));
    }
    for rule in POLICIES {
        for (k, v) in d.policy[rule].as_object().into_iter().flatten() {
            put(format!("rule {rule}"), &t(format!("policy_name.{rule}")), k, if k == "amount" { v.as_i64().map_or(Value::Null, |n| json!(a.env.money(n, &d.base))) } else { v.clone() });
        }
    }
    for p in d.people.iter().filter(|p| !p.hidden) {
        for (k, v) in [("name", json!(p.name)), ("team", json!(p.team)), ("inside", json!(p.inside))] {
            put(format!("person {}", p.id), &p.name, k, v);
        }
    }
    for c in &d.cards {
        let item = format!("{} {}", t("col.card".into()), c.last4);
        for (k, v) in [("name", json!(c.name)), ("kind", json!(t(format!("method.{}", c.kind)))), ("person", c.person.map_or(Value::Null, |p| json!(name_of(&d, p))))] {
            put(format!("card {}", c.last4), &item, k, v);
        }
    }
    for f in setup::fields(a.c)? {
        for k in ["label", "kind", "required", "hint", "options", "initial"] {
            let v = if k == "kind" { json!(t(format!("fields.kind_{}", f[k].as_str().unwrap_or_default()))) } else { f[k].clone() };
            put(format!("field {}", f["id"]), f["label"].as_str().unwrap_or_default(), k, v);
        }
    }
    for f in setup::forms(a.c)? {
        let columns = f["columns"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|c| t(format!("col.{c}"))).collect::<Vec<_>>();
        let (key, item) = (format!("form {}", f["id"]), f["name"].as_str().unwrap_or_default());
        put(key.clone(), item, "name", f["name"].clone());
        put(key, item, "columns", json!(columns));
    }
    for (k, v) in d.accounts.as_object().into_iter().flatten() {
        let item = if k == "vat" { t("col.vat".into()) } else { t(format!("method.{k}")) };
        put(format!("account {k}"), &item, "code", v["code"].clone());
        put(format!("account {k}"), &item, "account", v["name"].clone());
    }
    let own = t("card_field.settings".into());
    for (k, v) in [("base_currency", json!(d.base)), ("vat_rate", json!(d.vat_rate)), ("title_form", json!(d.title_form))] {
        put("settings".into(), &own, k, v);
    }
    Ok(out)
}

fn shown(a: &Act<'_>, field: &str, v: Option<&Shown>) -> String {
    let t = |k: &str| a.env.t(k, &[]);
    match v.map(|v| &v.1) {
        Some(Value::Bool(on)) => t(if *on { "sheet.yes" } else { "sheet.no" }),
        Some(Value::String(s)) if field == "limit_kind" => t(&format!("limit.{s}")),
        Some(Value::String(s)) if field == "receipt" => t(&format!("receipt_rule.{s}")),
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        Some(Value::Array(all)) if !all.is_empty() => all.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
        Some(Value::Number(n)) => n.to_string(),
        _ => t("card.empty"),
    }
}

/// What a new thing has before anyone sets it.
fn is_nothing(v: &Shown) -> bool {
    matches!(&v.1, Value::Null | Value::Bool(false)) || v.1 == "" || v.1 == "none" || v.1 == "common" || v.1.as_array().is_some_and(Vec::is_empty)
}

/// Says no to what `setup` would leave out without a word.
fn check_set_up(a: &Act<'_>, tool: &str, args: &Value) -> Out<()> {
    let refuse = |why: String| Err(tell(format!("{why} Nothing was changed.")));
    let fields = &args["fields"];
    if tool == tools::EDIT_CARD && !args["last4"].as_str().is_some_and(|t| t.len() == 4 && t.bytes().all(|b| b.is_ascii_digit())) {
        return refuse("`last4` must be four digits.".into());
    }
    if tool == tools::EDIT_FORM && !fields["columns"].is_null() {
        let kept = setup::forms(a.c)?.into_iter().find(|f| f["id"] == args["id"]).map(|f| f["unit"].clone());
        let unit = kept.unwrap_or_else(|| fields["unit"].clone());
        let known: &[&str] = if unit == "report" { &setup::REPORT_COLUMNS } else { &setup::EXPENSE_COLUMNS };
        if let Some(c) = fields["columns"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|c| !known.contains(c)) {
            return refuse(format!("A list of {}s has no column `{c}`. It takes: {}.", unit.as_str().unwrap_or("expense"), known.join(", ")));
        }
    }
    if tool == tools::EDIT_PERSON && fields["inside"] == false && args["id"].as_i64() == Some(a.data()?.me()) {
        return refuse("The user always belongs to the company.".into());
    }
    Ok(())
}

fn set_up(a: &Act<'_>, tool: &str, action: &str, args: &Value) -> Out<Done> {
    check_set_up(a, tool, args)?;
    let before = settings_map(a)?;
    let seen = {
        let d = a.data()?;
        let categories: Vec<Value> = d.categories.iter().map(|c| json!([c.id, c.rev, c.rules()])).collect();
        let people: Vec<Value> = d.people.iter().map(|p| json!([p.id, p.rev])).collect();
        json!([categories, people, d.policy, d.accounts, d.base, d.vat_rate, d.title_form, d.cards.iter().map(|c| card_json(&d, c)).collect::<Vec<_>>(), setup::fields(a.c)?, setup::forms(a.c)?])
    };
    let mut fields = if args["fields"].is_object() { args["fields"].clone() } else { json!({}) };
    for k in ["id", "rev", "last4", "children"] {
        if !args[k].is_null() {
            fields[k] = args[k].clone();
        }
    }
    let out = match tool {
        tools::EDIT_CATEGORY => setup::category_save(a, &fields)?,
        tools::EDIT_FIELD => setup::field_save(a, &fields)?,
        tools::EDIT_PERSON => setup::person_save(a, &fields)?,
        tools::EDIT_CARD => setup::wallet_save(a, &fields)?,
        tools::EDIT_FORM => setup::form_save(a, &fields)?,
        _ if action == "set_rules" => {
            let mut rules = args["rules"].clone();
            rules["rev"] = args["rev"].clone();
            setup::policy_save(a, &rules)?
        }
        _ => setup::settings_save(a, args)?,
    };
    let after = settings_map(a)?;
    let mut rows = vec![];
    for key in before.keys().chain(after.keys().filter(|k| !before.contains_key(*k))) {
        let (was, is) = (before.get(key), after.get(key));
        if was.map(|v| &v.1) == is.map(|v| &v.1) || (was.is_none() && is.is_some_and(is_nothing)) || (is.is_none() && was.is_some_and(is_nothing)) {
            continue;
        }
        let item = was.or(is).map_or("", |v| &v.0);
        let label = format!("{item}: {}", a.env.t(&format!("card_field.{}", key.1), &[]));
        rows.push((label, a.env.t("card.from_to", &[("now", shown(a, &key.1, was)), ("next", shown(a, &key.1, is))])));
    }
    if out.get("conflict").is_none() && rows.is_empty() {
        return Err(tell("This would change nothing."));
    }
    Ok(Done { title: "card.policy", seen, rows, ..plain("Changed.", out) })
}

fn save_shop_rule(a: &Act<'_>, args: &Value) -> Out<Done> {
    if let Some(id) = args["id"].as_i64().filter(|id| !a.data().is_ok_and(|d| d.rules.iter().any(|r| r.id == *id))) {
        return Err(tell(format!("No rule {id}. Nothing was changed.")));
    }
    let out = setup::rule_save(a, args)?;
    Ok(plain(format!("Rule kept. {} expenses filled.", out["filled"]), out))
}

fn order(a: &Act<'_>, tool: &str, args: &Value) -> Out<Done> {
    let d = a.data()?;
    let known: Vec<i64> = match tool {
        tools::EDIT_CATEGORY => d.categories.iter().filter(|c| c.parent == args["parent"].as_i64()).map(|c| c.id).collect(),
        _ => setup::fields(a.c)?.iter().filter_map(|f| f["id"].as_i64()).collect(),
    };
    let mut ids = model::ids(args, "ids");
    if let Some(id) = ids.iter().find(|id| !known.contains(id)) {
        return Err(tell(format!("{id} is not among those to put in order: {known:?}. Nothing was changed.")));
    }
    ids.extend(known.iter().filter(|id| !model::ids(args, "ids").contains(id)));
    if tool == tools::EDIT_CATEGORY { setup::category_order(a, args)? } else { setup::field_order(a, &json!({ "ids": ids }))? };
    Ok(plain("Put in order.", json!({ "ids": ids })))
}

fn delete_set_up(a: &Act<'_>, tool: &str, args: &Value) -> Out<Done> {
    let d = a.data()?;
    let t = |k: &str| a.env.t(k, &[]);
    let gone = |what: &str| tell(format!("No such {what}. Nothing was deleted."));
    let in_list = |all: Vec<Value>, key: &str| all.into_iter().find(|f| f["id"] == args["id"]).map(|f| f[key].as_str().unwrap_or_default().to_string());
    Ok(match tool {
        tools::EDIT_CATEGORY => {
            let c = args["id"].as_i64().and_then(|id| d.category(id)).ok_or_else(|| gone("category"))?;
            let below: Vec<String> = d.categories.iter().filter(|x| x.parent == Some(c.id)).map(|x| x.name.clone()).collect();
            let used = d.expenses.iter().filter(|e| e.trashed_at.is_none() && e.category.is_some_and(|x| x == c.id || d.category(x).is_some_and(|x| x.parent == Some(c.id)))).count();
            let mut rows = vec![(t("col.category"), d.full_name(c.id)), (t("card.used"), used.to_string())];
            if !below.is_empty() {
                rows.push((t("card.children"), some_of(a, &below)));
            }
            Done { title: "card.delete_category", rows, seen: json!([c.id, c.rev, used, below]), ..plain("Category deleted.", setup::category_delete(a, args)?) }
        }
        tools::EDIT_PERSON => {
            let p = args["id"].as_i64().and_then(|id| d.person(id)).ok_or_else(|| gone("person"))?;
            let used = d.expenses.iter().filter(|e| e.attendees.iter().any(|x| x.0 == p.id)).count();
            let rows = vec![(t("col.person"), p.name.clone()), (t("card.used"), used.to_string())];
            Done { title: "card.delete_person", rows, seen: json!([p.id, p.rev, used]), ..plain("Person taken off the list.", setup::person_delete(a, args)?) }
        }
        tools::EDIT_SHOP_RULE => {
            let r = d.rules.iter().find(|r| args["id"] == r.id).ok_or_else(|| gone("rule"))?;
            let rows = vec![(t("col.shop"), r.shop.clone()), (t("col.category"), r.category.map(|c| d.full_name(c)).unwrap_or_default()), (t("col.memo"), r.memo.clone())];
            let seen = json!([r.id, r.shop, r.category, r.memo]);
            Done { title: "card.delete_rule", rows: rows.into_iter().filter(|r| !r.1.is_empty()).collect(), seen, ..plain("Rule deleted.", setup::rule_delete(a, args)?) }
        }
        tools::EDIT_FIELD => {
            let name = in_list(setup::fields(a.c)?, "label").ok_or_else(|| gone("field"))?;
            Done { title: "card.delete_field", rows: vec![(t("card_field.label"), name.clone())], seen: json!(name), ..plain("Field deleted.", setup::field_delete(a, args)?) }
        }
        tools::EDIT_FORM => {
            let name = in_list(setup::forms(a.c)?, "name").ok_or_else(|| gone("form"))?;
            Done { title: "card.delete_form", rows: vec![(t("card_field.name"), name.clone())], seen: json!(name), ..plain("Form deleted.", setup::form_delete(a, args)?) }
        }
        _ => {
            let c = d.card(args["last4"].as_str().unwrap_or_default()).ok_or_else(|| gone("card"))?;
            let rows = vec![(t("col.card"), format!("{} {}", c.name, c.last4).trim().to_string())];
            Done { title: "card.delete_card", rows, seen: card_json(&d, c), ..plain("Card taken off the list.", setup::wallet_delete(a, args)?) }
        }
    })
}

fn sample_counts(d: &Data) -> [usize; 3] {
    [d.expenses.iter().filter(|e| e.sample).count(), d.reports.iter().filter(|r| r.sample).count(), d.lines.iter().filter(|l| l.sample && l.cancels.is_none()).count()]
}

fn clear_sample(a: &Act<'_>, args: &Value) -> Out<Done> {
    let counts = sample_counts(&a.data()?);
    if counts == [0, 0, 0] {
        return Err(tell("There is no sample."));
    }
    let rows = ["card.expenses", "card.titles", "tab.lines"].iter().zip(counts).map(|(k, n)| (a.env.t(k, &[]), n.to_string())).collect();
    Ok(Done { title: "card.clear_sample", rows, seen: json!(counts), ..plain("Sample deleted.", sample::clear(a, args)?) })
}
