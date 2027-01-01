//! The fields of a report: one table that the screen, the mail, the files and the checks all read.
//!
//! Stored in `reports.fields` as JSON. Numbers are whole: the value times 10^`dec`. Times are UTC minutes, positions a tenth of a
//! minute of arc (south and west below zero). A field nobody filled in has no key: 0 is a written 0.
use plugin_kit::serde_json::{Map, Value};

pub type Fields = Map<String, Value>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Dep,
    Noon,
    Arr,
}

pub const KINDS: [Kind; 3] = [Kind::Dep, Kind::Noon, Kind::Arr];

impl Kind {
    pub fn key(self) -> &'static str {
        match self {
            Kind::Dep => "dep",
            Kind::Noon => "noon",
            Kind::Arr => "arr",
        }
    }

    pub fn of(s: &str) -> Option<Kind> {
        KINDS.into_iter().find(|k| k.key() == s)
    }

    fn bit(self) -> u8 {
        1 << self as u8
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Type {
    /// At most this many letters.
    Text(usize),
    /// Several lines.
    Long(usize),
    /// Decimals, smallest and largest value as it is stored.
    Num(u32, i64, i64),
    /// Minutes, written as H:MM.
    Span,
    Time,
    Lat,
    Lon,
    /// `{ "code": "KRPUS" | null, "name": "Busan" }`
    Port,
    /// Minutes from UTC, in steps of 15.
    Offset,
    Pick(&'static [&'static str]),
    Yes,
    /// `[{ "place": text, "down": time, "up": time | null }]`
    Anchorages,
}

/// Where a field is empty and the report cannot be sent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Need {
    No,
    Yes,
    /// Of a noon report: only at sea and in transit, or only in port.
    Sea,
    InPort,
}

pub struct Field {
    pub key: &'static str,
    /// Bits of [`Kind`].
    on: u8,
    pub group: &'static str,
    pub kind: Type,
    pub unit: &'static str,
    /// Bits of the kinds it is needed in, and when.
    need_on: u8,
    need: Need,
    /// Folded away until it holds something: bits of the kinds.
    fold_on: u8,
    /// Of a noon report: shown at sea and in transit (1), in port (2), both (3).
    pub place: u8,
}

const D: u8 = 1;
const N: u8 = 2;
const A: u8 = 4;
const ALL: u8 = D | N | A;
const SEA: u8 = 1;
const PORT: u8 = 2;
const BOTH: u8 = SEA | PORT;

pub const WINDS: [&str; 16] = ["N", "NNE", "NE", "ENE", "E", "ESE", "SE", "SSE", "S", "SSW", "SW", "WSW", "W", "WNW", "NW", "NNW"];
pub const PLACES: [&str; 3] = ["sea", "port", "transit"];
pub const CARGO_UNITS: [&str; 3] = ["MT", "TEU", "M3"];

#[allow(clippy::too_many_arguments)]
const fn f(key: &'static str, on: u8, group: &'static str, kind: Type, unit: &'static str, need_on: u8, need: Need, fold_on: u8, place: u8) -> Field {
    Field { key, on, group, kind, unit, need_on, need, fold_on, place }
}
const fn plain(key: &'static str, on: u8, group: &'static str, kind: Type, unit: &'static str) -> Field {
    f(key, on, group, kind, unit, 0, Need::No, 0, BOTH)
}
const fn must(key: &'static str, on: u8, group: &'static str, kind: Type, unit: &'static str) -> Field {
    f(key, on, group, kind, unit, on, Need::Yes, 0, BOTH)
}

const LITRES: Type = Type::Num(1, 0, 10_000_000);
const TONS: Type = Type::Num(1, 0, 10_000_000);
const MILES: Type = Type::Num(1, 0, 300_000);
const TURNS: Type = Type::Num(0, 0, 99_999_999);
const DRAFT: Type = Type::Num(2, 0, 3_000);
const HOURS: Type = Type::Num(1, 0, 10_000);
const FUEL: Type = Type::Num(3, 0, 20_000_000);
const DIR: Type = Type::Pick(&WINDS);

