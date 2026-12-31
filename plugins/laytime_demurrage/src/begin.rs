//! When laytime starts, from the NOR and the term of the charter party.
use crate::doc::{Port, WEEK, counts_all};
use crate::num::{DAY, weekday};

/// Days looked ahead for a working day.
const AHEAD: i64 = 60;

/// Whether the term leaves out the whole of this day of the week.
fn whole_day_out(windows: &[(i64, i64)], week: i64) -> bool {
    let (from, to) = (week * DAY, (week + 1) * DAY);
    let mut at = from;
    let mut spans: Vec<(i64, i64)> = windows.iter().flat_map(|&(a, b)| if a > b { vec![(a, WEEK), (0, b)] } else { vec![(a, b)] }).collect();
    spans.sort_unstable();
    for (a, b) in spans {
        if a <= at {
            at = at.max(b);
        }
    }
    at >= to
}

fn works(p: &Port, day: i64) -> bool {
    let rests = if counts_all(&p.key) { weekday(day) == 6 } else { whole_day_out(&p.windows, weekday(day)) };
    !rests && !p.holidays.contains_key(&day)
}

fn next_work(p: &Port, from: i64) -> Option<i64> {
    (from..from + AHEAD).find(|d| works(p, *d))
}

/// The start and what decided it: `rule`, or `work` when work began before the notice time was over.
pub fn auto(p: &Port) -> Option<(i64, &'static str)> {
    let nor = p.nor?;
    let day = nor.div_euclid(DAY);
    let hours = |h: i64| Some(nor + h * 60);
    let next_day = |minute: i64| next_work(p, day + 1).map(|d| d * DAY + minute);
    let shift = |minute: i64| next_work(p, if nor % DAY <= minute { day } else { day + 1 }).map(|d| d * DAY + minute);
    let (rule, or_work) = p.begin.strip_prefix("or_").map_or((p.begin.as_str(), false), |r| (r, true));
    let by_rule = match rule {
        "nor" => Some(nor),
        "6h" => hours(6),
        "24h" => hours(24),
        "cal7" => Some((day + 1) * DAY + 420),
        "cal8" => Some((day + 1) * DAY + 480),
        "work7" => next_day(420),
        "work730" => next_day(450),
        "work8" => next_day(480),
        "work9" => next_day(540),
        "shift7" => shift(420),
        "shift8" => shift(480),
        "two" => [480, 840, DAY + 480].into_iter().map(|m| day * DAY + m).find(|t| *t >= nor),
        _ => hours(12),
    };
    let worked = p.records.iter().filter(|r| or_work && r.kind == "work" && r.from >= nor).map(|r| r.from).min();
    match (by_rule, worked) {
        (Some(t), Some(w)) if w >= t => Some((t, "rule")),
        (_, Some(w)) => Some((w, "work")),
        (t, None) => t.map(|t| (t, "rule")),
    }
}
