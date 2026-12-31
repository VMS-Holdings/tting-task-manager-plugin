//! Does the bank agree with the settlement, what goes back, and what is still to look at.
use crate::lines;
use crate::money::{self, A, Own, percents, rounded, sum};
use crate::project;
use crate::store::{self, Book, bad, conflict, funds, given, gone, int, refuse_at, text, won};
use crate::undo::{Keep, new_id};
use plugin_kit::Env;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

pub const RETURNS: [&str; 4] = ["interest_escrow", "interest_own", "income", "vat"];
/// Rows shown of one group of the difference. Its amount counts them all.
const ROWS: usize = 500;
/// The model leaves this where a person has to fill something in.
pub const TO_FILL: &str = "[확인";

// ---------- money to divide and give back ----------

pub struct Return {
    pub kind: &'static str,
    pub id: Option<i64>,
    pub rev: i64,
    /// What the person typed.
    pub typed: Option<i64>,
    pub lines_sum: i64,
    /// None: somebody has to divide it.
    pub split: Option<A>,
    pub kept: A,
    pub by_hand: bool,
    pub stale: bool,
    pub reason: String,
    pub reinvested: bool,
    pub ratio: Option<A>,
}

impl Return {
    pub fn amount(&self) -> i64 {
        self.typed.unwrap_or(self.lines_sum)
    }

    fn json(&self) -> Value {
        let mut out = json!({ "kind": self.kind, "exists": self.id.is_some(), "amount": self.amount(), "from_lines": self.typed.is_none(), "lines_sum": self.lines_sum,
            "split": self.split, "by_hand": self.by_hand, "stale": self.stale.then(|| json!({ "from": sum(&self.kept), "to": self.amount() })),
            "negative": self.amount() < 0, "reason": self.reason, "reinvested": self.reinvested, "ratio": self.ratio });
        if let Some(id) = self.id {
            out["id"] = json!(id);
            out["rev"] = json!(self.rev);
        }
        out
    }
}

fn divided(kind: &str, amount: i64, grant: A) -> Option<A> {
    if amount == 0 {
        Some([0; 3])
    } else if kind == "interest_escrow" {
        money::by_subsidy(amount, grant)
    } else {
        money::by_percent(amount, grant)
    }
}

pub fn returns(c: &Connection, b: &Book) -> Out<Vec<Return>> {
    type Row = (i64, i64, Option<i64>, String, bool, A, bool);
    let read = |r: &plugin_kit::rusqlite::Row| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, [r.get(6)?, r.get(7)?, r.get(8)?], r.get(9)?)));
    let mut kept: HashMap<String, Row> =
        db::all(c, "SELECT kind, id, rev, amount, reason, reinvested, a1, a2, a3, by_hand FROM returns WHERE project = ?1", [b.p.id], read)?.into_iter().collect();
    let account = |kind: &str| b.accounts.iter().find(|a| a.kind == kind).map(|a| a.id);
    let of = |kind: &str, on: Option<i64>| b.lines.iter().filter(|l| l.kind == kind && on.is_none_or(|a| a == l.account)).map(store::Line::net).sum::<i64>();
    let grant = b.p.grant;
    let mut out = vec![];
    for kind in RETURNS.into_iter().filter(|k| *k != "interest_escrow" || b.p.escrow) {
        let lines_sum = match kind {
            "interest_escrow" => of("interest", account("escrow")),
            "interest_own" => of("interest", account("own")),
            _ => of(kind, None),
        };
        let row = kept.remove(kind);
        let ratio = if kind == "interest_escrow" { percents([grant[0], grant[1]]).map(|[a, b]| [a, b, 0]) } else { percents(grant) };
        let (id, rev, typed, reason, reinvested, by, by_hand) = match row {
            Some((id, rev, typed, reason, reinvested, by, by_hand)) => (Some(id), rev, typed, reason, reinvested, by, by_hand),
            None => (None, 0, None, String::new(), false, [0; 3], false),
        };
        let amount = typed.unwrap_or(lines_sum);
        let stale = by_hand && sum(&by) != amount;
        // Money that came in counts only when a person has said how it is divided.
        let split = if amount < 0 || stale || id.is_none() && amount > 0 {
            None
        } else if by_hand {
            Some(by)
        } else {
            divided(kind, amount, grant)
        };
        out.push(Return { kind, id, rev, typed, lines_sum, split, kept: by, by_hand, stale, reason, reinvested, ratio });
    }
    Ok(out)
}

