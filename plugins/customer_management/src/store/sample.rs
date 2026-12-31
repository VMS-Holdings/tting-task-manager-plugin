//! Made-up records to look around with. Their texts are `sample.*` of the locales; their days are counted from today.
use super::calc::DAY;
use super::settings::{self, decimals};
use super::stages::{Stage, stages};
use super::text::money_in;
use super::{How, Res, Work, act_change, addresses, links, moves, object, records, trash};
use crate::cx::{day_of, iso, moment};
use chrono::{Duration, NaiveTime};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};

/// Type and relation.
const COMPANIES: [(&str, &str); 7] = [
    ("prospect", "customer"),
    ("prospect", "opportunity"),
    ("partner", "customer"),
    ("prospect", "opportunity"),
    ("prospect", "opportunity"),
    ("prospect", "qualified"),
    ("partner", "customer"),
];

struct Person {
    company: Option<usize>,
    role: Option<&'static str>,
    lifecycle: &'static str,
    status: &'static str,
}

const fn p(company: Option<usize>, role: Option<&'static str>, lifecycle: &'static str, status: &'static str) -> Person {
    Person { company, role, lifecycle, status }
}

const PEOPLE: [Person; 12] = [
    p(Some(1), Some("decision_maker"), "opportunity", "open_deal"),
    p(Some(0), Some("budget_holder"), "customer", "open_deal"),
    p(Some(3), Some("decision_maker"), "opportunity", "open_deal"),
    p(Some(2), Some("user"), "customer", "open_deal"),
    p(Some(4), Some("decision_maker"), "opportunity", "connected"),
    p(Some(0), Some("influencer"), "customer", "connected"),
    p(Some(5), Some("influencer"), "qualified", "bad_timing"),
    p(None, None, "lead", "attempted"),
    p(Some(6), Some("decision_maker"), "customer", "connected"),
    p(Some(1), Some("budget_holder"), "opportunity", "connected"),
    p(Some(2), Some("influencer"), "customer", "connected"),
    p(Some(3), Some("user"), "opportunity", "connected"),
];

struct Deal {
    company: usize,
    people: &'static [usize],
    /// In won, zero is none.
    amount: i64,
    /// Whole days in each stage it has left.
    stays: &'static [i64],
    /// Days since the last move.
    ago: i64,
    end: &'static str,
    /// Days from today to the planned closing day of an open deal.
    close: i64,
    dtype: &'static str,
    priority: Option<&'static str>,
}

/// The fourth has waited three times as long in its stage as the won ones did.
const DEALS: [Deal; 10] = [
    Deal { company: 0, people: &[5, 1], amount: 18_000_000, stays: &[], ago: 2, end: "open", close: 31, dtype: "existing", priority: Some("high") },
    Deal { company: 4, people: &[4], amount: 0, stays: &[], ago: 4, end: "open", close: 40, dtype: "new", priority: None },
    Deal { company: 3, people: &[2, 11], amount: 12_500_000, stays: &[4], ago: 5, end: "open", close: 16, dtype: "new", priority: Some("medium") },
    Deal { company: 1, people: &[0, 9], amount: 32_000_000, stays: &[5, 7], ago: 18, end: "open", close: 9, dtype: "new", priority: Some("high") },
    Deal {
        company: 0,
        people: &[1, 5],
        amount: 6_200_000,
        stays: &[3, 4, 6],
        ago: 3,
        end: "open",
        close: 20,
        dtype: "existing",
        priority: Some("medium"),
    },
    Deal {
        company: 2,
        people: &[3, 10],
        amount: 24_000_000,
        stays: &[4, 5, 6, 4],
        ago: 3,
        end: "open",
        close: 6,
        dtype: "existing",
        priority: Some("high"),
    },
    Deal { company: 6, people: &[8], amount: 15_800_000, stays: &[5, 6, 6, 4, 3], ago: 12, end: "won", close: 0, dtype: "new", priority: None },
    Deal {
        company: 0,
        people: &[1],
        amount: 3_500_000,
        stays: &[4, 5, 8, 5, 4],
        ago: 20,
        end: "won",
        close: 0,
        dtype: "new",
        priority: Some("medium"),
    },
    Deal { company: 2, people: &[10], amount: 8_400_000, stays: &[6, 7, 7, 3, 5], ago: 5, end: "won", close: 0, dtype: "new", priority: Some("low") },
    Deal { company: 5, people: &[6], amount: 2_700_000, stays: &[5, 6], ago: 9, end: "lost", close: 0, dtype: "new", priority: Some("low") },
];

