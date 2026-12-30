//! The arithmetic of the plugin: progress, scores, mastery and time. Nothing here reads the database or the clock.
use chrono::{Local, NaiveDate, NaiveTime, TimeZone};
use serde_json::{Value, json};
use std::hash::{BuildHasher, RandomState};

pub const PASS: f64 = 70.0;
pub const CHAPTERS: usize = 4;
pub const QUIZ: usize = 6;
pub const MASTERY: f64 = 20.0;
/// 99:59:59
pub const MOST_SECS: i64 = 359_999;

pub fn round2(n: f64) -> f64 {
    (n * 100.0).round() / 100.0
}

/// 50 rather than 50.0
pub fn num(n: f64) -> Value {
    if n.fract() == 0.0 { json!(n as i64) } else { json!(n) }
}

pub fn share(part: usize, all: usize) -> f64 {
    if all == 0 { 0.0 } else { round2(part as f64 / all as f64 * 100.0) }
}

pub fn passes(right: usize, all: usize) -> bool {
    all > 0 && right as f64 * 100.0 >= PASS * all as f64
}

/// The score of a task or a talk from what was said of each goal.
pub fn goal_score(marks: &[String]) -> i64 {
    let sum: f64 = marks.iter().map(|m| if m == "yes" { 1.0 } else if m == "some" { 0.5 } else { 0.0 }).sum();
    if marks.is_empty() { 0 } else { (sum / marks.len() as f64 * 100.0).round() as i64 }
}

pub fn mean(scores: &[f64]) -> Option<f64> {
    (!scores.is_empty()).then(|| round2(scores.iter().sum::<f64>() / scores.len() as f64))
}

pub fn story_score(picked: &[i64]) -> Option<i64> {
    let kept: Vec<f64> = picked.iter().map(|n| (*n).clamp(0, 100) as f64).collect();
    (!kept.is_empty()).then(|| (kept.iter().sum::<f64>() / kept.len() as f64).round() as i64)
}

/// The state of a course from the states of the units it needs.
pub fn course_status(units: &[&str]) -> &'static str {
    if units.iter().all(|u| *u == "none") {
        "none"
    } else if units.iter().all(|u| *u == "done") {
        "done"
    } else if units.iter().all(|u| matches!(*u, "done" | "failed")) {
        "failed"
    } else {
        "doing"
    }
}

pub fn mastery(now: f64, right: bool) -> f64 {
    let next = if right { now + (100.0 - now) * 0.03 } else { now * 0.85 };
    next.clamp(0.0, 100.0)
}

pub fn level(mastery: f64) -> &'static str {
    if mastery < 40.0 {
        "easy"
    } else if mastery < 70.0 {
        "medium"
    } else {
        "hard"
    }
}