/// In the order of the screen. Fuels are apart: see [`fuel_parts`].
pub const FIELDS: &[Field] = &[
    must("voyage_no", ALL, "head", Type::Text(40), ""),
    plain("author", ALL, "head", Type::Text(60), ""),
    must("offset", ALL, "head", Type::Offset, ""),
    must("at", N, "head", Type::Time, ""),
    must("place", N, "head", Type::Pick(&PLACES), ""),
    must("port", D | A, "ports", Type::Port, ""),
    f("port", N, "ports", Type::Port, "", N, Need::InPort, 0, PORT),
    f("etd", N, "ports", Type::Time, "", 0, Need::No, 0, PORT),
    f("next_port", D | N, "ports", Type::Port, "", D | N, Need::Sea, 0, SEA),
    f("eta", D | N, "ports", Type::Time, "", 0, Need::No, 0, SEA),
    f("eta_offset", D | N, "ports", Type::Offset, "", 0, Need::No, 0, SEA),
    f("to_go", D | N, "ports", MILES, "nm", 0, Need::No, 0, SEA),
    f("plan_speed", D | N, "ports", Type::Num(2, 0, 6_000), "kn", 0, Need::No, 0, SEA),
    plain("last_port", A, "ports", Type::Yes, ""),
    f("lat", ALL, "ports", Type::Lat, "", N, Need::Sea, 0, BOTH),
    f("lon", ALL, "ports", Type::Lon, "", N, Need::Sea, 0, BOTH),
    // Departure, in the order it happens.
    plain("pilot_on", D, "times", Type::Time, ""),
    plain("tug_on", D, "times", Type::Time, ""),
    must("last_line", D, "times", Type::Time, ""),
    plain("tug_off", D, "times", Type::Time, ""),
    plain("pilot_off", D, "times", Type::Time, ""),
    must("full_away", D | A, "times", Type::Time, ""),
    // Arrival, in the order it happens.
    must("standby", A, "times", Type::Time, ""),
    plain("anchor_down", A, "times", Type::Time, ""),
    plain("anchor_up", A, "times", Type::Time, ""),
    plain("pilot_on", A, "times", Type::Time, ""),
    plain("tug_on", A, "times", Type::Time, ""),
    must("first_line", A, "times", Type::Time, ""),
    plain("tug_off", A, "times", Type::Time, ""),
    f("dist", N | A, "run", MILES, "nm", N | A, Need::Sea, 0, SEA),
    f("hours", N, "run", Type::Span, "h", 0, Need::No, 0, SEA),
    f("revs", N, "run", TURNS, "rev", 0, Need::No, 0, SEA),
    must("revs", A, "run", TURNS, "rev"),
    must("sb_dist", D | A, "run", MILES, "nm"),
    must("sb_revs", D, "run", TURNS, "rev"),
    f("manual", N | A, "run", Type::Yes, "", 0, Need::No, 0, SEA),
    f("own_speed", N | A, "run", Type::Num(2, 0, 6_000), "kn", 0, Need::No, 0, SEA),
    f("own_rpm", N | A, "run", Type::Num(2, 0, 100_000), "", 0, Need::No, 0, SEA),
    f("own_slip", N | A, "run", Type::Num(2, -10_000, 10_000), "%", 0, Need::No, 0, SEA),
    f("ordered_speed", ALL, "run", Type::Num(2, 0, 6_000), "kn", 0, Need::No, ALL, BOTH),
    f("heading", ALL, "run", Type::Num(0, 0, 360), "deg", 0, Need::No, ALL, BOTH),
    f("output", ALL, "run", Type::Num(1, 0, 1_500), "%", 0, Need::No, ALL, BOTH),
    f("ge1", ALL, "run", HOURS, "h", 0, Need::No, ALL, BOTH),
    f("ge2", ALL, "run", HOURS, "h", 0, Need::No, ALL, BOTH),
    f("ge3", ALL, "run", HOURS, "h", 0, Need::No, ALL, BOTH),
    f("ge4", ALL, "run", HOURS, "h", 0, Need::No, ALL, BOTH),
    must("cargo", D, "cargo", Type::Num(3, 0, 1_000_000_000), ""),
    plain("cargo_unit", D, "cargo", Type::Pick(&CARGO_UNITS), ""),
    f("draft_f", ALL, "cargo", DRAFT, "m", D | A, Need::Yes, N, BOTH),
    f("draft_m", ALL, "cargo", DRAFT, "m", 0, Need::No, N, BOTH),
    f("draft_a", ALL, "cargo", DRAFT, "m", D | A, Need::Yes, N, BOTH),
    f("condition", ALL, "cargo", Type::Pick(&["laden", "ballast"]), "", 0, Need::No, ALL, BOTH),
    f("cyl_in", ALL, "lube", LITRES, "L", 0, Need::No, N | A, BOTH),
    f("mesys_in", ALL, "lube", LITRES, "L", 0, Need::No, N | A, BOTH),
    f("gesys_in", ALL, "lube", LITRES, "L", 0, Need::No, N | A, BOTH),
    plain("port_mesys", D, "lube", LITRES, "L"),
    plain("port_gesys", D, "lube", LITRES, "L"),
    plain("sea_cyl", A, "lube", LITRES, "L"),
    plain("sea_mesys", A, "lube", LITRES, "L"),
    plain("sea_gesys", A, "lube", LITRES, "L"),
    plain("sb_cyl", D | A, "lube", LITRES, "L"),
    plain("cyl_rob", ALL, "rob", LITRES, "L"),
    plain("mesys_rob", ALL, "rob", LITRES, "L"),
    plain("gesys_rob", ALL, "rob", LITRES, "L"),
    plain("water_in", ALL, "rob", TONS, "t"),
    plain("water_rob", ALL, "rob", TONS, "t"),
    plain("ballast", ALL, "rob", TONS, "t"),
    plain("constant", ALL, "rob", TONS, "t"),
    f("wind_dir", ALL, "weather", DIR, "", 0, Need::No, D | A, BOTH),
    f("wind_force", ALL, "weather", Type::Num(0, 0, 12), "", 0, Need::No, D | A, BOTH),
    f("rel_wind", ALL, "weather", Type::Num(1, 0, 1_000), "m/s", 0, Need::No, D | A, BOTH),
    f("rel_wind_dir", ALL, "weather", Type::Num(0, 1, 12), "oclock", 0, Need::No, D | A, BOTH),
    f("sea_height", ALL, "weather", Type::Num(1, 0, 400), "m", 0, Need::No, D | A, BOTH),
    f("sea_state", ALL, "weather", Type::Num(0, 0, 9), "", 0, Need::No, D | A, BOTH),
    f("sea_dir", ALL, "weather", DIR, "", 0, Need::No, D | A, BOTH),
    f("swell_dir", ALL, "weather", DIR, "", 0, Need::No, D | A, BOTH),
    f("swell_height", ALL, "weather", Type::Num(1, 0, 400), "m", 0, Need::No, D | A, BOTH),
    plain("current", N, "weather", Type::Num(1, 0, 150), "kn"),
    plain("current_dir", N, "weather", Type::Pick(&["with", "against"]), ""),
    f("visibility", ALL, "weather", Type::Num(1, 0, 500), "nm", 0, Need::No, D | A, BOTH),
    f("air_temp", ALL, "weather", Type::Num(1, -600, 600), "C", 0, Need::No, D | A, BOTH),
    f("sea_temp", ALL, "weather", Type::Num(1, -30, 450), "C", 0, Need::No, D | A, BOTH),
    f("pressure", ALL, "weather", Type::Num(1, 8_500, 10_900), "hPa", 0, Need::No, D | A, BOTH),
    f("bad_hours", ALL, "weather", HOURS, "h", 0, Need::No, D | A, BOTH),
    f("bad_dist", ALL, "weather", MILES, "nm", 0, Need::No, D | A, BOTH),
    plain("anchorages", A, "anchor", Type::Anchorages, ""),
    plain("remarks", ALL, "end", Type::Long(4_000), ""),
    plain("log_remarks", A, "end", Type::Long(4_000), ""),
    plain("master", ALL, "end", Type::Text(60), ""),
    plain("chief", A, "end", Type::Text(60), ""),
];

