//! The regulations' tables and the words the data is kept in.
use serde_json::{Value, json};

pub const KINDS: [&str; 14] = ["bulk", "gas", "tanker", "container", "general", "reefer", "combination", "lng", "vehicle", "roro_cargo", "roro_pax", "hsc", "cruise", "other"];
pub const ICES: [&str; 5] = ["", "IC", "IB", "IA", "IAS"];
/// LNG engines and the share of the fuel that slips through unburnt.
pub const ENGINES: [(&str, f64); 4] = [("otto_ms", 0.031), ("otto_ss", 0.017), ("diesel_ss", 0.002), ("lbsi", 0.026)];
/// `none`: not split by machine.
pub const MACHINES: [&str; 5] = ["main", "aux", "boiler", "other", "none"];
pub const EVENTS: [&str; 5] = ["dep", "noon", "arr", "anchor", "weigh"];
/// Only the first two make a stop a port of call.
pub const PURPOSES: [&str; 10] = ["cargo", "passengers", "bunkers", "supplies", "crew", "repair", "distress", "sts", "weather", "rescue"];
pub const OFFHIRE_REASONS: [&str; 4] = ["drydock", "emergency", "offhire", "other"];

/// Global warming potentials of CH4 and N2O: EU MRV, EU ETS and UK ETS, then FuelEU.
pub const GWP_ETS: (f64, f64) = (28.0, 265.0);
pub const GWP_FUELEU: (f64, f64) = (25.0, 298.0);
/// FuelEU's reference intensity in gCO2e/MJ.
const FUELEU_REFERENCE: f64 = 91.16;

#[derive(Debug, Clone, PartialEq)]
pub struct Fuel {
    pub id: String,
    pub name: String,
    /// `fossil`, `bio` or `synth`.
    pub class: String,
    pub co2: f64,
    pub ch4: f64,
    pub n2o: f64,
    /// Of LPG and the person's own fuels. That of LNG comes from the engine.
    pub slip: Option<f64>,
    pub lcv: f64,
    pub wtt: f64,
    pub e: Option<f64>,
    pub certified: bool,
    pub own: bool,
    pub rev: i64,
}

impl Fuel {
    /// Its CO2 counts as zero for the EU ETS and the UK ETS.
    pub fn zero_rated(&self) -> bool {
        self.class != "fossil" && self.certified
    }

    /// FuelEU well-to-wake intensity in gCO2e/MJ.
    pub fn intensity(&self, slip: f64) -> f64 {
        let (m, n) = GWP_FUELEU;
        match (self.class.as_str(), self.certified, self.e) {
            ("fossil", ..) => self.wtt + ((1.0 - slip) * (self.co2 + m * self.ch4 + n * self.n2o) + slip * m) / self.lcv,
            (_, true, Some(e)) => e + ((1.0 - slip) * (m * self.ch4 + n * self.n2o) + slip * m) / self.lcv,
            // Without proof it counts like the fossil fuel it stands in for.
            _ => 13.5 + (3.114 + m * 0.00005 + n * 0.00018) / 0.0405,
        }
    }

    pub fn json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "class": self.class, "co2": self.co2, "ch4": self.ch4, "n2o": self.n2o, "slip": self.slip, "lcv": self.lcv,
            "wtt": self.wtt, "e": self.e, "certified": self.certified, "own": self.own, "rev": self.rev, "ghg": self.intensity(self.slip.unwrap_or(0.0)) })
    }
}

/// Fuels everyone has. CH4 and N2O that the regulation leaves to be measured hold the highest default of the column.
pub fn built_in() -> Vec<Fuel> {
    let f = |id: &str, name: &str, class: &str, co2: f64, ch4: f64, n2o: f64, lcv: f64, wtt: f64| Fuel {
        id: id.into(),
        name: name.into(),
        class: class.into(),
        co2,
        ch4,
        n2o,
        slip: None,
        lcv,
        wtt,
        e: None,
        certified: false,
        own: false,
        rev: 1,
    };
    let (c, n) = (0.00005, 0.00018);
    vec![
        f("HFO", "HFO", "fossil", 3.114, c, n, 0.0405, 13.5),
        f("LFO", "LFO", "fossil", 3.151, c, n, 0.0410, 13.2),
        f("MGO", "MGO/MDO", "fossil", 3.206, c, n, 0.0427, 14.4),
        f("LNG", "LNG", "fossil", 2.750, 0.0, 0.00011, 0.0491, 18.5),
        f("LPG_B", "LPG (butane)", "fossil", 3.03, c, n, 0.046, 7.8),
        f("LPG_P", "LPG (propane)", "fossil", 3.00, c, n, 0.046, 7.8),
        f("MEOH", "Methanol", "fossil", 1.375, c, n, 0.0199, 31.3),
        f("ETOH", "Ethanol", "bio", 1.913, c, n, 0.027, 0.0),
        f("BIODIESEL", "Biodiesel", "bio", 2.834, c, n, 0.037, 0.0),
        f("HVO", "HVO", "bio", 3.115, c, n, 0.044, 0.0),
    ]
}

