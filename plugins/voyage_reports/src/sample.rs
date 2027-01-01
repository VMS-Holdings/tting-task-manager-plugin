//! Two made-up ships to look around with. The days are counted back from today, so that only today's noon report is left to write.
use crate::check::Around;
use crate::data::{self, Report, Ship};
use crate::model::Kind;
use crate::number;
use crate::store::{self, Change};
use crate::value::{self, DAY};
use plugin_kit::rpc::{Out, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{Env, db};

struct Row<'a> {
    kind: Kind,
    voyage: &'a str,
    offset: &'a str,
    status: &'a str,
    edits: i64,
    fields: Vec<(&'a str, String)>,
    /// What the report held when it was sent, where that differs.
    sent: Vec<(&'a str, &'a str)>,
}

fn add(c: &Connection, ship: &Ship, x: &Row) -> Out<i64> {
    let mut r = store::blank(c, ship, x.kind)?;
    r.auto.clear();
    r.fields = Map::new();
    let change = |k: &str, v: &str| Change { key: k.into(), from: None, to: json!(v) };
    let mut all = vec![change("offset", x.offset), change("voyage_no", x.voyage), change("master", &ship.master)];
    if ship.own {
        all.push(change("author", &ship.author));
    }
    if x.kind == Kind::Arr {
        all.push(change("chief", &ship.chief));
    }
    all.extend(x.fields.iter().map(|(k, v)| change(k, v)));
    let fill = |r: &mut Report, all: &[Change]| -> Out<()> {
        let said = store::apply(&Around::of(c, ship, r)?, r, all, false);
        if said.errors.is_empty() {
            return Ok(());
        }
        eprintln!("sample: {:?}", said.errors);
        Err(user("error.failed"))
    };
    fill(&mut r, &all)?;
    let base = r.base_at.unwrap_or_default();
    let written = (base + 20) * 60_000;
    r.number = number::next(c, ship, (base + r.offset()).div_euclid(DAY))?;
    (r.created_at, r.changed_at, r.status, r.edits, r.sample) = (written, written, x.status.into(), x.edits, true);
    if x.status == "got" {
        r.received_at = Some(written + 25 * 60_000);
    }
    let mut was = r.clone();
    store::put(c, &mut r)?;
    if matches!(x.status, "sent" | "changed") {
        fill(&mut was, &x.sent.iter().map(|(k, v)| change(k, v)).collect::<Vec<_>>())?;
        store::add_send(c, r.id, written + 10 * 60_000, "text", (store::next_batch(c)?, 1), &was.fields)?;
    }
    Ok(r.id)
}

fn new_ship(c: &Connection, env: &Env, name: &str, short: &str, own: bool) -> Out<Ship> {
    let t = |k: &str| env.texts.t(&env.lang, k, &[]);
    let base = t(name);
    // The person may have a ship of that name.
    let mut free = base.clone();
    let mut n = 1;
    while store::ship_named(c, &free)?.is_some() {
        n += 1;
        free = format!("{base} {n}");
    }
    let id = store::new_ship(c, &free, own)?;
    c.execute(
        "UPDATE ships SET short = ?2, company = 'HAEDAM', pitch = 5800, fuels = '[\"HFO\",\"MGO\"]', mail_to = 'ops@haedam.example', master = ?3, chief = ?4, author = ?5, sample = 1 WHERE id = ?1",
        params![id, short, t("sample.master"), t("sample.chief"), t("sample.author")],
    )?;
    data::ship(c, id)
}

fn texts<'a>(all: &[(&'a str, &str)]) -> Vec<(&'a str, String)> {
    all.iter().map(|(k, v)| (*k, v.to_string())).collect()
}

/// False: the sample is there already.
pub fn load(c: &Connection, env: &Env) -> Out<bool> {
    if db::count(c, "SELECT count(*) FROM ships WHERE sample = 1", [])? > 0 {
        return Ok(false);
    }
    own_ship(c, env)?;
    other_ship(c, env)?;
    db::bump(c)?;
    Ok(true)
}

