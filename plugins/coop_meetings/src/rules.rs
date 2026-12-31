//! What the articles of the co-op say about quorum, votes, proxies and signatures, and how many a rule asks for.
use crate::store::{Meeting, put_coop};
use crate::util::{Ctx, long, over, text};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};

/// The key of `settings` the co-op's own values are under.
pub const COOP: &str = "coop";
pub const KEYS: [&str; 12] =
    ["quorum", "ordinary", "special", "board_quorum", "board_vote", "proxy_kinds", "holder_max", "holder_who", "deadline", "sign_members", "board_sign", "notice_days"];
pub const KINDS: [&str; 4] = ["regular", "special", "delegates", "board"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rule {
    /// `None` is more than half, else `a` of `b` or more.
    pub part: Option<(i64, i64)>,
    /// Of everyone with a vote, not of those present.
    pub all: bool,
}

impl Rule {
    const HALF: Rule = Rule { part: None, all: false };

    /// How many of `n` it takes. None when there is nobody.
    pub fn need(self, n: i64) -> Option<i64> {
        (n > 0).then(|| match self.part {
            None => n / 2 + 1,
            Some((a, b)) => (n * a + b - 1) / b,
        })
    }

    pub fn read(v: &Value) -> Out<Self> {
        let bad = || user("error.rule");
        let part = match v["t"].as_str() {
            Some("majority") => None,
            Some("fraction") => {
                let (a, b) = v["a"].as_i64().zip(v["b"].as_i64()).ok_or_else(bad)?;
                if !(2..=10).contains(&b) || !(1..=b).contains(&a) {
                    return Err(bad());
                }
                Some((a, b))
            }
            _ => return Err(bad()),
        };
        match v["of"].as_str() {
            None if v["of"].is_null() => Ok(Rule { part, all: false }),
            Some("present") => Ok(Rule { part, all: false }),
            Some("all") => Ok(Rule { part, all: true }),
            _ => Err(bad()),
        }
    }

    pub fn json(self, with_of: bool) -> Value {
        let mut out = match self.part {
            None => json!({ "t": "majority" }),
            Some((a, b)) => json!({ "t": "fraction", "a": a, "b": b }),
        };
        if with_of {
            out["of"] = json!(if self.all { "all" } else { "present" });
        }
        out
    }

    /// In words, for a sheet.
    pub fn say(self, ctx: &Ctx) -> String {
        let of = ctx.say(if self.all { "rules.of_all" } else { "rules.of_present" });
        let how = match self.part {
            None => ctx.say("rules.majority"),
            Some((a, b)) => ctx.t("rules.fraction_is", &[("a", a.to_string()), ("b", b.to_string())]),
        };
        format!("{of} {how}")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    pub quorum: Rule,
    pub ordinary: Rule,
    pub special: Rule,
    pub board_quorum: Rule,
    pub board_vote: Rule,
    pub proxy_kinds: Vec<&'static str>,
    pub holder_max: i64,
    pub by_member: bool,
    pub by_family: bool,
    pub deadline: &'static str,
    pub sign_members: i64,
    pub sign_all: bool,
    pub notice_days: i64,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            quorum: Rule::HALF,
            ordinary: Rule::HALF,
            special: Rule { part: Some((2, 3)), all: false },
            board_quorum: Rule::HALF,
            board_vote: Rule::HALF,
            proxy_kinds: vec!["regular", "special"],
            holder_max: 1,
            by_member: true,
            by_family: true,
            deadline: "before_start",
            sign_members: 3,
            sign_all: true,
            notice_days: 7,
        }
    }
}

impl Rules {
    pub fn json(&self) -> Value {
        let who: Vec<&str> = [("member", self.by_member), ("family", self.by_family)].iter().filter(|w| w.1).map(|w| w.0).collect();
        json!({ "quorum": self.quorum.json(false), "ordinary": self.ordinary.json(true), "special": self.special.json(true),
            "board_quorum": self.board_quorum.json(false), "board_vote": self.board_vote.json(true), "proxy_kinds": self.proxy_kinds,
            "holder_max": self.holder_max, "holder_who": who, "deadline": self.deadline, "sign_members": self.sign_members,
            "board_sign": if self.sign_all { "all" } else { "picked" }, "notice_days": self.notice_days })
    }

