//! How values read in a mail, on a paper and in a file: the dates, decimals and units of a language.
use crate::data::{Report, Ship};
use crate::model::{self, FIELDS, Field, Kind, Type};
use crate::{label, ports, value};
use plugin_kit::Env;
use plugin_kit::serde_json::Value;

const MONTHS: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];

pub struct Say<'a> {
    pub env: &'a Env,
    pub lang: &'a str,
    /// Of a mail: old mail programs on board break anything that is not ASCII, so an English one holds nothing else.
    pub mail: bool,
}

/// Up to one side of the decimal point and the other. `keep`: decimals that stay although they are 0.
fn digits(v: i64, dec: u32, keep: u32) -> (String, String) {
    let p = 10_i64.pow(dec);
    let mut part = if dec == 0 {
        String::new()
    } else {
        format!("{:0w$}", v.abs() % p, w = dec as usize)
    };
    while part.len() > keep as usize && part.ends_with('0') {
        part.pop();
    }
    ((v.abs() / p).to_string(), part)
}

pub fn ascii(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            c if c.is_ascii() => out.push(c),
            '°' => out.push_str("deg"),
            '’' | '‘' | '′' => out.push('\''),
            '–' | '—' | '−' => out.push('-'),
            '\u{a0}' | '\u{202f}' => out.push(' '),
            '³' | '㎥' => out.push_str(if c == '³' { "3" } else { "m3" }),
            _ => {}
        }
    }
    out
}

impl<'a> Say<'a> {
    pub fn paper(env: &'a Env, lang: &'a str) -> Self {
        Say {
            env,
            lang,
            mail: false,
        }
    }

    pub fn mail(env: &'a Env, lang: &'a str) -> Self {
        Say {
            env,
            lang,
            mail: true,
        }
    }

    fn plain(&self) -> bool {
        self.mail && self.lang == "en"
    }

    fn own(&self, text: String) -> String {
        // Until a language file is there its texts are those of another one; those are better than none.
        let english = !text.chars().any(|c| !c.is_ascii() && c.is_alphabetic());
        if self.plain() && english {
            ascii(&text)
        } else {
            text
        }
    }

    pub fn t(&self, key: &str) -> String {
        self.own(self.env.texts.t(self.lang, key, &[]))
    }

    pub fn tv(&self, key: &str, vars: &[(&str, String)]) -> String {
        vars.iter()
            .fold(self.t(key), |s, (k, v)| s.replace(&format!("{{{k}}}"), v))
    }

    pub fn label(&self, kind: Kind, key: &str) -> String {
        match model::fuel_of(key) {
            // The name of a fuel is the person's own.
            Some((name, part)) => {
                let part = label::label(self.env, self.lang, kind, &model::fuel_key("\u{1}", part));
                self.own(part).replace('\u{1}', name)
            }
            None => self.own(label::label(self.env, self.lang, kind, key)),
        }
    }

    /// Main engine, generators, boiler.
    pub fn machine(&self, by: &str) -> String {
        match (self.plain(), by) {
            (true, "me") => "ME".into(),
            (true, "ge") => "GE".into(),
            (true, "bl") => "BLR".into(),
            _ => self.t(&format!("fuel.{by}")),
        }
    }

    pub fn unit(&self, unit: &str) -> String {
        if unit.is_empty() || unit == "MT" || unit == "TEU" {
            return unit.into();
        }
        if self.plain() {
            return match unit {
                "t" => "MT",
                "M3" => "m3",
                "deg" => "deg",
                "oclock" => "o'clock",
                u => u,
            }
            .into();
        }
        self.env.texts.t(self.lang, &format!("unit.{unit}"), &[])
    }

    fn point(&self) -> char {
        if matches!(self.lang, "es" | "fr" | "pt-BR") {
            ','
        } else {
            '.'
        }
    }

    /// `1028.600`, for a mail or a cell a program may read.
    pub fn number(&self, v: i64, dec: u32, keep: u32) -> String {
        let (whole, part) = digits(v, dec, keep);
        let sign = if v < 0 { "-" } else { "" };
        if part.is_empty() {
            format!("{sign}{whole}")
        } else {
            format!("{sign}{whole}{}{part}", self.point())
        }
    }

