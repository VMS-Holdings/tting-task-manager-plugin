//! A made-up channel to look around with. All of it is marked, so that it can go again without touching what is the person's own.
use crate::common::language;
use crate::jobs::Desk;
use crate::texts::SIDES;
use crate::{channels, count, voices};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{App, db, now_ms};

const HOUR: i64 = 3_600_000;
const TEMPLATE: &str = "experiment";
/// Status, source and picture of each idea.
const IDEAS: [(&str, &str, &str); 10] = [
    ("new", "channel", "🥩"),
    ("new", "ai", "🍚"),
    ("new", "video", ""),
    ("new", "ai", "🍳"),
    ("new", "manual", "🧊"),
    ("new", "ai", "🍋"),
    ("considering", "ai", "🍝"),
    ("considering", "manual", "🍞"),
    ("considering", "ai", "🥖"),
    ("archived", "manual", "🥄"),
];
/// Views and times of the made-up videos two of them come from.
const FROM: [(usize, i64, f64); 2] = [(0, 74_000, 6.2), (2, 31_000, 2.4)];
const VOICE: [&str; 11] = ["about", "temper", "expert", "rhythm", "energy", "opening", "call", "avoid", "dos", "donts", "example"];
/// Tables whose rows live in a channel.
const KINDS: [&str; 4] = ["ideas", "scripts", "voices", "sources"];

/// Everything made up is in a marked channel.
pub fn there(c: &Connection) -> Out<bool> {
    Ok(db::count(c, "SELECT EXISTS (SELECT 1 FROM channels WHERE sample)", [])? > 0)
}

struct Demo<'a> {
    app: &'a App,
    c: &'a Connection,
    channel: i64,
    now: i64,
    lang: String,
}

impl Demo<'_> {
    fn t(&self, key: &str) -> String {
        self.app.t(&format!("demo.{key}"), &[])
    }

    fn idea(&self, key: &str, (status, source, emoji): (&str, &str, &str), length: i64, ago: i64) -> Out<i64> {
        let at = self.now - ago;
        self.c.execute(
            "INSERT INTO ideas (channel, title, topic, angle, emoji, length, status, source, created, updated, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, 1)",
            params![self.channel, self.t(&format!("{key}.title")), self.t(&format!("{key}.topic")), self.t(&format!("{key}.angle")), emoji, length, status, source, at],
        )?;
        Ok(self.c.last_insert_rowid())
    }

    fn script(&self, key: &str, emoji: &str, length: i64, voice: i64, ago: i64) -> Out<i64> {
        let idea = self.idea(key, ("scripted", "manual", emoji), length, ago)?;
        let planned = json!({ "template": TEMPLATE, "language": self.lang, "length": length });
        let questions: Vec<String> = (1..=4).map(|n| self.app.t(&format!("question.q{n}"), &[])).collect();
        self.c.execute(
            "INSERT INTO scripts (channel, idea, title, topic, angle, template, language, length, voice, questions, asked, planned, created, updated, sample)
                SELECT channel, id, title, topic, angle, ?2, ?3, ?4, ?5, ?6, 1, ?7, created, updated, 1 FROM ideas WHERE id = ?1",
            params![idea, TEMPLATE, self.lang, length, voice, json!(questions).to_string(), planned.to_string()],
        )?;
        Ok(self.c.last_insert_rowid())
    }

    fn version(&self, script: i64, side: &str, n: i64, (key, why): (&str, &str), ago: i64) -> Out<()> {
        let text = self.t(key);
        let sections = if side == SIDES[0] { count::sections(&text).len() } else { 0 };
        let shares: Vec<i64> = (0..sections).map(|n| if n == 0 || n + 1 == sections { 1 } else { 3 }).collect();
        self.c.execute(
            "INSERT INTO versions (script, side, n, text, why, shares, started, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            params![script, side, n, text, why, json!(shares).to_string(), self.now - ago],
        )?;
        Ok(())
    }

    fn source(&self, script: i64, key: &str, star: bool, ago: i64) -> Out<()> {
        self.c.execute(
            "INSERT INTO sources (channel, kind, title, text, star, created, sample) VALUES (?1, 'text', ?2, ?3, ?4, ?5, 1)",
            params![self.channel, self.t(&format!("{key}.title")), self.t(&format!("{key}.text")), star, self.now - ago],
        )?;
        self.c.execute("INSERT INTO script_sources (script, source) VALUES (?1, ?2)", (script, self.c.last_insert_rowid()))?;
        Ok(())
    }

    fn fill(&self) -> Out<()> {
        let traits: Map<String, Value> = VOICE.iter().map(|k| (k.to_string(), json!(self.t(&format!("voice.{k}"))))).collect();
        let voice = voices::insert(self.c, self.channel, &json!({ "name": self.t("voice.name"), "traits": traits }))?;
        self.c.execute("UPDATE voices SET sample = 1 WHERE id = ?1", [voice])?;
        for (n, about) in IDEAS.into_iter().enumerate() {
            let id = self.idea(&format!("ideas.i{}", n + 1), about, 480, n as i64 * HOUR)?;
            if let Some((_, views, times)) = FROM.iter().find(|f| f.0 == n) {
                let from = |part: &str| self.t(&format!("ideas.i{}.{part}", n + 1));
                self.c.execute("UPDATE ideas SET from_title = ?2, from_channel = ?3, from_views = ?4, from_times = ?5 WHERE id = ?1", params![id, from("from"), from("by"), views, times])?;
            }
            if n == 0 {
                self.c.execute("UPDATE ideas SET template = ?2 WHERE id = ?1", (id, TEMPLATE))?;
            }
        }
        let first = self.script("s1", "🥚", 90, voice, HOUR)?;
        self.c.execute("UPDATE scripts SET answers = ?2, side = 'script' WHERE id = ?1", (first, self.t("s1.answers")))?;
        self.version(first, "outline", 1, ("s1.outline", "made"), 5 * HOUR)?;
        for (n, (key, why)) in [("s1.first", "made"), ("s1.second", "mended"), ("s1.third", "voiced")].into_iter().enumerate() {
            self.version(first, "script", n as i64 + 1, (key, why), (4 - n as i64) * HOUR - HOUR)?;
        }
        for (n, way) in ["question", "story", "fact"].into_iter().enumerate() {
            self.c.execute("INSERT INTO hooks (script, way, text) VALUES (?1, ?2, ?3)", (first, way, self.t(&format!("s1.hook{}", n + 1))))?;
        }
        self.source(first, "src1", true, 6 * HOUR)?;
        self.source(first, "src2", false, 6 * HOUR)?;
        let second = self.script("s2", "🍲", 480, voice, 26 * HOUR)?;
        self.version(second, "outline", 1, ("s2.outline", "made"), 26 * HOUR)
    }
}

