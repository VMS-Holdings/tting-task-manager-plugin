//! Reads the values of a report out of a log or a mail without the model: a name with its value behind it.
use crate::mail;
use crate::model::{self, Kind, Type};
use crate::moment::{self, Clue, Is, Token};
use crate::say::{self, Say};
use crate::{ports, value};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{Env, LANGS};

/// What the text is held against.
#[derive(Debug, Clone)]
pub struct Hint {
    pub kind: Kind,
    /// sea, port or transit, of a noon report.
    pub place: String,
    pub offset: i64,
    /// Local day of a time without a date.
    pub day: i64,
    /// Local day of the last report, or today: a date without a year is near to it.
    pub near: i64,
    pub fuels: Vec<String>,
    pub south: bool,
    pub west: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub key: String,
    /// As the contract writes a value.
    pub to: Value,
    pub quote: String,
    /// Day and month could be the other way round.
    pub doubt: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Stock {
    Rob,
    In,
    Use,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Mark {
    Num(&'static str),
    Time(&'static str),
    Port(&'static str),
    /// The rest of the line.
    Text(&'static str),
    Stock(Stock),
    Machine(&'static str),
    Phase(&'static str),
    /// cyl, mesys, gesys, water
    Oil(&'static str),
    Wind,
    Sea,
    Swell,
    Draft,
    Voyage,
    Current,
    Noon,
    Said(&'static str, &'static str),
    /// Its number is worked out from others.
    Skip,
}
use Mark::*;

/// Longer ones first where one begins with another.
const PHRASES: &[(&str, Mark)] = &[
    ("NEXT PORT ETA", Time("eta")),
    ("NEXT PORT", Port("next_port")),
    ("DESTINATION", Port("next_port")),
    ("DEST", Port("next_port")),
    ("BOUND FOR", Port("next_port")),
    ("DEPARTURE PORT", Port("port")),
    ("ARRIVAL PORT", Port("port")),
    ("PORT OF DEPARTURE", Port("port")),
    ("PORT OF ARRIVAL", Port("port")),
    ("PRESENT PORT", Port("port")),
    ("DEPARTED FROM", Port("port")),
    ("DEPARTED", Port("port")),
    ("SAILED FROM", Port("port")),
    ("ARRIVED AT", Port("port")),
    ("ARRIVED", Port("port")),
    ("TOTAL DISTANCE", Skip),
    ("TOTAL DIST", Skip),
    ("DISTANCE TO GO", Num("to_go")),
    ("DIST TO GO", Num("to_go")),
    ("REMAINING DISTANCE", Num("to_go")),
    ("REMAINING DIST", Num("to_go")),
    ("DTG", Num("to_go")),
    ("TO GO", Num("to_go")),
    ("STANDBY DISTANCE", Num("sb_dist")),
    ("STANDBY DIST", Num("sb_dist")),
    ("SBY DIST", Num("sb_dist")),
    ("S/BY DIST", Num("sb_dist")),
    ("BAD WEATHER DIST", Num("bad_dist")),
    ("DISTANCE", Num("dist")),
    ("DIST", Num("dist")),
    ("STANDBY REV", Num("sb_revs")),
    ("SBY REV", Num("sb_revs")),
    ("REVOLUTIONS", Num("revs")),
    ("REVOLUTION", Num("revs")),
    ("REVS", Num("revs")),
    ("REV", Num("revs")),
    ("STEAMING TIME", Num("hours")),
    ("STEAMING HOURS", Num("hours")),
    ("STEAMING HRS", Num("hours")),
    ("ORDERED SPEED", Num("ordered_speed")),
    ("INSTRUCTED SPEED", Num("ordered_speed")),
    ("C/P SPEED", Num("ordered_speed")),
    ("ETA SPEED", Num("plan_speed")),
    ("PLANNED SPEED", Num("plan_speed")),
    ("EXPECTED SPEED", Num("plan_speed")),
    ("SPEED", Skip),
    ("SPD", Skip),
    ("RPM", Skip),
    ("SLIP", Skip),
    ("TOTAL", Skip),
    ("HEADING", Num("heading")),
    ("COURSE", Num("heading")),
    ("HDG", Num("heading")),
    ("M/E LOAD", Num("output")),
    ("ME LOAD", Num("output")),
    ("M/E OUTPUT", Num("output")),
    ("ME OUTPUT", Num("output")),
    ("GE1", Num("ge1")),
    ("GE2", Num("ge2")),
    ("GE3", Num("ge3")),
    ("GE4", Num("ge4")),
    ("G/E1", Num("ge1")),
    ("G/E2", Num("ge2")),
    ("G/E3", Num("ge3")),
    ("G/E4", Num("ge4")),
    ("CARGO", Num("cargo")),
    ("DRAFT", Draft),
    ("DRAFTS", Draft),
    ("DRAUGHT", Draft),
    ("LADEN", Said("condition", "laden")),
    ("IN BALLAST", Said("condition", "ballast")),
    ("BALLAST CONDITION", Said("condition", "ballast")),
    ("BALLAST WATER", Num("ballast")),
    ("BALLAST", Num("ballast")),
    ("CONSTANT", Num("constant")),
    ("CYLINDER OIL", Oil("cyl")),
    ("CYL OIL", Oil("cyl")),
    ("CYL LO", Oil("cyl")),
    ("ME SYSTEM OIL", Oil("mesys")),
    ("M/E SYSTEM OIL", Oil("mesys")),
    ("ME SYS OIL", Oil("mesys")),
    ("M/E SYS OIL", Oil("mesys")),
    ("GE SYSTEM OIL", Oil("gesys")),
    ("G/E SYSTEM OIL", Oil("gesys")),
    ("GE SYS OIL", Oil("gesys")),
    ("G/E SYS OIL", Oil("gesys")),
    ("FRESH WATER", Oil("water")),
    ("F/W", Oil("water")),
    ("FW", Oil("water")),
    ("ROB", Stock(Stock::Rob)),
    ("REMAINING ON BOARD", Stock(Stock::Rob)),
    ("RECEIVED", Stock(Stock::In)),
    ("RCVD", Stock(Stock::In)),
    ("BUNKERED", Stock(Stock::In)),
    ("SUPPLIED", Stock(Stock::In)),
    ("CONSUMPTION", Stock(Stock::Use)),
    ("CONSUMED", Stock(Stock::Use)),
    ("CONS", Stock(Stock::Use)),
    ("MAIN ENGINE", Machine("me")),
    ("M/E", Machine("me")),
    ("ME", Machine("me")),
    ("GENERATORS", Machine("ge")),
    ("GENERATOR", Machine("ge")),
    ("AUX ENGINE", Machine("ge")),
    ("G/E", Machine("ge")),
    ("GE", Machine("ge")),
    ("A/E", Machine("ge")),
    ("AE", Machine("ge")),
    ("D/G", Machine("ge")),
    ("DG", Machine("ge")),
    ("AUX", Machine("ge")),
    ("BOILER", Machine("bl")),
    ("BLR", Machine("bl")),
    ("IN PORT", Phase("port")),
    ("AT SEA", Phase("sea")),
    ("MANOEUVRING", Phase("sb")),
    ("MANEUVERING", Phase("sb")),
    ("WIND", Wind),
    ("SEA TEMP", Num("sea_temp")),
    ("SEA WATER TEMP", Num("sea_temp")),
    ("SW TEMP", Num("sea_temp")),
    ("AIR TEMP", Num("air_temp")),
    ("SEA STATE", Num("sea_state")),
    ("SEA HEIGHT", Num("sea_height")),
    ("WAVE HEIGHT", Num("sea_height")),
    ("WAVES", Sea),
    ("WAVE", Sea),
    ("SEA", Sea),
    ("SWELL", Swell),
    ("CURRENT", Current),
    ("VISIBILITY", Num("visibility")),
    ("VIS", Num("visibility")),
    ("BAROMETER", Num("pressure")),
    ("BARO", Num("pressure")),
    ("PRESSURE", Num("pressure")),
    ("PRESS", Num("pressure")),
    ("PILOT ON BOARD", Time("pilot_on")),
    ("PILOT ONBOARD", Time("pilot_on")),
    ("PILOT ON", Time("pilot_on")),
    ("POB", Time("pilot_on")),
    ("PILOT OFF", Time("pilot_off")),
    ("PILOT AWAY", Time("pilot_off")),
    ("PILOT DISEMBARKED", Time("pilot_off")),
    ("TUGS MADE FAST", Time("tug_on")),
    ("TUG MADE FAST", Time("tug_on")),
    ("TUGS FAST", Time("tug_on")),
    ("TUG FAST", Time("tug_on")),
    ("TUGS OFF", Time("tug_off")),
    ("TUG OFF", Time("tug_off")),
    ("TUGS AWAY", Time("tug_off")),
    ("TUG AWAY", Time("tug_off")),
    ("LAST LINE", Time("last_line")),
    ("ALL LINES LET GO", Time("last_line")),
    ("ALL LINE LET GO", Time("last_line")),
    ("CAST OFF", Time("last_line")),
    ("FULL AWAY", Time("full_away")),
    ("FAOP", Time("full_away")),
    ("COSP", Time("full_away")),
    ("BOSV", Time("full_away")),
    ("STANDBY ENGINE", Time("standby")),
    ("EOSP", Time("standby")),
    ("SBE", Time("standby")),
    ("STANDBY", Phase("sb")),
    ("SBY", Phase("sb")),
    ("S/BY", Phase("sb")),
    ("S/B", Phase("sb")),
    ("DROPPED ANCHOR", Time("anchor_down")),
    ("ANCHOR DROPPED", Time("anchor_down")),
    ("ANCHOR DOWN", Time("anchor_down")),
    ("ANCHOR AWEIGH", Time("anchor_up")),
    ("ANCHOR UP", Time("anchor_up")),
    ("FIRST LINE", Time("first_line")),
    ("ETA", Time("eta")),
    ("ETD", Time("etd")),
    ("NOON", Noon),
    ("DATE", Time("at")),
    ("REPORT TIME", Time("at")),
    ("VOYAGE", Voyage),
    ("VOY", Voyage),
    ("MASTER", Text("master")),
    ("CAPTAIN", Text("master")),
    ("CAPT", Text("master")),
    ("CHIEF ENGINEER", Text("chief")),
    ("C/E", Text("chief")),
    ("REMARKS", Text("remarks")),
    ("REMARK", Text("remarks")),
    ("RMKS", Text("remarks")),
    ("RMK", Text("remarks")),
];

/// Names on board for the fuels most ships list.
const ALIASES: &[(&str, &str)] = &[
    ("IFO", "HFO"),
    ("HSFO", "HFO"),
    ("FO", "HFO"),
    ("VLSFO", "LFO"),
    ("LSFO", "LFO"),
    ("MDO", "MGO"),
    ("LSMGO", "MGO"),
    ("DO", "MGO"),
];

fn phrase(t: &[Token], i: usize) -> Option<(usize, Mark)> {
    PHRASES
        .iter()
        .filter_map(|(words, mark)| {
            let n = words.split(' ').count();
            words
                .split(' ')
                .enumerate()
                .all(|(k, w)| t.get(i + k).is_some_and(|x| x.is(w)))
                .then_some((n, *mark))
        })
        .max_by_key(|(n, _)| *n)
}

fn wind(word: &str) -> Option<&'static str> {
    model::WINDS.into_iter().find(|w| *w == word)
}

/// The words of a line between two tokens.
type Quote<'a> = &'a dyn Fn(&[Token], usize, usize) -> String;

struct Reader<'a> {
    env: &'a Env,
    hint: &'a Hint,
    offset: i64,
    after: Option<i64>,
    /// Whether a comma stands before decimals in this text. None: no number tells.
    comma: Option<bool>,
    out: Vec<Read>,
}

impl Reader<'_> {
    fn clue(&self, after: bool) -> Clue {
        Clue {
            offset: self.offset,
            after: self.after.filter(|_| after),
            day: self.hint.day,
            near: self.hint.near,
            day_first: false,
        }
    }

    /// Kept when the report has the field, the value fits it, and nothing was read for it before.
    fn put(&mut self, key: &str, to: Value, quote: &str, doubt: bool) -> bool {
        let shows = match model::fuel_of(key) {
            Some((_, part)) => {
                model::fuel_parts(self.hint.kind).contains(&part)
                    && !(self.hint.place == "port"
                        && self.hint.kind == Kind::Noon
                        && part == "sea_me")
            }
            None => model::field(self.hint.kind, key)
                .is_some_and(|f| f.shows(self.hint.kind, &self.hint.place)),
        };
        if !shows || self.out.iter().any(|r| r.key == key) {
            return false;
        }
        let Some(to) = tidy(self.hint, self.offset, key, &to) else {
            return false;
        };
        self.out.push(Read {
            key: key.into(),
            to,
            quote: quote.trim().into(),
            doubt,
        });
        true
    }

    fn time(&mut self, key: &str, m: &moment::Moment, quote: &str) {
        let group = model::field(self.hint.kind, key).map_or("", |f| f.group);
        let zone = if key == "eta" {
            m.zone.unwrap_or(self.offset)
        } else {
            self.offset
        };
        let to = json!(value::time_text(m.utc, zone));
        if key == "eta" && zone != self.offset {
            self.put("eta_offset", json!(value::offset_text(zone)), quote, false);
        }
        if self.put(key, to, quote, m.doubt) && group == "times" {
            self.after = Some(m.utc + self.offset);
        }
    }

    /// A fuel of the ship that begins at this token, and how many tokens it takes.
    fn fuel(&self, t: &[Token], i: usize) -> Option<(String, usize)> {
        let named = |name: &str| {
            let words = moment::tokens(name);
            (!words.is_empty()
                && words
                    .iter()
                    .enumerate()
                    .all(|(k, w)| t.get(i + k).is_some_and(|x| x.is(&w.text))))
            .then_some(words.len())
        };
        let own = self
            .hint
            .fuels
            .iter()
            .filter_map(|f| Some((f.clone(), named(f)?)))
            .max_by_key(|(_, n)| *n);
        own.or_else(|| {
            let (_, name) = ALIASES.iter().find(|(a, _)| t[i].is(a))?;
            self.hint
                .fuels
                .iter()
                .find(|f| f.as_str() == *name)
                .map(|f| (f.clone(), 1))
        })
    }

    fn line(&mut self, line: &str, stock_before: Option<Stock>) -> Option<Stock> {
        let mut t = moment::tokens(line);
        if let Some((lat, lon, from, to)) = moment::position(line) {
            let from = line[..from]
                .to_uppercase()
                .rfind("POS")
                .filter(|p| from - p < 14)
                .unwrap_or(from);
            self.put("lat", json!(lat), &line[from..to], false);
            self.put("lon", json!(lon), &line[from..to], false);
            t.retain(|x| x.end <= from || x.start >= to);
        }
        let quote = |t: &[Token], a: usize, b: usize| {
            line[t[a].start..t[b.min(t.len()) - 1].end].to_string()
        };
        let mut mark: Option<Mark> = None;
        // Where the name of the value stands that comes next.
        let mut from = 0;
        let mut stock = stock_before;
        let mut fuel: Option<String> = None;
        let mut oil: Option<&'static str> = None;
        let mut machine: Option<&'static str> = None;
        let mut phase: Option<&'static str> = None;
        let mut loose: Option<usize> = None;
        let mut any_number = false;
        let mut heading = false;
        let mut i = 0;
        while i < t.len() {
            if let Some((name, n)) = self.fuel(&t, i) {
                if machine.is_none() && !matches!(mark, Some(Stock(_))) || fuel.is_some() {
                    from = i;
                }
                (fuel, oil, mark) = (Some(name), None, None);
                i += n;
                continue;
            }
            if let Some((n, m)) = phrase(&t, i) {
                // `ME` alone in a sentence is no engine; behind it stands a number or a fuel.
                let behind = i + n;
                match m {
                    Stock(s) => {
                        if fuel.is_none() && oil.is_none() {
                            from = i;
                        }
                        (stock, machine, mark, heading) = (Some(s), None, Some(m), true);
                    }
                    Machine(by) => {
                        if fuel.is_none() {
                            from = i;
                        }
                        (machine, stock, mark) = (Some(by), Some(Stock::Use), None);
                    }
                    Phase(p) => {
                        // `STANDBY 31 DEC 1530` is the time the engines were made ready.
                        let time = (p == "sb" && self.hint.kind == Kind::Arr)
                            .then(|| {
                                moment::at(
                                    &t,
                                    behind + usize::from(t.get(behind).is_some_and(|x| x.is(":"))),
                                    &self.clue(true),
                                    false,
                                )
                            })
                            .flatten();
                        if let Some(time) = time {
                            self.time("standby", &time, &quote(&t, i, time.to));
                            i = time.to;
                            continue;
                        }
                        phase = Some(p);
                    }
                    Oil(o) => {
                        if !matches!(mark, Some(Stock(_))) {
                            from = i;
                        }
                        (oil, fuel, machine, mark) = (Some(o), None, None, None);
                    }
                    Time(key) => {
                        let found = moment::find(
                            &t,
                            behind,
                            &self.clue(
                                model::field(self.hint.kind, key)
                                    .is_some_and(|f| f.group == "times"),
                            ),
                            key == "at",
                        );
                        if let Some(time) = found {
                            if key == "eta" {
                                self.port_between(line, &t, behind, time.from, "next_port", i);
                            }
                            self.time(key, &time, &quote(&t, i, time.to));
                            i = time.to;
                            any_number = true;
                            continue;
                        }
                        mark = None;
                    }
                    Noon => {
                        if let Some(time) = moment::find(&t, behind, &self.clue(false), true)
                            .filter(|_| self.hint.kind == Kind::Noon)
                        {
                            self.time("at", &time, &quote(&t, i, time.to));
                            t.drain(time.from..time.to);
                            any_number = true;
                        }
                    }
                    Port(key) => {
                        let end = self.stop(&t, behind);
                        self.port_between(line, &t, behind, end, key, i);
                        i = end.max(behind);
                        mark = None;
                        continue;
                    }
                    Text(key) => {
                        // Only at the start of a line: `the master ordered` is a sentence.
                        if i == 0 {
                            let rest = line[t[behind - 1].end..]
                                .trim_start_matches([' ', '.', ':', '-', '\t'])
                                .trim();
                            if !rest.is_empty() {
                                self.put(key, json!(rest), line, false);
                            }
                            return None;
                        }
                    }
                    Voyage => {
                        let skip = |x: &Token| {
                            x.is == Is::Sign && !x.is("(") || x.is("NO") || x.is("NUMBER")
                        };
                        let first = (behind..t.len()).find(|k| !skip(&t[*k]));
                        if let Some(k) =
                            first.filter(|k| t[*k].text.bytes().any(|b| b.is_ascii_digit()))
                        {
                            let word = line[t[k].start..]
                                .split(|c: char| c.is_whitespace() || ",;()".contains(c))
                                .next()
                                .unwrap_or_default();
                            self.put(
                                "voyage_no",
                                json!(word),
                                &line[t[i].start..t[k].start + word.len()],
                                false,
                            );
                            i = (k..t.len())
                                .find(|n| t[*n].start >= t[k].start + word.len())
                                .unwrap_or(t.len());
                            continue;
                        }
                    }
                    Said(key, what) => {
                        self.put(key, json!(what), &quote(&t, i, behind), false);
                    }
                    Num("to_go") if loose.is_some() => {
                        // `179 NM TO GO`
                        let k = loose.take().unwrap_or(i);
                        self.put("to_go", json!(t[k].text), &quote(&t, k, behind), false);
                    }
                    m => {
                        (mark, from) = (Some(m), i);
                        (fuel, oil, machine) = (None, None, None);
                    }
                }
                i = behind;
                continue;
            }
            if t[i].is == Is::Num {
                any_number = true;
                i = self.number(
                    &t,
                    (i, from),
                    &mut mark,
                    &mut loose,
                    (&mut fuel, oil, &mut machine, phase, stock),
                    &quote,
                );
                continue;
            }
            self.word(&t, i, from, mark, &quote);
            i += 1;
        }
        // `ROB` or `ROB:` on a line of its own is about the lines below.
        if any_number || !heading {
            stock_before.filter(|_| any_number && !t.is_empty() && self.fuel(&t, 0).is_some())
        } else {
            stock
        }
    }

    /// The first token from `i` on that ends the name of a port.
    fn stop(&self, t: &[Token], i: usize) -> usize {
        let starts = usize::from(t.get(i).is_some_and(|x| x.is(":") || x.is("-")));
        (i + starts..t.len())
            .find(|k| {
                t[*k].is == Is::Num
                    || [",", ";", "/", "|", "("].contains(&t[*k].text.as_str())
                    || (*k > i + starts && phrase(t, *k).is_some())
            })
            .unwrap_or(t.len())
    }

    fn port_between(
        &mut self,
        line: &str,
        t: &[Token],
        from: usize,
        to: usize,
        key: &str,
        label: usize,
    ) {
        let words: Vec<&Token> = t[from.min(to)..to]
            .iter()
            .skip_while(|x| x.is == Is::Sign || ["AT", "TO", "IS"].contains(&x.text.as_str()))
            .collect();
        let (Some(first), Some(last)) = (words.first(), words.last()) else {
            return;
        };
        let name = line[first.start..last.end].trim();
        let quote = &line[t[label].start..last.end];
        match ports::exact(name) {
            Some(p) => self.put(key, json!({ "code": p.code, "name": p.name }), quote, false),
            // Behind `ETA` or `DEPARTED` may stand any word.
            None if quote.to_uppercase().contains("PORT")
                || quote.to_uppercase().starts_with("DEST") =>
            {
                self.put(key, json!({ "code": null, "name": name }), quote, false)
            }
            None => false,
        };
    }

    fn word(&mut self, t: &[Token], i: usize, from: usize, mark: Option<Mark>, quote: Quote<'_>) {
        let word = t[i].text.as_str();
        let split = word.trim_end_matches(|c: char| c.is_ascii_digit());
        let q = quote(t, from, i + 1);
        match mark {
            Some(Wind) => {
                if let Some(d) = wind(split) {
                    self.put("wind_dir", json!(d), &q, false);
                }
                // NE5, BF5
                if split != word && (wind(split).is_some() || split == "BF") {
                    self.put("wind_force", json!(&word[split.len()..]), &q, false);
                }
            }
            Some(Sea) => {
                if let Some(d) = wind(word) {
                    self.put("sea_dir", json!(d), &q, false);
                }
            }
            Some(Swell) => {
                if let Some(d) = wind(word) {
                    self.put("swell_dir", json!(d), &q, false);
                }
            }
            Some(Current) => {
                let way = match word {
                    "WITH" | "FAIR" | "FAVOURABLE" | "FAVORABLE" | "FOLLOWING" => "with",
                    "AGAINST" | "ADVERSE" | "FOUL" | "HEAD" => "against",
                    _ => return,
                };
                self.put("current_dir", json!(way), &q, false);
            }
            _ => {}
        }
    }

    #[allow(clippy::type_complexity)]
    fn number(
        &mut self,
        t: &[Token],
        (i, from): (usize, usize),
        mark: &mut Option<Mark>,
        loose: &mut Option<usize>,
        about: (
            &mut Option<String>,
            Option<&'static str>,
            &mut Option<&'static str>,
            Option<&'static str>,
            Option<Stock>,
        ),
        quote: Quote<'_>,
    ) -> usize {
        let (fuel, oil, machine, phase, stock) = about;
        let below = i > 0
            && t[i - 1].is("-")
            && t[i - 1].end == t[i].start
            && !(i > 1 && t[i - 2].is == Is::Num);
        let text = format!("{}{}", if below { "-" } else { "" }, t[i].text);
        let unit = t
            .get(i + 1)
            .filter(|x| x.is == Is::Word)
            .map_or("", |x| x.text.as_str());
        let end = i
            + 1
            + usize::from(
                [
                    "NM", "MT", "M", "KN", "KTS", "HRS", "HOURS", "HR", "H", "L", "T", "TEU",
                    "CBM", "MB", "HPA", "C",
                ]
                .contains(&unit),
            );
        let q = quote(t, from, end);
        // A part of a time or a date is no value.
        if t.get(i + 1).is_some_and(|x| x.is(":")) && t.get(i + 2).is_some_and(|x| x.digits() == 2)
        {
            if *mark == Some(Num("hours")) {
                self.put(
                    "hours",
                    json!(format!("{}:{}", t[i].text, t[i + 2].text)),
                    &quote(t, from, i + 3),
                    false,
                );
            }
            return i + 3;
        }
        if ["HRS", "HOURS", "HR", "H"].contains(&unit)
            && t[i].digits() <= 2
            && !matches!(mark, Some(Num("ge1" | "ge2" | "ge3" | "ge4" | "bad_hours")))
        {
            let minutes = value::number(&text, 2).ok().map(|v| (v * 60 + 50) / 100);
            if let Some(m) = minutes {
                self.put(
                    "hours",
                    json!(format!("{}:{:02}", m / 60, m % 60)),
                    &quote(t, i, end),
                    false,
                );
            }
            return end;
        }
        if let Some(name) = fuel.clone() {
            let part = match (stock, *machine) {
                (Some(Stock::Rob), _) => "rob".to_string(),
                (Some(Stock::In), _) => "in".to_string(),
                (_, Some(by)) => format!("{}_{by}", phase.unwrap_or_else(|| self.phase(by))),
                _ => return end,
            };
            self.put(&model::fuel_key(&name, &part), json!(text), &q, false);
            *machine = None;
            return end;
        }
        if let Some(o) = oil {
            let key = match stock {
                Some(Stock::Rob) => format!("{o}_rob"),
                Some(Stock::In) => format!("{o}_in"),
                _ => format!("{}_{o}", phase.unwrap_or_else(|| self.phase("me"))),
            };
            self.put(&key, json!(text), &q, false);
            return end;
        }
        let high = ["M", "MS", "MTR", "METER", "METERS", "METRES"].contains(&unit)
            || t[i].text.contains('.');
        match *mark {
            Some(Num("cargo")) => {
                self.put("cargo", json!(text), &q, false);
                let of = match unit {
                    "MT" | "T" | "TONS" | "MTS" => "MT",
                    "TEU" => "TEU",
                    "CBM" | "M3" => "M3",
                    _ => "",
                };
                if !of.is_empty() {
                    self.put("cargo_unit", json!(of), &q, false);
                }
            }
            Some(Num("hours")) => {
                if let Ok(v) = value::number(&text, 2) {
                    let m = (v * 60 + 50) / 100;
                    self.put(
                        "hours",
                        json!(format!("{}:{:02}", m / 60, m % 60)),
                        &q,
                        false,
                    );
                }
            }
            Some(Num(key)) => {
                self.put(key, json!(text), &q, false);
            }
            // Knots are no Beaufort.
            Some(Wind) if !["KN", "KTS", "KT", "KNOTS", "M"].contains(&unit) => {
                self.put("wind_force", json!(text), &q, false);
                return end;
            }
            Some(Sea) => {
                self.put(
                    if high { "sea_height" } else { "sea_state" },
                    json!(text),
                    &q,
                    false,
                );
                return end;
            }
            Some(Swell) => {
                self.put("swell_height", json!(text), &q, false);
                return end;
            }
            Some(Current) => {
                self.put("current", json!(text.trim_start_matches('-')), &q, false);
                return end;
            }
            Some(Draft) => {
                self.draft(t, i, from, quote);
                return end;
            }
            Some(_) => {}
            None => *loose = Some(i),
        }
        *mark = None;
        end
    }

    /// `F 10.80 A 11.40`, `10.80/11.40`, `10.80/11.00/11.40`
    fn draft(&mut self, t: &[Token], i: usize, from: usize, quote: Quote<'_>) {
        let key = |x: &str| match x {
            "F" | "FWD" | "FORE" | "FORWARD" => Some("draft_f"),
            "MID" | "MIDSHIP" | "MIDSHIPS" => Some("draft_m"),
            "A" | "AFT" | "AFTER" => Some("draft_a"),
            _ => None,
        };
        let begin = t[..i]
            .iter()
            .rposition(|x| x.text.starts_with("DRA"))
            .unwrap_or(0);
        let named = t[begin..i]
            .iter()
            .rev()
            .take_while(|x| x.is != Is::Num)
            .find_map(|x| key(&x.text));
        let paired = t[begin..]
            .iter()
            .filter(|x| x.is == Is::Word)
            .any(|x| x.text == "F/A")
            || !t[begin..].iter().any(|x| key(&x.text).is_some());
        let numbers = t[begin..].iter().filter(|x| x.is == Is::Num).count();
        let nth = t[begin..i].iter().filter(|x| x.is == Is::Num).count();
        let of = named.filter(|_| !paired).or(match (paired, numbers, nth) {
            (true, 2, 0) | (true, 3, 0) => Some("draft_f"),
            (true, 3, 1) => Some("draft_m"),
            (true, 2, 1) | (true, 3, 2) => Some("draft_a"),
            _ => None,
        });
        if let Some(of) = of {
            self.put(of, json!(t[i].text), &quote(t, from, i + 1), false);
        }
    }

    /// When nothing says whether it was burnt in port, at sea or on standby.
    fn phase(&self, by: &str) -> &'static str {
        match (self.hint.kind, by) {
            (Kind::Dep, "me") => "sb",
            (Kind::Dep, _) => "port",
            _ => "sea",
        }
    }
}

/// The value as the contract writes it, None when it does not fit the field.
pub fn tidy(hint: &Hint, offset: i64, key: &str, to: &Value) -> Option<Value> {
    let kind = say::kind_of(hint.kind, key)?;
    let ctx = value::Ctx {
        offset,
        after: None,
        day: hint.day,
        south: hint.south,
        west: hint.west,
    };
    let v = value::parse(kind, to, &ctx).ok().flatten()?;
    let mut text = value::text(kind, &v, offset);
    if kind == Type::Port {
        let name = text["name"].clone();
        let known = text["code"]
            .as_str()
            .and_then(ports::by_code)
            .or_else(|| ports::exact(name.as_str().unwrap_or_default()));
        text = known.map_or(
            json!({ "code": null, "name": name }),
            |p| json!({ "code": p.code, "name": p.name }),
        );
    }
    Some(text)
}

/// `UTC+8` of the time of the report, wherever it stands but behind the ETA.
fn own_zone(text: &str) -> Option<i64> {
    text.lines()
        .filter(|l| !l.to_uppercase().contains("ETA"))
        .find_map(|l| {
            let t = moment::tokens(l);
            (0..t.len()).find_map(|i| {
                let named = t[i].is("UTC") || t[i].is("GMT");
                let sign = t.get(i + 1).filter(|x| named && (x.is("+") || x.is("-")))?;
                let h = t.get(i + 2).filter(|x| (1..=4).contains(&x.digits()))?;
                let m = if t.get(i + 3).is_some_and(|x| x.is(":")) {
                    t.get(i + 4).map(|x| format!(":{}", x.text))
                } else {
                    None
                };
                value::offset_of(&format!("{}{}{}", sign.text, h.text, m.unwrap_or_default()))
            })
        })
}

pub fn read(env: &Env, text: &str, hint: &Hint) -> Vec<Read> {
    let labels = labels(env, hint);
    let mut hint = hint.clone();
    // Which fields count depends on where the ship is, so that is read before them.
    if hint.kind == Kind::Noon
        && let Some(place) = place(env, &labels, text)
    {
        hint.place = place.into();
    }
    let mut r = Reader {
        env,
        hint: &hint,
        offset: hint.offset,
        after: None,
        comma: decimal_comma(text),
        out: vec![],
    };
    if let Some(zone) = own_zone(text) {
        r.offset = zone;
        let quote = text
            .lines()
            .find(|l| own_zone(l) == Some(zone))
            .unwrap_or_default();
        r.put("offset", json!(value::offset_text(zone)), quote, false);
    }
    let mut stock = None;
    for line in text
        .lines()
        .map(|l| l.trim_matches(|c: char| c == '>' || c.is_whitespace()))
    {
        if line.is_empty() {
            stock = None;
        } else if !r.own_words(&labels, line) {
            stock = r.line(line, stock);
        }
    }
    r.out
}

/// The anchorages, which the model is not asked for.
pub fn anchorages(env: &Env, text: &str, hint: &Hint) -> Option<Read> {
    (hint.kind == Kind::Arr)
        .then(|| read(env, text, hint).into_iter().find(|r| r.key == "anchorages"))
        .flatten()
}

/// `346,0` or `1320,400` against `346.0`.
fn decimal_comma(text: &str) -> Option<bool> {
    let (mut comma, mut point) = (0, 0);
    for n in text
        .split(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.'))
        .map(|n| n.trim_matches(['.', ',']))
    {
        match n.split([',', '.']).collect::<Vec<_>>()[..] {
            [a, b] if n.contains(',') => comma += i32::from(b.len() != 3 || a.len() > 3),
            [_, _] | [_, _, _] if n.rfind('.') > n.rfind(',') => point += 1,
            _ => {}
        }
    }
    (comma != point).then_some(comma > point)
}

fn place(env: &Env, labels: &[Label], text: &str) -> Option<&'static str> {
    text.lines().find_map(|l| {
        if l.to_uppercase().contains("NOON IN PORT") {
            return Some("port");
        }
        let (name, rest) = l.split_once([':', '：'])?;
        let name = name.trim().trim_start_matches(['>', ' ']).to_uppercase();
        labels
            .iter()
            .filter(|l| l.key == "place" && l.before == name)
            .find_map(|l| {
                let say = Say::mail(env, l.lang);
                model::PLACES
                    .into_iter()
                    .find(|p| say.option(p).to_uppercase() == rest.trim().to_uppercase())
            })
    })
}

// ---------- the words of our own mails ----------

struct Label {
    /// Around the name of the fuel, or all of it.
    before: String,
    behind: Option<String>,
    key: String,
    lang: &'static str,
}

/// What this plugin calls the fields in its mails, in every language.
fn labels(env: &Env, hint: &Hint) -> Vec<Label> {
    let mut out = vec![];
    for lang in LANGS {
        let say = Say::mail(env, lang);
        for (key, label) in mail::labels(&say, hint.kind) {
            let (before, behind) = match label.split_once('\u{1}') {
                Some((a, b)) => (a.to_uppercase(), Some(b.to_uppercase())),
                None => (label.to_uppercase(), None),
            };
            out.push(Label {
                before,
                behind,
                key,
                lang,
            });
        }
    }
    out
}

impl Reader<'_> {
    /// `HFO consumed: 29.200 MT (ME 26.400, …)`. False when the line is not one of ours.
    fn own_words(&mut self, labels: &[Label], line: &str) -> bool {
        let Some((name, rest)) = line.split_once([':', '：']) else {
            return false;
        };
        let (up, rest) = (name.trim().to_uppercase(), rest.trim());
        let mut known = false;
        for l in labels {
            let fuel = match &l.behind {
                None if l.before == up => None,
                Some(behind) => match up
                    .strip_prefix(&l.before)
                    .and_then(|r| r.strip_suffix(behind.as_str()))
                {
                    Some(f) if !f.trim().is_empty() => {
                        let own = self
                            .hint
                            .fuels
                            .iter()
                            .find(|x| x.to_uppercase() == f.trim());
                        Some(own.cloned().unwrap_or_else(|| f.trim().to_string()))
                    }
                    _ => continue,
                },
                None => continue,
            };
            // The names of places and people are the same everywhere; a word may mean two things in two languages.
            if self.own_value(l, fuel, rest, line) {
                return true;
            }
            known |= l.key.is_empty();
        }
        known
    }

    /// `East Road 30 DEC 2026 0800 ~ 30 DEC 2026 1400`, as [`Say::value`] writes it. `-`: no time.
    fn anchorage(&self, text: &str, comma: bool) -> Option<Value> {
        let clue = Clue {
            day_first: comma,
            ..self.clue(false)
        };
        let time = |t: &str| {
            if t == "-" {
                return Some(String::new());
            }
            let words = moment::tokens(t);
            let m = moment::at(&words, 0, &clue, false).filter(|m| m.to == words.len())?;
            Some(value::time_text(m.utc, self.offset))
        };
        let (head, up) = text.rsplit_once(" ~ ")?;
        let starts = head.char_indices().filter(|(i, _)| *i == 0 || head[..*i].ends_with(' '));
        // The longest end that is a time: a clock alone is one too.
        let (at, down) = starts.into_iter().find_map(|(i, _)| Some((i, time(&head[i..])?)))?;
        Some(json!({ "place": head[..at].trim(), "down": down, "up": time(up.trim())? }))
    }

    fn own_value(&mut self, l: &Label, fuel: Option<String>, rest: &str, line: &str) -> bool {
        // `Distance` is a word of more than one language, so the numbers tell first.
        let comma = self
            .comma
            .unwrap_or(matches!(l.lang, "es" | "fr" | "pt-BR"));
        let first = |s: &str| -> String {
            let n: String = s
                .trim_start()
                .chars()
                .take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | ':'))
                .collect();
            // `ME 26.000, GE 2.500`
            let n = n.trim_end_matches([',', '.']);
            if comma { n.replace(',', ".") } else { n.into() }
        };
        if let Some(fuel) = fuel {
            if fuel.contains('.') || fuel.chars().count() > 20 {
                return false;
            }
            if let Some(phase) = l.key.strip_prefix("used.") {
                let mut any = false;
                for by in ["me", "ge", "bl"] {
                    let (word, inside) = (
                        Say::mail(self.env, l.lang).machine(by),
                        rest.split_once('(').map_or("", |x| x.1),
                    );
                    if let Some(at) = inside.find(&word) {
                        any |= self.put(
                            &model::fuel_key(&fuel, &format!("{phase}_{by}")),
                            json!(first(&inside[at + word.len()..])),
                            line,
                            false,
                        );
                    }
                }
                return any;
            }
            return self.put(
                &model::fuel_key(&fuel, &l.key),
                json!(first(rest)),
                line,
                false,
            );
        }
        let Some(kind) = say::kind_of(self.hint.kind, &l.key) else {
            return false;
        };
        match kind {
            Type::Time => {
                let clue = Clue {
                    day_first: comma,
                    ..self.clue(false)
                };
                let Some(m) = moment::at(&moment::tokens(rest), 0, &clue, false) else {
                    return false;
                };
                self.time(&l.key, &m, line);
                self.out.last().is_some_and(|r| r.key == l.key)
            }
            Type::Num(..) => {
                let done = self.put(&l.key, json!(first(rest)), line, false);
                if l.key == "cargo" {
                    let unit = rest.split_whitespace().nth(1).unwrap_or_default();
                    let unit = if unit == "m3" || unit == "㎥" {
                        "M3"
                    } else {
                        unit
                    };
                    self.put("cargo_unit", json!(unit), line, false);
                }
                done
            }
            Type::Span => {
                let text = first(rest);
                let to = if text.contains(':') {
                    text
                } else {
                    let Ok(v) = value::number(&text, 2) else {
                        return false;
                    };
                    let m = (v * 60 + 50) / 100;
                    format!("{}:{:02}", m / 60, m % 60)
                };
                self.put(&l.key, json!(to), line, false)
            }
            Type::Port => {
                let (name, code) = rest.rsplit_once('(').map_or((rest, None), |(n, c)| {
                    (n.trim(), Some(c.trim_end_matches(')')))
                });
                let to = match code.and_then(ports::by_code).or_else(|| ports::exact(name)) {
                    Some(p) => json!({ "code": p.code, "name": p.name }),
                    None => json!({ "code": null, "name": rest }),
                };
                self.put(&l.key, to, line, false)
            }
            Type::Pick(all) => {
                let say = Say::mail(self.env, l.lang);
                let own = all
                    .iter()
                    .find(|o| say.option(o).to_uppercase() == rest.to_uppercase());
                own.is_some_and(|o| self.put(&l.key, json!(o), line, false))
            }
            Type::Yes => self.put(&l.key, json!("yes"), line, false),
            Type::Anchorages => {
                let rows: Option<Vec<Value>> = rest.split("; ").map(|a| self.anchorage(a, comma)).collect();
                rows.is_some_and(|rows| self.put(&l.key, json!(rows), line, false))
            }
            Type::Lat | Type::Lon => false,
            _ => self.put(&l.key, json!(rest), line, false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::say::tests::made;
    use std::collections::BTreeMap;

    pub fn hint(kind: Kind) -> Hint {
        let day = value::days(2026, 12, 31).unwrap();
        Hint {
            kind,
            place: "sea".into(),
            offset: 480,
            day,
            near: day - 1,
            fuels: vec!["HFO".into(), "MGO".into()],
            south: false,
            west: false,
        }
    }

    fn all(text: &str, kind: Kind) -> BTreeMap<String, String> {
        let m = made("ko");
        let env = m.app.env();
        let rows = read(&env, text, &hint(kind));
        for r in &rows {
            assert!(text.contains(&r.quote), "{r:?}");
        }
        rows.into_iter()
            .map(|r| {
                (
                    r.key,
                    r.to.as_str().map_or_else(
                        || r.to["name"].as_str().unwrap_or_default().to_string(),
                        String::from,
                    ),
                )
            })
            .collect()
    }

    fn has(got: &BTreeMap<String, String>, want: &[(&str, &str)]) {
        for (k, v) in want {
            assert_eq!(got.get(*k).map(String::as_str), Some(*v), "{k} in {got:#?}");
        }
    }

    #[test]
    fn reads_the_example_without_the_model() {
        let got = all(
            &crate::read::example(value::days(2026, 12, 31).unwrap()),
            Kind::Noon,
        );
        let want = [
            ("at", "2026-12-31 12:00"),
            ("lat", "03-45.0N"),
            ("lon", "105-20.0E"),
            ("dist", "328"),
            ("hours", "24:00"),
            ("wind_dir", "NE"),
            ("wind_force", "5"),
            ("sea_height", "2"),
            ("fuel.HFO.sea_me", "26.4"),
            ("fuel.HFO.sea_ge", "2.5"),
            ("fuel.HFO.sea_bl", "0.3"),
            ("fuel.MGO.sea_me", "0"),
            ("fuel.MGO.sea_ge", "0"),
            ("fuel.MGO.sea_bl", "0"),
            ("fuel.HFO.rob", "1082.6"),
            ("fuel.MGO.rob", "117.8"),
            ("next_port", "Singapore"),
            ("to_go", "179"),
        ];
        has(&got, &want);
        assert_eq!(got.len(), want.len(), "{got:#?}");
    }

    #[test]
    fn reads_logs_written_in_other_ways() {
        let got = all(
            "NOON REPORT 31/12/2026 1200 LT (UTC+8)\nVOY NO. 2612\nLAT 03 45.0 N LONG 105 20.0 E\nDistance 328.5 nm, steaming time 23.5 hrs\nREV 115,200\nM/E HFO 26.4 MT\nROB\nHFO: 1,028.6\nMGO: 117.8\n\nETA SINGAPORE 01 JAN 0058\nWIND NE/5 SEA 4 SWELL NE 1.5M\nCURRENT 0.5 KN AGAINST\nMASTER: J. DOE\nREMARKS: slowed down due to heavy weather",
            Kind::Noon,
        );
        has(
            &got,
            &[
                ("at", "2026-12-31 12:00"),
                ("voyage_no", "2612"),
                ("lat", "03-45.0N"),
                ("dist", "328.5"),
                ("hours", "23:30"),
                ("revs", "115200"),
                ("fuel.HFO.sea_me", "26.4"),
                ("fuel.HFO.rob", "1028.6"),
                ("fuel.MGO.rob", "117.8"),
                ("eta", "2027-01-01 00:58"),
                ("next_port", "Singapore"),
                ("wind_dir", "NE"),
                ("wind_force", "5"),
                ("sea_state", "4"),
                ("swell_dir", "NE"),
                ("current", "0.5"),
                ("current_dir", "against"),
                ("master", "J. DOE"),
                ("remarks", "slowed down due to heavy weather"),
            ],
        );
    }

    #[test]
    fn reads_the_times_of_a_departure_and_an_arrival() {
        let got = all(
            "DEPARTURE PORT: BUSAN\nPOB 24 DEC 0850\nTUG FAST 0910\nLAST LINE 0930\nPILOT OFF 1020\nFULL AWAY 1100\nSTANDBY DIST 9 NM\nCARGO 48000.5 MT\nDRAFT F 10.80 A 11.40\nHFO GE 2.4 BLR 0.8",
            Kind::Dep,
        );
        has(
            &got,
            &[
                ("port", "Busan"),
                ("pilot_on", "2026-12-24 08:50"),
                ("tug_on", "2026-12-24 09:10"),
                ("last_line", "2026-12-24 09:30"),
                ("pilot_off", "2026-12-24 10:20"),
                ("full_away", "2026-12-24 11:00"),
                ("sb_dist", "9"),
                ("cargo", "48000.5"),
                ("cargo_unit", "MT"),
                ("draft_f", "10.80"),
                ("draft_a", "11.40"),
                ("fuel.HFO.port_ge", "2.4"),
                ("fuel.HFO.port_bl", "0.8"),
            ],
        );
        let got = all(
            "EOSP 31 DEC 2330\nFIRST LINE 0215\nROB HFO 1010.2",
            Kind::Arr,
        );
        has(
            &got,
            &[
                ("standby", "2026-12-31 23:30"),
                ("first_line", "2027-01-01 02:15"),
                ("fuel.HFO.rob", "1010.2"),
            ],
        );
    }

    #[test]
    fn a_date_in_doubt_is_marked_and_a_length_is_no_time() {
        let m = made("ko");
        let env = m.app.env();
        let near = Hint {
            near: value::days(2026, 4, 2).unwrap(),
            ..hint(Kind::Noon)
        };
        let rows = read(&env, "NOON 03/04 1200", &near);
        assert!(
            rows[0].doubt && rows[0].to == json!("2026-04-03 12:00"),
            "{rows:?}"
        );
        assert!(
            read(&env, "24 HRS", &hint(Kind::Noon))
                .iter()
                .all(|r| r.key == "hours")
        );
    }

    #[test]
    fn reads_back_the_anchorages() {
        let m = made("ko");
        let c = m.app.db().unwrap();
        let id = m.ids[2];
        assert_eq!(crate::data::report(&c, id).unwrap().kind, Kind::Arr);
        let at = |t: &str| format!("2026-12-22 {t}");
        let rows = json!([{ "place": "East Road", "down": at("08:30"), "up": at("09:10") }, { "place": "No. 3", "down": at("09:30"), "up": at("10:00") }]);
        crate::say::tests::change(&m.app, Some(id), m.ship, "arr", json!([{ "key": "anchorages", "to": rows }]));
        let r = crate::data::report(&c, id).unwrap();
        for lang in plugin_kit::LANGS {
            let v = crate::mail::message(&m.app, &json!({ "ids": [id], "lang": lang, "human": true, "data": false })).unwrap();
            let body = v["body"].as_str().unwrap();
            assert_eq!(v["blocked"], json!([]));
            let day = r.base_at.unwrap() / value::DAY;
            let of = Hint { offset: r.offset(), day, near: day, ..hint(r.kind) };
            let got = anchorages(&m.app.env(), body, &of).unwrap_or_else(|| panic!("{lang}\n{body}"));
            assert_eq!(got.to, rows, "{lang}");
        }
    }

    #[test]
    fn reads_back_the_mails_this_plugin_writes() {
        let m = made("ko");
        for lang in ["en", "fr", "ko"] {
            for (i, id) in m.ids.iter().enumerate() {
                let v = crate::mail::message(
                    &m.app,
                    &json!({ "ids": [id], "lang": lang, "human": true, "data": false }),
                )
                .unwrap();
                let c = m.app.db().unwrap();
                let r = crate::data::report(&c, *id).unwrap();
                let day = r.base_at.unwrap() / value::DAY;
                let rows = read(
                    &m.app.env(),
                    v["body"].as_str().unwrap(),
                    &Hint {
                        offset: r.offset(),
                        day,
                        near: day,
                        ..hint(r.kind)
                    },
                );
                let skip = ["manual", "last_port", "eta_offset"];
                for k in r.fields.keys().filter(|k| !skip.contains(&k.as_str())) {
                    // The remarks for the abstract only show on its last port.
                    let got = rows.iter().find(|x| x.key == *k).unwrap_or_else(|| {
                        panic!("{lang} {i} {k}\n{}", v["body"].as_str().unwrap())
                    });
                    assert_eq!(got.to, crate::say::raw(&r, k), "{lang} {i} {k}");
                }
            }
        }
    }
}
