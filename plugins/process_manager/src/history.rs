//! The past: once a minute how busy the computer was and which apps used the most.
use crate::app::App;
use crate::db::{all, count, one, run};
use crate::look::{Seen, Snapshot, read};
use crate::rpc::{Out, Rpc, lock, user};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

const MINUTE: u64 = 60_000;
/// A longer gap means the computer slept: an average over it would say nothing.
const GAP: u64 = 150_000;
/// The app answers only once it has noted that the plugin runs, which is after `activate` returns.
pub const FIRST_READ: Duration = Duration::from_secs(3);
/// Minutes after which the newest row no longer says how it is now.
const FRESH: i64 = 3;
const KEEP_EACH: usize = 8;
/// CPU below this is not worth a row.
const IDLE: f64 = 0.2;

/// Name, how far back in minutes, and how many minutes one point stands for.
const RANGES: [(&str, i64, i64); 4] = [("hour", 60, 1), ("day", 24 * 60, 6), ("week", 7 * 24 * 60, 45), ("month", 30 * 24 * 60, 180)];

pub fn range(name: &str) -> Out<(i64, i64)> {
    RANGES.iter().find(|r| r.0 == name).map(|r| (r.1, r.2)).ok_or(user("error.bad_range"))
}

/// Looks after `wait`, apart from the call. The first look does not wait for the app's `tick`: a row needs two.
pub fn soon(app: Arc<App>, wait: Duration) {
    thread::spawn(move || {
        thread::sleep(wait);
        record(&app);
    });
}

/// Once a minute, before `tick` is answered: only what is asked meanwhile does not count as use of the plugin,
/// and the app updates a plugin when it has not been used for a while.
pub fn record(app: &App) {
    let mut before = lock(&app.minute);
    let done = match app.keep_days() {
        Some(days) => minute(app, &mut before, days),
        None => {
            *before = None;
            app.db().and_then(|c| forget(&c, i64::MAX))
        }
    };
    app.refused.store(done.as_ref().is_err_and(|e| e.1 == "error.no_permission"), Ordering::Relaxed);
    if let Err(e) = done {
        eprintln!("history: {}", e.1);
    }
}

fn minute(app: &App, before: &mut Option<Snapshot>, days: i64) -> Out<()> {
    let now = read(app)?;
    let since = before.as_ref().and_then(|b| now.at.checked_sub(b.at));
    // Too soon for a row: the next look still compares with the one before.
    if since.is_some_and(|ms| ms < MINUTE / 4) {
        return Ok(());
    }
    let cpu = app.take_cpu();
    let Some(was) = before.take().filter(|_| since.is_some_and(|ms| ms < GAP)) else {
        *before = Some(now);
        return Ok(());
    };
    let seen = Seen::between(&was, now);
    *before = Some(seen.now.clone());
    let mut c = app.db()?;
    keep(&mut c, &seen, cpu)?;
    forget(&c, (seen.now.at / MINUTE) as i64 - days * 24 * 60)
}

/// `cpu`: the average of the looks the screen took meanwhile, when there were any.
pub fn keep(c: &mut Connection, seen: &Seen, cpu: Option<f64>) -> Out<()> {
    let mut apps: HashMap<&str, (f64, u64, u32)> = HashMap::new();
    for (p, u, g) in seen.rows() {
        let a = apps.entry(&g.name).or_default();
        a.0 += u.cpu.unwrap_or(0.0);
        a.1 += p.mem.unwrap_or(0);
        a.2 += 1;
    }
    let mut by: Vec<_> = apps.into_iter().collect();
    by.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
    let mut kept: Vec<_> = by.iter().take(KEEP_EACH).filter(|a| a.1.0 >= IDLE).cloned().collect();
    by.sort_by_key(|a| std::cmp::Reverse(a.1.1));
    for a in by.into_iter().take(KEEP_EACH) {
        if !kept.iter().any(|k| k.0 == a.0) {
            kept.push(a);
        }
    }
    let (at, m, f) = ((seen.now.at / MINUTE) as i64, &seen.now.machine, seen.flow);
    let tx = c.transaction()?;
    run(&tx, "INSERT OR REPLACE INTO samples VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        (at, cpu.unwrap_or(m.cpu()), m.mem_used as i64, m.mem_total as i64, f.disk_read as i64, f.disk_written as i64, f.net_in as i64, f.net_out as i64))?;
    run(&tx, "DELETE FROM busy WHERE at = ?1", [at])?;
    for (name, (cpu, mem, n)) in kept {
        run(&tx, "INSERT OR IGNORE INTO apps (name) VALUES (?1)", [name])?;
        run(&tx, "INSERT INTO busy SELECT ?1, id, ?3, ?4, ?5 FROM apps WHERE name = ?2", (at, name, cpu, mem as i64, n))?;
    }
    tx.commit()?;
    Ok(())
}

/// Deletes what is older than the minute `before`.
pub fn forget(c: &Connection, before: i64) -> Out<()> {
    if run(c, "DELETE FROM samples WHERE at < ?1", [before])? > 0 {
        run(c, "DELETE FROM busy WHERE at < ?1", [before])?;
        run(c, "DELETE FROM apps WHERE id NOT IN (SELECT app FROM busy)", [])?;
    }
    Ok(())
}

fn now_minute() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as i64 / 60
}

