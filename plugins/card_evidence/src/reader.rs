//! Reads proofs one after another behind the screen. What it finds is written as it comes, and the count of changes tells the screen.
use crate::ask::{self, Blind};
use crate::{dates, files, money, pictures};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use plugin_kit::db::{bump, count, one};
use plugin_kit::rpc::{Out, Rpc, lock, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{App, Env};
use std::fs;
use std::sync::{Arc, Mutex};

/// Pixels on the longer side of what is sent.
const SENT: u32 = 1500;

#[derive(Default)]
struct State {
    /// Only there when the app runs the plugin: outside it there is nobody who could read.
    app: Option<Arc<App>>,
    on: bool,
    n: usize,
    all: usize,
    found: Option<bool>,
}

#[derive(Default)]
pub struct Reader(Mutex<State>);

type Next = (i64, i64, String, Option<String>, i64);

impl Reader {
    /// What was being read when the plugin ended is not read any more. The person starts it again.
    pub fn begin(&self, app: &Arc<App>) {
        lock(&self.0).app = Some(app.clone());
        let work = || -> Out<()> {
            let c = app.db()?;
            if c.execute(
                "UPDATE files SET reading = 'none' WHERE reading IN ('waiting', 'reading')",
                [],
            )? > 0
            {
                bump(&c)?;
            }
            Ok(())
        };
        if let Err(e) = work() {
            eprintln!("reader: {}", e.1);
        }
    }

    pub fn progress(&self) -> Value {
        let st = lock(&self.0);
        if st.on {
            json!({ "on": true, "n": st.n, "all": st.all })
        } else {
            json!({ "on": false, "n": 0, "all": 0 })
        }
    }

    pub fn found(&self) -> &'static str {
        match lock(&self.0).found {
            Some(true) => "ok",
            Some(false) => "missing",
            None => "unknown",
        }
    }

    pub fn here(&self) -> bool {
        lock(&self.0).app.is_some()
    }

    /// Puts proofs in line. Those without a picture, and those a settled card holds, stay as they are.
    pub fn line_up(&self, c: &Connection, ids: &[i64]) -> Out<usize> {
        let mut n = 0;
        for id in ids {
            n += c.execute(
                "UPDATE files SET reading = 'waiting' WHERE id = ?1 AND path IS NOT NULL AND pages > 0 AND reading NOT IN ('waiting', 'reading')
                 AND NOT EXISTS (SELECT 1 FROM links l JOIN splits s ON s.card = l.card WHERE l.file = files.id AND s.state = 'settled')",
                [id],
            )?;
        }
        if n > 0 {
            bump(c)?;
        }
        Ok(n)
    }

    /// Starts the thread unless it runs.
    pub fn wake(self: &Arc<Self>, more: usize) {
        let mut st = lock(&self.0);
        let Some(app) = st.app.clone().filter(|_| more > 0) else {
            return;
        };
        st.all += more;
        if st.on {
            return;
        }
        (st.on, st.n, st.all) = (true, 0, more);
        let me = self.clone();
        std::thread::spawn(move || {
            loop {
                let mut going = me.step(&app);
                while let Ok(true) = going {
                    going = me.step(&app);
                }
                let mut st = lock(&me.0);
                // Something may have come in line since the last look, while `on` still said that this thread takes it.
                let more = app.db().and_then(|c| {
                    Ok(count(
                        &c,
                        "SELECT count(*) FROM files WHERE reading = 'waiting'",
                        [],
                    )?)
                });
                if going.is_err() || !more.is_ok_and(|n| n > 0) {
                    st.on = false;
                    break;
                }
            }
            let _ = app.db().and_then(|c| Ok(bump(&c)?));
        });
    }

    pub fn stop(&self, c: &Connection) -> Rpc {
        c.execute(
            "UPDATE files SET reading = 'none' WHERE reading = 'waiting'",
            [],
        )?;
        bump(c)?;
        let mut st = lock(&self.0);
        st.all = st.n;
        Ok(json!({}))
    }

    /// Reads the next proof. False when none is left.
    fn step(&self, app: &App) -> Out<bool> {
        let mut next: Option<Next> = None;
        // A write waits for the change that put proofs in line, also when that one is still under way.
        app.write(|c| {
            next = one(c, "SELECT id, rev, kind, path, pages FROM files WHERE reading = 'waiting' ORDER BY id LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
            if let Some((id, ..)) = next {
                c.execute("UPDATE files SET reading = 'reading' WHERE id = ?1", [id])?;
                bump(c)?;
            }
            Ok(Value::Null)
        })?;
        let Some(next) = next else { return Ok(false) };
        {
            let mut st = lock(&self.0);
            st.n += 1;
            st.all = st.all.max(st.n);
        }
        let id = next.0;
        let read = look(app, &next);
        if read != Err(Blind::Failed) {
            lock(&self.0).found = Some(read.is_ok());
        }
        if read == Err(Blind::Missing) {
            // The others would fail in the same way.
            let c = app.db()?;
            c.execute(
                "UPDATE files SET reading = 'none' WHERE reading IN ('waiting', 'reading')",
                [],
            )?;
            bump(&c)?;
            return Ok(false);
        }
        app.write(|c| {
            let state = match read {
                Ok(found) => keep(c, &app.env(), &next, &found)?,
                Err(_) => "failed",
            };
            c.execute("UPDATE files SET reading = ?2 WHERE id = ?1", (id, state))?;
            bump(c)?;
            Ok(Value::Null)
        })?;
        Ok(true)
    }
}

fn look(app: &App, (_, _, _, path, pages): &Next) -> Result<Value, Blind> {
    let bytes = path
        .as_ref()
        .and_then(|p| fs::read(app.env().data.join(p)).ok())
        .ok_or(Blind::Failed)?;
    let pictures: Vec<(&str, String)> = (0..*pages as usize)
        .filter_map(|n| pictures::jpeg(bytes.clone(), n, SENT, 0))
        .map(|b| ("image/jpeg", BASE64.encode(b)))
        .collect();
    if pictures.is_empty() {
        Err(Blind::Failed)
    } else {
        ask::proof(app, &pictures)
    }
}

/// What of an answer can be true, as it is stored.
fn checked(found: &Value, usual: &str, lang: &str) -> Map<String, Value> {
    let mut out = Map::new();
    let today = dates::today();
    if let Some(day) = dates::read_day(&s(found, "day"), lang, today).filter(|d| *d <= today) {
        out.insert("day".into(), json!(dates::iso(day)));
    }
    if let Some((time, _)) = dates::read_time(&s(found, "time")) {
        out.insert("time".into(), json!(time));
    }
    let shop: String = s(found, "shop")
        .chars()
        .filter(|c| !c.is_control())
        .take(100)
        .collect();
    if !shop.is_empty() {
        out.insert("shop".into(), json!(shop));
    }
    let code = s(found, "currency").to_uppercase();
    let currency = if money::digits(&code).is_some() {
        code
    } else {
        usual.to_string()
    };
    if let Some(amount) = money::digits(&currency)
        .and_then(|d| money::parse(&s(found, "amount"), d))
        .filter(|n| *n != 0)
    {
        out.insert("amount".into(), json!(amount));
        out.insert("currency".into(), json!(currency));
    }
    let approval = s(found, "approval");
    if !approval.is_empty()
        && approval.len() <= 30
        && approval
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        out.insert("approval".into(), json!(approval));
    }
    out
}