fn find_return(c: &Connection, a: &Value) -> Out<(Book, Return)> {
    let b = Book::load(c, int(a, "project")?)?;
    let kind = s(a, "kind");
    let found = returns(c, &b)?.into_iter().find(|r| r.kind == kind).ok_or_else(|| bad("kind"))?;
    Ok((b, found))
}

pub fn save_return(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let (b, old) = find_return(c, a)?;
    match (old.id, a["rev"].as_i64()) {
        (None, Some(_)) => return Err(gone()),
        (Some(_), rev) if rev != Some(old.rev) => return Err(conflict(old.json())),
        _ => {}
    }
    let typed = given(a, "amount").map(|v| won(v, "amount")).transpose()?;
    let amount = typed.unwrap_or(old.lines_sum);
    if amount < 0 {
        return Err(refuse_at("amount", "return.negative", json!({})));
    }
    let auto = divided(old.kind, amount, b.p.grant);
    let split = match given(a, "split") {
        Some(v) => funds(v, "split")?,
        None => auto.ok_or_else(|| refuse_at("split", "return.no_grant", json!({})))?,
    };
    if old.kind == "interest_escrow" && split[2] != 0 {
        return Err(refuse_at("split", "error.escrow_own", json!({})));
    }
    let off = sum(&split) - amount;
    if off != 0 {
        return Err(refuse_at("split", "error.sum_split", json!({ "amount": off.abs() })));
    }
    let reason = text(a, "reason", 1000)?.unwrap_or(old.reason);
    if old.kind == "income" && amount > 0 && reason.is_empty() {
        return Err(refuse_at("reason", "error.need_reason", json!({})));
    }
    // Only money that was earned can go back into the project.
    let reinvested = old.kind == "income" && a["reinvested"].as_bool().unwrap_or(old.reinvested);
    let by_hand = auto != Some(split);
    let id = match old.id {
        Some(id) => id,
        None => {
            let id = new_id(c, "returns")?;
            c.execute("INSERT INTO returns (id, project, kind, rev) VALUES (?1, ?2, ?3, 0)", (id, b.p.id, old.kind))?;
            id
        }
    };
    let sql = "UPDATE returns SET amount = ?1, reason = ?2, reinvested = ?3, a1 = ?4, a2 = ?5, a3 = ?6, by_hand = ?7, rev = rev + 1 WHERE id = ?8";
    c.execute(sql, (typed, reason, reinvested, split[0], split[1], split[2], by_hand, id))?;
    db::bump(c)?;
    Ok(json!({ "ok": true }))
}

pub fn delete_return(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let (b, old) = find_return(c, a)?;
    let id = old.id.ok_or_else(gone)?;
    if a["rev"].as_i64() != Some(old.rev) {
        return Err(conflict(old.json()));
    }
    let mut keep = Keep::new(c, Some(b.p.id));
    keep.delete("returns", id)?;
    db::bump(c)?;
    Ok(json!({ "ok": true, "undo": keep.done()? }))
}

pub fn set(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let p = store::project(c, int(a, "project")?)?;
    if a["rev"].as_i64() != Some(p.rev) {
        return Err(conflict(project::show(env, &Book::load(c, p.id)?)));
    }
    let method = match given(a, "method") {
        None => p.method,
        Some(m) => m.as_str().filter(|m| ["", "simple", "ratio"].contains(m)).ok_or_else(|| bad("method"))?.to_string(),
    };
    let floor10 = a["floor10"].as_bool().unwrap_or(p.floor10);
    let memo = text(a, "memo", 2000)?.unwrap_or(p.memo);
    c.execute("UPDATE projects SET method = ?1, floor10 = ?2, memo = ?3, rev = rev + 1 WHERE id = ?4", (method, floor10, memo, p.id))?;
    db::bump(c)?;
    Ok(json!({ "ok": true }))
}

