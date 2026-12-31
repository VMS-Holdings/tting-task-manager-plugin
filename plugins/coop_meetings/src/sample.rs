//! Two made-up meetings to look around in: a general meeting whose records clash, and a board meeting that is signed.
use crate::meetings::wipe;
use crate::rules::Rules;
use crate::sign;
use crate::store::{self, insert, maybe, sql, yes};
use crate::util::Ctx;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::rusqlite::Connection;
use plugin_kit::rusqlite::types::Value as Sql;
use plugin_kit::serde_json::{Value, json};

struct Names(Vec<String>);

impl Names {
    fn at(&self, i: usize) -> &str {
        self.0.get(i).map_or("", String::as_str)
    }
}

fn some(s: &str) -> Sql {
    maybe(&Some(s.to_string()))
}

fn meeting(c: &Connection, kind: &str, name: &str, when: [&str; 4], place: &str, chair: &str, clerk: &str) -> Out<i64> {
    let [date, time, base, notice] = when;
    insert(
        c,
        "meetings",
        &[
            ("kind", sql(kind)),
            ("name", sql(name)),
            ("date", some(date)),
            ("time", some(time)),
            ("base_date", some(base)),
            ("notice_date", some(notice)),
            ("place", sql(place)),
            ("chair", sql(chair)),
            ("clerk", sql(clerk)),
            ("rules", sql(&Rules::default().json().to_string())),
            ("sample", yes(true)),
        ],
    )
}

struct Seat<'a> {
    meeting: i64,
    at: usize,
    name: &'a str,
    rep: &'a str,
    group: bool,
    joined: &'a str,
    role: &'a str,
}

fn member(c: &Connection, s: Seat) -> Out<i64> {
    let kind = if s.group { "group" } else { "person" };
    let no = format!("{:03}", s.at + 1);
    insert(c, "members", &[("meeting", Sql::Integer(s.meeting)), ("no", sql(&no)), ("name", sql(s.name)), ("kind", sql(kind)), ("rep", sql(s.rep)), ("joined", some(s.joined)), ("role", sql(s.role))])
}

fn attend(c: &Connection, of: i64, name: &str, how: &str) -> Out<()> {
    insert(c, "attends", &[("meeting", Sql::Integer(of)), ("name", sql(name)), ("how", sql(how))]).map(|_| ())
}

fn joined(i: usize) -> String {
    format!("{}-{:02}-{:02}", 2018 + i % 6, 1 + i % 9, 10 + i % 9)
}

fn regular(ctx: &Ctx, c: &Connection) -> Out<i64> {
    let (names, helpers) = (Names(ctx.list("sample.members")), Names(ctx.list("sample.helpers")));
    let of = meeting(c, "regular", &ctx.say("sample.regular"), ["2026-03-21", "14:00", "2026-03-01", "2026-03-10"], &ctx.say("sample.hall"), names.at(0), "")?;
    let mut ids = vec![];
    for i in 0..13 {
        let day = if i == 12 { "2026-03-10".to_string() } else { joined(i) };
        let rep = if i == 11 { ctx.say("sample.group_rep") } else { String::new() };
        ids.push(member(c, Seat { meeting: of, at: i, name: names.at(i), rep: &rep, group: i == 11, joined: &day, role: "" })?);
    }
    for i in [0, 1, 2, 3, 5, 12] {
        attend(c, of, names.at(i), "direct")?;
    }
    for i in 0..2 {
        attend(c, of, helpers.at(i), "proxy")?;
    }
    let papers = [
        (1, names.at(2), "member", true),
        (6, names.at(0), "member", true),
        (7, names.at(0), "member", true),
        (8, helpers.at(0), "family", true),
        (9, helpers.at(1), "unknown", true),
        (10, names.at(2), "member", false),
        (11, names.at(5), "member", true),
    ];
    for (who, holder, relation, paper) in papers {
        let no = format!("{:03}", who + 1);
        let cols = [("principal", sql(names.at(who))), ("principal_no", sql(&no)), ("holder", sql(holder)), ("relation", sql(relation)), ("paper", yes(paper)), ("given_date", some("2026-03-20")), ("given_time", some("10:00")), ("meeting", Sql::Integer(of))];
        insert(c, "proxies", &cols)?;
    }
    let titles = Names(ctx.list("sample.items"));
    let votes = [None, Some((8, 1, 0)), Some((6, 2, 1)), Some((4, 4, 1)), Some((5, 3, 0))];
    for (i, vote) in votes.into_iter().enumerate() {
        let attach = match i {
            0 => json!([{ "kind": "named", "name": ctx.say("sample.last_minutes") }]),
            1 => json!([{ "kind": "accounts" }]),
            _ => json!([]),
        };
        let mut cols = vec![
            ("meeting", Sql::Integer(of)),
            ("pos", Sql::Integer(i as i64 + 1)),
            ("title", sql(titles.at(i))),
            ("kind", sql(if vote.is_some() { "vote" } else { "report" })),
            ("rule", sql(&json!({ "as": if i == 2 { "special" } else { "ordinary" } }).to_string())),
            ("attach", sql(&attach.to_string())),
        ];
        if let Some((y, n, a)) = vote {
            cols.extend([("yes", Sql::Integer(y)), ("no", Sql::Integer(n)), ("abstain", Sql::Integer(a))]);
        }
        if i == 1 {
            cols.push(("memo", sql(&ctx.say("sample.memo"))));
        }
        if i == 4 {
            cols.extend([("excluded", sql(&json!([ids[5]]).to_string())), ("excluded_why", sql(&ctx.say("sample.why")))]);
        }
        insert(c, "items", &cols)?;
    }
    let lines = Names(ctx.list("sample.accounts"));
    let amounts = [(Some(4_800_000), 4_800_000), (Some(12_600_000), 12_600_000), (Some(9_000_000), 9_000_000), (Some(2_400_000), 2_400_000), (Some(1_200_000), 1_150_000), (None, 360_000)];
    for (i, (before, after)) in amounts.into_iter().enumerate() {
        for (side, amount) in [("before", before), ("after", Some(after))] {
            if let Some(n) = amount {
                let cols = [("meeting", Sql::Integer(of)), ("side", sql(side)), ("pos", Sql::Integer(i as i64 + 1)), ("section", sql(lines.at(i * 2))), ("item", sql(lines.at(i * 2 + 1))), ("amount", Sql::Integer(n))];
                insert(c, "accounts", &cols)?;
            }
        }
    }
    Ok(of)
}

