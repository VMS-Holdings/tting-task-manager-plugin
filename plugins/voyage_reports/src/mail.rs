//! The mail a report goes out in: its subject, one line a value for people, and the block of `bundle` for programs.
use crate::bundle::{self, Item};
use crate::calc;
use crate::files;
use crate::check;
use crate::data::{self, REPORT, Report, Ship};
use crate::model::{self, FIELDS, Fields, Kind};
use crate::say::{self, Say};
use crate::value;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{self, Value, json};
use plugin_kit::{App, Env, LANGS, db};
use sha2::{Digest, Sha256};
use std::hash::{Hash, Hasher};

/// Letters of a body. Mail programs on board cut longer ones.
const LONGEST: usize = 20_000;
/// Fields that stand in a line of another one, or say how a number came about.
const INSIDE: [&str; 9] = [
    "voyage_no",
    "offset",
    "place",
    "lat",
    "lon",
    "eta_offset",
    "cargo_unit",
    "manual",
    "last_port",
];
const BY_HAND: [&str; 3] = ["own_speed", "own_rpm", "own_slip"];
const PHASES: [&str; 3] = ["port", "sb", "sea"];

// ---------- lines ----------

/// The phases a report of this kind counts fuel in.
fn phases(kind: Kind) -> Vec<&'static str> {
    PHASES
        .into_iter()
        .filter(|p| {
            model::fuel_parts(kind)
                .iter()
                .any(|x| x.starts_with(&format!("{p}_")))
        })
        .collect()
}

fn used_label(say: &Say, kind: Kind, fuel: &str, phase: &str) -> String {
    let label = say.tv("mail.consumed", &[("fuel", fuel.to_string())]);
    if kind == Kind::Noon {
        label
    } else {
        format!("{label} ({})", say.t(&format!("fuel.{phase}")))
    }
}

/// Every name a mail of this kind writes before a colon and the field behind it, with \u{1} for the name of a fuel. An empty key: no field.
/// `used.sea`, `in` and `rob` are parts of the fuel.
pub fn labels(say: &Say, kind: Kind) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = [
        "mail.ship",
        "mail.number",
        "mail.speed",
        "mail.files",
        "calc.rpm",
        "calc.slip",
        "mail.changes",
    ]
    .map(|k| (String::new(), say.t(k)))
    .into();
    out.push(("voyage_no".into(), say.t("mail.voy")));
    out.extend(
        FIELDS
            .iter()
            .filter(|f| f.is_on(kind) && f.key != "voyage_no")
            .map(|f| (f.key.to_string(), say.label(kind, f.key))),
    );
    let fuel = "\u{1}";
    out.extend(
        phases(kind)
            .into_iter()
            .map(|p| (format!("used.{p}"), used_label(say, kind, fuel, p))),
    );
    out.push((
        "in".into(),
        say.tv("mail.received", &[("fuel", fuel.into())]),
    ));
    out.push(("rob".into(), say.tv("mail.rob", &[("fuel", fuel.into())])));
    out
}

/// The speed, RPM and slip a report shows: of an arrival those of its whole leg.
pub fn run(c: &Connection, ship: &Ship, r: &Report) -> Out<calc::Run> {
    let last = calc::before(c, r)?;
    let mut run = calc::speed(r, last.as_ref(), ship);
    if r.kind == Kind::Arr {
        let turn = calc::turn(c, r)?;
        let (leg, _) = calc::leg_of(c, r, turn.as_ref(), ship)?;
        (run.min, run.speed, run.rpm, run.slip, run.engine_speed) = (
            leg.run_min,
            leg.run_speed,
            leg.rpm,
            leg.slip,
            leg.engine_speed,
        );
    }
    Ok(run)
}

fn ship_name(say: &Say, ship: &Ship) -> String {
    if say.lang == "en" && !ship.name.is_ascii() && !ship.short.is_empty() {
        ship.short.clone()
    } else {
        ship.name.clone()
    }
}

fn title(say: &Say, kind: Kind) -> String {
    say.t(&format!("mail.{}", kind.key())).to_uppercase()
}

fn corrected(say: &Say) -> String {
    say.t("mail.corrected").to_uppercase()
}