// ---------- why something is left ----------

pub struct Reason {
    pub rev: i64,
    pub text: String,
}

impl Reason {
    pub fn asks(&self) -> bool {
        self.text.contains(TO_FILL)
    }
}

/// By category and fund (1 to 3).
pub fn reasons(c: &Connection, project: i64) -> Out<HashMap<(i64, usize), Reason>> {
    let sql = "SELECT r.category, r.fund, r.rev, r.text FROM reasons r JOIN categories k ON k.id = r.category WHERE k.project = ?1";
    let read = |r: &plugin_kit::rusqlite::Row| Ok(((r.get(0)?, r.get::<_, i64>(1)? as usize), Reason { rev: r.get(2)?, text: r.get(3)? }));
    Ok(db::all(c, sql, [project], read)?.into_iter().collect())
}

pub fn save_reason(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let (category, fund) = (int(a, "category")?, int(a, "fund")?);
    if !(1..=3).contains(&fund) {
        return Err(bad("fund"));
    }
    if db::count(c, "SELECT count(*) FROM categories WHERE id = ?1", [category])? == 0 {
        return Err(gone());
    }
    let said = text(a, "text", 1000)?.unwrap_or_default();
    let old: Option<(i64, String)> = db::one(c, "SELECT rev, text FROM reasons WHERE category = ?1 AND fund = ?2", [category, fund], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let (rev, was) = old.unwrap_or_default();
    if a["rev"].as_i64().unwrap_or(0) != rev {
        return Err(conflict(json!({ "category": category, "fund": fund, "rev": rev, "text": was })));
    }
    // An empty one keeps its row, so that its `rev` goes on counting.
    let sql = "INSERT INTO reasons (category, fund, text, rev) VALUES (?1, ?2, ?3, 1) ON CONFLICT (category, fund) DO UPDATE SET text = excluded.text, rev = rev + 1";
    c.execute(sql, (category, fund, said))?;
    db::bump(c)?;
    Ok(json!({ "ok": true, "rev": rev + 1 }))
}

// ---------- the review ----------

struct Group {
    key: &'static str,
    amount: i64,
    rows: Vec<Value>,
    n: usize,
    most: usize,
}

impl Group {
    fn new(key: &'static str, most: usize) -> Self {
        Group { key, amount: 0, rows: vec![], n: 0, most }
    }

    fn put(&mut self, key: String, date: &str, text: &str, amount: i64, kind: &str, act: Option<&str>) {
        if amount == 0 {
            return;
        }
        self.amount += amount;
        self.n += 1;
        if self.rows.len() < self.most {
            self.rows.push(json!({ "key": key, "date": date, "text": text, "amount": amount, "kind": kind, "act": act }));
        }
    }
}

pub struct Review {
    pub bank: Value,
    pub funds: Vec<Value>,
    pub sum: Value,
    pub returns: Vec<Return>,
    pub back: Value,
    pub checks: Vec<Value>,
    own: Value,
    over_funds: Vec<usize>,
}

fn item_key(b: &Book, spending: usize) -> String {
    b.spendings[spending].line.map_or(format!("e{}", b.spendings[spending].id), |l| l.to_string())
}

/// Shows at most `most` rows of each group.
pub fn bank(b: &Book, most: usize) -> Value {
    let mut groups = ["interest", "refund", "unbooked", "other", "unexplained"].map(|key| Group::new(key, most));
    let [interest, refund, unbooked, other, unexplained] = &mut groups;
    let (mut came, mut moved) = (0, 0);
    for l in &b.lines {
        let (key, net, text) = (l.id.to_string(), l.net(), if l.memo.is_empty() { &l.party } else { &l.memo });
        moved += net;
        match l.kind.as_str() {
            "grant" | "own" => came += net,
            "spend" => unbooked.put(key, &l.date, text, -lines::open_amount(b, l), "spend", Some("book")),
            "interest" => interest.put(key, &l.date, text, net, "interest", None),
            "refund" => refund.put(key, &l.date, text, lines::open_amount(b, l), "refund", Some("link")),
            "vat" => refund.put(key, &l.date, text, net, "vat", None),
            // Still undecided, but shown where the money will go once somebody says what was refunded.
            "none" if l.guessed() == "refund" => refund.put(key, &l.date, text, net, "refund", Some("link")),
            "none" => unbooked.put(key, &l.date, text, net, "none", (net < 0).then_some("book")),
            kind => other.put(key, &l.date, text, net, kind, None),
        }
    }
    for (n, x) in b.spendings.iter().enumerate().filter(|(_, x)| x.line.is_none()) {
        unbooked.put(item_key(b, n), &x.date, &x.text, sum(&x.amount), "spend", None);
    }
    for k in b.cancels.iter().filter(|k| k.line.is_none()) {
        if let Some(n) = b.spending(k.spending) {
            refund.put(item_key(b, n), &k.date, &b.spendings[n].text, -sum(&k.amount), "refund", None);
        }
    }
    let opening: i64 = b.standing.values().map(|s| s.opening).sum();
    other.amount += opening;

    let silent = |a: &store::Account| a.typed.is_none() && b.standing.get(&a.id).is_none_or(|s| s.lines == 0);
    let balances: Option<Vec<i64>> = b.accounts.iter().map(|a| b.balance(a)).collect();
    let missing = if b.lines.is_empty() {
        Some("lines")
    } else if b.p.escrow && b.accounts.iter().any(silent) {
        Some("escrow")
    } else if balances.is_none() {
        Some("balance")
    } else {
        None
    };
    let balance = balances.map(|x| sum(&x));
    let settle = came - sum(&b.total_spent());
    let diff = balance.filter(|_| missing.is_none()).map(|x| x - settle);
    if let (Some(x), None) = (balance, missing) {
        unexplained.amount = x - opening - moved;
    }
    let interest = groups[0].amount;
    let solved = (diff.is_some() && groups[1..].iter().all(|g| g.amount == 0)).then_some(if interest == 0 { "even" } else { "interest" });
    let gap = b.gaps.iter().zip(&b.lines).find_map(|(g, l)| g.map(|x| json!({ "key": l.id.to_string(), "date": l.date, "amount": x })));
    let groups: Vec<Value> = groups.into_iter().map(|g| json!({ "key": g.key, "amount": g.amount, "more": g.n - g.rows.len(), "rows": g.rows })).collect();
    json!({ "balance": balance, "opening": opening, "settle": settle, "diff": diff, "missing": missing, "solved": solved, "groups": groups, "gap": gap })
}

impl Review {
    pub fn of(c: &Connection, b: &Book) -> Out<Review> {
        let (grant, spent) = (b.p.grant, b.total_spent());
        let denied = b.spendings.iter().fold([0; 3], |a, x| money::add(a, x.denied));
        let returns = returns(c, b)?;
        let reasons = reasons(c, b.p.id)?;
        let bank = bank(b, ROWS);

        let (gp, sp) = (percents(grant), percents(spent));
        let funds = (0..3).map(|n| json!({ "grant": grant[n], "ratio": gp.map(|p| p[n]), "spent": spent[n], "spent_ratio": sp.map(|p| p[n]), "left": grant[n] - spent[n] })).collect();
        let whole = json!({ "grant": sum(&grant), "ratio": gp.map(|_| 100), "spent": sum(&spent), "spent_ratio": sp.map(|_| 100), "left": sum(&grant) - sum(&spent) });

        let own = money::own_share(grant, spent);
        let (state, need) = match own {
            Own::None => ("none", 0),
            Own::Ok => ("ok", 0),
            Own::Short(n) => ("short", n),
            Own::RoundedSame(n) => ("rounded_same", n),
        };
        let mut keys: Vec<String> = vec![];
        if state == "short" {
            keys = (0..b.spendings.len()).filter(|n| b.net(*n)[0] + b.net(*n)[1] > 0).map(|n| item_key(b, n)).collect();
            keys.dedup();
        }

        let (simple, ratio) = (money::back_simple(grant, spent, denied), money::back_ratio(grant, spent, denied));
        let suggested = if ratio.total() > simple.total() { "ratio" } else { "simple" };
        let method = if b.p.method.is_empty() { suggested } else { &b.p.method };
        let by = if method == "ratio" { ratio } else { simple };
        let part = |kinds: &[&str]| -> Option<[i64; 2]> {
            let of = returns.iter().filter(|r| kinds.contains(&r.kind) && !r.reinvested).map(|r| r.split).collect::<Option<Vec<A>>>()?;
            Some(of.iter().fold([0; 2], |a, x| [a[0] + x[0], a[1] + x[1]]))
        };
        let interest = part(&["interest_escrow", "interest_own"]).map(|x| if b.p.floor10 { x.map(money::cut_to_ten) } else { x });
        let rows = [("rest", Some(by.rest)), ("denied", Some(by.denied)), ("interest", interest), ("income", part(&["income"])), ("vat", part(&["vat"]))];
        let total = rows.iter().map(|r| r.1).collect::<Option<Vec<_>>>().map(|all| all.iter().fold([0; 2], |a, x| [a[0] + x[0], a[1] + x[1]]));
        let returned: i64 = b.lines.iter().filter(|l| l.kind == "giveback").map(|l| l.money_out).sum();
        let own_part: i64 = returns.iter().filter(|r| !r.reinvested).filter_map(|r| r.split).map(|x| x[2]).sum();
        let back = json!({ "simple": { "total": simple.total() }, "ratio": { "total": ratio.total() }, "method": method, "suggested": suggested, "chosen": !b.p.method.is_empty(),
            "rows": rows.iter().map(|(key, amount)| json!({ "key": key, "amount": amount })).collect::<Vec<_>>(), "total": total, "sum": total.map(|t| t[0] + t[1]),
            "returned": returned, "left": total.map(|t| t[0] + t[1] - returned), "own_part": own_part, "audit": money::may_need_audit(grant) });

        let checks = checks(b, &bank, state, &returns, &reasons);
        Ok(Review { bank, funds, sum: whole, returns, back, checks, own: json!({ "state": state, "need": need, "keys": keys }), over_funds: (1..4).filter(|n| spent[n - 1] > grant[n - 1]).collect() })
    }

    pub fn json(&self, b: &Book) -> Value {
        let budget = b.categories.iter().fold([0; 3], |a, k| money::add(a, k.budget));
        let spent = b.spent.iter().fold([0; 3], |a, x| money::add(a, *x));
        json!({ "bank": self.bank, "funds": self.funds, "sum": self.sum, "own": self.own, "over_funds": self.over_funds, "categories": project::category_rows(b),
            "category_sum": { "budget": budget, "spent": spent, "left": money::sub(budget, spent) }, "returns": self.returns.iter().map(Return::json).collect::<Vec<_>>(),
            "back": self.back, "checks": self.checks, "floor10": b.p.floor10, "memo": b.p.memo, "rev": b.p.rev })
    }
}

fn checks(b: &Book, bank: &Value, own: &str, returns: &[Return], reasons: &HashMap<(i64, usize), Reason>) -> Vec<Value> {
    let mut out = vec![];
    let mut put = |yes: bool, key: &str, n: Option<usize>, amount: Option<i64>, to: Value| {
        if yes {
            let mut x = json!({ "key": format!("check.{key}"), "to": to });
            if let Some(n) = n {
                x["n"] = json!(n);
            }
            if let Some(a) = amount {
                x["amount"] = json!(a);
            }
            out.push(x);
        }
    };
    let open = |kind: &str| b.lines.iter().filter(|l| l.kind == kind && lines::open_amount(b, l) > 0).map(|l| l.id.to_string()).collect::<Vec<_>>();
    let todo = b.lines.iter().filter(|l| l.kind == "none").count();
    put(todo > 0, "kind", Some(todo), None, json!({ "tab": "bank", "show": "todo" }));
    for (kind, key) in [("spend", "category"), ("refund", "refund")] {
        let keys = open(kind);
        put(!keys.is_empty(), key, Some(keys.len()), None, json!({ "tab": "bank", "only": keys }));
    }
    let unpaid = b.spendings.iter().filter(|x| x.line.is_none()).count();
    put(unpaid > 0, "unpaid", Some(unpaid), None, json!({ "tab": "bank", "show": "unpaid" }));
    let unexplained = bank["groups"][4]["amount"].as_i64().unwrap_or(0);
    put(unexplained != 0, "unexplained", None, Some(unexplained), json!({ "tab": "review", "section": "bank" }));
    put(own == "short", "own", None, None, json!({ "tab": "review", "section": "funds" }));
    let over = (0..b.categories.len()).filter(|k| b.over(*k) > 0).count();
    put(over > 0, "over", Some(over), None, json!({ "tab": "review", "section": "categories" }));
    let came = |kind: &str| b.lines.iter().filter(|l| l.kind == kind).map(|l| l.money_in).sum::<i64>();
    for (kind, key, planned) in [("grant", "grant_in", b.p.grant[0] + b.p.grant[1]), ("own", "own_in", b.p.grant[2])] {
        put(came(kind) != planned, key, None, None, json!({ "tab": "project", "section": "grant" }));
    }
    let silent = |k: usize| (0..3).any(|f| b.categories[k].budget[f] > b.spent[k][f] && reasons.get(&(b.categories[k].id, f + 1)).is_none_or(|r| r.text.is_empty() || r.asks()));
    let why = (0..b.categories.len()).filter(|k| silent(*k)).count();
    put(why > 0, "reason", Some(why), None, json!({ "tab": "report", "section": "reasons" }));
    let split = returns.iter().filter(|r| r.split.is_none()).count();
    put(split > 0, "split", Some(split), None, json!({ "tab": "review", "section": "returns" }));
    put(b.p.national == "unknown", "national", None, None, json!({ "tab": "project", "section": "basic" }));
    out
}

pub fn read(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let b = Book::load(c, int(a, "project")?)?;
    Ok(Review::of(c, &b)?.json(&b))
}

pub fn widget(c: &Connection, _: &Env, _: &Value) -> Rpc {
    let Some(id) = store::last_opened(c)? else {
        return Ok(json!({ "project": null, "left": null, "due": null, "checks": [], "n": 0 }));
    };
    let b = Book::load(c, id)?;
    let r = Review::of(c, &b)?;
    Ok(json!({ "project": { "name": b.p.name }, "left": r.back["left"], "due": project::due(&b.p).map(|d| d.to_string()), "n": r.checks.len(), "checks": r.checks }))
}

/// One reason for each fund and category in which something is left, for the assistant.
pub fn all_reasons(c: &Connection, project: i64) -> Rpc {
    let b = Book::load(c, project)?;
    let kept = reasons(c, project)?;
    let mut out = vec![];
    for (k, x) in b.categories.iter().enumerate() {
        for f in 0..3 {
            let (left, r) = (x.budget[f] - b.spent[k][f], kept.get(&(x.id, f + 1)));
            if left != 0 || r.is_some_and(|r| !r.text.is_empty()) {
                out.push(json!({ "category": x.id, "name": x.name, "fund": f + 1, "budget": x.budget[f], "spent": b.spent[k][f], "left": left,
                    "text": r.map_or("", |r| &r.text), "rev": r.map_or(0, |r| r.rev), "to_fill": r.is_some_and(Reason::asks) }));
            }
        }
    }
    Ok(json!({ "reasons": out }))
}

/// `part / whole` as it stands in a table: `92.0%`, empty when there is nothing to divide by.
pub fn tenths(part: i64, whole: i64) -> Value {
    rounded(part, whole, 1000).map_or(Value::Null, |n| json!(format!("{}{}.{}%", if n < 0 { "-" } else { "" }, n.abs() / 10, n.abs() % 10)))
}
