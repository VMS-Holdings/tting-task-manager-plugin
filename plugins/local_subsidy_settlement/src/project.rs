//! A project: what the city agreed to, its budget, and what the frame of the screen shows of it.
use crate::money::{self, A};
use crate::review;
use crate::store::{self, Book, Category, Project, bad, conflict, day, funds, given, gone, int, list, name, refuse, refuse_at, text, tr};
use crate::undo::{Keep, delete, new_id};
use chrono::NaiveDate;
use plugin_kit::Env;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use std::collections::HashSet;

pub const TABS: [&str; 4] = ["bank", "review", "report", "project"];
const CATEGORIES: usize = 300;

// ---------- reading ----------

pub fn due(p: &Project) -> Option<NaiveDate> {
    p.end.as_deref().and_then(day).and_then(money::report_due)
}

/// By what a category is divided over the funds: its own budget, else what the project got.
pub fn weights(p: &Project, k: &Category) -> A {
    if money::sum(&k.budget) > 0 { k.budget } else { p.grant }
}

fn rate(by: A) -> Option<[f64; 3]> {
    let whole = money::sum(&by);
    let tenths = |x| money::rounded(x, whole, 1000).map(|n| n as f64 / 10.0);
    Some([tenths(by[0])?, tenths(by[1])?, tenths(by[2])?])
}

pub fn category_rows(b: &Book) -> Vec<Value> {
    let mut n = vec![0; b.categories.len()];
    for at in b.spendings.iter().filter_map(|x| b.category(x.category)) {
        n[at] += 1;
    }
    let row = |(at, k): (usize, &Category)| {
        json!({ "id": k.id, "rev": k.rev, "name": k.name, "budget": k.budget, "spent": b.spent[at], "left": money::sub(k.budget, b.spent[at]),
            "rate": rate(weights(&b.p, k)), "n": n[at], "over": b.over(at) > 0 })
    };
    b.categories.iter().enumerate().map(row).collect()
}

pub fn accounts(b: &Book) -> Vec<Value> {
    let row = |a: &store::Account| {
        let at = b.standing.get(&a.id).cloned().unwrap_or_default();
        json!({ "id": a.id, "rev": a.rev, "kind": a.kind, "name": a.name, "balance": b.balance(a), "typed": a.typed.is_some(),
            "balance_date": if a.typed.is_some() { a.typed_date.clone() } else { at.last_date }, "lines": at.lines })
    };
    b.accounts.iter().map(row).collect()
}

fn came_in(b: &Book, kind: &str) -> i64 {
    b.lines.iter().filter(|l| l.kind == kind).map(|l| l.money_in).sum()
}

pub fn show(env: &Env, b: &Book) -> Value {
    let p = &b.p;
    let mut accounts = accounts(b);
    for a in accounts.iter_mut().filter(|a| a["name"] == "") {
        a["name"] = json!(tr(env, &format!("account.{}", s(a, "kind")), &[]));
    }
    json!({ "id": p.id, "rev": p.rev, "name": p.name, "region": p.region, "year": p.year, "start": p.start, "end": p.end, "org": p.org, "escrow": p.escrow,
        "national": p.national, "contract": p.contract, "grant": p.grant, "ratio": money::percents(p.grant), "total": money::sum(&p.grant), "method": p.method,
        "floor10": p.floor10, "memo": p.memo, "tab": p.tab, "sample": p.sample, "due": due(p).map(|d| d.to_string()),
        "in_grant": came_in(b, "grant"), "in_own": came_in(b, "own"), "accounts": accounts, "categories": category_rows(b) })
}

pub fn counts(b: &Book) -> Value {
    let guesses: Vec<&store::Line> = b.lines.iter().filter(|l| l.kind == "none" && l.guess.is_some()).collect();
    json!({
        "lines": b.lines.len(),
        "todo": b.lines.iter().filter(|l| l.kind == "none").count(),
        "unpaid": b.spendings.iter().filter(|x| x.line.is_none()).count(),
        "cancel": crate::lines::items(b).filter(|i| crate::lines::state(b, *i) != "none").count(),
        "guesses": guesses.len(),
        "guess_all": guesses.iter().filter(|l| crate::lines::takes(b, l)).count(),
    })
}