    /// `1,028.6`, for people.
    pub fn grouped(&self, v: i64, dec: u32, keep: u32) -> String {
        let (whole, part) = digits(v, dec, keep);
        let by = match self.lang {
            "es" | "pt-BR" => '.',
            "fr" => '\u{202f}',
            _ => ',',
        };
        let mut out = String::from(if v < 0 { "-" } else { "" });
        for (i, c) in whole.chars().enumerate() {
            if i > 0 && (whole.len() - i).is_multiple_of(3) {
                out.push(by);
            }
            out.push(c);
        }
        if !part.is_empty() {
            out.push(self.point());
            out.push_str(&part);
        }
        out
    }

    pub fn day(&self, day: i64) -> String {
        let (y, m, d) = value::civil(day);
        match self.lang {
            "en" if self.mail => format!("{d:02} {} {y}", MONTHS[m as usize - 1]),
            "es" | "fr" | "pt-BR" => format!("{d:02}/{m:02}/{y}"),
            _ => value::day_text(day),
        }
    }

    /// `31 DEC 2026 1200`, without the zone.
    pub fn time(&self, utc: i64, offset: i64) -> String {
        let (day, m) = (
            (utc + offset).div_euclid(value::DAY),
            (utc + offset).rem_euclid(value::DAY),
        );
        let colon = if self.plain() { "" } else { ":" };
        format!("{} {:02}{colon}{:02}", self.day(day), m / 60, m % 60)
    }

    pub fn when(&self, utc: i64, offset: i64) -> String {
        format!(
            "{} ({})",
            self.time(utc, offset),
            value::offset_text(offset)
        )
    }

    /// `24.0`, or `24:10` when that is no whole tenth.
    pub fn hours(&self, min: i64) -> String {
        if min % 6 == 0 {
            self.number(min / 6, 1, 1)
        } else {
            format!("{}:{:02}", min / 60, min % 60)
        }
    }

    /// `SINGAPORE (SGSIN)`
    pub fn port(&self, v: &Value) -> String {
        let (code, name) = (v["code"].as_str(), v["name"].as_str().unwrap_or_default());
        match code.and_then(ports::by_code) {
            Some(p) if self.plain() => format!("{} ({})", ascii(p.name).to_uppercase(), p.code),
            Some(p) if self.mail => format!("{} ({})", p.label(self.lang), p.code),
            _ => ports::label(code, name, self.lang),
        }
    }

    pub fn option(&self, v: &str) -> String {
        match v {
            "sea" | "port" | "transit" | "laden" | "ballast" | "with" | "against" => {
                self.t(&format!("opt.{v}"))
            }
            "M3" => self.unit(v),
            _ => v.into(),
        }
    }

    /// The value of a field as people read it, without its unit. `zone`: say the zone of a time also when it is that of the report.
    pub fn value(&self, r: &Report, key: &str, v: &Value) -> String {
        let of = kind_of(r.kind, key);
        let n = v.as_i64().unwrap_or_default();
        match of {
            Some(Type::Num(dec, ..)) if self.mail => {
                self.number(n, dec, if key == "cargo" { 0 } else { dec })
            }
            Some(Type::Num(dec, ..)) => self.grouped(
                n,
                dec,
                if dec == 2 {
                    2
                } else {
                    u32::from(dec > 0 && key != "cargo")
                },
            ),
            Some(Type::Time) => {
                let own = offset_for(r, key);
                if own == r.offset() {
                    self.time(n, own)
                } else {
                    self.when(n, own)
                }
            }
            Some(Type::Span) => self.hours(n),
            Some(Type::Port) => self.port(v),
            Some(Type::Pick(_)) => self.option(v.as_str().unwrap_or_default()),
            Some(Type::Yes) => self.t("opt.yes"),
            Some(Type::Anchorages) => {
                let at = |t: &Value| t.as_i64().map_or("-".into(), |t| self.time(t, r.offset()));
                let one = |a: &Value| {
                    format!(
                        "{} {} ~ {}",
                        a["place"].as_str().unwrap_or_default(),
                        at(&a["down"]),
                        at(&a["up"])
                    )
                    .trim()
                    .to_string()
                };
                v.as_array()
                    .into_iter()
                    .flatten()
                    .map(one)
                    .collect::<Vec<_>>()
                    .join("; ")
            }
            Some(kind) => value::text(kind, v, r.offset())
                .as_str()
                .unwrap_or_default()
                .to_string(),
            None => String::new(),
        }
    }