/// EU ETS: the share of a year's emissions to surrender for.
pub fn phase_in(year: i64) -> f64 {
    match year {
        ..2024 => 0.0,
        2024 => 0.4,
        2025 => 0.7,
        _ => 1.0,
    }
}

/// FuelEU's limit in gCO2e/MJ.
pub fn fueleu_limit(year: i64) -> f64 {
    let cut = match year {
        ..2025 => 0.0,
        2025..2030 => 0.02,
        2030..2035 => 0.06,
        2035..2040 => 0.145,
        2040..2045 => 0.31,
        2045..2050 => 0.62,
        _ => 0.80,
    };
    FUELEU_REFERENCE * (1.0 - cut)
}

/// FuelEU's penalty in euros for a balance in tonnes. `n`: the how manieth year in a row it falls short.
pub fn penalty(balance_t: f64, ghg: f64, n: i64) -> f64 {
    if balance_t >= 0.0 || ghg <= 0.0 {
        return 0.0;
    }
    -balance_t * 1e6 / (ghg * 41_000.0) * 2_400.0 * (1.0 + (n.max(1) - 1) as f64 / 10.0)
}

/// How much less than the reference line CII asks for.
pub fn cii_cut(year: i64) -> Option<f64> {
    Some(match year {
        2023 => 0.05,
        2024 => 0.07,
        2025 => 0.09,
        2026 => 0.11,
        2027 => 0.13625,
        2028 => 0.1625,
        2029 => 0.18875,
        2030 => 0.215,
        _ => return None,
    })
}

pub struct CiiLine {
    pub capacity: f64,
    pub a: f64,
    pub c: f64,
    pub d: [f64; 4],
}

/// Is a ship of this kind measured by its deadweight (or by its gross tonnage)?
pub fn by_dwt(kind: &str) -> bool {
    !matches!(kind, "vehicle" | "roro_cargo" | "roro_pax" | "hsc" | "cruise")
}

pub fn cii_line(kind: &str, gt: f64, dwt: f64) -> Option<CiiLine> {
    let line = |capacity: f64, a: f64, c: f64, d: [f64; 4]| Some(CiiLine { capacity, a, c, d });
    match kind {
        "bulk" => line(dwt.min(279_000.0), 4745.0, 0.622, [0.86, 0.94, 1.06, 1.18]),
        "gas" if dwt >= 65_000.0 => line(dwt, 14405e7, 2.071, [0.81, 0.91, 1.12, 1.44]),
        "gas" => line(dwt, 8104.0, 0.639, [0.85, 0.95, 1.06, 1.25]),
        "tanker" => line(dwt, 5247.0, 0.610, [0.82, 0.93, 1.08, 1.28]),
        "container" => line(dwt, 1984.0, 0.489, [0.83, 0.94, 1.07, 1.19]),
        "general" if dwt >= 20_000.0 => line(dwt, 31948.0, 0.792, [0.83, 0.94, 1.06, 1.19]),
        "general" => line(dwt, 588.0, 0.3885, [0.83, 0.94, 1.06, 1.19]),
        "reefer" => line(dwt, 4600.0, 0.557, [0.78, 0.91, 1.07, 1.20]),
        "combination" => line(dwt, 5119.0, 0.622, [0.87, 0.96, 1.06, 1.14]),
        "lng" if dwt >= 100_000.0 => line(dwt, 9.827, 0.0, [0.89, 0.98, 1.06, 1.13]),
        "lng" if dwt >= 65_000.0 => line(dwt, 14479e10, 2.673, [0.78, 0.92, 1.10, 1.37]),
        "lng" => line(65_000.0, 14779e10, 2.673, [0.78, 0.92, 1.10, 1.37]),
        "vehicle" if gt >= 30_000.0 => line(gt.min(57_700.0), 3627.0, 0.590, [0.86, 0.94, 1.06, 1.16]),
        "vehicle" => line(gt, 330.0, 0.329, [0.86, 0.94, 1.06, 1.16]),
        "roro_cargo" => line(gt, 1967.0, 0.485, [0.76, 0.89, 1.08, 1.27]),
        "roro_pax" => line(gt, 2023.0, 0.460, [0.76, 0.92, 1.14, 1.30]),
        "hsc" => line(gt, 4196.0, 0.460, [0.76, 0.92, 1.14, 1.30]),
        "cruise" => line(gt, 930.0, 0.383, [0.87, 0.95, 1.06, 1.16]),
        _ => None,
    }
}