/// The project that was asked for, else the one opened last.
pub fn chosen(c: &Connection, a: &Value) -> Out<Option<i64>> {
    let asked = match a["project"].as_i64() {
        Some(id) => db::one(c, "SELECT id FROM projects WHERE id = ?1", [id], |r| r.get(0))?,
        None => None,
    };
    if asked.is_some() { Ok(asked) } else { store::last_opened(c) }
}

pub fn state(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let projects: Vec<Value> = store::projects(c)?.iter().map(|p| json!({ "id": p.id, "name": p.name, "region": p.region, "year": p.year, "sample": p.sample })).collect();
    let forms = db::all(c, "SELECT id, name FROM forms ORDER BY id", [], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)? })))?;
    let mut out = json!({ "rev": db::rev(c)?, "today": store::today().to_string(), "projects": projects, "project": null, "checks": [], "forms": forms,
        "counts": { "lines": 0, "todo": 0, "unpaid": 0, "cancel": 0, "guesses": 0, "guess_all": 0 } });
    if let Some(id) = chosen(c, a)? {
        let b = Book::load(c, id)?;
        out["project"] = show(env, &b);
        out["checks"] = json!(review::Review::of(c, &b)?.checks);
        out["counts"] = counts(&b);
    }
    Ok(out)
}

// ---------- changing ----------

pub fn open(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let id = int(a, "project")?;
    store::project(c, id)?;
    let tab = s(a, "tab");
    if !TABS.contains(&tab.as_str()) {
        return Err(bad("tab"));
    }
    let other = store::last_opened(c)? != Some(id);
    c.execute("UPDATE projects SET tab = ?1, opened_at = max(?2, (SELECT max(opened_at) FROM projects) + 1) WHERE id = ?3", (tab, plugin_kit::now_ms(), id))?;
    // The widget shows the project opened last. Which tab is open changes nothing anywhere else.
    if other {
        db::bump(c)?;
    }
    Ok(json!({ "ok": true }))
}

fn one_of<'a>(f: &'a Value, k: &str, all: &[&str], now: &'a str) -> Out<&'a str> {
    match given(f, k) {
        None => Ok(now),
        Some(v) => v.as_str().filter(|v| all.contains(v)).ok_or_else(|| bad(k)),
    }
}

/// A day that may be cleared: not sent keeps it, empty or null clears it.
fn may_clear(f: &Value, k: &str, now: Option<String>) -> Out<Option<String>> {
    match f.get(k) {
        None => Ok(now),
        Some(v) if v.is_null() || v.as_str().is_some_and(|x| x.trim().is_empty()) => Ok(None),
        Some(_) => store::date(f, k).map(Some),
    }
}

/// What the screen read, to put beside what it was about to save.
fn now(c: &Connection, env: &Env, id: i64) -> Out<Value> {
    Ok(show(env, &Book::load(c, id)?))
}