fn own_ship(c: &Connection, env: &Env) -> Out<()> {
    let ship = new_ship(c, env, "sample.ship_own", "SOLBIT", true)?;
    let t = |k: &str| env.texts.t(&env.lang, k, &[]);
    let today = (store::now_min() + 480).div_euclid(DAY);
    let day = |back: i64, clock: &str| format!("{} {clock}", value::day_text(today - back));
    let (busan, singapore) = ("KRPUS", "SGSIN");

    // The last arrival of 2610: 2611 starts from it.
    let mut arr = texts(&[
        ("port", "CNTAO"), ("last_port", "yes"), ("lat", "36-04.0N"), ("lon", "120-19.0E"), ("dist", "516"), ("revs", "179100"), ("sb_dist", "12"), ("condition", "laden"),
        ("draft_f", "10.90"), ("draft_m", "11.00"), ("draft_a", "11.10"),
        ("fuel.HFO.in", "0"), ("fuel.HFO.sea_me", "41.6"), ("fuel.HFO.sea_ge", "3.9"), ("fuel.HFO.sea_bl", "0.4"), ("fuel.HFO.sb_me", "1.7"), ("fuel.HFO.sb_ge", "0.6"), ("fuel.HFO.sb_bl", "0.1"), ("fuel.HFO.rob", "694.9"),
        ("fuel.MGO.in", "0"), ("fuel.MGO.sea_me", "0"), ("fuel.MGO.sea_ge", "0"), ("fuel.MGO.sea_bl", "0"), ("fuel.MGO.sb_me", "0"), ("fuel.MGO.sb_ge", "0"), ("fuel.MGO.sb_bl", "0"), ("fuel.MGO.rob", "117.8"),
        ("sea_cyl", "404"), ("sea_mesys", "38"), ("sea_gesys", "20"), ("sb_cyl", "15"), ("cyl_rob", "18474"), ("mesys_rob", "15200"), ("gesys_rob", "4202"), ("water_rob", "184"), ("ballast", "420"), ("constant", "310"),
        ("wind_dir", "NW"), ("wind_force", "4"), ("sea_height", "1.0"),
    ]);
    arr.extend([
        ("full_away", day(15, "08:00")), ("standby", day(14, "22:30")), ("pilot_on", day(13, "00:40")), ("tug_on", day(13, "01:30")), ("first_line", day(13, "02:30")), ("tug_off", day(13, "02:50")),
        ("remarks", t("sample.remark_arr")), ("log_remarks", t("sample.remark_arr")),
    ]);
    add(c, &ship, &Row { kind: Kind::Arr, voyage: "2610", offset: "UTC+8", status: "sent", edits: 1, fields: arr, sent: vec![] })?;

    // 2611, Qingdao to Busan: complete from the first line to the last.
    let mut dep = texts(&[
        ("port", "CNTAO"), ("next_port", busan), ("to_go", "504"), ("plan_speed", "13.50"), ("lat", "36-04.0N"), ("lon", "120-19.0E"),
        ("sb_dist", "10"), ("sb_revs", "4120"), ("ordered_speed", "13.50"), ("heading", "146"), ("output", "68"), ("condition", "ballast"),
        ("ge1", "40"), ("ge2", "3.5"), ("cargo", "0"), ("cargo_unit", "MT"), ("draft_f", "5.60"), ("draft_m", "6.40"), ("draft_a", "7.20"),
        ("fuel.HFO.in", "0"), ("fuel.HFO.port_ge", "3.9"), ("fuel.HFO.port_bl", "0.5"), ("fuel.HFO.sb_me", "1.9"), ("fuel.HFO.sb_ge", "0.4"), ("fuel.HFO.sb_bl", "0"), ("fuel.HFO.rob", "688.2"),
        ("fuel.MGO.in", "0"), ("fuel.MGO.port_ge", "0"), ("fuel.MGO.port_bl", "0"), ("fuel.MGO.sb_me", "0"), ("fuel.MGO.sb_ge", "0"), ("fuel.MGO.sb_bl", "0"), ("fuel.MGO.rob", "117.8"),
        ("port_mesys", "0"), ("port_gesys", "22"), ("sb_cyl", "14"), ("cyl_rob", "18460"), ("mesys_rob", "15200"), ("gesys_rob", "4180"), ("water_in", "120"), ("water_rob", "286"), ("ballast", "16400"), ("constant", "310"),
    ]);
    dep.extend([
        ("pilot_on", day(12, "16:35")), ("tug_on", day(12, "16:40")), ("last_line", day(12, "17:00")), ("tug_off", day(12, "17:20")), ("pilot_off", day(12, "18:05")), ("full_away", day(12, "18:30")),
        ("eta", day(10, "09:00")), ("eta_offset", "UTC+9".into()),
    ]);
    add(c, &ship, &Row { kind: Kind::Dep, voyage: "2611", offset: "UTC+8", status: "sent", edits: 1, fields: dep, sent: vec![] })?;
    let mut noon = texts(&[
        ("place", "sea"), ("next_port", busan), ("to_go", "268"), ("plan_speed", "13.40"), ("eta_offset", "UTC+9"), ("lat", "34-20.0N"), ("lon", "124-10.0E"), ("dist", "236"), ("revs", "82150"), ("ge1", "17.5"), ("ge2", "0"),
        ("fuel.HFO.sea_me", "19.3"), ("fuel.HFO.sea_ge", "1.8"), ("fuel.HFO.sea_bl", "0.2"), ("fuel.HFO.rob", "666.9"), ("fuel.MGO.sea_me", "0"), ("fuel.MGO.sea_ge", "0"), ("fuel.MGO.sea_bl", "0"), ("fuel.MGO.rob", "117.8"),
        ("cyl_rob", "18270"), ("mesys_rob", "15180"), ("gesys_rob", "4170"), ("water_rob", "274"), ("ballast", "16400"),
        ("wind_dir", "NW"), ("wind_force", "4"), ("sea_height", "1.2"), ("sea_state", "3"), ("sea_dir", "NW"), ("swell_dir", "NW"), ("swell_height", "1.0"), ("current", "0.4"), ("current_dir", "against"),
        ("visibility", "10"), ("air_temp", "7.5"), ("sea_temp", "11.2"), ("pressure", "1024"),
    ]);
    noon.extend([("at", day(11, "12:00")), ("eta", day(10, "09:00")), ("remarks", t("sample.remark_noon"))]);
    add(c, &ship, &Row { kind: Kind::Noon, voyage: "2611", offset: "UTC+8", status: "sent", edits: 1, fields: noon, sent: vec![] })?;
    let mut arr = texts(&[
        ("port", busan), ("last_port", "yes"), ("lat", "35-06.0N"), ("lon", "129-04.0E"), ("dist", "268"), ("revs", "93260"), ("ge1", "27"), ("ge2", "4.5"), ("sb_dist", "14"), ("condition", "ballast"),
        ("draft_f", "5.60"), ("draft_m", "6.40"), ("draft_a", "7.20"),
        ("fuel.HFO.in", "0"), ("fuel.HFO.sea_me", "22"), ("fuel.HFO.sea_ge", "2.1"), ("fuel.HFO.sea_bl", "0.3"), ("fuel.HFO.sb_me", "1.8"), ("fuel.HFO.sb_ge", "0.6"), ("fuel.HFO.sb_bl", "0.1"), ("fuel.HFO.rob", "640"),
        ("fuel.MGO.in", "0"), ("fuel.MGO.sea_me", "0"), ("fuel.MGO.sea_ge", "0"), ("fuel.MGO.sea_bl", "0"), ("fuel.MGO.sb_me", "0"), ("fuel.MGO.sb_ge", "0"), ("fuel.MGO.sb_bl", "0"), ("fuel.MGO.rob", "117.8"),
        ("sea_cyl", "392"), ("sea_mesys", "38"), ("sea_gesys", "20"), ("sb_cyl", "16"), ("cyl_rob", "18052"), ("mesys_rob", "15162"), ("gesys_rob", "4160"), ("water_rob", "262"), ("ballast", "16400"), ("constant", "310"),
        ("wind_dir", "N"), ("wind_force", "3"), ("sea_height", "0.8"),
    ]);
    arr.extend([
        ("standby", day(10, "09:00")), ("pilot_on", day(10, "14:40")), ("tug_on", day(10, "15:10")), ("first_line", day(10, "16:00")), ("tug_off", day(10, "16:25")),
        ("remarks", t("sample.remark_arr")), ("log_remarks", t("sample.remark_arr")),
    ]);
    let id = add(c, &ship, &Row { kind: Kind::Arr, voyage: "2611", offset: "UTC+9", status: "sent", edits: 1, fields: arr, sent: vec![] })?;
    anchor(c, &ship, id, "Busan N-5", &day(10, "09:50"), &day(10, "14:10"))?;

    // 2612, Busan to Singapore: under way.
    let eta = value::day_text(today + 1) + " 01:00";
    let mut dep = texts(&[
        ("port", busan), ("next_port", singapore), ("to_go", "2534"), ("plan_speed", "13.80"), ("eta_offset", "UTC+8"), ("lat", "35-06.0N"), ("lon", "129-04.0E"),
        ("sb_dist", "9"), ("sb_revs", "3640"), ("ordered_speed", "13.80"), ("heading", "208"), ("output", "72"), ("condition", "laden"),
        ("cargo", "52400"), ("cargo_unit", "MT"), ("draft_f", "11.20"), ("draft_m", "11.32"), ("draft_a", "11.45"),
        ("fuel.HFO.in", "600"), ("fuel.HFO.port_ge", "2.8"), ("fuel.HFO.port_bl", "0.4"), ("fuel.HFO.sb_me", "2.1"), ("fuel.HFO.sb_ge", "0.3"), ("fuel.HFO.sb_bl", "0"), ("fuel.HFO.rob", "1234.4"),
        ("fuel.MGO.in", "0"), ("fuel.MGO.port_ge", "0"), ("fuel.MGO.port_bl", "0"), ("fuel.MGO.sb_me", "0"), ("fuel.MGO.sb_ge", "0"), ("fuel.MGO.sb_bl", "0"), ("fuel.MGO.rob", "117.8"),
        ("port_mesys", "0"), ("port_gesys", "26"), ("sb_cyl", "15"), ("cyl_rob", "18037"), ("mesys_rob", "15162"), ("gesys_rob", "4134"), ("water_in", "150"), ("water_rob", "368"), ("ballast", "420"), ("constant", "310"),
    ]);
    dep.extend([
        ("pilot_on", day(7, "09:05")), ("tug_on", day(7, "09:15")), ("last_line", day(7, "09:30")), ("tug_off", day(7, "09:50")), ("pilot_off", day(7, "10:35")), ("full_away", day(7, "11:00")), ("eta", eta.clone()),
    ]);
    add(c, &ship, &Row { kind: Kind::Dep, voyage: "2612", offset: "UTC+9", status: "sent", edits: 1, fields: dep, sent: vec![] })?;
    type Day<'a> = (i64, &'a str, [&'a str; 2], &'a str, &'a str, [&'a str; 3], &'a str, [&'a str; 4], &'a str, &'a str);
    let days: [Day; 6] = [
        (6, "UTC+9", ["31-10.0N", "124-20.0E"], "346", "120480", ["27", "2.5", "0.3"], "1204.6", ["NW", "5", "1.8", "12.5"], "2188", "sent"),
        (5, "UTC+8", ["26-20.0N", "121-00.0E"], "350", "122060", ["26.8", "2.5", "0.3"], "1175", ["N", "5", "2.0", "18.4"], "1838", "sent"),
        (4, "UTC+8", ["22-05.0N", "117-30.0E"], "331", "115320", ["26.6", "2.5", "0.3"], "1145.6", ["NE", "6", "2.4", "21.8"], "1507", "sent"),
        (3, "UTC+8", ["18-00.0N", "113-40.0E"], "329", "114750", ["26.4", "2.5", "0.3"], "1116.4", ["NE", "5", "2.2", "24.6"], "1178", "changed"),
        (2, "UTC+8", ["13-12.0N", "111-00.0E"], "334", "116290", ["26.5", "2.5", "0.3"], "1087.1", ["NE", "5", "2.0", "26.9"], "844", "sent"),
        (1, "UTC+8", ["08-36.0N", "107-45.0E"], "337", "117400", ["26.5", "2.5", "0.3"], "1057.8", ["NE", "4", "1.6", "27.8"], "507", "draft"),
    ];
    for (i, (back, offset, [lat, lon], dist, revs, [me, ge, bl], rob, [wind, force, sea, air], to_go, status)) in days.into_iter().enumerate() {
        let mut noon = texts(&[
            ("place", "sea"), ("next_port", singapore), ("to_go", to_go), ("plan_speed", "13.80"), ("eta_offset", "UTC+8"), ("lat", lat), ("lon", lon), ("dist", dist), ("revs", revs),
            ("fuel.HFO.sea_me", me), ("fuel.HFO.sea_ge", ge), ("fuel.HFO.sea_bl", bl), ("fuel.HFO.rob", rob), ("fuel.MGO.sea_me", "0"), ("fuel.MGO.sea_ge", "0"), ("fuel.MGO.sea_bl", "0"), ("fuel.MGO.rob", "117.8"),
            ("wind_dir", wind), ("wind_force", force), ("sea_height", sea), ("sea_dir", wind), ("air_temp", air), ("visibility", "10"),
        ]);
        let spent = i as i64 + 1;
        noon.extend([
            ("at", day(back, "12:00")), ("eta", eta.clone()), ("remarks", t("sample.remark_noon")),
            ("cyl_rob", (18_037 - 262 * spent).to_string()), ("mesys_rob", (15_162 - 24 * spent).to_string()), ("gesys_rob", (4_134 - 11 * spent).to_string()), ("water_rob", (368 - 12 * spent).to_string()), ("ballast", "420".into()),
        ]);
        let changed = status == "changed";
        let sent = if changed { vec![("dist", "392"), ("wind_force", "6")] } else { vec![] };
        add(c, &ship, &Row { kind: Kind::Noon, voyage: "2612", offset, status, edits: if changed { 2 } else { 1 }, fields: noon, sent })?;
    }
    Ok(())
}