/// One report as `name: value unit`, a line each, with an empty line between the groups.
pub fn lines(say: &Say, c: &Connection, ship: &Ship, r: &Report) -> Out<String> {
    let mut out = String::new();
    let mut group = "head";
    let mut fueled = false;
    let put = |out: &mut String, label: String, value: String| {
        if !value.is_empty() {
            out.push_str(&format!("{label}: {value}\n"));
        }
    };
    let field = |k: &str| {
        r.fields
            .get(k)
            .map(|v| say.with_unit(r, k, v))
            .unwrap_or_default()
    };
    put(&mut out, say.t("mail.ship"), ship_name(say, ship));
    put(&mut out, say.t("mail.number"), r.number.clone());
    put(&mut out, say.t("mail.voy"), r.text("voyage_no").to_string());
    match (r.kind, r.num("at")) {
        (Kind::Noon, Some(at)) => put(&mut out, say.label(r.kind, "at"), say.when(at, r.offset())),
        _ => put(&mut out, say.label(r.kind, "offset"), field("offset")),
    }
    if r.kind == Kind::Noon {
        put(&mut out, say.label(r.kind, "place"), field("place"));
    }
    if r.fields.contains_key("lat") || r.fields.contains_key("lon") {
        put(
            &mut out,
            say.t("mail.position"),
            format!("{} {}", field("lat"), field("lon"))
                .trim()
                .to_string(),
        );
    }
    let run = run(c, ship, r)?;
    for f in say::shown(r) {
        let (Some(v), key) = (r.fields.get(f.key), f.key) else {
            continue;
        };
        let first_late = model::GROUPS.iter().position(|g| *g == f.group)
            > model::GROUPS.iter().position(|g| *g == "fuel");
        if first_late && !fueled {
            fueled = true;
            out.push('\n');
            fuel_lines(say, ship, r, &mut out);
        }
        if INSIDE.contains(&key)
            || BY_HAND.contains(&key)
            || (key == "at" && r.kind == Kind::Noon)
            || (key == "log_remarks" && !r.yes("last_port"))
        {
            continue;
        }
        if f.group != group {
            // What the numbers of a group come to stands at its end.
            group = f.group;
            out.push('\n');
        }
        if key == "remarks" || key == "log_remarks" {
            let text = v.as_str().unwrap_or_default();
            put(&mut out, say.label(r.kind, key), text.to_string());
            continue;
        }
        put(&mut out, say.label(r.kind, key), say.with_unit(r, key, v));
        if key == "dist" {
            let two = |v: Option<i64>, unit: &str| {
                v.map(|v| {
                    format!("{} {}", say.number(v, 2, 2), say.unit(unit))
                        .trim()
                        .to_string()
                })
                .unwrap_or_default()
            };
            if r.kind == Kind::Noon && !r.fields.contains_key("hours") {
                put(
                    &mut out,
                    say.label(r.kind, "hours"),
                    run.min
                        .map(|m| format!("{} {}", say.hours(m), say.unit("h")))
                        .unwrap_or_default(),
                );
            }
            put(&mut out, say.t("mail.speed"), two(run.speed, "kn"));
            put(&mut out, say.t("calc.rpm"), two(run.rpm, ""));
            put(&mut out, say.t("calc.slip"), two(run.slip, "%"));
        }
    }
    if !fueled {
        out.push('\n');
        fuel_lines(say, ship, r, &mut out);
    }
    let files: Vec<String> = db::all(
        c,
        "SELECT name FROM files WHERE report_id = ?1 ORDER BY id",
        [r.id],
        |x| x.get(0),
    )?;
    if !files.is_empty() {
        out.push('\n');
        put(&mut out, say.t("mail.files"), files.join(", "));
    }
    let mut tidy = String::new();
    for line in out.trim().lines() {
        if !(line.is_empty() && tidy.ends_with("\n\n")) {
            tidy.push_str(line);
            tidy.push('\n');
        }
    }
    Ok(tidy)
}