/// The line from `from` on, `size` minutes a point. Minutes nothing was kept for have no point.
pub fn line(c: &Connection, from: i64, size: i64) -> Out<Vec<Value>> {
    Ok(all(
        c,
        "SELECT at / ?2 * ?2, avg(cpu), max(cpu), avg(mem), max(mem_total), avg(disk_read), avg(disk_written), avg(net_in), avg(net_out) FROM samples WHERE at >= ?1 GROUP BY 1 ORDER BY 1",
        [from, size],
        |r| {
            let n = |i| r.get::<_, f64>(i).map(|x| x as i64);
            Ok(json!({ "at": r.get::<_, i64>(0)? * MINUTE as i64, "cpu": r.get::<_, f64>(1)?, "cpu_max": r.get::<_, f64>(2)?, "mem": n(3)?, "mem_total": r.get::<_, i64>(4)?,
                "disk_read": n(5)?, "disk_written": n(6)?, "net_in": n(7)?, "net_out": n(8)? }))
        },
    )?)
}

/// The apps that used the most from the minute `from` until before `to`.
pub fn busy(c: &Connection, from: i64, to: i64) -> Out<Vec<Value>> {
    let minutes = count(c, "SELECT count(*) FROM samples WHERE at >= ?1 AND at < ?2", [from, to])?.max(1);
    Ok(all(
        c,
        "SELECT a.name, sum(b.cpu) / ?3, avg(b.mem), max(b.n) FROM busy b JOIN apps a ON a.id = b.app WHERE b.at >= ?1 AND b.at < ?2 GROUP BY b.app ORDER BY 2 DESC, 3 DESC LIMIT 16",
        [from, to, minutes],
        |r| Ok(json!({ "name": r.get::<_, String>(0)?, "cpu": r.get::<_, f64>(1)?, "mem": r.get::<_, f64>(2)? as i64, "n": r.get::<_, i64>(3)? })),
    )?)
}

pub fn first(c: &Connection) -> Out<Option<i64>> {
    Ok(one(c, "SELECT min(at) FROM samples", [], |r| r.get::<_, Option<i64>>(0))?.flatten())
}

pub fn call(app: &App, m: &str, args: &Value) -> Rpc {
    let c = app.db()?;
    match m {
        "line" => {
            let (back, size) = range(args["range"].as_str().unwrap_or_default())?;
            let to = now_minute() + 1;
            Ok(json!({ "from": (to - back) * MINUTE as i64, "to": to * MINUTE as i64, "size": size * MINUTE as i64, "points": line(&c, to - back, size)?, "first": first(&c)?.map(|x| x * MINUTE as i64), "days": app.keep_days() }))
        }
        _ => {
            let (_, size) = range(args["range"].as_str().unwrap_or_default())?;
            let at = args["at"].as_i64().ok_or(user("error.bad_range"))? / MINUTE as i64;
            Ok(json!({ "rows": busy(&c, at, at + size)? }))
        }
    }
}

/// For the widget: the minute kept last. It reads the storage only, since what is asked of the app keeps the plugin in use.
pub fn last(app: &App) -> Rpc {
    let c = app.db()?;
    let from = now_minute() - FRESH;
    let now = one(&c, "SELECT at, cpu, mem, mem_total FROM samples WHERE at >= ?1 ORDER BY at DESC LIMIT 1", [from], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)))?;
    let now = match now {
        Some((at, cpu, mem, mem_total)) => json!({ "at": at * MINUTE as i64, "cpu": cpu, "mem": mem, "mem_total": mem_total, "apps": busy(&c, at, at + 1)? }),
        None => Value::Null,
    };
    Ok(json!({ "days": app.keep_days(), "refused": app.refused.load(Ordering::Relaxed), "now": now }))
}

/// A minute since 1970 in local time, as an assistant reads and gives it.
pub fn clock(c: &Connection, at: i64) -> rusqlite::Result<String> {
    c.query_row("SELECT strftime('%Y-%m-%d %H:%M', ?1 * 60, 'unixepoch', 'localtime')", [at], |r| r.get(0))
}

/// For an assistant: a coarse line and the busiest apps, in local time.
pub fn told(app: &App, args: &Value) -> Out<(String, Value)> {
    let c = app.db()?;
    if let Some(at) = args["at"].as_str() {
        let at: i64 = one(&c, "SELECT strftime('%s', ?1, 'utc') / 60", [at], |r| r.get::<_, Option<i64>>(0))?.flatten().ok_or(user("error.bad_time"))?;
        let (from, to) = (at - 2, at + 3);
        let n = count(&c, "SELECT count(*) FROM samples WHERE at >= ?1 AND at < ?2", [from, to])?;
        let text = if n == 0 { "Nothing was kept for that time: the app was closed, the computer slept, or it is older than what is kept." } else { "Averages of the 5 minutes around that time." };
        return Ok((text.into(), json!({ "kept_days": app.keep_days(), "at": clock(&c, at)?, "computer": line(&c, from, 1)?.into_iter().take(n as usize).collect::<Vec<_>>(), "apps": busy(&c, from, to)? })));
    }
    let (back, size) = range(args["range"].as_str().unwrap_or("day"))?;
    let to = now_minute() + 1;
    let mut points = line(&c, to - back, size * 4)?;
    for p in &mut points {
        p["at"] = json!(clock(&c, p["at"].as_i64().unwrap_or(0) / MINUTE as i64)?);
    }
    let first = first(&c)?.map(|at| clock(&c, at)).transpose()?;
    Ok((format!("{} points. CPU is in percent of the whole computer, memory in bytes, disk and network in bytes a second.", points.len()), json!({ "kept_days": app.keep_days(), "kept_since": first, "points": points, "apps": busy(&c, to - back, to)? })))
}

impl App {
    /// The looks the screen takes add up to a truer average than the last one alone.
    pub fn count_cpu(&self, cpu: f64, ms: u64) {
        let mut a = lock(&self.cpu);
        a.0 += cpu * ms as f64;
        a.1 += ms as f64;
    }

    fn take_cpu(&self) -> Option<f64> {
        let (sum, ms) = std::mem::take(&mut *lock(&self.cpu));
        (ms > MINUTE as f64 / 2.0).then(|| sum / ms)
    }
}