    pub fn with_unit(&self, r: &Report, key: &str, v: &Value) -> String {
        let unit = if key == "cargo" {
            r.text("cargo_unit")
        } else {
            unit_of(r.kind, key)
        };
        let text = self.value(r, key, v);
        let unit = self.unit(unit);
        if unit.is_empty() {
            text
        } else {
            format!("{text} {unit}")
        }
    }
}

pub fn kind_of(kind: Kind, key: &str) -> Option<Type> {
    match model::fuel_of(key) {
        Some((_, part)) => model::fuel_parts(kind)
            .contains(&part)
            .then_some(model::FUEL_TYPE),
        None => model::field(kind, key).map(|f| f.kind),
    }
}

pub fn unit_of(kind: Kind, key: &str) -> &'static str {
    if model::fuel_of(key).is_some() {
        "t"
    } else {
        model::field(kind, key).map_or("", |f| f.unit)
    }
}

/// The zone a time of the report is written in.
pub fn offset_for(r: &Report, key: &str) -> i64 {
    if key == "eta" {
        r.num("eta_offset").unwrap_or(r.offset())
    } else {
        r.offset()
    }
}

/// The fields that count where the ship is, in the order of the screen, without the fuels.
pub fn shown(r: &Report) -> impl Iterator<Item = &'static Field> {
    let (kind, place) = (r.kind, r.text("place").to_string());
    FIELDS.iter().filter(move |f| f.shows(kind, &place))
}

/// The parts of a fuel that count where the ship is: in port nothing drives it.
pub fn parts(r: &Report) -> Vec<&'static str> {
    model::fuel_parts(r.kind)
        .iter()
        .copied()
        .filter(|p| !(r.in_port() && *p == "sea_me"))
        .collect()
}

/// Those of the ship, then others the report has.
pub fn fuels(ship: &Ship, r: &Report) -> Vec<String> {
    let mut out = ship.fuels.clone();
    for (name, _) in r.fields.keys().filter_map(|k| model::fuel_of(k)) {
        if !out.iter().any(|f| f == name) {
            out.push(name.to_string());
        }
    }
    out
}

/// Every key that counts, in the order of the screen, with the fuels where the screen has them.
pub fn keys(ship: &Ship, r: &Report) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut fueled = false;
    let fuel = |out: &mut Vec<String>| {
        for f in fuels(ship, r) {
            out.extend(parts(r).iter().map(|p| model::fuel_key(&f, p)));
        }
    };
    for f in shown(r) {
        if !fueled
            && model::GROUPS.iter().position(|g| *g == f.group)
                > model::GROUPS.iter().position(|g| *g == "fuel")
        {
            fuel(&mut out);
            fueled = true;
        }
        out.push(f.key.into());
    }
    out
}

/// The text the contract sends for a stored field.
pub fn raw(r: &Report, key: &str) -> Value {
    match (kind_of(r.kind, key), r.fields.get(key)) {
        (Some(kind), Some(v)) => value::text(kind, v, offset_for(r, key)),
        _ => "".into(),
    }
}