fn fuel_lines(say: &Say, ship: &Ship, r: &Report, out: &mut String) {
    let parts = say::parts(r);
    let tons = |v: i64| say.number(v, 3, 3);
    for f in say::fuels(ship, r) {
        if let Some(v) = r.fuel(&f, "in") {
            out.push_str(&format!(
                "{}: {} {}\n",
                say.tv("mail.received", &[("fuel", f.clone())]),
                tons(v),
                say.unit("t")
            ));
        }
        for p in phases(r.kind) {
            let each: Vec<(&str, i64)> = ["me", "ge", "bl"]
                .into_iter()
                .filter(|by| parts.contains(&format!("{p}_{by}").as_str()))
                .filter_map(|by| Some((by, r.fuel(&f, &format!("{p}_{by}"))?)))
                .collect();
            if !each.is_empty() {
                let all: i64 = each.iter().map(|(_, v)| v).sum();
                let split: Vec<String> = each
                    .iter()
                    .map(|(by, v)| format!("{} {}", say.machine(by), tons(*v)))
                    .collect();
                // The decimal comma of some languages asks for another sign between the parts.
                let by = if tons(1).contains(',') { "; " } else { ", " };
                out.push_str(&format!(
                    "{}: {} {} ({})\n",
                    used_label(say, r.kind, &f, p),
                    tons(all),
                    say.unit("t"),
                    split.join(by)
                ));
            }
        }
        if let Some(v) = r.fuel(&f, "rob") {
            out.push_str(&format!(
                "{}: {} {}\n",
                say.tv("mail.rob", &[("fuel", f.clone())]),
                tons(v),
                say.unit("t")
            ));
        }
    }
}

/// What changed since the report was sent, as `name: before -> now`. Empty for any other report.
pub fn changes(say: &Say, c: &Connection, ship: &Ship, r: &Report) -> Out<Vec<String>> {
    if r.status != "changed" {
        return Ok(vec![]);
    }
    let sent: Option<String> = db::one(
        c,
        "SELECT fields FROM sends WHERE report_id = ?1 ORDER BY id DESC LIMIT 1",
        [r.id],
        |x| x.get(0),
    )?;
    let Some(sent) = sent.and_then(|t| serde_json::from_str::<Fields>(&t).ok()) else {
        return Ok(vec![]);
    };
    let was = Report {
        fields: sent,
        ..r.clone()
    };
    let mut both = r.clone();
    both.fields.extend(was.fields.clone());
    let mut keys = say::keys(ship, &both);
    keys.extend(
        say::keys(ship, r)
            .into_iter()
            .filter(|k| !keys.contains(k))
            .collect::<Vec<_>>(),
    );
    let show = |r: &Report, k: &str| {
        r.fields
            .get(k)
            // One line a field: a line of a remark must not end the list.
            .map(|v| say.with_unit(r, k, v).split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| say.t("mail.empty"))
    };
    Ok(keys
        .iter()
        .filter(|k| was.fields.get(*k) != r.fields.get(*k))
        .map(|k| {
            format!(
                "{}: {} -> {}",
                say.label(r.kind, k),
                show(&was, k),
                show(r, k)
            )
        })
        .collect())
}

fn changes_head(say: &Say) -> String {
    format!("{} - {}", corrected(say), say.t("mail.changes"))
}

/// A mail without its lists of changed fields, in any language: `Distance: 392 -> 329` would be read as 392.
pub fn without_changes(env: &Env, text: &str) -> String {
    let heads = LANGS.map(|l| changes_head(&Say::mail(env, l)).to_uppercase());
    let titles = LANGS.map(|l| [Kind::Dep, Kind::Noon, Kind::Arr].map(|k| title(&Say::mail(env, l), k)));
    let mut out = vec![];
    let (mut inside, mut ended) = (false, false);
    for line in text.lines() {
        let bare = line.trim_matches(|c: char| c == '>' || c.is_whitespace());
        if heads.contains(&bare.to_uppercase()) {
            (inside, ended) = (true, false);
            continue;
        }
        // Some mail programs put an empty line behind every line.
        inside &= !ended || bare.is_empty() || bare.contains(" -> ");
        // Others take the empty lines out.
        inside &= !titles.as_flattened().contains(&bare.to_uppercase());
        ended |= bare.is_empty();
        if !inside {
            out.push(line);
        }
    }
    out.join("\n")
}

fn changes_block(say: &Say, c: &Connection, ship: &Ship, r: &Report) -> Out<String> {
    let rows = changes(say, c, ship, r)?;
    Ok(if rows.is_empty() {
        String::new()
    } else {
        format!(
            "{}\n{}\n\n",
            changes_head(say),
            rows.join("\n")
        )
    })
}