struct Talk {
    kind: &'static str,
    /// Days from today, and the time of day.
    at: (i64, u32, u32),
    /// Without a deal it is on the people alone.
    deal: Option<usize>,
    people: &'static [usize],
    more: &'static [(&'static str, &'static str)],
}

const fn t(
    kind: &'static str,
    at: (i64, u32, u32),
    deal: Option<usize>,
    people: &'static [usize],
    more: &'static [(&'static str, &'static str)],
) -> Talk {
    Talk { kind, at, deal, people, more }
}

const TALKS: [Talk; 20] = [
    t("call", (-29, 10, 20), Some(3), &[0], &[("outcome", "connected"), ("direction", "in")]),
    t("meeting", (-24, 14, 0), Some(3), &[0], &[("outcome", "completed")]),
    t("message", (-18, 17, 5), Some(3), &[0, 9], &[("direction", "out"), ("channel", "email")]),
    t("call", (-16, 11, 40), Some(3), &[9], &[("outcome", "connected"), ("direction", "in")]),
    t("call", (-2, 10, 10), Some(0), &[5], &[("outcome", "connected"), ("direction", "out")]),
    t("message", (-4, 9, 30), Some(1), &[4], &[("direction", "in"), ("channel", "text")]),
    t("meeting", (-8, 15, 0), Some(2), &[2, 11], &[("outcome", "completed")]),
    t("message", (-3, 16, 20), Some(2), &[11], &[("direction", "out"), ("channel", "chat")]),
    t("call", (-10, 13, 30), Some(4), &[1], &[("outcome", "connected"), ("direction", "in")]),
    t("message", (-3, 11, 15), Some(4), &[1], &[("direction", "in"), ("channel", "email")]),
    t("meeting", (6, 14, 0), Some(4), &[1, 5], &[("outcome", "scheduled")]),
    t("meeting", (-9, 10, 0), Some(5), &[3], &[("outcome", "completed")]),
    t("message", (-3, 14, 45), Some(5), &[10], &[("direction", "out"), ("channel", "email")]),
    t("call", (-14, 16, 0), Some(6), &[8], &[("outcome", "connected"), ("direction", "out")]),
    t("note", (-11, 9, 50), Some(6), &[], &[]),
    t("message", (-21, 10, 35), Some(7), &[1], &[("direction", "in"), ("channel", "email")]),
    t("call", (-6, 15, 20), Some(8), &[10], &[("outcome", "connected"), ("direction", "in")]),
    t("call", (-9, 11, 0), Some(9), &[6], &[("outcome", "connected"), ("direction", "out")]),
    t("note", (-25, 18, 10), None, &[7], &[]),
    t("call", (-12, 14, 30), None, &[7], &[("outcome", "message"), ("direction", "out")]),
];

/// Deal, days from today, time, type, priority, repeats every month.
type Task = (usize, i64, Option<&'static str>, &'static str, Option<&'static str>, bool);
const TASKS: [Task; 5] = [
    (3, -2, None, "email", Some("high"), false),
    (5, 0, None, "call", Some("medium"), false),
    (2, 1, Some("10:00"), "todo", None, false),
    (0, 3, None, "todo", Some("low"), false),
    (8, 8, None, "todo", None, true),
];

/// The sample is written in won; this is what one of each currency stands for.
const WON_PER: [(&str, i64); 6] = [("KRW", 1), ("USD", 1_000), ("JPY", 10), ("CNY", 200), ("EUR", 1_000), ("BRL", 200)];

struct Made<'a> {
    w: &'a Work<'a>,
    stages: Vec<Stage>,
    currency: String,
    owner: Value,
    companies: Vec<i64>,
    people: Vec<i64>,
    deals: Vec<i64>,
}

impl Made<'_> {
    fn text(&self, key: String) -> Value {
        json!(self.w.cx.t(&format!("sample.{key}"), &[]))
    }

    fn worth(&self, won: i64) -> i64 {
        let per = WON_PER.iter().find(|c| c.0 == self.currency).map_or(1, |c| c.1);
        won / per * 10_i64.pow(decimals(&self.currency))
    }

    fn insert(&self, kind: &str, created: i64, cols: Value) -> Out<i64> {
        let mut all: Map<String, Value> = object(&cols);
        all.extend(object(&json!({ "kind": kind, "created_at": created, "sample": true, "owner": self.owner })));
        records::insert(self.w, &all)
    }
}