/// Writes what was read. What a person wrote stays, also when they wrote it while the proof was being read.
fn keep(c: &Connection, env: &Env, (id, rev, kind, ..): &Next, found: &Value) -> Out<&'static str> {
    let mut set = checked(found, &files::usual_currency(c, env)?, &env.lang);
    if set.is_empty() {
        return Ok("failed");
    }
    let Some((now, linked, day, shop, amount, approval, time)) = one(
        c,
        "SELECT rev, EXISTS (SELECT 1 FROM links WHERE file = files.id), day, shop, amount, approval, time FROM files WHERE id = ?1",
        [id],
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, bool>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<i64>>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, Option<String>>(6)?,
            ))
        },
    )?
    else {
        return Ok("read");
    };
    let own = now > 1 || *rev > 1;
    if own {
        for (key, there) in [
            ("day", day.is_some()),
            ("time", time.is_some()),
            ("shop", !shop.is_empty()),
            ("amount", amount.is_some()),
            ("currency", amount.is_some()),
            ("approval", !approval.is_empty()),
        ] {
            if there {
                set.remove(key);
            }
        }
    }
    // Put to a card use, it is the kind of proof the person said it is.
    if !own
        && !linked
        && kind == "receipt"
        && crate::book::PROOFS.iter().any(|k| found["kind"] == *k)
    {
        set.insert("kind".into(), found["kind"].clone());
    }
    crate::edit::update(c, "files", *id, &set)?;
    Ok("read")
}