/// What a file on the person's computer may be called.
pub fn file_name(text: &str) -> String {
    let kept: String = text
        .chars()
        .map(|c| {
            // `TEST/2026/001` stays one number.
            if "/\\|:".contains(c) {
                '-'
            } else if c.is_control() || "<>\"?*".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let short: String = kept
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(80)
        .collect();
    let short = short.trim_matches(['.', ' ', '-']).to_string();
    if short.is_empty() {
        "file".into()
    } else {
        short
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::app::This;
    use crate::{data, store};
    use plugin_kit::App;
    use plugin_kit::serde_json::json;
    use std::sync::Arc;

    pub struct Made {
        pub app: Arc<App>,
        pub ship: i64,
        /// Voyage 2611, then 2612, in time.
        pub ids: Vec<i64>,
    }

    pub fn report(app: &App, ship: i64, kind: &str, values: &[(&str, &str)]) -> i64 {
        let port = |k: &str, v: &str| {
            if ["port", "next_port"].contains(&k) {
                ports::by_code(v).map_or(
                    json!({ "code": null, "name": v }),
                    |p| json!({ "code": p.code, "name": p.name }),
                )
            } else {
                json!(v)
            }
        };
        let changes: Vec<Value> = values
            .iter()
            .map(|(k, v)| json!({ "key": k, "to": port(k, v) }))
            .collect();
        change(app, None, ship, kind, json!(changes))
    }

    pub fn change(app: &App, id: Option<i64>, ship: i64, kind: &str, changes: Value) -> i64 {
        let save = |c: &plugin_kit::rusqlite::Connection| {
            let (r, said) = store::save(
                c,
                id,
                ship,
                Kind::of(kind).unwrap(),
                &store::changes(&json!({ "changes": changes })),
            )?;
            assert!(
                said.errors.is_empty() && said.conflicts.is_empty(),
                "{kind}: {said:?}"
            );
            Ok(json!(r.id))
        };
        app.write(save).unwrap().as_i64().unwrap()
    }

    /// Two voyages of a made-up ship: 2611 is over, 2612 lacks today's noon.
    pub fn made(lang: &str) -> Made {
        let app = App::test(This, env!("CARGO_MANIFEST_DIR"), lang);
        let set = json!({ "changes": [
            { "key": "name", "to": "솔빛호" }, { "key": "short", "to": "SOLBIT" }, { "key": "company", "to": "HAEDAM" }, { "key": "pitch", "to": "5.8" }, { "key": "own", "to": true },
            { "key": "fuels", "to": ["HFO", "MGO"] }, { "key": "mail_to", "to": "ops@haedam.example" }, { "key": "mail_lang", "to": "en" }, { "key": "master", "to": "한서준" }, { "key": "chief", "to": "윤도현" }
        ] });
        let ship = app
            .write(|c| Ok(json!(store::save_ship(c, None, &store::changes(&set))?.0)))
            .unwrap()
            .as_i64()
            .unwrap();
        let mut ids = vec![];
        let mut add = |kind: &str, day: &str, values: &[(&str, &str)]| {
            let full: Vec<(&str, String)> = values
                .iter()
                .map(|(k, v)| {
                    (
                        *k,
                        v.strip_prefix('@')
                            .map_or_else(|| (*v).to_string(), |t| format!("{day} {t}")),
                    )
                })
                .collect();
            ids.push(report(
                &app,
                ship,
                kind,
                &full
                    .iter()
                    .map(|(k, v)| (*k, v.as_str()))
                    .collect::<Vec<_>>(),
            ));
        };
        add(
            "dep",
            "2026-12-20",
            &[
                ("offset", "UTC+8"),
                ("voyage_no", "2611"),
                ("port", "CNTAO"),
                ("next_port", "KRPUS"),
                ("last_line", "@09:30"),
                ("full_away", "@11:00"),
                ("sb_dist", "8"),
                ("sb_revs", "4000"),
                ("cargo", "52000"),
                ("cargo_unit", "MT"),
                ("draft_f", "11.2"),
                ("draft_a", "11.6"),
                ("fuel.HFO.port_ge", "3"),
                ("fuel.HFO.sb_me", "2"),
                ("fuel.HFO.rob", "1320.4"),
                ("fuel.MGO.rob", "117.8"),
                ("cyl_rob", "12000"),
            ],
        );
        add(
            "noon",
            "2026-12-21",
            &[
                ("offset", "UTC+9"),
                ("at", "@12:00"),
                ("place", "sea"),
                ("lat", "34-30.0N"),
                ("lon", "125-00.0E"),
                ("dist", "330"),
                ("revs", "112000"),
                ("fuel.HFO.sea_me", "26"),
                ("fuel.HFO.sea_ge", "2.5"),
                ("fuel.HFO.rob", "1291.9"),
                ("fuel.MGO.sea_me", "0"),
                ("fuel.MGO.rob", "117.8"),
            ],
        );
        add(
            "arr",
            "2026-12-22",
            &[
                ("offset", "UTC+9"),
                ("port", "KRPUS"),
                ("last_port", "yes"),
                ("standby", "@08:00"),
                ("first_line", "@11:00"),
                ("dist", "270"),
                ("revs", "92000"),
                ("sb_dist", "12"),
                ("draft_f", "11.1"),
                ("draft_a", "11.5"),
                ("fuel.HFO.sea_me", "22"),
                ("fuel.HFO.sb_me", "3"),
                ("fuel.HFO.rob", "1240"),
                ("fuel.MGO.rob", "117.8"),
                ("log_remarks", "연료 점검을 마치고 <b>이상 없이</b> 댐."),
                ("sea_cyl", "400"),
                ("cyl_rob", "11600"),
            ],
        );
        add(
            "dep",
            "2026-12-24",
            &[
                ("offset", "UTC+9"),
                ("voyage_no", "2612"),
                ("port", "KRPUS"),
                ("next_port", "SGSIN"),
                ("last_line", "@09:30"),
                ("full_away", "@11:00"),
                ("sb_dist", "9"),
                ("sb_revs", "4200"),
                ("cargo", "48000.5"),
                ("cargo_unit", "MT"),
                ("draft_f", "10.8"),
                ("draft_a", "11.4"),
                ("fuel.HFO.port_ge", "2.4"),
                ("fuel.HFO.port_bl", "0.8"),
                ("fuel.HFO.sb_me", "2.1"),
                ("fuel.HFO.sb_bl", "0.3"),
                ("fuel.HFO.rob", "1234.4"),
                ("fuel.MGO.rob", "117.8"),
            ],
        );
        add(
            "noon",
            "2026-12-25",
            &[
                ("offset", "UTC+9"),
                ("at", "@12:00"),
                ("place", "sea"),
                ("lat", "31-10.0N"),
                ("lon", "124-20.0E"),
                ("dist", "346"),
                ("revs", "120500"),
                ("fuel.HFO.sea_me", "27"),
                ("fuel.HFO.sea_ge", "2.5"),
                ("fuel.HFO.sea_bl", "0.3"),
                ("fuel.HFO.rob", "1204.6"),
                ("fuel.MGO.sea_me", "0"),
                ("fuel.MGO.rob", "117.8"),
                ("wind_dir", "NE"),
                ("wind_force", "5"),
                ("sea_height", "2.0"),
                ("to_go", "2167"),
                ("eta", "2026-12-31 20:00"),
            ],
        );
        add(
            "noon",
            "2026-12-26",
            &[
                ("offset", "UTC+8"),
                ("at", "@12:00"),
                ("place", "sea"),
                ("lat", "26-20.0N"),
                ("lon", "121-00.0E"),
                ("dist", "350"),
                ("revs", "122000"),
                ("fuel.HFO.sea_me", "26.8"),
                ("fuel.HFO.sea_ge", "2.5"),
                ("fuel.HFO.sea_bl", "0.3"),
                ("fuel.HFO.rob", "1175.0"),
                ("fuel.MGO.sea_me", "0"),
                ("fuel.MGO.rob", "117.8"),
                ("wind_dir", "NE"),
                ("wind_force", "4"),
                ("remarks", "날씨가 좋고 항해에 이상이 없음."),
            ],
        );
        Made { app, ship, ids }
    }

    #[test]
    fn numbers_and_times_read_as_the_language_writes_them() {
        let m = made("ko");
        let env = m.app.env();
        let (en, fr, ja) = (
            Say::mail(&env, "en"),
            Say::mail(&env, "fr"),
            Say::paper(&env, "ja"),
        );
        assert_eq!(
            (
                en.number(1_028_600, 3, 3),
                fr.number(1_028_600, 3, 3),
                ja.grouped(10578, 1, 1)
            ),
            ("1028.600".into(), "1028,600".into(), "1,057.8".into())
        );
        assert_eq!(
            (en.hours(1440), en.hours(1450), en.number(-160, 2, 2)),
            ("24.0".into(), "24:10".into(), "-1.60".into())
        );
        let r = data::report(&m.app.db().unwrap(), m.ids[4]).unwrap();
        let at = r.base_at.unwrap();
        assert_eq!(
            (en.when(at, 540), fr.when(at, 540), ja.when(at, 540)),
            (
                "25 DEC 2026 1200 (UTC+9)".into(),
                "25/12/2026 12:00 (UTC+9)".into(),
                "2026-12-25 12:00 (UTC+9)".into()
            )
        );
        assert_eq!(
            en.port(&json!({ "code": "SGSIN", "name": "Singapore" })),
            "SINGAPORE (SGSIN)"
        );
        assert_eq!(file_name("a/b<c>?"), "a-b c");
        assert_eq!(file_name("TEST/2026/001"), "TEST-2026-001");
        assert_eq!(file_name("../.."), "file");
    }
}
