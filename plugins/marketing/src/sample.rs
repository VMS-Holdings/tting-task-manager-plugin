//! Made-up videos and reels to look around in. The texts are in the locale files, the numbers here.
use crate::app::App;
use crate::board::{Book, HOUR};
use crate::db;
use crate::rpc::{Out, user};
use crate::store::{self, Account, Idea, Measure, Reel, Ref};
use rusqlite::Connection;
use serde_json::json;

const DAY: i64 = 24 * HOUR;

/// Key of the texts, views, usual views, format.
const REFS: [(&str, i64, i64, &str); 4] = [("fridge", 1_200_000, 40_000, "ai"), ("knife", 520_000, 90_000, "face"), ("egg", 300_000, 25_000, "words"), ("market", 640_000, 400_000, "face")];

const FOLLOWERS: i64 = 3_480;
const FORMATS: [&str; 3] = ["face", "words", "ai"];

/// Key of the texts, hours since it was posted, format, views, shares, saves, new followers.
type Made = (&'static str, i64, &'static str, i64, i64, i64, Option<i64>);
const REELS: [Made; 8] = [
    ("soup", 28 * 24, "face", 8_200, 31, 74, Some(12)),
    ("rice", 24 * 24, "face", 6_900, 22, 51, Some(8)),
    ("toast", 20 * 24, "words", 11_400, 40, 95, Some(19)),
    ("salad", 16 * 24, "words", 9_300, 35, 88, Some(14)),
    ("tofu", 12 * 24, "ai", 96_000, 1_180, 2_350, Some(412)),
    ("noodle", 9 * 24, "ai", 21_500, 130, 240, Some(63)),
    ("omelet", 5 * 24, "words", 12_100, 44, 101, Some(17)),
    ("curry", 10, "face", 1_900, 6, 11, None),
];
/// The versions of `tofu`: key of the text, the part, and the numbers of the trial reel after two days.
type Version = (&'static str, &'static str, Option<(i64, i64, i64, i64)>);
const VERSIONS: [Version; 3] = [("question", "hook", Some((41_000, 520, 1_010, 176))), ("mistake", "hook", Some((17_500, 160, 300, 52))), ("words", "format", None)];

fn measure(at: i64, views: i64, shares: i64, saves: i64) -> Measure {
    Measure { at, views: Some(views), reach: Some(views * 83 / 100), likes: Some(views * 4 / 100), comments: Some(views / 400), shares: Some(shares), saves: Some(saves) }
}

pub fn load(c: &Connection, app: &App) -> Out<()> {
    let (now, env) = (app.now(), app.env());
    if !Book::read(c, now)?.empty() {
        return Err(user("error.not_empty"));
    }
    let t = |key: &str| env.texts.t(&env.lang, &format!("sample.{key}"), &[]);
    let format = |key: &str| t(&format!("format.{key}"));
    db::put_setting(c, "aim", &json!(t("aim")))?;
    db::put_setting(c, "sample_aim", &json!(true))?;
    store::put_formats(c, &json!(FORMATS.map(format)))?;
    if store::account(c)?.followers.is_none() {
        store::put_account(c, &Account { professional: Some(true), followers: Some(FOLLOWERS) })?;
    }
    let mut theirs = vec![];
    for (key, views, usual, kind) in REFS.iter().rev() {
        let one = |k: &str| t(&format!("ref.{key}.{k}"));
        let r = Ref { creator: one("creator"), views: Some(*views), usual: Some(*usual), hook: one("hook"), place: one("place"), flow: one("flow"), format: format(kind), sample: true, ..Ref::default() };
        theirs.push((*key, r.put(c, now)?, r.creator));
    }
    let mut own = vec![];
    for (key, hours, kind, views, shares, saves, follows) in REELS {
        let one = |k: &str| t(&format!("reel.{key}.{k}"));
        let best = key == "tofu";
        let r = Reel {
            title: one("title"),
            hook: one("hook"),
            topic: one("topic"),
            format: format(kind),
            posted_at: now - hours * HOUR,
            follows,
            why: if best { t("why") } else { String::new() },
            why_by: if best { "person".into() } else { String::new() },
            place: if best { t("place") } else { String::new() },
            flow: if best { t("flow") } else { String::new() },
            sample: true,
            ..Reel::default()
        };
        let id = r.put(c, now)?;
        if hours >= 24 {
            store::add_measure(c, id, &measure(r.posted_at + 2 * DAY, views * 6 / 10, shares * 6 / 10, saves * 6 / 10))?;
        }
        store::add_measure(c, id, &measure(now - HOUR, views, shares, saves))?;
        own.push((key, id, r));
    }
    let (_, base, tofu) = own.iter().find(|x| x.0 == "tofu").ok_or_else(|| user("error.failed"))?;
    for (key, part, numbers) in VERSIONS {
        let mut i = Idea { version: true, from_id: Some(*base), changed: Some(part.into()), title: tofu.title.clone(), told: true, sample: true, ..Idea::default() };
        *i.part_mut(part) = if part == "format" { format(key) } else { t(&format!("version.{key}")) };
        if let Some((views, shares, saves, follows)) = numbers {
            let r = Reel { hook: i.hook.clone(), posted_at: now - 50 * HOUR, trial: true, follows: Some(follows), ..tofu.clone() };
            let r = Reel { why: String::new(), why_by: String::new(), title: i.hook.clone(), ..r };
            let id = r.put(c, now)?;
            store::add_measure(c, id, &measure(now - 2 * HOUR, views, shares, saves))?;
            i.reel_id = Some(id);
        }
        i.put(c, now)?;
    }
    for (key, from) in [("leftover", "fridge"), ("scissors", "knife")] {
        let one = |k: &str| t(&format!("idea.{key}.{k}"));
        let (_, id, creator) = theirs.iter().find(|x| x.0 == from).ok_or_else(|| user("error.failed"))?;
        let i = Idea { ref_id: Some(*id), credit: creator.clone(), title: one("title"), hook: one("hook"), place: one("place"), flow: one("flow"), format: format("words"), sample: true, ..Idea::default() };
        i.put(c, now)?;
    }
    Ok(())
}

/// Removes what is still as it was made up. What the person changed stays.
pub fn clear(c: &Connection, app: &App) -> Out<usize> {
    if db::setting(c, "sample_aim")? == true {
        c.execute("DELETE FROM settings WHERE key IN ('aim', 'sample_aim')", [])?;
        // The language of the app may be another one by now.
        let (texts, formats, account) = (app.env().texts, store::formats(c)?, store::account(c)?);
        if crate::LANGS.iter().any(|lang| formats == FORMATS.map(|key| texts.t(lang, &format!("sample.format.{key}"), &[]))) {
            c.execute("DELETE FROM settings WHERE key = 'formats'", [])?;
        }
        if crate::insta::link(c)?["name"].is_null() && (account.professional, account.followers) == (Some(true), Some(FOLLOWERS)) {
            c.execute("DELETE FROM settings WHERE key = 'account'", [])?;
        }
    }
    Ok(c.execute("DELETE FROM ideas WHERE sample = 1", [])? + c.execute("DELETE FROM reels WHERE sample = 1", [])? + c.execute("DELETE FROM refs WHERE sample = 1", [])?)
}
