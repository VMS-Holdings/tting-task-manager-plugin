use crate::num::day_of;
use crate::sof::{What, rules, what};

/// Every record and time: `stop 2026-11-05 13:00 2026-11-05 19:30 Rain [doubt]`.
fn lines(text: &str) -> Vec<String> {
    near(text, "2026-11-04")
}

fn near(text: &str, hint: &str) -> Vec<String> {
    let mut out = vec![];
    for s in rules(text, day_of(hint).unwrap()) {
        let v = s.json(None);
        for t in v["times"].as_array().unwrap() {
            out.push(format!("{} {}{}", t["key"].as_str().unwrap(), t["at"].as_str().unwrap_or("-"), doubt(t)));
        }
        for r in v["records"].as_array().unwrap() {
            let f = |k: &str| r[k].as_str().unwrap_or("-").to_string();
            out.push(format!("{} {} {} {}{}", f("kind"), f("from"), f("to"), f("why"), doubt(r)));
        }
    }
    out
}

fn doubt(v: &plugin_kit::serde_json::Value) -> String {
    v["doubt"].as_str().map_or(String::new(), |d| format!(" [{d}{}]", if v["ok"] == true { "" } else { " off" }))
}

#[test]
fn a_line_has_a_date_times_and_words() {
    assert_eq!(lines("05/11/2026 1300-1930 Rain\n1930 - 2400 Loading\n07/11 02:00 to 10:00 rain"), [
        "stop 2026-11-05 13:00 2026-11-05 19:30 Rain [day off]",
        "work 2026-11-05 19:30 2026-11-06 00:00 Loading [day off]",
        "stop 2026-11-07 02:00 2026-11-07 10:00 rain [day off]",
    ]);
    assert_eq!(lines("2026-11-05\t13:00\t19:30\tRain, all holds\n\t20:00\t21:00\tShifting: waiting for tug"), [
        "stop 2026-11-05 13:00 2026-11-05 19:30 Rain, all holds",
        "delay 2026-11-05 20:00 2026-11-05 21:00 Shifting: waiting for tug",
    ]);
}

#[test]
fn midnight() {
    assert_eq!(lines("5 Nov 2026 2000-2400 rain\n6 Nov 2026 0000-0200 rain\n6 Nov 24:00 to 7 Nov 01:00 rain"), [
        "stop 2026-11-05 20:00 2026-11-06 00:00 rain",
        "stop 2026-11-06 00:00 2026-11-06 02:00 rain",
        "stop 2026-11-07 00:00 2026-11-07 01:00 rain",
    ]);
}

#[test]
fn half_days_only_when_written() {
    assert_eq!(lines("Nov 5, 2026 7:30-9:00 rain\n1:30 pm - 3:00 p.m. rain\n11월 6일 오후 1시 ~ 오후 2시 30분 비"), [
        "stop 2026-11-05 07:30 2026-11-05 09:00 rain",
        "stop 2026-11-05 13:30 2026-11-05 15:00 rain",
        "stop 2026-11-06 13:00 2026-11-06 14:30 비",
    ]);
}

#[test]
fn an_end_before_the_start_is_the_next_day() {
    assert_eq!(lines("5 Nov 2300-0200 rain\n0300-0400 rain\n0500-0500 rain"), [
        "stop 2026-11-05 23:00 2026-11-06 02:00 rain",
        "stop 2026-11-06 03:00 2026-11-06 04:00 rain",
        "stop 2026-11-06 05:00 2026-11-06 05:00 rain [zero off]",
    ]);
}

#[test]
fn lengths_and_open_ends() {
    assert_eq!(lines("5 Nov rain 2 hours from 2300\n6 Nov 0400 strike\n6 Nov 0930 loading 1.5 hours\n6 Nov 1200 waiting for cargo"), [
        "stop 2026-11-05 23:00 2026-11-06 01:00 rain",
        "stop 2026-11-06 04:00 2026-11-06 09:30 strike [open_end]",
        "work 2026-11-06 09:30 2026-11-06 11:00 loading",
        "delay 2026-11-06 12:00 - waiting for cargo [open_end off]",
    ]);
    assert_eq!(lines("5 Nov 1300 rain started\n1930 rain stopped, resumed loading\n2200 completed loading"), [
        "end 2026-11-05 22:00",
        "stop 2026-11-05 13:00 2026-11-05 19:30 rain started [open_end]",
        "work 2026-11-05 19:30 2026-11-05 22:00 rain stopped, resumed loading [open_end]",
    ]);
}

#[test]
fn years() {
    assert_eq!(near("30 Dec 1000-1100 rain\n2 Jan 1000-1100 rain", "2026-12-28"), ["stop 2026-12-30 10:00 2026-12-30 11:00 rain", "stop 2027-01-02 10:00 2027-01-02 11:00 rain"]);
    assert_eq!(near("30 Dec 1000-1100 rain", "2027-01-05"), ["stop 2026-12-30 10:00 2026-12-30 11:00 rain"]);
}