/// The groups in the order of the screen. `fuel` stands between `cargo` and `lube`.
pub const GROUPS: [&str; 11] = ["head", "ports", "times", "run", "cargo", "fuel", "lube", "rob", "weather", "anchor", "end"];

/// The parts of one fuel in a report, as the last word of `fuel.<name>.<part>`.
pub const fn fuel_parts(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Dep => &["in", "port_ge", "port_bl", "sb_me", "sb_ge", "sb_bl", "rob"],
        Kind::Noon => &["in", "sea_me", "sea_ge", "sea_bl", "rob"],
        Kind::Arr => &["in", "sea_me", "sea_ge", "sea_bl", "sb_me", "sb_ge", "sb_bl", "rob"],
    }
}

pub const FUEL_TYPE: Type = FUEL;

/// `fuel.HFO.rob`. A fuel's name holds no dot.
pub fn fuel_key(name: &str, part: &str) -> String {
    format!("fuel.{name}.{part}")
}

/// The fuel and the part of such a key.
pub fn fuel_of(key: &str) -> Option<(&str, &str)> {
    key.strip_prefix("fuel.")?.rsplit_once('.')
}

impl Field {
    pub fn is_on(&self, kind: Kind) -> bool {
        self.on & kind.bit() != 0
    }

    pub fn folds(&self, kind: Kind) -> bool {
        self.fold_on & kind.bit() != 0
    }

    /// Whether it counts where the ship is. `place` is the field of that name, only of a noon report.
    pub fn shows(&self, kind: Kind, place: &str) -> bool {
        self.is_on(kind) && (kind != Kind::Noon || self.place & if place == "port" { PORT } else { SEA } != 0)
    }

    pub fn needed(&self, kind: Kind, place: &str) -> bool {
        let sea = kind != Kind::Noon || place != "port";
        self.need_on & kind.bit() != 0
            && match self.need {
                Need::No => false,
                Need::Yes => true,
                Need::Sea => sea,
                Need::InPort => !sea,
            }
    }
}

/// The field of `key` in a report of this kind. None for a fuel: its type is [`FUEL_TYPE`].
pub fn field(kind: Kind, key: &str) -> Option<&'static Field> {
    FIELDS.iter().find(|f| f.key == key && f.is_on(kind))
}