/// False when it is there already.
pub fn load(app: &App, c: &Connection) -> Out<bool> {
    if there(c)? {
        return Ok(false);
    }
    let t = |key: &str| app.t(&format!("demo.{key}"), &[]);
    let lang = language(&json!(app.env().lang)).unwrap_or_else(|_| "en".into());
    let channel = channels::add(app, c, &json!({ "name": t("channel"), "about": t("about"), "face": false }))?;
    let who = channels::WHO.map(|k| t(&format!("who.{k}")));
    c.execute(
        "UPDATE channels SET sample = 1, title_rules = ?2, template = ?3, who_basics = ?4, who_mind = ?5, who_online = ?6, who_life = ?7, who_questions = ?8 WHERE id = ?1",
        params![channel, t("titles"), TEMPLATE, who[0], who[1], who[2], who[3], who[4]],
    )?;
    Demo { app, c, channel, now: now_ms(), lang }.fill()?;
    Ok(true)
}

/// How much of each kind would go, and how many channels.
pub fn counts(c: &Connection) -> Out<Vec<(&'static str, i64)>> {
    let mut all = vec![("channels", db::count(c, "SELECT count(*) FROM channels WHERE sample", [])?)];
    for kind in KINDS {
        all.push((kind, db::count(c, &format!("SELECT count(*) FROM {kind} WHERE sample"), [])?));
    }
    Ok(all)
}

/// Removes what is made up. A channel the person has put something into stays, and so does a source their script uses.
pub fn clear(desk: &Desk, c: &Connection) -> Rpc {
    if !there(c)? {
        return Err(user("error.gone"));
    }
    for script in db::all(c, "SELECT id FROM scripts WHERE sample", [], |r| r.get(0))? {
        desk.forget(script);
    }
    c.execute("DELETE FROM scripts WHERE sample", [])?;
    c.execute("DELETE FROM ideas WHERE sample", [])?;
    c.execute("UPDATE sources SET sample = 0 WHERE sample AND EXISTS (SELECT 1 FROM script_sources x WHERE x.source = sources.id)", [])?;
    c.execute("DELETE FROM sources WHERE sample", [])?;
    for voice in db::all(c, "SELECT id FROM voices WHERE sample", [], |r| r.get(0))? {
        voices::delete(c, voice)?;
    }
    let own = KINDS.map(|kind| format!("EXISTS (SELECT 1 FROM {kind} k WHERE k.channel = channels.id)")).join(" OR ");
    c.execute(&format!("DELETE FROM channels WHERE sample AND NOT ({own})"), [])?;
    c.execute("UPDATE channels SET sample = 0 WHERE sample", [])?;
    db::bump(c)?;
    Ok(json!({}))
}