pub fn save(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let empty = json!({});
    let f = given(a, "fields").unwrap_or(&empty);
    let old = given(a, "id").map(|_| store::project(c, int(a, "id")?)).transpose()?;
    if let Some(p) = &old && a["rev"].as_i64() != Some(p.rev) {
        return Err(conflict(now(c, env, p.id)?));
    }
    let new = old.is_none();
    let p = old.unwrap_or_else(|| Project {
        id: 0,
        rev: 0,
        name: String::new(),
        region: String::new(),
        year: None,
        start: None,
        end: None,
        org: String::new(),
        escrow: false,
        national: "unknown".into(),
        contract: "subsidy".into(),
        grant: [0; 3],
        method: String::new(),
        floor10: false,
        memo: String::new(),
        tab: "bank".into(),
        sample: false,
    });
    let title = if new || f.get("name").is_some() { name(f)? } else { p.name.clone() };
    let region = text(f, "region", 120)?.unwrap_or(p.region);
    let org = text(f, "org", 120)?.unwrap_or(p.org);
    let dated = p.start.is_some();
    let (start, end) = (may_clear(f, "start", p.start)?, may_clear(f, "end", p.end)?);
    let year = match f.get("year") {
        // The first start date says the fiscal year when nobody did.
        None => p.year.or_else(|| start.as_ref().filter(|_| !dated).and_then(|d| d[..4].parse().ok())),
        Some(Value::Null) => None,
        Some(v) => Some(v.as_i64().filter(|y| (2000..=2100).contains(y)).ok_or_else(|| refuse_at("year", "error.year", json!({})))?),
    };
    if start.as_ref().zip(end.as_ref()).is_some_and(|(s, e)| e < s) {
        return Err(refuse_at("end", "error.period", json!({})));
    }
    let escrow = f["escrow"].as_bool().unwrap_or(p.escrow);
    let national = one_of(f, "national", &["none", "yes", "unknown"], &p.national)?;
    let contract = one_of(f, "contract", &["subsidy", "consign"], &p.contract)?;
    let grant = given(f, "grant").map(|v| funds(v, "grant")).transpose()?.unwrap_or(p.grant);

    let id = if new { new_id(c, "projects")? } else { p.id };
    if new {
        c.execute("INSERT INTO projects (id, name, rev, opened_at) VALUES (?1, ?2, 0, max(?3, (SELECT coalesce(max(opened_at), 0) + 1 FROM projects)))", (id, &title, plugin_kit::now_ms()))?;
    }
    c.execute(
        "UPDATE projects SET name = ?1, region = ?2, year = ?3, start_date = ?4, end_date = ?5, org = ?6, escrow = ?7, national = ?8, contract = ?9,
            g1 = ?10, g2 = ?11, g3 = ?12, rev = rev + 1 WHERE id = ?13",
        (&title, region, year, start, end, org, escrow, national, contract, grant[0], grant[1], grant[2], id),
    )?;
    set_accounts(c, id, escrow)?;
    if given(a, "categories").is_some() {
        set_categories(c, env, id, list(a, "categories"))?;
    }
    db::bump(c)?;
    Ok(json!({ "ok": true, "id": id }))
}

fn set_accounts(c: &Connection, project: i64, escrow: bool) -> Out<()> {
    let here = db::one(c, "SELECT id FROM accounts WHERE project = ?1 AND kind = 'escrow'", [project], |r| r.get::<_, i64>(0))?;
    match here {
        Some(id) if !escrow => {
            if db::count(c, "SELECT count(*) FROM lines WHERE account = ?1", [id])? > 0 {
                return Err(refuse_at("escrow", "error.escrow_lines", json!({})));
            }
            delete(c, "accounts", id)?;
        }
        None if escrow => {
            c.execute("INSERT INTO accounts (id, project, kind) VALUES (?1, ?2, 'escrow')", (new_id(c, "accounts")?, project))?;
        }
        _ => {}
    }
    if db::count(c, "SELECT count(*) FROM accounts WHERE project = ?1 AND kind = 'own'", [project])? == 0 {
        c.execute("INSERT INTO accounts (id, project, kind) VALUES (?1, ?2, 'own')", (new_id(c, "accounts")?, project))?;
    }
    Ok(())
}

