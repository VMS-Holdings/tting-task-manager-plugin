//! A charter in words: every field that is filled, in one order and one language. The report and the note for operations are made of it.
use crate::doc::{rows, text};
use crate::num::comma;
use crate::save::sends;
use crate::store::Rec;
use crate::view::{self, Around};
use plugin_kit::serde_json::Value;
use plugin_kit::text::Texts;

/// Heads with whether the column is a number, and the rows.
pub type Table = (Vec<(String, bool)>, Vec<Vec<String>>);

#[derive(Default)]
pub struct Part {
    pub title: String,
    pub pairs: Vec<(String, String)>,
    /// Columns without a word are left out.
    pub table: Option<Table>,
    /// Whether whoever runs the ship needs it.
    pub ops: bool,
}

pub struct Words<'a> {
    pub texts: &'a Texts,
    pub lang: &'a str,
}

impl Words<'_> {
    pub fn t(&self, key: &str) -> String {
        self.texts.t(self.lang, key, &[])
    }

    fn with(&self, key: &str, name: &str, v: String) -> String {
        self.texts.t(self.lang, key, &[(name, v)])
    }

    /// One of a few words, such as a status.
    fn word(&self, group: &str, v: &Value) -> String {
        v.as_str().filter(|v| !v.is_empty()).map(|v| self.t(&format!("{group}.{v}"))).unwrap_or_default()
    }

    fn yes(&self, v: &Value) -> String {
        self.t(if *v == true { "act.yes" } else { "act.no" })
    }
}

fn n(v: &Value) -> String {
    match v {
        Value::Number(n) => n.to_string(),
        v => v.as_str().map(comma).unwrap_or_default(),
    }
}

fn join(all: &[String], by: &str) -> String {
    all.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(by)
}

fn span(a: &Value, b: &Value) -> String {
    let one = |v: &Value| v.as_str().unwrap_or_default().to_string();
    if a.is_null() && b.is_null() { String::new() } else { format!("{} ~ {}", one(a), one(b)).trim().to_string() }
}

type Pairs<'a> = Vec<(&'a str, String)>;