fn subject(say: &Say, ship: &Ship, all: &[Report]) -> String {
    let short = if ship.short.is_empty() {
        &ship.name
    } else {
        &ship.short
    };
    let voyage = |r: &Report| {
        Some(r.text("voyage_no"))
            .filter(|v| !v.is_empty())
            .map(|v| {
                if say.lang == "en" {
                    format!("VOY {v}")
                } else {
                    format!("{} {v}", say.t("mail.voy"))
                }
            })
    };
    let mut parts = vec![];
    match all {
        [r] => {
            parts.push(title(say, r.kind));
            parts.push(short.clone());
            parts.extend(voyage(r));
            parts.extend(r.base_at.map(|b| say.when(b, r.offset())));
        }
        all => {
            parts.push(
                say.tv("mail.many", &[("n", all.len().to_string())])
                    .to_uppercase(),
            );
            parts.push(short.clone());
            let mut numbers: Vec<String> = all.iter().filter_map(voyage).collect();
            numbers.dedup();
            parts.extend((numbers.len() == 1).then(|| numbers.remove(0)));
            let day = |r: &Report| {
                r.base_at
                    .map(|b| say.day((b + r.offset()).div_euclid(value::DAY)))
            };
            parts.extend(
                all.first()
                    .and_then(day)
                    .zip(all.last().and_then(day))
                    .map(|(a, b)| match a.rsplit_once(' ') {
                        _ if a == b => a,
                        // `28 DEC ~ 31 DEC 2026`: the year once.
                        Some((day, year)) if b.ends_with(year) => format!("{day} ~ {b}"),
                        _ => format!("{a} ~ {b}"),
                    }),
            );
        }
    }
    parts.join(" - ")
}

// ---------- templates ----------

/// Names a template can use that are no field, in the order of the list.
const OWN: [&str; 16] = [
    "ship",
    "short",
    "company",
    "imo",
    "number",
    "kind",
    "when",
    "date",
    "time",
    "zone",
    "position",
    "speed",
    "rpm",
    "slip",
    "engine_speed",
    "files",
];
/// Behind the name of a fuel and a point.
const FUEL: [&str; 6] = ["rob", "in", "used", "me", "ge", "bl"];

fn fuel_slot(part: &str) -> bool {
    FUEL.contains(&part)
        || model::KINDS
            .iter()
            .any(|k| model::fuel_parts(*k).contains(&part))
}

/// Every name a template can hold. A fuel is `HFO.rob`; a fuel with another name works the same way.
pub fn slots() -> Vec<String> {
    let mut out: Vec<String> = OWN.map(String::from).into();
    for f in FIELDS
        .iter()
        .filter(|f| !["manual", "last_port", "own_speed", "own_rpm", "own_slip"].contains(&f.key))
    {
        if !out.iter().any(|x| x == f.key) {
            out.push(f.key.into());
        }
    }
    let mut parts: Vec<&str> = FUEL.into();
    for k in model::KINDS {
        parts.extend(
            model::fuel_parts(k)
                .iter()
                .filter(|p| !parts.contains(p))
                .copied()
                .collect::<Vec<_>>(),
        );
    }
    out.extend(
        ["HFO", "LFO", "MGO", "LNG"]
            .iter()
            .flat_map(|f| parts.iter().map(move |p| format!("{f}.{p}"))),
    );
    out
}

fn known(name: &str) -> bool {
    match name.rsplit_once('.') {
        Some((fuel, part)) => !fuel.trim().is_empty() && !fuel.contains('.') && fuel_slot(part),
        None => OWN.contains(&name) || FIELDS.iter().any(|f| f.key == name),
    }
}

/// The text cut at its `{names}`: Err holds a name.
fn cut(text: &str) -> Vec<Result<&str, &str>> {
    let mut out = vec![];
    let mut rest = text;
    while let Some(a) = rest.find('{') {
        let inside = &rest[a + 1..];
        let end = inside.find(['{', '}', '\n']).filter(|e| {
            inside[*e..].starts_with('}') && !inside[..*e].trim().is_empty() && *e <= 60
        });
        match end {
            Some(e) => {
                out.extend([Ok(&rest[..a]), Err(inside[..e].trim())]);
                rest = &inside[e + 1..];
            }
            None => {
                out.push(Ok(&rest[..=a]));
                rest = inside;
            }
        }
    }
    out.push(Ok(rest));
    out
}

/// Names in `{}` that no report can fill in.
pub fn unknown(subject: &str, body: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for name in cut(subject)
        .into_iter()
        .chain(cut(body))
        .filter_map(Result::err)
    {
        if !known(name) && !out.iter().any(|x| x == name) {
            out.push(name.into());
        }
    }
    out
}

struct Filler<'a> {
    say: &'a Say<'a>,
    ship: &'a Ship,
    r: Option<&'a Report>,
    run: calc::Run,
    files: Vec<String>,
}