    /// `v` over `self`: a value that is not named stays.
    pub fn with(&self, v: &Value) -> Out<Self> {
        if !v.is_object() {
            return Err(user("error.rule"));
        }
        let v = over(&self.json(), v);
        let bad = || user("error.rule");
        let number = |key: &str, low: i64, high: i64| v[key].as_i64().filter(|n| (low..=high).contains(n)).ok_or_else(bad);
        let words = |key: &str, all: &[&'static str]| -> Out<Vec<&'static str>> {
            let given = v[key].as_array().ok_or_else(bad)?;
            given.iter().map(|g| all.iter().find(|a| g == **a).copied().ok_or_else(bad)).collect::<Out<Vec<_>>>().map(|got| all.iter().filter(|a| got.contains(a)).copied().collect())
        };
        let word = |key: &str, all: &[&'static str]| all.iter().find(|a| v[key] == **a).copied().ok_or_else(bad);
        let half = |key: &str| Rule::read(&v[key]).map(|r| Rule { all: false, ..r });
        let who = words("holder_who", &["member", "family"])?;
        Ok(Rules {
            quorum: half("quorum")?,
            ordinary: Rule::read(&v["ordinary"])?,
            special: Rule::read(&v["special"])?,
            board_quorum: half("board_quorum")?,
            board_vote: Rule::read(&v["board_vote"])?,
            proxy_kinds: words("proxy_kinds", &KINDS)?,
            holder_max: number("holder_max", 1, 10)?,
            by_member: who.contains(&"member"),
            by_family: who.contains(&"family"),
            deadline: word("deadline", &["before_start", "day_before", "any"])?,
            sign_members: number("sign_members", 0, 20)?,
            sign_all: word("board_sign", &["all", "picked"])? == "all",
            notice_days: number("notice_days", 0, 60)?,
        })
    }

    pub fn quorum_of(&self, board: bool) -> Rule {
        if board { self.board_quorum } else { self.quorum }
    }
}

// ---------- the co-op ----------
pub struct Coop {
    pub name: String,
    pub rules: Rules,
    pub sources: Value,
    pub v: i64,
}

pub fn coop(c: &Connection) -> Out<Coop> {
    let kept = db::setting(c, COOP)?;
    let rules = if kept["rules"].is_object() { Rules::default().with(&kept["rules"])? } else { Rules::default() };
    Ok(Coop { name: kept["name"].as_str().unwrap_or_default().into(), rules, sources: over(&json!({}), &kept["sources"]), v: kept["v"].as_i64().unwrap_or(0) })
}

/// The name that goes into the minutes. The sample has its own.
pub fn coop_name(ctx: &Ctx, c: &Connection, m: &Meeting) -> Out<String> {
    if m.sample { Ok(ctx.say("sample.coop")) } else { Ok(coop(c)?.name) }
}

pub fn get(c: &Connection) -> Rpc {
    let own = coop(c)?;
    let sample = db::count(c, "SELECT count(*) FROM meetings WHERE sample = 1", [])? > 0;
    Ok(json!({ "name": own.name, "rules": own.rules.json(), "sources": own.sources, "v": own.v, "sample": sample }))
}

pub fn save(c: &Connection, args: &Value) -> Rpc {
    let old = coop(c)?;
    if args["v"].as_i64().is_some_and(|v| v != old.v) {
        return Ok(json!({ "conflict": { "now": get(c)? } }));
    }
    let name = if args["name"].is_null() { old.name } else { text(args, "name", 100)? };
    let rules = if args["rules"].is_null() { old.rules } else { old.rules.with(&args["rules"])? };
    let mut sources = Map::new();
    let given = if args["sources"].is_null() { &old.sources } else { &args["sources"] };
    for key in KEYS {
        let one = &given[key];
        let (article, quote) = (text(one, "article", 100)?, long(one, "quote", 1000)?);
        if !(article.is_empty() && quote.is_empty()) {
            sources.insert(key.into(), json!({ "article": article, "quote": quote }));
        }
    }
    put_coop(c, &json!({ "name": name, "rules": rules.json(), "sources": sources, "v": old.v + 1 }))?;
    db::bump(c)?;
    Ok(json!({}))
}

/// What an item of the agenda says about its rule: one of the meeting's, or its own.
pub fn item_rule(v: &Value) -> Out<Value> {
    match v["as"].as_str() {
        None if v.is_null() => Ok(json!({ "as": "ordinary" })),
        Some(which @ ("ordinary" | "special")) => Ok(json!({ "as": which })),
        Some("own") => {
            let mut own = Rule::read(v)?.json(true);
            own["as"] = json!("own");
            Ok(own)
        }
        _ => Err(user("error.rule")),
    }
}

pub fn of_item(kept: &Value, m: &Meeting) -> Rule {
    match kept["as"].as_str() {
        Some("own") => Rule::read(kept).unwrap_or(Rule::HALF),
        Some("special") => m.rules.special,
        _ if m.board() => m.rules.board_vote,
        _ => m.rules.ordinary,
    }
}

/// Whether the meeting is told in time: the days between, and what to say about it.
pub fn notice(m: &Meeting) -> Value {
    let days = m.notice.as_deref().zip(m.date.as_deref()).and_then(|(n, d)| crate::dates::between(n, d));
    let code = match days {
        None => "none",
        Some(n) if n > m.rules.notice_days => "ok",
        Some(n) if n == m.rules.notice_days => "edge",
        Some(_) => "short",
    };
    json!({ "code": code, "days": days })
}