/// Makes the categories what the list says, in its order.
fn set_categories(c: &Connection, env: &Env, project: i64, to: &[Value]) -> Out<()> {
    if to.len() > CATEGORIES {
        return Err(bad("categories"));
    }
    let here = store::categories(c, project)?;
    let (mut names, mut stay) = (HashSet::new(), HashSet::new());
    for (pos, k) in to.iter().enumerate() {
        let title = name(k)?;
        if !names.insert(title.to_lowercase()) {
            return Err(refuse_at("name", "error.same_name", json!({})));
        }
        let budget = funds(&k["budget"], "budget")?;
        let Some(id) = given(k, "id").map(|_| int(k, "id")).transpose()? else {
            let id = new_id(c, "categories")?;
            c.execute("INSERT INTO categories (id, project, name, pos, b1, b2, b3) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", (id, project, title, pos as i64, budget[0], budget[1], budget[2]))?;
            continue;
        };
        let Some(old) = here.iter().find(|x| x.id == id && given(k, "rev").is_none_or(|r| r.as_i64() == Some(x.rev))) else {
            return Err(conflict(now(c, env, project)?));
        };
        stay.insert(id);
        let bump = i64::from(old.name != title || old.budget != budget);
        c.execute("UPDATE categories SET name = ?1, pos = ?2, b1 = ?3, b2 = ?4, b3 = ?5, rev = rev + ?6 WHERE id = ?7", (title, pos as i64, budget[0], budget[1], budget[2], bump, id))?;
    }
    for old in here.iter().filter(|x| !stay.contains(&x.id)) {
        let n = db::count(c, "SELECT count(*) FROM spendings WHERE category = ?1", [old.id])?;
        if n > 0 {
            return Err(refuse_at("categories", "error.category_used", json!({ "n": n })));
        }
        c.execute("DELETE FROM reasons WHERE category = ?1", [old.id])?;
        delete(c, "categories", old.id)?;
    }
    Ok(())
}

pub fn delete_category(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let id = int(a, "id")?;
    let project = db::one(c, "SELECT project FROM categories WHERE id = ?1", [id], |r| r.get::<_, i64>(0))?.ok_or_else(gone)?;
    let all = store::categories(c, project)?;
    let old = all.iter().find(|x| x.id == id).ok_or_else(gone)?;
    if a["rev"].as_i64() != Some(old.rev) {
        let b = Book::load(c, project)?;
        return Err(conflict(category_rows(&b).into_iter().find(|x| x["id"] == id).unwrap_or(Value::Null)));
    }
    let spendings = db::all(c, "SELECT id FROM spendings WHERE category = ?1 ORDER BY id", [id], |r| r.get::<_, i64>(0))?;
    let to = a["move_to"].as_i64();
    if !spendings.is_empty() && !to.is_some_and(|t| t != id && all.iter().any(|x| x.id == t)) {
        return Err(refuse_at("move_to", "error.category_used", json!({ "n": spendings.len() })));
    }
    let mut keep = Keep::new(c, Some(project));
    for n in spendings {
        keep.touch("spendings", n)?;
        c.execute("UPDATE spendings SET category = ?1 WHERE id = ?2", (to, n))?;
    }
    for n in db::all(c, "SELECT rowid FROM reasons WHERE category = ?1", [id], |r| r.get::<_, i64>(0))? {
        keep.delete("reasons", n)?;
    }
    keep.delete("categories", id)?;
    // An open form with the old list of categories would otherwise put it back.
    c.execute("UPDATE projects SET rev = rev + 1 WHERE id = ?1", [project])?;
    db::bump(c)?;
    Ok(json!({ "ok": true, "undo": keep.done()? }))
}

/// Everything of one project, and what could bring it back.
pub fn wipe(c: &Connection, id: i64) -> Out<()> {
    store::project(c, id)?;
    for sql in [
        "DELETE FROM cancels WHERE spending IN (SELECT id FROM spendings WHERE project = ?1)",
        "DELETE FROM reasons WHERE category IN (SELECT id FROM categories WHERE project = ?1)",
    ] {
        c.execute(sql, [id])?;
    }
    for (table, of) in [("spendings", "project = ?1"), ("lines", "account IN (SELECT id FROM accounts WHERE project = ?1)"), ("returns", "project = ?1"), ("categories", "project = ?1"), ("accounts", "project = ?1"), ("projects", "id = ?1")] {
        // The last id goes through `delete`, which keeps it from being given away again.
        if let Some(last) = db::one(c, &format!("SELECT max(rowid) FROM {table} WHERE {of}"), [id], |r| r.get::<_, Option<i64>>(0))?.flatten() {
            c.execute(&format!("DELETE FROM {table} WHERE {of} AND rowid <> ?2"), [id, last])?;
            delete(c, table, last)?;
        }
    }
    c.execute("DELETE FROM undo WHERE project = ?1", [id])?;
    db::bump(c)
        .map_err(Into::into)
}