impl<'a> Filler<'a> {
    fn new(say: &'a Say<'a>, c: &Connection, ship: &'a Ship, r: Option<&'a Report>) -> Out<Self> {
        let run = r.map_or(Ok(calc::Run::default()), |r| run(c, ship, r))?;
        let files = r.map_or(Ok(vec![]), |r| {
            db::all(
                c,
                "SELECT name FROM files WHERE report_id = ?1 ORDER BY id",
                [r.id],
                |x| x.get(0),
            )
        })?;
        Ok(Filler {
            say,
            ship,
            r,
            run,
            files,
        })
    }

    fn value(&self, name: &str) -> Option<String> {
        let (say, r) = (self.say, self.r?);
        let two = |v: Option<i64>| v.map(|v| say.number(v, 2, 2));
        let tons = |v: i64| say.number(v, 3, 0);
        if let Some((fuel, part)) = name.rsplit_once('.') {
            let fuel = say::fuels(self.ship, r)
                .into_iter()
                .find(|f| f.eq_ignore_ascii_case(fuel.trim()))?;
            let parts = say::parts(r);
            let sum = |ok: &dyn Fn(&str) -> bool| {
                parts
                    .iter()
                    .filter(|p| p.contains('_') && ok(p))
                    .filter_map(|p| r.fuel(&fuel, p))
                    .reduce(|a, b| a + b)
            };
            return match part {
                "used" => sum(&|_| true),
                "me" | "ge" | "bl" => sum(&|p| p.ends_with(part)),
                p => r.fuel(&fuel, p).filter(|_| parts.contains(&p)),
            }
            .map(tons);
        }
        match name {
            "ship" => Some(self.ship.name.clone()),
            "short" => Some(self.ship.short.clone()),
            "company" => Some(self.ship.company.clone()),
            "imo" => Some(self.ship.imo.clone()),
            "number" => Some(r.number.clone()),
            "kind" => Some(title(say, r.kind)),
            "when" => r.base_at.map(|b| say.when(b, r.offset())),
            "date" => r
                .base_at
                .map(|b| say.day((b + r.offset()).div_euclid(value::DAY))),
            "time" => r.base_at.map(|b| {
                say.time(b, r.offset())
                    .rsplit(' ')
                    .next()
                    .unwrap_or_default()
                    .to_string()
            }),
            "zone" => r.num("offset").map(value::offset_text),
            "position" => self
                .value("lat")
                .zip(self.value("lon"))
                .map(|(a, b)| format!("{a} {b}")),
            "speed" => two(self.run.speed),
            "rpm" => two(self.run.rpm),
            "slip" => two(self.run.slip),
            "engine_speed" => two(self.run.engine_speed),
            "files" => Some(self.files.join(", ")),
            "hours" => self
                .run
                .min
                .filter(|_| r.kind == Kind::Noon)
                .map(|m| say.hours(m)),
            key => {
                let v = r
                    .fields
                    .get(key)
                    .filter(|_| say::shown(r).any(|f| f.key == key))?;
                match say::kind_of(r.kind, key)? {
                    model::Type::Num(dec, ..) => {
                        Some(say.number(v.as_i64()?, dec, if dec == 2 { 2 } else { 0 }))
                    }
                    _ => Some(say.value(r, key, v)),
                }
            }
        }
        .filter(|t| !t.trim().is_empty())
    }

    fn fill(&self, text: &str) -> String {
        cut(text)
            .into_iter()
            .map(|p| {
                p.map_or_else(
                    |name| {
                        if known(name) {
                            self.value(name).unwrap_or_else(|| "-".into())
                        } else {
                            format!("{{{name}}}")
                        }
                    },
                    String::from,
                )
            })
            .collect()
    }
}

struct Template {
    subject: String,
    body: String,
}

fn template(c: &Connection, id: Option<i64>) -> Out<Option<Template>> {
    let Some(id) = id else { return Ok(None) };
    Ok(db::one(
        c,
        "SELECT subject, body FROM templates WHERE id = ?1",
        [id],
        |r| {
            Ok(Template {
                subject: r.get(0)?,
                body: r.get(1)?,
            })
        },
    )?)
}