#[test]
fn day_and_month_either_way() {
    // 13/04 shows that the day stands first.
    assert_eq!(near("03/04 1000-1100 rain\n13/04 1000-1100 rain", "2027-04-01"), ["stop 2027-04-03 10:00 2027-04-03 11:00 rain", "stop 2027-04-13 10:00 2027-04-13 11:00 rain"]);
    // Only one way keeps the lines in order.
    assert_eq!(near("30 Mar 1000-1100 rain\n03/04 1000-1100 rain\n5 April 1000-1100 rain", "2027-03-30"), [
        "stop 2027-03-30 10:00 2027-03-30 11:00 rain",
        "stop 2027-04-03 10:00 2027-04-03 11:00 rain",
        "stop 2027-04-05 10:00 2027-04-05 11:00 rain",
    ]);
    assert_eq!(near("03/04 1000-1100 rain", "2027-04-01"), ["stop 2027-04-03 10:00 2027-04-03 11:00 rain [day off]"]);
}

#[test]
fn days_that_do_not_exist() {
    assert_eq!(near("30/02/2027 1000-1100 rain\n1200-1300 rain", "2027-02-20"), ["stop - - rain [no_date off]", "stop - - rain [no_date off]"]);
    assert_eq!(near("29 Feb 1000-1100 rain", "2027-02-20"), ["stop - - rain [no_date off]"]);
    assert_eq!(near("29 Feb 1000-1100 rain", "2028-02-20"), ["stop 2028-02-29 10:00 2028-02-29 11:00 rain"]);
}

#[test]
fn five_times_and_ports() {
    let text = "Load port: Alpha\nVessel arrived 3 Nov 2026 0500\nNOR tendered 3 Nov 0900\nNOR accepted 3 Nov 1000\nLaytime commenced 3 Nov 2100\nLaytime ended 10 Nov 1630\nQuantity 48,000 MT, 1200 MT by grab\n\
        Discharge port: Beta\nNOR tendered 24 Nov 0200\n26 Nov 0900-1500 rain";
    assert_eq!(lines(text), [
        "arrived 2026-11-03 05:00", "nor 2026-11-03 09:00", "nor_ok 2026-11-03 10:00", "start 2026-11-03 21:00", "end 2026-11-10 16:30", "nor 2026-11-24 02:00", "stop 2026-11-26 09:00 2026-11-26 15:00 rain",
    ]);
    let s = rules(text, day_of("2026-11-04").unwrap());
    assert_eq!(s.iter().map(|s| (s.name.as_str(), s.kind)).collect::<Vec<_>>(), [("Alpha", Some("load")), ("Beta", Some("dis"))]);
}

#[test]
fn unknown_and_out_of_order() {
    assert_eq!(lines("5 Nov 1300-1400 pilot on board\n4 Nov 1300-1400 rain\n6 Nov 1000 to 5 Nov 0900 rain"), [
        "- 2026-11-05 13:00 2026-11-05 14:00 pilot on board [kind off]",
        "stop 2026-11-04 13:00 2026-11-04 14:00 rain [order off]",
        "stop 2026-11-06 10:00 2026-11-05 09:00 rain [order off]",
    ]);
}

#[test]
fn seven_languages() {
    use What::{Kind, Time};
    for (text, want) in [
        ("비", Kind("stop")), ("비로 중단", Kind("stop")), ("크레인 고장", Kind("stop")), ("파업", Kind("stop")), ("선석 대기", Kind("delay")), ("지연", Kind("delay")), ("양하", Kind("work")), ("작업 재개", Kind("work")), ("준비", What::Unknown),
        ("NOR 제출", Time("nor")), ("NOR 접수", Time("nor_ok")), ("도착", Time("arrived")), ("정박시간 시작", Time("start")), ("정박시간 종료", Time("end")), ("적하 완료", Time("end")),
        ("降雨", Kind("stop")), ("クレーン故障", Kind("stop")), ("待機", Kind("delay")), ("荷役再開", Kind("work")), ("NOR 受理", Time("nor_ok")), ("停泊時間開始", Time("start")), ("荷役完了", Time("end")),
        ("下雨", Kind("stop")), ("罢工", Kind("stop")), ("等待泊位", Kind("delay")), ("卸货", Kind("work")), ("抵港", Time("arrived")), ("卸货完成", Time("end")),
        ("Lluvia", Kind("stop")), ("Avería de grúa", Kind("stop")), ("Espera", Kind("delay")), ("Descarga", Kind("work")), ("NOR aceptada", Time("nor_ok")), ("Llegada", Time("arrived")),
        ("Pluie", Kind("stop")), ("Grève", Kind("stop")), ("Attente du quai", Kind("delay")), ("Déchargement", Kind("work")), ("Début des staries", Time("start")), ("Fin du chargement", Time("end")),
        ("Chuva", Kind("stop")), ("Greve", Kind("stop")), ("Aguardando berço", Kind("delay")), ("Carregamento", Kind("work")), ("NOR aceito", Time("nor_ok")), ("Chegada", Time("arrived")),
        ("Rain", Kind("stop")), ("Training", What::Unknown), ("Loading stopped, waiting for barge", Kind("stop")),
    ] {
        assert_eq!(what(text), want, "{text}");
    }
    assert_eq!(lines("2026年11月5日 13時30分～15時 雨\n5 de noviembre de 2026 1600-1700 lluvia\n5 novembre 18h00-19h30 pluie\n6 nov 13h - 14h chuva"), [
        "stop 2026-11-05 13:30 2026-11-05 15:00 雨",
        "stop 2026-11-05 16:00 2026-11-05 17:00 lluvia",
        "stop 2026-11-05 18:00 2026-11-05 19:30 pluie",
        "stop 2026-11-06 13:00 2026-11-06 14:00 chuva",
    ]);
}