pub fn load(w: &Work) -> Res<Value> {
    if db::count(w.c, "SELECT count(*) FROM records WHERE sample = 1", [])? > 0 {
        return Ok(json!({ "added": 0 }));
    }
    let mut m = Made {
        w,
        stages: stages(w.c)?,
        currency: settings::currency(w.cx, w.c),
        owner: settings::me(w.c)?,
        companies: vec![],
        people: vec![],
        deals: vec![],
    };
    companies(&mut m)?;
    people(&mut m)?;
    DEALS.iter().enumerate().try_for_each(|(i, d)| deal(&mut m, i, d))?;
    talks(&m)?;
    tasks(&m)?;
    Ok(json!({ "added": size(w.c)? }))
}

fn companies(m: &mut Made) -> Res<()> {
    for (i, (ctype, lifecycle)) in COMPANIES.iter().enumerate() {
        let n = i + 1;
        let domain = m.text(format!("co{n}.domain"));
        let domain = domain.as_str().unwrap_or_default();
        let phone = m.w.cx.t("sample.office", &[("n", format!("11{n:02}"))]);
        let id = m.insert("company", m.w.cx.now - (60 - i as i64) * DAY, json!({
            "name": m.text(format!("co{n}.name")), "industry": m.text(format!("co{n}.industry")), "website": format!("https://{domain}"), "phone": phone,
            "city": m.text("city".into()), "ctype": ctype, "lifecycle": lifecycle,
        }))?;
        addresses::insert(m.w, id, domain, true)?;
        m.companies.push(id);
    }
    Ok(())
}

fn people(m: &mut Made) -> Res<()> {
    for (i, person) in PEOPLE.iter().enumerate() {
        let n = i + 1;
        let phone = m.w.cx.t("sample.phone", &[("n", format!("22{n:02}"))]);
        let id = m.insert("contact", m.w.cx.now - (55 - i as i64) * DAY, json!({
            "last": m.text(format!("p{n}.last")), "first": m.text(format!("p{n}.first")), "job": m.text(format!("p{n}.job")), "mobile": null, "phone": phone,
            "role": person.role, "lifecycle": person.lifecycle, "status": person.status,
        }))?;
        if let Some(company) = person.company {
            let mail = format!("{}@{}", m.w.cx.t(&format!("sample.p{n}.mail"), &[]), m.w.cx.t(&format!("sample.co{}.domain", company + 1), &[]));
            addresses::insert(m.w, id, &mail, true)?;
            links::tie(m.w, (id, "contact"), (m.companies[company], "company"))?;
        }
        m.people.push(id);
    }
    Ok(())
}

fn deal(m: &mut Made, i: usize, d: &Deal) -> Res<()> {
    let open: Vec<&Stage> = m.stages.iter().filter(|s| s.is_open()).collect();
    // The person may have fewer stages than the sample was written for.
    let slot = |n: usize| open[n.min(open.len() - 1)];
    let last = m.stages.iter().find(|s| s.kind == d.end && !s.is_open()).unwrap_or(slot(d.stays.len()));
    let mut way: Vec<&Stage> = (0..d.stays.len()).map(slot).collect();
    way.push(last);
    let moved = m.w.cx.now - d.ago * DAY;
    let created = moved - d.stays.iter().sum::<i64>() * DAY;
    let today = m.w.cx.today();
    let close = if last.is_open() { today + Duration::days(d.close) } else { day_of(moved) };
    let n = i + 1;
    let reason = |end: &str| if d.end == end { m.text(format!("d{n}.reason")) } else { Value::Null };
    let id = m.insert("deal", created, json!({
        "name": m.text(format!("d{n}.name")), "stage": last.id, "amount": (d.amount > 0).then(|| m.worth(d.amount)), "close": iso(close), "dtype": d.dtype, "priority": d.priority,
        "next_step": if last.is_open() { m.text(format!("d{n}.next")) } else { Value::Null }, "won_reason": reason("won"), "lost_reason": reason("lost"), "pos": n as f64,
    }))?;
    links::tie(m.w, (id, "deal"), (m.companies[d.company], "company"))?;
    for person in d.people {
        links::tie(m.w, (id, "deal"), (m.people[*person], "contact"))?;
    }
    act_change::auto_line_at(m.w, id, &json!({ "what": "created", "from": null, "to": null, "name": null }), created, true)?;
    let mut at = created;
    for (k, stage) in way.iter().enumerate() {
        if k > 0 {
            act_change::auto_line_at(m.w, id, &json!({ "what": "stage", "from": way[k - 1].tag(), "to": stage.tag(), "name": null }), at, true)?;
        }
        moves::enter(m.w, id, stage.id, at)?;
        if let Some(days) = d.stays.get(k) {
            at += days * DAY;
            m.w.c.execute("UPDATE stage_log SET out_at = ?2 WHERE deal = ?1 AND out_at IS NULL", (id, at))?;
        }
    }
    if n == 4 {
        let before = (id, "amount", m.worth(d.amount - 2_000_000).to_string(), m.worth(d.amount).to_string(), moved, How::Person.key());
        m.w.c.execute("INSERT INTO history (record, field, old, new, at, how) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", before)?;
    }
    m.deals.push(id);
    Ok(())
}