fn board(ctx: &Ctx, c: &Connection) -> Out<()> {
    let names = Names(ctx.list("sample.directors"));
    let of = meeting(c, "board", &ctx.say("sample.board"), ["2026-02-20", "10:00", "2026-02-20", "2026-02-10"], &ctx.say("sample.office"), names.at(0), names.at(1))?;
    let roles = ["chair", "director", "director", "director", "director", "auditor"];
    for (i, role) in roles.into_iter().enumerate() {
        member(c, Seat { meeting: of, at: i, name: names.at(i), rep: "", group: false, joined: &joined(i), role })?;
    }
    for i in [0, 1, 2, 5] {
        attend(c, of, names.at(i), "direct")?;
    }
    let vote = [("yes", Sql::Integer(2)), ("no", Sql::Integer(1)), ("abstain", Sql::Integer(0))];
    let mut cols = vec![("meeting", Sql::Integer(of)), ("pos", Sql::Integer(1)), ("title", sql(&ctx.say("sample.board_item"))), ("kind", sql("vote")), ("rule", sql(r#"{"as":"ordinary"}"#)), ("memo", sql(&ctx.say("sample.board_memo")))];
    cols.extend(vote);
    let item = insert(c, "items", &cols)?;
    for key in [format!("item:{item}:intro"), "close".into()] {
        insert(c, "paragraphs", &[("meeting", Sql::Integer(of)), ("key", sql(&key)), ("skip", yes(true))])?;
    }
    for kind in ["quorum", "sign"] {
        sign::confirm(ctx, c, &json!({ "meeting": of, "kind": kind, "by": names.at(0) }))?;
    }
    sign::finalize(ctx, c, &json!({ "meeting": of, "failed": false }))?;
    for s in store::signers(c, of)? {
        sign::mark(ctx, c, &json!({ "meeting": of, "id": s.id, "on": true, "date": "2026-02-20" }))?;
    }
    Ok(())
}

fn there(c: &Connection) -> Out<Option<i64>> {
    Ok(db::one(c, "SELECT id FROM meetings WHERE sample = 1 ORDER BY kind <> 'regular', id LIMIT 1", [], |r| r.get(0))?)
}

pub fn load(ctx: &Ctx, c: &Connection) -> Rpc {
    if let Some(of) = there(c)? {
        return Ok(json!({ "added": false, "id": of }));
    }
    board(ctx, c)?;
    let of = regular(ctx, c)?;
    db::bump(c)?;
    Ok(json!({ "added": true, "id": of }))
}

pub fn clear(c: &Connection) -> Rpc {
    let all = db::all(c, "SELECT id FROM meetings WHERE sample = 1", [], |r| r.get::<_, i64>(0))?;
    for of in &all {
        wipe(c, *of)?;
    }
    db::bump(c)?;
    Ok::<Value, _>(json!({ "n": all.len() }))
}