impl Words<'_> {
    fn pairs(&self, title: &str, ops: bool, all: Pairs) -> Part {
        Part { title: self.t(title), pairs: all.into_iter().filter(|p| !p.1.trim().is_empty()).map(|(k, v)| (self.t(k), v)).collect(), table: None, ops }
    }

    fn table(&self, title: &str, ops: bool, heads: &[(&str, bool)], body: Vec<Vec<String>>) -> Part {
        let used: Vec<usize> = (0..heads.len()).filter(|i| body.iter().any(|r| r.get(*i).is_some_and(|c| !c.is_empty()))).collect();
        let pick = |r: Vec<String>| used.iter().map(|i| r.get(*i).cloned().unwrap_or_default()).collect::<Vec<_>>();
        let heads = used.iter().map(|i| (self.t(heads[*i].0), heads[*i].1)).collect();
        Part { title: self.t(title), pairs: vec![], table: Some((heads, body.into_iter().map(pick).filter(|r| r.iter().any(|c| !c.is_empty())).collect())), ops }
    }

    fn per(&self, unit: &Value) -> String {
        self.t(match unit.as_str() {
            Some("day") => "unit.per_day",
            Some("month") => "unit.per_month",
            Some("hour") => "unit.per_hour",
            Some("ton") => "unit.ton",
            Some("pct") => "unit.pct",
            Some("per30") => "unit.per30",
            Some("average") => "unit.average",
            _ => "unit.lump",
        })
    }

    /// Every part of a charter that has something in it.
    pub fn parts(&self, r: &Rec, settings: &Value, around: &Around, turns: bool) -> Vec<Part> {
        let d = &r.doc;
        let calc = view::calc(settings, &r.kind, d, around).calc;
        let s = |k: &str| text(d, k).to_string();
        let money = |v: &Value| if v.is_null() { String::new() } else { format!("{} {}", s("currency"), n(v)) };
        let party = match (r.kind.as_str(), r.side.as_str()) {
            ("tc", "in") | ("voyage" | "coa", "in") => "f.party_owner",
            ("tc", _) => "f.party_charterer",
            _ => "f.party_shipper",
        };
        let coa = around.coa.as_ref().map(|c| c.no.clone()).unwrap_or_default();
        let mut out = vec![self.pairs("sub.basic", true, vec![
            ("f.no", r.no.clone()), ("f.status", self.word("status", &r.status.as_str().into())), ("report.kind", self.t(&format!("kind.{}", r.kind))),
            ("report.side", self.t(&format!("side.{}_{}", r.kind, r.side))), ("f.vessel", s("vessel")), ("f.nominated", s("nominated")), ("f.vessel_type", s("vessel_type")), (party, s("party")),
            ("kind.coa", coa), ("f.cp_date", s("cp_date")), ("f.laycan", span(&d["laycan"]["from"], &d["laycan"]["to"])), ("report.narrowed", span(&d["laycan"]["narrow_from"], &d["laycan"]["narrow_to"])),
            ("f.start", s("start")), ("f.end", s("end")), ("f.form", s("form")), ("f.place", s("place")), ("f.area", s("area")), ("f.ref", s("ref")), ("f.voyage", s("voyage")),
            ("f.coordinator", s("coordinator")), ("f.pay_terms", s("pay_terms")), ("f.invoice_pct", n(&d["invoice_pct"])), ("f.balance_pct", if d["invoice_pct"].is_null() { String::new() } else { n(&calc["balance_pct"]) }),
        ])];
        let comms = |out: &mut Vec<Part>| {
            let body = rows(d, "comms").iter().map(|c| {
                let unit = calc["comms"][text(c, "id")]["unit"].clone();
                vec![text(c, "name").into(), n(&c["rate"]), if c["rate"].is_null() { String::new() } else { self.per(&unit) }, span(&c["from"], &c["to"]), text(c, "note").into()]
            });
            out.push(self.table("f.comms", false, &[("report.name", false), ("report.rate", true), ("f.unit", false), ("f.period", false), ("f.note", false)], body.collect()));
        };
        if r.kind == "tc" {
            self.time_charter(r, &calc, &mut out);
            comms(&mut out);
        } else {
            self.cargo(r, &calc, around, &mut out);
            comms(&mut out);
        }
        if turns && r.kind == "tc" {
            let body = rows(&calc["hires"], "rows").iter().map(|x| {
                vec![x["n"].to_string(), text(x, "from").into(), text(x, "to").into(), n(&x["days"]), text(x, "due_date").into(), n(&x["hire"]), n(&x["comm"]), n(&x["extra"]), n(&x["fuel"]), n(&x["cut"]),
                    if x["total"].is_null() { self.t("turn.rate_open") } else { n(&x["total"]) }, self.turn_state(&x["state"], &r.side)]
            });
            let heads = [("turn.n", true), ("report.from", false), ("report.to", false), ("report.days", true), ("report.due", false), ("turn.hire", true), ("turn.comm", true), ("turn.extra", true), ("report.fuel", true), ("turn.cut", true), ("turn.total", true), ("f.status", false)];
            let mut part = self.table("sub.turns", false, &heads, body.collect());
            part.title = format!("{} ({})", part.title, s("currency"));
            out.push(part);
        }
        if r.kind != "tc" {
            let per = self.per(&d["dem"]["per"]);
            let rate = |k: &str| if d["dem"][k].is_null() { String::new() } else { format!("{} / {per}", money(&d["dem"][k])) };
            let any = ["load_dem", "load_des", "dis_dem", "dis_des", "load_hours", "dis_hours"].iter().any(|k| !d["dem"][*k].is_null());
            let at = out.iter().position(|p| p.title == self.t("f.comms")).unwrap_or(out.len());
            out.insert(at, self.pairs("sub.dem", true, vec![
                ("f.dem_load_dem", rate("load_dem")), ("f.dem_load_des", rate("load_des")), ("f.dem_dis_dem", rate("dis_dem")), ("f.dem_dis_des", rate("dis_des")), ("f.dem_load_hours", n(&d["dem"]["load_hours"])),
                ("f.dem_dis_hours", n(&d["dem"]["dis_hours"])), ("f.dem_reversible", if any { self.yes(&d["dem"]["reversible"]) } else { String::new() }),
            ]));
        }
        out.push(Part { title: self.t("f.note"), pairs: if s("note").trim().is_empty() { vec![] } else { vec![(String::new(), s("note"))] }, table: None, ops: true });
        out.retain(|p| !p.pairs.is_empty() || p.table.as_ref().is_some_and(|t| !t.1.is_empty()));
        out
    }

    fn turn_state(&self, state: &Value, side: &str) -> String {
        match state.as_str() {
            Some("paid") if side == "out" => self.t("turn.got"),
            _ => self.word("turn", state),
        }
    }

    fn time_charter(&self, r: &Rec, calc: &Value, out: &mut Vec<Part>) {
        let d = &r.doc;
        let port = |k: &str| {
            let p = &d[k];
            vec![self.t(&format!("f.{k}")), text(p, "port").into(), text(p, "est").into(), text(p, "proj").into(), text(p, "act").into(), text(p, "note").into()]
        };
        let body = ["delivery", "redelivery"].map(port).into_iter().filter(|r| r[1..].iter().any(|c| !c.is_empty())).collect();
        let mut ports = self.table("report.handing", true, &[("report.what", false), ("report.port", false), ("report.est", false), ("report.proj", false), ("report.act", false), ("f.note", false)], body);
        ports.title += " (GMT)";
        out.push(ports);
        let p = &d["period"];
        let long = |k: &str| if p[k].is_null() { String::new() } else { format!("{} {}", n(&p[k]), self.word("unit", &p[format!("{k}_unit")])) };
        let margin = [("less", "−"), ("more", "+")].map(|(k, sign)| p[k].as_str().filter(|v| *v != "0").map(|v| format!("{sign}{} {}", comma(v), self.t("unit.day"))).unwrap_or_default());
        out.push(self.pairs("f.period", true, vec![
            ("f.period_min", long("min")), ("f.period_max", long("max")), ("report.margin", join(&margin, " / ")), ("f.period_first", text(calc, "first").into()), ("f.period_last", text(calc, "last").into()),
            ("f.redelivery_est", text(calc, "est").into()),
        ]));
        let body = rows(d, "hire").iter().map(|h| {
            let at = &calc["hire"][text(h, "id")];
            vec![text(at, "from").into(), text(at, "to").into(), n(&at["days"]), if h["rate"].is_null() { self.t("turn.rate_open") } else { n(&h["rate"]) }, self.per(&h["unit"]), text(h, "note").into()]
        });
        let mut hire = self.table("f.hire", false, &[("report.from", false), ("report.to", false), ("report.days", true), ("report.rate", true), ("f.unit", false), ("f.note", false)], body.collect());
        hire.title = format!("{} ({})", hire.title, text(d, "currency"));
        let cycle = if d["cycle"] == "month" { self.t("unit.month") } else { format!("{} {}", text(d, "cycle"), self.t("unit.day")) };
        out.push(hire);
        out.push(self.pairs("report.billing", false, vec![("f.cycle", cycle), ("f.advance", self.yes(&d["advance"])), ("f.offhire_days", n(&d["offhire_days"]))]));
        let body = rows(d, "extras").iter().map(|x| {
            let when = if x["unit"] == "lump" { match text(x, "on") { "first" => self.t("report.first"), "last" => self.t("report.last"), day => day.into() } } else { span(&x["from"], &x["to"]) };
            vec![text(x, "name").into(), n(&x["amount"]), self.per(&x["unit"]), when, text(x, "note").into()]
        });
        out.push(self.table("f.extras", false, &[("report.name", false), ("report.amount", true), ("f.unit", false), ("report.when", false), ("f.note", false)], body.collect()));
        let body = rows(d, "fuels").iter().map(|f| {
            let best = |act: &str, est: &str| n(if f[act].is_null() { &f[est] } else { &f[act] });
            vec![text(f, "name").into(), best("del_act", "del_est"), n(&f["del_price"]), best("red_act", "red_est"), n(&f["red_price"])]
        });
        out.push(self.table("f.fuels", true, &[("report.name", false), ("report.del_qty", true), ("report.del_price", true), ("report.red_qty", true), ("report.red_price", true)], body.collect()));
        let fuels = |x: &Value| join(&rows(x, "fuels").iter().map(|f| format!("{} {}", text(f, "name"), n(&f["qty"]))).collect::<Vec<_>>(), ", ");
        let sea = rows(d, "sea").iter().map(|x| vec![n(&x["speed"]), self.word("report", &x["state"]), fuels(x)]);
        out.push(self.table("f.sea", true, &[("report.speed", true), ("f.status", false), ("report.per_day", false)], sea.collect()));
        let stay = rows(d, "stay").iter().map(|x| vec![self.word("report", &x["what"]), fuels(x)]);
        out.push(self.table("f.stay", true, &[("report.what", false), ("report.per_day", false)], stay.collect()));
        out.push(self.pairs("report.limits", true, vec![("f.limits_wind", n(&d["limits"]["wind"])), ("f.limits_wave", n(&d["limits"]["wave"])), ("f.limits_swell", n(&d["limits"]["swell"]))]));
        let notices = rows(d, "notices").iter().map(|x| {
            let days = x["days"].as_i64().unwrap_or(0);
            let name = self.with(&format!("notice_name.{}{}", text(x, "at"), if days == 0 { "_day" } else { "" }), "days", days.to_string());
            let who = self.t(if x["send"].as_bool().unwrap_or_else(|| sends(&r.side, text(x, "at"))) { "report.send" } else { "report.receive" });
            vec![if text(x, "name").is_empty() { name } else { text(x, "name").into() }, who, text(&calc["notices"][text(x, "id")], "date").into(), text(x, "sent").into()]
        });
        out.push(self.table("f.notices", true, &[("report.name", false), ("report.who", false), ("report.date", false), ("report.told", false)], notices.collect()));
        let exts = rows(d, "extensions").iter().map(|x| {
            let at = &calc["exts"][text(x, "id")];
            let rate = if x["rate"].is_null() { self.t("turn.rate_open") } else { format!("{} / {}", n(&x["rate"]), self.per(&x["rate_unit"])) };
            vec![format!("{} {}", n(&x["n"]), self.word("unit", &x["unit"])).trim().into(), text(at, "start").into(), text(at, "end").into(), rate, text(x, "deadline").into(), self.word("option", &x["state"])]
        });
        out.push(self.table("f.extensions", true, &[("f.period", false), ("report.from", false), ("report.to", false), ("report.rate", false), ("report.deadline", false), ("f.status", false)], exts.collect()));
        let buys = rows(d, "purchases").iter().map(|x| {
            let price = if x["price"].is_null() { String::new() } else { format!("{} {}", text(x, "currency"), n(&x["price"])) };
            vec![self.word("option", &x["what"]), price, text(x, "deadline").into(), self.word("option", &x["state"])]
        });
        out.push(self.table("f.purchases", false, &[("report.what", false), ("report.price", true), ("report.deadline", false), ("f.status", false)], buys.collect()));
    }

    fn cargo(&self, r: &Rec, calc: &Value, around: &Around, out: &mut Vec<Part>) {
        let d = &r.doc;
        let qty = |v: &Value| if v.is_null() { String::new() } else { format!("{} {}", n(v), text(d, "unit")).trim().into() };
        let names = |k: &str| rows(d, k).iter().map(|x| text(x, "name").to_string()).collect::<Vec<_>>().join(", ");
        let tol = if d["tol_pct"].is_null() { String::new() } else { format!("{}% {}", n(&d["tol_pct"]), text(d, "tol")) };
        let mut pairs: Pairs = vec![
            ("f.cargo", text(d, "cargo").into()), ("f.cargoes", names("cargoes")), (if r.kind == "coa" { "f.total_qty" } else { "f.qty" }, qty(&d["qty"])), ("report.tolerance", tol), ("f.min", qty(&calc["min"])),
            ("f.max", qty(&calc["max"])), ("f.stowage", n(&d["stowage"])), ("f.min_invoice", qty(&d["min_invoice"])), ("f.draft", n(&d["draft"])), ("f.supplier", text(d, "supplier").into()),
            ("f.receiver", text(d, "receiver").into()), ("f.destination", text(d, "destination").into()),
        ];
        if r.kind == "coa" {
            pairs.extend([("f.firm", n(&d["firm"])), ("f.optional", n(&d["optional"])), ("f.per_lifting", qty(&d["per_lifting"])), ("f.ship_types", names("ship_types"))]);
        }
        out.push(self.pairs("f.cargo", true, pairs));
        for (list, title) in [("ports", "f.ports"), ("options", "f.options")] {
            let body = rows(d, list).iter().map(|p| {
                let way = if text(p, "port").is_empty() && p["rate"].is_null() { String::new() } else { self.t(if p["way"] == "dis" { "f.dis_port" } else { "f.load_port" }) };
                vec![way, text(p, "port").into(), text(p, "berth").into(), text(p, "cargo").into(), n(&p["qty"]), n(&p["rate"]), text(p, "terms").into(), n(&p["turn"])]
            });
            let heads = [("report.what", false), ("report.port", false), ("report.berth", false), ("f.cargo", false), ("report.qty", true), ("report.port_rate", true), ("report.terms", false), ("report.turn", true)];
            out.push(self.table(title, true, &heads, body.collect()));
        }
        let from_coa = calc["coa_freight"].as_array().filter(|_| d["use_coa"] == true);
        let freight = from_coa.map_or_else(|| rows(d, "freight"), Vec::as_slice);
        let body = freight.iter().map(|f| vec![text(f, "load").into(), text(f, "dis").into(), text(f, "cargo").into(), if f["rate"].is_null() { self.t("turn.rate_open") } else { n(&f["rate"]) }, self.per(&f["unit"]), text(f, "note").into()]);
        let heads = [("f.load_port", false), ("f.dis_port", false), ("f.cargo", false), ("report.rate", true), ("f.unit", false), ("f.note", false)];
        let mut part = self.table("f.freight", false, &heads, body.collect());
        part.title = format!("{} ({})", part.title, text(d, "currency"));
        out.push(part);
        let body = rows(d, "surcharges").iter().map(|x| vec![if text(x, "name").is_empty() { self.word("report", &x["what"]) } else { text(x, "name").into() }, n(&x["amount"]), self.per(&x["unit"]), text(x, "note").into()]);
        out.push(self.table("f.surcharges", false, &[("report.name", false), ("report.amount", true), ("f.unit", false), ("f.note", false)], body.collect()));
        let body = rows(d, "claims").iter().map(|x| vec![text(x, "who").into(), x["days"].as_i64().map(|n| n.to_string()).unwrap_or_default(), text(x, "from").into()]);
        out.push(self.table("f.claims", false, &[("report.who", false), ("report.days", true), ("report.counted", false)], body.collect()));
        if r.kind == "coa" {
            let body = around.lifts.iter().map(|l| {
                let (a, b) = crate::cargo::laycan(&l.doc);
                let show = |m: Option<i64>| crate::clock::wide(m);
                vec![l.seq.map(|n| n.to_string()).unwrap_or_default(), n(&l.doc["qty"]), span(&show(a), &show(b)), crate::cargo::port(&l.doc, "load").into(), crate::cargo::port(&l.doc, "dis").into(), text(&l.doc, "vessel").into(), self.word("status", &l.status.as_str().into())]
            });
            let heads = [("f.no", true), ("report.qty", true), ("f.laycan", false), ("f.load_port", false), ("f.dis_port", false), ("f.vessel", false), ("f.status", false)];
            out.push(self.table("f.liftings", true, &heads, body.collect()));
        }
    }
}