pub fn remove(c: &Connection, _: &Env, a: &Value) -> Rpc {
    wipe(c, int(a, "id")?)?;
    Ok(json!({ "ok": true }))
}

/// How much goes with a project: bank lines, spendings and reasons.
pub fn size(c: &Connection, id: i64) -> Out<[i64; 3]> {
    Ok([
        db::count(c, "SELECT count(*) FROM lines l JOIN accounts a ON a.id = l.account WHERE a.project = ?1", [id])?,
        db::count(c, "SELECT count(*) FROM spendings WHERE project = ?1", [id])?,
        db::count(c, "SELECT count(*) FROM reasons r JOIN categories k ON k.id = r.category WHERE k.project = ?1 AND r.text <> ''", [id])?,
    ])
}

/// Divides an amount for the screen. `why` is the key of a text when it cannot be done.
pub fn split(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let p = store::project(c, int(a, "project")?)?;
    let amount = a["amount"].as_i64().filter(|n| n.abs() <= money::MOST * 10).ok_or_else(|| bad("amount"))?;
    let (parts, why) = match a["by"].as_str() {
        Some("budget") => {
            let all = store::categories(c, p.id)?;
            let by = a["category"].as_i64().and_then(|id| all.iter().find(|k| k.id == id)).map_or(p.grant, |k| weights(&p, k));
            (money::by_weight(amount, by), "error.no_rate")
        }
        Some("grant") => (money::by_percent(amount, p.grant), "return.no_grant"),
        Some("escrow") => (money::by_subsidy(amount, p.grant), "return.no_grant"),
        _ => return Err(bad("by")),
    };
    let why = if amount < 0 { "return.negative" } else { why };
    Ok(match parts {
        Some(x) => json!({ "amount": x }),
        None => json!({ "amount": null, "why": why }),
    })
}

/// One category at a time, for the assistant. The rest of the list stays as it is.
pub fn edit_category(c: &Connection, env: &Env, action: &str, a: &Value) -> Rpc {
    let project = match action {
        "change" => db::one(c, "SELECT project FROM categories WHERE id = ?1", [int(a, "category")?], |r| r.get(0))?.ok_or_else(gone)?,
        _ => int(a, "project")?,
    };
    let p = store::project(c, project)?;
    let mut all: Vec<Value> = store::categories(c, project)?.iter().map(|k| json!({ "id": k.id, "rev": k.rev, "name": k.name, "budget": k.budget })).collect();
    match action {
        "add" => all.push(json!({ "name": a["name"], "budget": given(a, "budget").cloned().unwrap_or(json!([0, 0, 0])) })),
        "change" => {
            let k = all.iter_mut().find(|k| k["id"] == a["category"]).ok_or_else(gone)?;
            if k["rev"] != a["rev"] {
                return Err(conflict(k.clone()));
            }
            for field in ["name", "budget"] {
                if let Some(v) = given(a, field) {
                    k[field] = v.clone();
                }
            }
        }
        _ => {
            let order: Vec<i64> = list(a, "categories").iter().filter_map(Value::as_i64).collect();
            let mut same: Vec<i64> = order.clone();
            let mut here: Vec<i64> = all.iter().filter_map(|k| k["id"].as_i64()).collect();
            same.sort_unstable();
            here.sort_unstable();
            if same != here {
                return Err(refuse("error.no_category", json!({})));
            }
            all.sort_by_key(|k| order.iter().position(|id| k["id"] == *id));
        }
    }
    save(c, env, &json!({ "id": project, "rev": p.rev, "fields": {}, "categories": all }))?;
    let b = Book::load(c, project)?;
    Ok(json!({ "ok": true, "categories": category_rows(&b) }))
}