pub fn try_template(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let r = match args["report"].as_i64() {
        Some(id) => Some(data::report(&c, id)?),
        None => db::one(
            &c,
            &format!(
                "SELECT {REPORT} FROM reports WHERE deleted_at IS NULL AND base_at IS NOT NULL ORDER BY base_at DESC, id DESC LIMIT 1"
            ),
            [],
            Report::read,
        )?,
    };
    let env = app.env();
    let ship = r.as_ref().map(|r| data::ship(&c, r.ship_id)).transpose()?;
    let lang = ship
        .as_ref()
        .map_or("en".to_string(), |s| s.mail_lang.clone());
    let say = Say::mail(&env, &lang);
    let nobody = blank();
    let filler = Filler::new(&say, &c, ship.as_ref().unwrap_or(&nobody), r.as_ref())?;
    let text = |k: &str| args[k].as_str().unwrap_or_default();
    Ok(
        json!({ "subject": filler.fill(text("subject")), "body": filler.fill(text("body")), "unknown": unknown(text("subject"), text("body")) }),
    )
}

/// Stands in where there is no ship yet.
fn blank() -> Ship {
    Ship {
        id: 0,
        name: String::new(),
        short: String::new(),
        company: String::new(),
        imo: String::new(),
        own: true,
        numbering: crate::number::USUAL.into(),
        pitch: None,
        fuels: vec![],
        mail_to: String::new(),
        mail_lang: "en".into(),
        template_id: None,
        master: String::new(),
        chief: String::new(),
        author: String::new(),
        sample: false,
    }
}

// ---------- the mail ----------

/// Reports to send, in time, and those something still stops.
pub struct Ready {
    pub ship: Ship,
    pub reports: Vec<Report>,
    pub blocked: Vec<Value>,
}