fn talks(m: &Made) -> Res<()> {
    for (i, talk) in TALKS.iter().enumerate() {
        let (days, hour, minute) = talk.at;
        let at = moment(m.w.cx.today() + Duration::days(days), NaiveTime::from_hms_opt(hour, minute, 0).unwrap_or_default());
        let amount = |won: i64| money_in(m.w.cx, &m.currency, m.worth(won));
        let deal = talk.deal.map_or(0, |d| DEALS[d].amount);
        let body = m.w.cx.t(&format!("sample.a{}", i + 1), &[("amount", amount(deal)), ("limit", amount(deal + 3_000_000))]);
        let mut cols = object(&json!({ "type": talk.kind, "body": body, "at": at, "created_at": at, "owner": m.owner, "sample": true }));
        cols.extend(talk.more.iter().map(|(k, v)| (k.to_string(), json!(v))));
        if talk.kind == "meeting" {
            cols.insert("end_at".into(), json!(at + 3_600_000));
        }
        let id = act_change::insert(m.w, &cols)?;
        for person in talk.people {
            act_change::tie(m.w, id, m.people[*person], talk.kind != "note")?;
        }
        if let Some(d) = talk.deal {
            act_change::tie(m.w, id, m.deals[d], false)?;
            act_change::tie(m.w, id, m.companies[DEALS[d].company], false)?;
        }
    }
    Ok(())
}

fn tasks(m: &Made) -> Res<()> {
    for (i, (deal, days, time, kind, priority, monthly)) in TASKS.iter().enumerate() {
        let due = iso(m.w.cx.today() + Duration::days(*days));
        let n = i + 1;
        let body = if n == 1 { m.w.cx.t("sample.t1.body", &[]) } else { String::new() };
        let mut cols = object(&json!({
            "type": "task", "title": m.text(format!("t{n}.title")), "body": body, "task_type": kind, "priority": priority, "due": due, "due_time": time,
            "at": m.w.cx.now, "created_at": m.w.cx.now, "owner": m.owner, "sample": true, "repeat": monthly.then(|| json!({ "every": 1, "unit": "month" })),
        }));
        act_change::into_series(&mut cols);
        let id = act_change::insert(m.w, &cols)?;
        act_change::tie(m.w, id, m.deals[*deal], false)?;
        act_change::tie(m.w, id, m.companies[DEALS[*deal].company], false)?;
    }
    Ok(())
}

fn size(c: &Connection) -> Out<i64> {
    Ok(db::count(
        c,
        "SELECT (SELECT count(*) FROM records WHERE sample = 1) + (SELECT count(*) FROM activities WHERE sample = 1 AND type <> 'auto')",
        [],
    )?)
}

/// Activities of the person that are on sample records and on none of the person's own.
fn mine(c: &Connection) -> Out<Vec<i64>> {
    let sql = "SELECT a.id FROM activities a WHERE a.sample = 0 AND a.type <> 'auto'
        AND EXISTS (SELECT 1 FROM activity_links l JOIN records r ON r.id = l.record WHERE l.activity = a.id AND r.sample = 1)
        AND NOT EXISTS (SELECT 1 FROM activity_links l JOIN records r ON r.id = l.record WHERE l.activity = a.id AND r.sample = 0)";
    Ok(db::all(c, sql, [], |r| r.get(0))?)
}

pub fn about(c: &Connection) -> Rpc {
    Ok(json!({ "n": size(c)?, "mine": mine(c)?.len() }))
}

pub fn clear(w: &Work) -> Res<Value> {
    let n = size(w.c)?;
    let sample = |table: &str| db::all(w.c, &format!("SELECT id FROM {table} WHERE sample = 1"), [], |r| r.get::<_, i64>(0));
    for id in sample("activities")?.into_iter().chain(mine(w.c)?) {
        trash::drop_activity(w, id)?;
    }
    for id in sample("records")? {
        trash::drop_record(w, id)?;
    }
    Ok(json!({ "n": n }))
}