fn anchor(c: &Connection, ship: &Ship, id: i64, place: &str, down: &str, up: &str) -> Out<()> {
    let mut r = data::report(c, id)?;
    let change = Change { key: "anchorages".into(), from: None, to: json!([{ "place": place, "down": down, "up": up }]) };
    let around = Around::of(c, ship, &r)?;
    store::apply(&around, &mut r, &[change], false);
    store::put(c, &mut r)?;
    c.execute("UPDATE sends SET fields = ?2 WHERE report_id = ?1", (id, Value::Object(r.fields).to_string()))?;
    Ok(())
}

fn other_ship(c: &Connection, env: &Env) -> Out<()> {
    let ship = new_ship(c, env, "sample.ship_other", "HANGYEOL", false)?;
    let local = store::now_min() + 60;
    // Its last noon that has passed.
    let last = local.div_euclid(DAY) - i64::from(local.rem_euclid(DAY) < DAY / 2);
    let day = |back: i64, clock: &str| format!("{} {clock}", value::day_text(last - back));
    let eta = value::day_text(last + 2) + " 07:00";
    let mut dep = texts(&[
        ("port", "ESALG"), ("next_port", "NLRTM"), ("to_go", "1420"), ("plan_speed", "13.00"), ("lat", "36-08.0N"), ("lon", "005-26.0W"), ("sb_dist", "11"), ("sb_revs", "4480"),
        ("cargo", "38600"), ("cargo_unit", "MT"), ("draft_f", "9.80"), ("draft_a", "10.10"), ("condition", "laden"),
        ("fuel.HFO.in", "0"), ("fuel.HFO.port_ge", "2.6"), ("fuel.HFO.port_bl", "0.4"), ("fuel.HFO.sb_me", "2"), ("fuel.HFO.sb_ge", "0.3"), ("fuel.HFO.rob", "716.4"), ("fuel.MGO.port_ge", "0"), ("fuel.MGO.rob", "88.5"),
    ]);
    dep.extend([("last_line", day(3, "16:30")), ("full_away", day(3, "18:00")), ("eta", eta.clone()), ("eta_offset", "UTC+1".into())]);
    add(c, &ship, &Row { kind: Kind::Dep, voyage: "HG-031", offset: "UTC+1", status: "got", edits: 1, fields: dep, sent: vec![] })?;
    type Day<'a> = (i64, [&'a str; 2], &'a str, &'a str, &'a str, &'a str, &'a str, [&'a str; 3], i64);
    let days: [Day; 3] = [
        (2, ["37-10.0N", "009-20.0W"], "234", "81340", "18.6", "695.3", "1186", ["W", "4", "2.1"], 1),
        // Sent a second time by the ship.
        (1, ["42-10.0N", "009-50.0W"], "312", "108900", "24.8", "667.7", "874", ["NW", "6", "3.4"], 2),
        (0, ["46-50.0N", "007-00.0W"], "310", "108210", "24.6", "640.3", "564", ["W", "5", "2.8"], 1),
    ];
    for (back, [lat, lon], dist, revs, me, rob, to_go, [wind, force, sea], edits) in days {
        let mut noon = texts(&[
            ("place", "sea"), ("next_port", "NLRTM"), ("to_go", to_go), ("plan_speed", "13.00"), ("lat", lat), ("lon", lon), ("dist", dist), ("revs", revs),
            ("fuel.HFO.sea_me", me), ("fuel.HFO.sea_ge", "2.5"), ("fuel.HFO.sea_bl", if back == 2 { "0" } else { "0.3" }), ("fuel.HFO.rob", rob), ("fuel.MGO.sea_ge", "0"), ("fuel.MGO.rob", "88.5"),
            ("wind_dir", wind), ("wind_force", force), ("sea_height", sea),
        ]);
        noon.extend([("at", day(back, "12:00")), ("eta", eta.clone()), ("eta_offset", "UTC+1".into())]);
        add(c, &ship, &Row { kind: Kind::Noon, voyage: "HG-031", offset: "UTC+1", status: "got", edits, fields: noon, sent: vec![] })?;
    }
    Ok(())
}

/// Reports the person wrote on the made-up ships.
pub fn own_reports(c: &Connection) -> Out<i64> {
    Ok(db::count(c, "SELECT count(*) FROM reports r JOIN ships s ON s.id = r.ship_id WHERE s.sample = 1 AND r.sample = 0 AND r.deleted_at IS NULL", [])?)
}

/// Removes the made-up ships with all that is on them. The answer: how many reports, and the files nothing needs any more.
pub fn clear(c: &Connection) -> Out<(i64, Vec<String>)> {
    let n = db::count(c, "SELECT count(*) FROM reports r JOIN ships s ON s.id = r.ship_id WHERE s.sample = 1", [])?;
    let mut paths = vec![];
    for id in db::all(c, "SELECT id FROM ships WHERE sample = 1", [], |r| r.get::<_, i64>(0))? {
        paths.extend(store::delete_ship(c, id)?);
    }
    db::bump(c)?;
    Ok((n, paths))
}