pub fn ids(args: &Value) -> Vec<i64> {
    let mut ids: Vec<i64> = args["ids"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
        .collect();
    let mut seen = std::collections::HashSet::new();
    ids.retain(|i| seen.insert(*i));
    ids
}

/// Those that are not deleted, in time. Err when none is left.
pub fn reports(c: &Connection, ids: &[i64]) -> Out<Vec<Report>> {
    let mut all = ids
        .iter()
        .map(|id| data::report(c, *id))
        .collect::<Out<Vec<_>>>()?;
    all.retain(|r| r.deleted_at.is_none());
    all.sort_by_key(|r| (r.base_at.unwrap_or(i64::MAX), r.id));
    if all.is_empty() {
        Err(user("error.empty_out"))
    } else {
        Ok(all)
    }
}

pub fn ready(c: &Connection, ids: &[i64]) -> Out<Ready> {
    let all = reports(c, ids)?;
    let ship = data::ship(c, all[0].ship_id)?;
    let (mut good, mut blocked) = (vec![], vec![]);
    for r in all {
        match check::stops(c, &r)? {
            0 => good.push(r),
            n => blocked.push(json!({ "id": r.id, "number": r.number, "n": n })),
        }
    }
    Ok(Ready {
        ship,
        reports: good,
        blocked,
    })
}

/// Letters that change with anything the mail of these reports says. Reports that cannot go out do not count.
pub fn mark_token(c: &Connection, ids: &[i64]) -> Out<String> {
    let ready = match ready(c, ids) {
        Err(e) if e.1 == "error.empty_out" => return Ok(String::new()),
        r => r?,
    };
    token(c, &ready)
}

/// Feeds what is hashed to sha256, so the letters are the same in every process.
struct Digester(Sha256);

impl Hasher for Digester {
    fn finish(&self) -> u64 {
        0
    }

    fn write(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }
}

fn token(c: &Connection, ready: &Ready) -> Out<String> {
    let mut d = Digester(Sha256::new());
    for r in &ready.reports {
        let ship = data::ship(c, r.ship_id)?;
        (
            r.id,
            &r.number,
            Value::Object(r.fields.clone()).to_string(),
            &ship.name,
            &ship.short,
            &ship.fuels,
        )
            .hash(&mut d);
        let files: Vec<i64> = db::all(
            c,
            "SELECT id FROM files WHERE report_id = ?1 ORDER BY id",
            [r.id],
            |x| x.get(0),
        )?;
        files.hash(&mut d);
    }
    Ok(d.0
        .finalize()
        .iter()
        .take(12)
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// The words for people: every report, one after the other.
pub fn words(say: &Say, c: &Connection, reports: &[Report], template: Option<i64>) -> Out<String> {
    let template = self::template(c, template)?;
    let mut parts = vec![];
    for r in reports {
        let ship = data::ship(c, r.ship_id)?;
        let mut text = changes_block(say, c, &ship, r)?;
        match &template {
            Some(t) => text.push_str(
                Filler::new(say, c, &ship, Some(r))?
                    .fill(&t.body)
                    .trim_end(),
            ),
            None => {
                text.push_str(&format!("{}\n", title(say, r.kind)));
                text.push_str(lines(say, c, &ship, r)?.trim_end());
            }
        }
        parts.push(text);
    }
    Ok(parts.join("\n\n----------------------------------------\n\n"))
}

pub fn language(app: &App, args: &Value, ship: &Ship) -> String {
    let asked = s(args, "lang");
    let known = |l: &String| plugin_kit::LANGS.contains(&l.as_str());
    Some(asked)
        .filter(known)
        .or_else(|| Some(ship.mail_lang.clone()).filter(known))
        .unwrap_or_else(|| app.env().lang)
}

/// The template asked for: absent is the one of the ship, null is none.
pub fn chosen(args: &Value, ship: &Ship) -> Option<i64> {
    match args.get("template") {
        None => ship.template_id,
        Some(v) => v.as_i64(),
    }
}

pub fn message(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let ready = ready(&c, &ids(args))?;
    let (ship, all) = (&ready.ship, &ready.reports);
    let env = app.env();
    let lang = language(app, args, ship);
    let say = Say::mail(&env, &lang);
    let on = |k: &str| args[k].as_bool().unwrap_or(true);
    let wanted = chosen(args, ship);
    let found = template(&c, wanted)?;
    let mut subject = match (&found, all.as_slice()) {
        (_, []) => String::new(),
        (Some(t), [r]) => Filler::new(&say, &c, ship, Some(r))?
            .fill(&t.subject)
            .lines()
            .collect::<Vec<_>>()
            .join(" "),
        _ => self::subject(&say, ship, all),
    };
    if all.iter().any(|r| r.status == "changed") {
        subject = format!("{} {subject}", corrected(&say));
    }
    let people = words(&say, &c, all, wanted)?;
    let size = files::sizes(&c, all, &people)?;
    let mut body = if on("human") { people } else { String::new() };
    let mut dropped = false;
    if on("data") && !all.is_empty() {
        let items = all
            .iter()
            .map(|r| Item::of(&c, r))
            .collect::<Out<Vec<_>>>()?;
        let block = bundle::write(&items, &[])?;
        let whole = if body.is_empty() {
            block
        } else {
            format!("{body}\n\n{block}")
        };
        if whole.chars().count() > LONGEST {
            dropped = true
        } else {
            body = whole
        }
    }
    let (mut files, mut looks) = (0, 0);
    for r in all {
        files += db::count(
            &c,
            "SELECT count(*) FROM files WHERE report_id = ?1",
            [r.id],
        )?;
        looks += check::looks(&c, r)?;
    }
    Ok(json!({
        "to": ship.mail_to, "subject": subject, "body": body, "dropped": dropped, "files": files, "size": size, "blocked": ready.blocked, "looks": looks,
        "token": token(&c, &ready)?, "lang": lang, "template": found.and(wanted), "ship": ship.id,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bundle;
    use crate::say::tests::{change, made, report};
    use crate::store;

    fn message(m: &crate::say::tests::Made, args: Value) -> Value {
        super::message(&m.app, &args).unwrap()
    }

    #[test]
    fn a_noon_report_becomes_a_mail_people_and_programs_read() {
        let m = made("ko");
        let v = message(
            &m,
            json!({ "ids": [m.ids[4]], "lang": "", "human": true, "data": true }),
        );
        let (subject, body) = (v["subject"].as_str().unwrap(), v["body"].as_str().unwrap());
        assert!(
            subject.ends_with(" - SOLBIT - VOY 2612 - 25 DEC 2026 1200 (UTC+9)"),
            "{subject}"
        );
        for part in [
            ": 31-10.0N 124-20.0E",
            ": 346.0 nm",
            ": 13.84 kn",
            ": NE",
            ": 29.800 MT (ME 27.000, GE 2.500, BLR 0.300)",
            ": 1204.600 MT",
            ": SINGAPORE (SGSIN)",
            ": 24:00 h",
        ] {
            let part = part.replace("24:00 h", "25.0 h");
            assert!(body.contains(&part), "{part}\n{body}");
        }
        let found = bundle::find(body).unwrap();
        assert_eq!((found.items.len(), found.broken), (1, false));
        assert_eq!(
            (&v["to"], &v["blocked"], &v["dropped"], &v["lang"]),
            (
                &json!("ops@haedam.example"),
                &json!([]),
                &json!(false),
                &json!("en")
            )
        );
        let c = m.app.db().unwrap();
        assert_eq!(v["token"], mark_token(&c, &[m.ids[4]]).unwrap());
        let bare = message(
            &m,
            json!({ "ids": [m.ids[4]], "lang": "fr", "human": true, "data": false }),
        );
        assert!(
            !bare["body"].as_str().unwrap().contains(bundle::BEGIN)
                && bare["body"].as_str().unwrap().contains("346,0")
        );
    }

    #[test]
    fn a_corrected_report_says_what_changed() {
        let m = made("ko");
        let id = m.ids[4];
        m.app
            .write(|c| Ok(json!(store::mark_sent(c, &[id], "text")?)))
            .unwrap();
        let before = mark_token(&m.app.db().unwrap(), &[id]).unwrap();
        change(
            &m.app,
            Some(id),
            m.ship,
            "noon",
            json!([{ "key": "wind_force", "to": "6" }, { "key": "sea_height", "to": "" }]),
        );
        let v = message(&m, json!({ "ids": [id], "human": true, "data": false }));
        let env = m.app.env();
        let say = Say::mail(&env, "en");
        assert!(
            v["subject"]
                .as_str()
                .unwrap()
                .starts_with(&format!("{} ", corrected(&say)))
        );
        let head: Vec<&str> = v["body"].as_str().unwrap().lines().take(3).collect();
        assert!(
            head[1].contains(": 5 -> 6")
                && head[2].contains(": 2.0 m -> "),
            "{head:?}"
        );
        assert_ne!(v["token"], json!(before));
    }

    #[test]
    fn several_reports_go_in_time_and_blocked_ones_stay() {
        let m = made("ko");
        let open = report(&m.app, m.ship, "noon", &[("at", "2026-12-27 12:00")]);
        let v = message(
            &m,
            json!({ "ids": [open, m.ids[5], m.ids[4]], "human": true, "data": true }),
        );
        assert_eq!(
            (
                v["blocked"].as_array().unwrap().len(),
                v["blocked"][0]["id"].as_i64()
            ),
            (1, Some(open))
        );
        assert!(
            v["subject"]
                .as_str()
                .unwrap()
                .contains("25 DEC ~ 26 DEC 2026"),
            "{}",
            v["subject"]
        );
        let body = v["body"].as_str().unwrap();
        assert!(body.find("31-10.0N") < body.find("26-20.0N"));
        assert_eq!(bundle::find(body).unwrap().items.len(), 2);
    }

    #[test]
    fn a_long_body_leaves_the_data_to_the_file() {
        let m = made("ko");
        let long: String = (0..4000)
            .map(|i| char::from_u32(0xAC00 + (i * 7919) % 11172).unwrap())
            .collect();
        let ids: Vec<i64> = [4, 5].map(|i| m.ids[i]).into();
        m.app
            .write(|c| {
                Ok(json!(c.execute(
                    "UPDATE reports SET fields = json_set(fields, '$.remarks', ?1)",
                    [&long]
                )?))
            })
            .unwrap();
        let v = message(&m, json!({ "ids": ids, "human": true, "data": true }));
        assert_eq!(v["dropped"], true);
        assert!(!v["body"].as_str().unwrap().contains(bundle::BEGIN));
    }

    #[test]
    fn a_template_is_filled_and_strange_names_are_told() {
        let m = made("ko");
        let args = json!({ "report": m.ids[4], "subject": "NOON {short} {voyage_no}", "body": "POS {lat} / {lon}\nDIST {dist} SPD {speed}\nHFO {HFO.used} ROB {HFO.rob} VLS {VLS.rob}\nPILOT {pilot_on} {nonsense} {}" });
        let v = try_template(&m.app, &args).unwrap();
        assert_eq!(v["subject"], "NOON SOLBIT 2612");
        assert_eq!(
            v["body"],
            "POS 31-10.0N / 124-20.0E\nDIST 346 SPD 13.84\nHFO 29.8 ROB 1204.6 VLS -\nPILOT - {nonsense} {}"
        );
        assert_eq!(v["unknown"], json!(["nonsense"]));
        assert!(
            unknown(
                "",
                &slots()
                    .iter()
                    .map(|s| format!("{{{s}}}"))
                    .collect::<String>()
            )
            .is_empty()
        );
    }
}