fn plain(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// `accept` holds the answers that count, divided by `|`.
pub fn blank_ok(accept: &str, answer: &str) -> bool {
    let answer = plain(answer);
    !answer.is_empty() && accept.split('|').any(|a| plain(a) == answer)
}

/// `words` is `word|another way to say it:1 / word:-1`: each group counts once.
pub fn word_points(words: &str, answer: &str) -> i64 {
    let answer = plain(answer);
    let points = |group: &str| {
        let (names, n) = group.rsplit_once(':')?;
        let found = names.split('|').map(plain).any(|w| !w.is_empty() && answer.contains(&w));
        found.then(|| n.trim().parse::<i64>().unwrap_or(0))
    };
    words.split(" / ").filter_map(points).sum()
}

/// What is left when blanks, quotation marks and capital letters do not count.
pub fn bare(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The last moment of a due date in this computer's time zone. Without a time, the end of that day.
pub fn due_at(date: &str, time: Option<&str>) -> Option<i64> {
    let date = NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
    let time = match time {
        Some(t) => NaiveTime::parse_from_str(t, "%H:%M").ok()?,
        None => NaiveTime::from_hms_opt(23, 59, 59)?,
    };
    let at = date.and_time(time);
    // An hour that a clock change skips has no moment of its own: the next hour stands for it.
    let zoned = Local.from_local_datetime(&at).earliest().or_else(|| Local.from_local_datetime(&(at + chrono::Duration::hours(1))).earliest())?;
    Some(zoned.timestamp_millis())
}

/// When a task ends: the time limit from its start or the due date, whichever is first.
pub fn end_at(limit_min: Option<i64>, started: Option<i64>, due: Option<i64>) -> Option<i64> {
    let limit = limit_min.zip(started).map(|(m, at)| at + m * 60_000);
    limit.into_iter().chain(due).min()
}

/// The end as the screen shows it: a clock that was turned back never leaves more than the whole limit.
pub fn end_shown(end: i64, limit_min: Option<i64>, now: i64) -> i64 {
    limit_min.map_or(end, |m| end.min(now + m * 60_000))
}

pub fn clock(secs: i64) -> String {
    let n = secs.clamp(0, MOST_SECS);
    format!("{:02}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
}

pub fn dice() -> u64 {
    RandomState::new().hash_one(0)
}

/// The same `seed` always gives the same order.
pub fn shuffled(n: usize, seed: u64) -> Vec<usize> {
    let mut order: Vec<usize> = (0..n).collect();
    let mut state = seed;
    for i in (1..n).rev() {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        order.swap(i, ((z ^ (z >> 31)) % (i as u64 + 1)) as usize);
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_and_test_scores() {
        assert_eq!([share(1, 32), share(2, 4), share(1, 6), share(0, 0), share(4, 4)], [3.13, 50.0, 16.67, 0.0, 100.0]);
        assert_eq!([share(2, 6), share(5, 7), share(0, 5)], [33.33, 71.43, 0.0]);
        assert!(passes(4, 5) && !passes(2, 3) && passes(7, 10) && !passes(0, 0));
        assert_eq!((num(50.0), num(16.67)), (json!(50), json!(16.67)));
    }

    #[test]
    fn scores_from_goals() {
        let of = |yes: usize, some: usize, no: usize| {
            let marks = [vec!["yes"; yes], vec!["some"; some], vec!["no"; no]].concat();
            goal_score(&marks.iter().map(|m| m.to_string()).collect::<Vec<_>>())
        };
        assert_eq!([of(3, 1, 1), of(0, 1, 4), of(0, 0, 5), of(2, 1, 0), of(5, 0, 0), of(0, 0, 0)], [70, 10, 0, 83, 100, 0]);
        assert_eq!((mean(&[90.0, 80.0, 100.0]), mean(&[67.0, 80.0]), mean(&[])), (Some(90.0), Some(73.5), None));
        assert_eq!((story_score(&[45]), story_score(&[45, 80, 90]), story_score(&[]), story_score(&[-5, 140])), (Some(45), Some(72), None, Some(50)));
    }

    #[test]
    fn course_states() {
        assert_eq!(course_status(&["done"; 4]), "done");
        assert_eq!(course_status(&["done", "done", "done", "failed"]), "failed");
        assert_eq!(course_status(&["done", "done", "none", "none"]), "doing");
        assert_eq!(course_status(&["done", "done", "wait", "failed"]), "doing");
        assert_eq!(course_status(&["none"; 4]), "none");
    }

    #[test]
    fn mastery_and_levels() {
        let go = |steps: &[bool]| steps.iter().fold(MASTERY, |m, right| mastery(m, *right));
        let shown = |steps: &[bool]| go(steps).round() as i64;
        assert_eq!([shown(&[false]), shown(&[false; 2]), shown(&[false; 3]), shown(&[false, false, false, true])], [17, 14, 12, 15]);
        assert_eq!((shown(&[true; 20]), shown(&[false; 60])), (56, 0));
        assert!((go(&[false, false, false, true]) - 14.91).abs() < 0.01);
        assert!(go(&[true; 5000]) <= 100.0 && go(&[false; 5000]) >= 0.0);
        assert_eq!((level(go(&[true; 9])), level(go(&[true; 10])), level(go(&[true; 32])), level(go(&[true; 33]))), ("easy", "medium", "medium", "hard"));
        assert_eq!((level(39.99), level(40.0), level(69.99), level(70.0)), ("easy", "medium", "medium", "hard"));
    }

    #[test]
    fn words_and_blanks() {
        let words = "역할:1 / 상황|처지:1 / 대충:-1";
        assert_eq!((word_points(words, "역할과 상황"), word_points(words, "역할, 상황, 대충"), word_points(words, "역할 역할"), word_points(words, "상황 처지")), (2, 1, 1, 1));
        assert!(blank_ok("인정|공감", " 공감 ") && blank_ok("Goal", "gOAL") && !blank_ok("인정", "인정하기") && !blank_ok("인정|", " "));
        assert_eq!(bare("“지금 창고에\n확인할게요.” OK"), bare("지금 창고에 확인할게요 ok"));
    }

    #[test]
    fn ends_of_tasks() {
        let at = |d: &str, t: Option<&str>| due_at(d, t).unwrap();
        let start = at("2026-12-31", Some("23:50"));
        assert_eq!(end_at(Some(20), Some(start), None), Some(at("2027-01-01", Some("00:10"))));
        assert_eq!(at("2027-01-01", None) - at("2027-01-01", Some("23:59")), 59_000);
        assert_eq!(end_at(Some(20), Some(start), Some(start + 60_000)), Some(start + 60_000));
        assert_eq!(end_at(Some(20), None, None), None);
        assert!(due_at("2026-02-30", None).is_none() && due_at("2026-02-03", Some("25:00")).is_none());
        let end = start + 20 * 60_000;
        assert_eq!(end_shown(end, Some(20), start - 3_600_000), start - 3_600_000 + 20 * 60_000);
        assert_eq!(end_shown(end, Some(20), start + 5), end);
    }

    #[test]
    fn clocks() {
        assert_eq!([clock(50), clock(3661), clock(400_000), clock(-1)], ["00:00:50", "01:01:01", "99:59:59", "00:00:00"]);
    }

    #[test]
    fn shuffles_everything_once() {
        let mut order = shuffled(6, 7);
        assert_eq!(order, shuffled(6, 7));
        assert!((0..20).any(|s| shuffled(6, s) != order));
        order.sort_unstable();
        assert_eq!(order, [0, 1, 2, 3, 4, 5]);
        assert!(shuffled(0, 1).is_empty());
    }
}
