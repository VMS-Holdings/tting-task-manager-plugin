use crate::app::App;
use crate::day::{self, Ctx};
use crate::host::StandIn;
use crate::model::*;
use crate::reader::read;
use crate::rpc::lock;
use crate::{amount, words};
use chrono::NaiveDate;
use serde_json::{Value, json};
use std::sync::Arc;

/// A text and the names of water, book, stretch, walk and plant.
const SAMPLES: [(&str, &str, [&str; 5]); 7] = [
    ("en", "Drank two glasses of water and walked for 30 minutes. Read 12 pages of my book yesterday but forgot to write it down", ["Drink water", "Read a book", "Stretch", "Go for a walk", "Care for plants"]),
    ("ja", "水をコップ2杯飲んで、30分歩いた。昨日は本を12ページ読んだのに、記録し忘れてた", ["水を飲む", "本を読む", "ストレッチ", "ウォーキング", "植物の世話"]),
    ("zh-Hans", "喝了两杯水，走了30分钟。昨天看了12页书，忘了记下来", ["喝水", "看书", "拉伸", "散步", "照顾花草"]),
    ("ko", "물 두 잔 마시고 30분 걸었어. 어제 책 12쪽 읽었는데 깜빡하고 못 적었어", ["물 마시기", "책 읽기", "스트레칭", "걷기", "화분 돌보기"]),
    ("es", "Bebí dos vasos de agua y caminé 30 minutos. Ayer leí 12 páginas de mi libro, pero se me olvidó anotarlo", ["Beber agua", "Leer un libro", "Estirar", "Caminar", "Cuidar las plantas"]),
    ("fr", "J'ai bu deux verres d'eau et marché 30 minutes. Hier, j'ai lu 12 pages de mon livre, mais j'ai oublié de le noter", ["Boire de l'eau", "Lire un livre", "S'étirer", "Marcher", "S'occuper des plantes"]),
    ("pt-BR", "Bebi dois copos de água e caminhei 30 minutos. Ontem li 12 páginas do meu livro, mas esqueci de anotar", ["Beber água", "Ler um livro", "Alongar", "Caminhar", "Cuidar das plantas"]),
];

const NOW: &str = "2026-12-29T10:00";

fn setup(lang: &str, now: &str) -> (Arc<App>, Ctx) {
    let app = App::test(lang, now);
    let ctx = app.ctx(&app.db().unwrap()).unwrap();
    (app, ctx)
}

fn date(s: &str) -> NaiveDate {
    day::read(s).unwrap()
}

fn habit(id: i64, name: &str, goal: Option<(&str, i64)>, freq: Freq) -> Habit {
    let mut set = Set { freq, ..Set::plain(name, date("2026-11-25")) };
    if let Some((unit, goal)) = goal {
        (set.counts, set.goal, set.step) = (true, goal * 100, default_step(unit, goal * 100));
        (set.unit, set.unit_name) = if UNITS.contains(&unit) { (unit.into(), String::new()) } else { ("custom".into(), unit.into()) };
    }
    Habit { id, set, archived: false, sample: true, ver: 1 }
}

/// The habits of the sample: 1 water, 2 book, 3 stretch, 4 walk, 5 plant.
fn habits(lang: &str) -> Vec<Habit> {
    let [water, book, stretch, walk, plant] = SAMPLES.iter().find(|s| s.0 == lang).unwrap().2;
    vec![
        habit(1, water, Some(("cups", 8)), DAILY),
        habit(2, book, Some(("pages", 10)), DAILY),
        habit(3, stretch, None, Freq::Days(0b1_1111)),
        habit(4, walk, Some(("min", 30)), Freq::Weekly(3)),
        habit(5, plant, None, Freq::Interval { n: 3, base: Some(date("2026-11-26")) }),
    ]
}

/// `name action amount unit date`, then the marks of `short`.
fn loose(l: &Loose) -> String {
    let marks: String = l.guess.iter().map(|g| format!(" ~{g}")).chain(l.check.iter().map(|c| format!(" !{c}"))).collect();
    let amount = l.amount.map_or("-".into(), |n| format!("{}{}", num(n), if l.unit == "custom" { &l.unit_name } else { &l.unit }));
    format!("{} {} {amount} {}{marks}{}", l.name, l.action.map_or("wish", Action::as_str), &day::write(l.date)[5..], if l.offer_yesterday { " <" } else { "" })
}

fn apart(found: &Found) -> Vec<String> {
    found.unmatched.iter().map(loose).collect()
}

fn quotes(found: &Found) -> Vec<&str> {
    found.unmatched.iter().map(|l| l.quote.as_str()).collect()
}

/// `habit action amount date`, then what is guessed (`~`), to be checked (`!`) and whether yesterday is offered (`<`).
fn short(r: &FoundRow) -> String {
    let amount = r.amount.map_or("-".into(), |n| num(n).to_string());
    let marks: String = r.guess.iter().map(|g| format!(" ~{g}")).chain(r.check.iter().map(|c| format!(" !{c}"))).collect();
    format!("{} {} {amount} {}{marks}{}", r.habit_id, r.action.as_str(), &day::write(r.date)[5..], if r.offer_yesterday { " <" } else { "" })
}

fn rows(found: &Found) -> Vec<String> {
    found.rows.iter().map(short).collect()
}

fn rules_at(lang: &str, now: &str, text: &str) -> Found {
    let (app, ctx) = setup(lang, now);
    let found = read(&app, &ctx, &habits(lang), text);
    assert!(found.by_rules);
    found
}

fn rules(text: &str) -> Vec<String> {
    rows(&rules_at("ko", NOW, text))
}

/// Reads with an answer of the model made up here.
fn told(lang: &str, now: &str, text: &str, answer: Value) -> Found {
    let (app, ctx) = setup(lang, now);
    let stand_in: StandIn = Arc::new(move |_| Ok(json!({ "value": answer })));
    *lock(&app.host.stand_in) = Some(stand_in);
    read(&app, &ctx, &habits(lang), text)
}

fn rec(id: i64, quote: &str, date_text: Value, date: Value, action: &str, amount: Value, unit: Value) -> Value {
    json!({ "habit_id": id, "quote": quote, "date_text": date_text, "date": date, "action": action, "amount": amount, "unit": unit, "note": null })
}

fn far(quote: &str, name: &str, action: &str, date_text: Value, amount: Value, unit: Value) -> Value {
    json!({ "quote": quote, "name": name, "action": action, "date_text": date_text, "date": null, "amount": amount, "unit": unit })
}

fn records(list: Vec<Value>) -> Value {
    json!({ "records": list, "habits": [], "unmatched": [] })
}

fn one(now: &str, text: &str, record: Value) -> Vec<String> {
    let found = told("ko", now, text, records(vec![record]));
    assert!(!found.by_rules);
    rows(&found)
}

fn days_in(lang: &str, now: &str, text: &str) -> Vec<String> {
    let (_, ctx) = setup(lang, now);
    words::days(&words::plain(text), &ctx).iter().map(|d| d.days.iter().map(|x| day::write(*x)).collect::<Vec<_>>().join(" ")).collect()
}

/// What the text says in the unit, in hundredths.
fn amount_in(lang: &str, unit: &str, text: &str) -> amount::Said {
    let set = habit(1, "x", Some((unit, 10)), DAILY).set;
    let own = if set.unit == "custom" { vec![unit.to_string()] } else { vec![] };
    amount::said(&amount::scan(&words::plain(text), &[], lang, &own).measures, &set, None)
}

#[test]
fn sample_text_by_rules_in_every_language() {
    for (lang, text, _) in SAMPLES {
        let found = rules_at(lang, NOW, text);
        let bare: Vec<String> = found.rows.iter().map(|r| format!("{} {} {} {}", r.habit_id, r.action.as_str(), num(r.amount.unwrap_or(0)), day::write(r.date))).collect();
        assert_eq!(bare, ["1 add 2 2026-12-29", "4 add 30 2026-12-29", "2 add 12 2026-12-28"], "{lang}");
        assert_eq!(found.unmatched, vec![], "{lang}");
        assert!(found.rows.iter().all(|r| r.check.is_empty() && !r.guess.contains(&"date") && !r.guess.contains(&"amount")), "{lang} {found:?}");
    }
}

#[test]
fn days_of_the_table() {
    let all = |lang: &str, cases: &[(&str, &str)]| {
        let wrong: Vec<_> = cases.iter().map(|(text, days)| (text, days, days_in(lang, NOW, text))).filter(|(_, days, got)| got != &[**days]).collect();
        assert!(wrong.is_empty(), "{lang} {wrong:#?}");
    };
    all("ko", &[
        ("오늘", "2026-12-29"), ("방금", "2026-12-29"), ("아까", "2026-12-29"), ("오늘 아침", "2026-12-29"), ("어제", "2026-12-28"), ("어젯밤", "2026-12-28"), ("어제 새벽", "2026-12-28"),
        ("그제", "2026-12-27"), ("엊그제", "2026-12-27"), ("3일 전", "2026-12-26"), ("이틀 전", "2026-12-27"), ("일주일 전", "2026-12-22"), ("2주 전", "2026-12-15"),
        ("월요일", "2026-12-28"), ("화요일", "2026-12-29"), ("수요일에", "2026-12-23"), ("지난 화요일", "2026-12-22"), ("지난주 월요일", "2026-12-21"), ("지난 주 일요일", "2026-12-27"), ("이번 주 월요일", "2026-12-28"), ("이번 주 금요일", "2027-01-01"),
        ("12월 25일", "2026-12-25"), ("12/25", "2026-12-25"), ("25일", "2026-12-25"), ("30일", "2026-11-30"), ("1월 3일", "2026-01-03"), ("2026-12-01", "2026-12-01"), ("12월 21일 월요일", "2026-12-21"), ("내일", "2026-12-30"),
        ("이번 주 매일", "2026-12-28 2026-12-29"), ("매일 이번 주", "2026-12-28 2026-12-29"), ("월요일부터 금요일까지", "2026-12-21 2026-12-22 2026-12-23 2026-12-24 2026-12-25"), ("이번 주 월요일부터 금요일까지", "2026-12-28 2026-12-29"),
        ("지난주 월요일부터 수요일까지", "2026-12-21 2026-12-22 2026-12-23"), ("월요일부터 오늘까지", "2026-12-28 2026-12-29"), ("25일부터 27일까지", "2026-12-25 2026-12-26 2026-12-27"), ("어제와 오늘", "2026-12-28 2026-12-29"),
        ("2/30", ""), ("13/14", ""), ("지난주", ""), ("주말", ""),
    ]);
    all("en", &[
        ("yesterday", "2026-12-28"), ("last night", "2026-12-28"), ("the day before yesterday", "2026-12-27"), ("3 days ago", "2026-12-26"), ("two days ago", "2026-12-27"), ("a week ago", "2026-12-22"), ("on Monday", "2026-12-28"), ("last Tuesday", "2026-12-22"),
        ("Monday last week", "2026-12-21"), ("last week Monday", "2026-12-21"), ("December 25th", "2026-12-25"), ("25 Dec", "2026-12-25"), ("the 25th", "2026-12-25"), ("12/5", "2026-12-05"), ("25/12", "2026-12-25"), ("every day this week", "2026-12-28 2026-12-29"),
        ("Monday to Friday", "2026-12-21 2026-12-22 2026-12-23 2026-12-24 2026-12-25"), ("from Monday through Wednesday", "2026-12-21 2026-12-22 2026-12-23"),
    ]);
    all("ja", &[
        ("昨日", "2026-12-28"), ("一昨日", "2026-12-27"), ("3日前", "2026-12-26"), ("二日前", "2026-12-27"), ("月曜日に", "2026-12-28"), ("先週の月曜日", "2026-12-21"), ("12月25日", "2026-12-25"), ("12/5", "2026-12-05"), ("25日", "2026-12-25"), ("今週毎日", "2026-12-28 2026-12-29"),
        ("月曜日から金曜日まで", "2026-12-21 2026-12-22 2026-12-23 2026-12-24 2026-12-25"),
    ]);
    all("zh-Hans", &[
        ("昨天", "2026-12-28"), ("前天", "2026-12-27"), ("三天前", "2026-12-26"), ("周一", "2026-12-28"), ("上周一", "2026-12-21"), ("上个星期三", "2026-12-23"), ("12月25号", "2026-12-25"), ("12/5", "2026-12-05"), ("这周每天", "2026-12-28 2026-12-29"),
        ("周一到周五", "2026-12-21 2026-12-22 2026-12-23 2026-12-24 2026-12-25"),
    ]);
    all("es", &[
        ("ayer", "2026-12-28"), ("anteayer", "2026-12-27"), ("hace 3 días", "2026-12-26"), ("hace dos días", "2026-12-27"), ("el lunes", "2026-12-28"), ("el martes pasado", "2026-12-22"), ("el lunes de la semana pasada", "2026-12-21"), ("25 de diciembre", "2026-12-25"),
        ("el 25", "2026-12-25"), ("5/12", "2026-12-05"), ("12/25", "2026-12-25"), ("todos los días de esta semana", "2026-12-28 2026-12-29"), ("de lunes a viernes", "2026-12-21 2026-12-22 2026-12-23 2026-12-24 2026-12-25"), ("esta mañana", "2026-12-29"),
    ]);
    all("fr", &[
        ("hier", "2026-12-28"), ("hier soir", "2026-12-28"), ("avant-hier", "2026-12-27"), ("il y a 3 jours", "2026-12-26"), ("lundi", "2026-12-28"), ("mardi dernier", "2026-12-22"), ("lundi de la semaine dernière", "2026-12-21"), ("le 25 décembre", "2026-12-25"), ("le 25", "2026-12-25"),
        ("5/12", "2026-12-05"), ("tous les jours cette semaine", "2026-12-28 2026-12-29"), ("du lundi au vendredi", "2026-12-21 2026-12-22 2026-12-23 2026-12-24 2026-12-25"),
    ]);
    all("pt-BR", &[
        ("ontem", "2026-12-28"), ("anteontem", "2026-12-27"), ("há 3 dias", "2026-12-26"), ("dois dias atrás", "2026-12-27"), ("segunda", "2026-12-28"), ("terça passada", "2026-12-22"), ("segunda-feira da semana passada", "2026-12-21"), ("25 de dezembro", "2026-12-25"), ("dia 25", "2026-12-25"),
        ("5/12", "2026-12-05"), ("todos os dias desta semana", "2026-12-28 2026-12-29"), ("de segunda a sexta", "2026-12-21 2026-12-22 2026-12-23 2026-12-24 2026-12-25"),
    ]);
    for (lang, text) in [("ko", "3일 동안"), ("ko", "2일째"), ("en", "1/2 cup"), ("en", "may 5 pages"), ("es", "por la mañana"), ("fr", "le 5 km"), ("en", "the last 3 pages")] {
        assert_eq!(days_in(lang, NOW, text), Vec::<String>::new(), "{lang} {text}");
    }
}

#[test]
fn days_near_the_ends_of_months_and_years() {
    assert_eq!(days_in("ko", "2027-01-02T10:00", "12/31"), ["2026-12-31"]);
    assert_eq!(days_in("ko", "2026-03-31T10:00", "30일"), ["2026-03-30"]);
    assert_eq!(days_in("ko", "2026-03-01T10:00", "30일"), ["2026-01-30"]);
    assert_eq!(days_in("ko", "2026-03-01T10:00", "2월 29일"), ["2024-02-29"]);
    let (_, mut ctx) = setup("ko", NOW);
    ctx.sunday_first = true;
    let days = |text: &str| words::days(&words::plain(text), &ctx)[0].days.clone();
    assert_eq!(days("이번 주 매일"), [date("2026-12-27"), date("2026-12-28"), date("2026-12-29")]);
    assert_eq!(days("지난주 일요일"), [date("2026-12-20")]);
}

#[test]
fn amounts() {
    use amount::Said::{Is, Nothing, Unclear};
    let cases = [
        ("ko", "cups", "2", Is(200)), ("ko", "cups", "두 잔", Is(200)), ("ko", "cups", "세 번", Is(300)), ("ko", "cups", "반 잔", Is(50)), ("ko", "cups", "한 잔 반", Is(150)), ("ko", "ml", "1,200", Is(120_000)), ("ko", "ml", "1.5리터", Is(150_000)),
        ("ko", "pages", "스무 쪽", Is(2000)), ("ko", "pages", "스물다섯 페이지", Is(2500)), ("ko", "pages", "책12쪽", Is(1200)), ("ko", "pages", "이십 쪽", Is(2000)), ("ko", "pages", "백이십 쪽", Is(12_000)), ("ko", "pages", "12", Is(1200)), ("ko", "pages", "읽었어", Nothing),
        ("ko", "min", "한 시간 반", Is(9000)), ("ko", "min", "1시간 20분", Is(8000)), ("ko", "min", "1.5시간", Is(9000)), ("ko", "min", "반 시간", Is(3000)), ("ko", "min", "오 분", Is(500)), ("ko", "hours", "90분", Is(150)), ("ko", "km", "500미터", Is(50)), ("ko", "km", "3킬로 반", Is(350)), ("ko", "km", "5km", Is(500)),
        ("ko", "min", "7시부터 8시 반까지", Is(9000)), ("ko", "min", "9시부터 1시까지", Is(24_000)), ("ko", "min", "23:30부터 00:30까지", Is(6000)), ("ko", "min", "밤 11시 반부터 새벽 12시 반까지", Is(6000)), ("ko", "min", "오전 9시부터 오전 8시까지", Is(138_000)), ("ko", "min", "저녁 7시~9시", Is(12_000)),
        ("ko", "min", "오후 11시부터 1시까지", Is(12_000)), ("ko", "min", "9:00~21:00", Is(72_000)), ("ko", "min", "7시부터 7시까지", Unclear), ("ko", "min", "일곱 시부터 여덟 시까지", Is(6000)), ("ko", "min", "7시부터 8시까지 1시간", Is(6000)), ("ko", "min", "7시에 30분", Is(3000)), ("ko", "min", "7시 반에", Nothing),
        ("ko", "cups", "500ml", Unclear), ("ko", "ml", "두 잔", Unclear), ("ko", "pages", "30분", Unclear), ("ko", "cups", "2병", Unclear), ("ko", "cups", "-3잔", Unclear), ("ko", "cups", "2~3잔", Unclear), ("ko", "cups", "두세 잔", Unclear), ("ko", "cups", "몇 잔", Unclear), ("ko", "cups", "0잔", Unclear),
        ("ko", "cups", "2잔 3잔", Unclear), ("ko", "times", "이번 사회 구분", Nothing), ("ko", "times", "100만 번", Is(100_000_000)), ("ko", "times", "1000만 번", Unclear), ("ko", "세트", "3세트", Is(300)), ("ko", "보", "만 보", Is(1_000_000)), ("ko", "min", "30분 전에", Nothing),
        ("en", "cups", "two glasses", Is(200)), ("en", "cups", "a glass of water", Is(100)), ("en", "cups", "1/2 cup", Is(50)), ("en", "cups", "a couple of glasses", Is(200)), ("en", "pages", "twenty-five pages", Is(2500)), ("en", "pages", "a hundred and twenty pages", Is(12_000)), ("en", "pages", "1,200 pages", Is(120_000)),
        ("en", "min", "an hour and a half", Is(9000)), ("en", "min", "one and a half hours", Is(9000)), ("en", "min", "half an hour", Is(3000)), ("en", "min", "1h30", Is(9000)), ("en", "min", "1h 20m", Is(8000)), ("en", "min", "45m", Is(4500)), ("en", "min", "a 30-minute walk", Is(3000)), ("en", "min", "from 7 to 8:30", Is(9000)),
        ("en", "min", "9am to 1pm", Is(24_000)), ("en", "min", "11:30 pm to 12:30 am", Is(6000)), ("en", "min", "half past seven", Nothing), ("en", "km", "ran 5k", Is(500)), ("en", "km", "3 miles", Unclear), ("en", "times", "twice", Is(200)), ("en", "sets", "3 sets", Is(300)), ("en", "pages", "from 10 to 20 pages", Unclear),
        ("ja", "cups", "2杯", Is(200)), ("ja", "cups", "二杯", Is(200)), ("ja", "min", "1時間半", Is(9000)), ("ja", "min", "三十分間", Is(3000)), ("ja", "min", "7時から8時半まで", Is(9000)), ("ja", "pages", "二十五ページ", Is(2500)), ("ja", "cups", "十分飲んだ", Nothing), ("ja", "times", "3回", Is(300)),
        ("zh-Hans", "cups", "两杯", Is(200)), ("zh-Hans", "cups", "两三杯", Unclear), ("zh-Hans", "min", "一个半小时", Is(9000)), ("zh-Hans", "min", "半小时", Is(3000)), ("zh-Hans", "min", "半个小时", Is(3000)), ("zh-Hans", "min", "从7点到8点半", Is(9000)), ("zh-Hans", "min", "一刻钟", Is(1500)), ("zh-Hans", "cups", "一点水", Nothing),
        ("zh-Hans", "pages", "一百二十页", Is(12_000)), ("zh-Hans", "km", "3公里", Is(300)),
        ("es", "cups", "dos vasos", Is(200)), ("es", "min", "una hora y media", Is(9000)), ("es", "min", "media hora", Is(3000)), ("es", "min", "treinta y cinco minutos", Is(3500)), ("es", "km", "1,5 km", Is(150)), ("es", "ml", "1.200 ml", Is(120_000)), ("es", "min", "de 7 a 8 y media", Is(9000)), ("es", "min", "de las 7 a las 8:30", Is(9000)), ("es", "pages", "de 7 a 8 páginas", Unclear),
        ("fr", "min", "une heure et demie", Is(9000)), ("fr", "min", "une demi-heure", Is(3000)), ("fr", "min", "1h30", Is(9000)), ("fr", "min", "de 7h à 8h30", Is(9000)), ("fr", "min", "à 7h30", Nothing), ("fr", "min", "un quart d'heure", Is(1500)), ("fr", "pages", "soixante-douze pages", Is(7200)), ("fr", "pages", "quatre-vingt-dix pages", Is(9000)), ("fr", "ml", "1 200 ml", Is(120_000)),
        ("pt-BR", "cups", "dois copos", Is(200)), ("pt-BR", "min", "uma hora e meia", Is(9000)), ("pt-BR", "min", "meia hora", Is(3000)), ("pt-BR", "min", "das 7h às 8h30", Is(9000)), ("pt-BR", "min", "das 7 às 8 e meia", Is(9000)), ("pt-BR", "min", "às 7 horas", Nothing), ("pt-BR", "pages", "trinta e cinco páginas", Is(3500)),
    ];
    let wrong: Vec<_> = cases.iter().map(|c| (c, amount_in(c.0, c.1, c.2))).filter(|(c, got)| c.3 != *got).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn only_what_is_in_the_text_stays() {
    let answer = json!({
        "records": [
            rec(1, "물 두잔  마시고", json!(null), json!(null), "add", json!(2), json!("잔")),
            rec(1, "주스 세 잔", json!(null), json!(null), "add", json!(3), json!("잔")),
            rec(99, "수영했어", json!(null), json!(null), "done", json!(null), json!(null)),
        ],
        "habits": [], "unmatched": [far("기타 쳤어", "기타", "done", json!(null), json!(null), json!(null)), far("노래했어", "노래", "done", json!(null), json!(null), json!(null))],
    });
    let found = told("ko", NOW, "물 두 잔 마시고 수영했어. 기타 쳤어", answer);
    assert_eq!(rows(&found), ["1 add 2 12-29"]);
    assert_eq!(found.rows[0].quote, "물 두 잔 마시고");
    assert_eq!(quotes(&found), ["수영했어", "기타 쳤어"]);
    assert_eq!(apart(&found), ["수영 done - 12-29", "기타 done - 12-29"]);
    assert!(!found.by_rules && !found.more);
}

#[test]
fn another_shape_goes_to_the_rules() {
    for answer in [json!(null), json!({ "records": [] }), json!({ "records": [{ "quote": "물" }], "habits": [], "unmatched": [] }), json!({ "records": [rec(1, "물 두 잔", json!(null), json!(null), "drink", json!(2), json!("잔"))], "habits": [], "unmatched": [] })] {
        let found = told("ko", NOW, "물 두 잔", answer);
        assert!(found.by_rules);
        assert_eq!(rows(&found), ["1 add 2 12-29"]);
    }
}

#[test]
fn the_day_is_read_from_the_text_again() {
    let null = || json!(null);
    let add = |quote: &str, text: Value, date: Value| rec(2, quote, text, date, "add", json!(12), json!("쪽"));
    // The model's date is wrong, or there is none.
    assert_eq!(one(NOW, "어제 책 12쪽 읽었어", add("어제 책 12쪽", json!("어제"), json!("2026-12-20"))), ["2 add 12 12-28"]);
    assert_eq!(one(NOW, "어제 책 12쪽 읽었어", add("책 12쪽", null(), null())), ["2 add 12 12-28"]);
    assert_eq!(one(NOW, "책 12쪽 읽었어 어제", add("책 12쪽", json!("어제"), json!("2026-12-28"))), ["2 add 12 12-28"]);
    // The day goes on in its sentence and ends with it.
    assert_eq!(one(NOW, "그제 물 두 잔 마시고 책 12쪽 읽었어", add("책 12쪽", null(), null())), ["2 add 12 12-27"]);
    assert_eq!(one(NOW, "그제 물 두 잔 마셨어. 책 12쪽 읽었어", add("책 12쪽", null(), null())), ["2 add 12 12-29"]);
    assert_eq!(one(NOW, "그제 물 두 잔 마셨어. 책 12쪽 읽었어", add("책 12쪽", json!("그제"), json!("2026-12-27"))), ["2 add 12 12-29 ~date"]);
    assert_eq!(one(NOW, "그제 물 두 잔 마시고 아까 책 12쪽 읽었어", add("책 12쪽", json!("그제"), json!("2026-12-27"))), ["2 add 12 12-29"]);
    // Words that the code does not read.
    assert_eq!(one(NOW, "크리스마스에 책 12쪽 읽었어", add("크리스마스에 책 12쪽", json!("크리스마스"), json!("2026-12-25"))), ["2 add 12 12-25 ~date"]);
    assert_eq!(one(NOW, "크리스마스에 바빴는데 책 12쪽 읽었어", add("책 12쪽", json!("크리스마스"), json!("2026-12-25"))), ["2 add 12 12-25 ~date"]);
    assert_eq!(one(NOW, "2/30에 책 12쪽 읽었어", add("2/30에 책 12쪽", json!("2/30"), json!("2026-03-02"))), ["2 add 12 03-02 ~date"]);
    // No day in the text, whatever the model says.
    assert_eq!(one(NOW, "책 12쪽 읽었어", add("책 12쪽", null(), json!("2026-12-20"))), ["2 add 12 12-29 ~date"]);
    assert_eq!(one(NOW, "아침에 책 12쪽 읽었어", add("아침에 책 12쪽", json!("아침에"), null())), ["2 add 12 12-29"]);
    // Days that cannot be written come back as they are.
    assert_eq!(one(NOW, "내일 책 12쪽", add("내일 책 12쪽", json!("내일"), null())), ["2 add 12 12-30"]);
    assert_eq!(told("ko", NOW, "1월 3일 책 12쪽", records(vec![add("1월 3일 책 12쪽", json!("1월 3일"), null())])).rows[0].date, date("2026-01-03"));
}

#[test]
fn several_days_are_several_rows() {
    let text = "이번 주 매일 물 8잔 마시고 스트레칭했어";
    let water = |date: &str| rec(1, "이번 주 매일 물 8잔 마시고", json!("이번 주 매일"), json!(date), "add", json!(8), json!("잔"));
    let stretch = rec(3, "스트레칭했어", json!("이번 주 매일"), json!("2026-12-28"), "done", json!(null), json!(null));
    // The model may already give one record for each day.
    let found = told("ko", NOW, text, records(vec![water("2026-12-28"), water("2026-12-29"), stretch]));
    assert_eq!(rows(&found), ["1 add 8 12-28", "1 add 8 12-29", "3 done - 12-28", "3 done - 12-29"]);
    let text = "11월 1일부터 11월 25일까지 물 8잔 마시고 책 10쪽 읽었어";
    let day = json!("11월 1일부터 11월 25일까지");
    let found = told("ko", NOW, text, records(vec![rec(1, "물 8잔 마시고", day.clone(), json!(null), "add", json!(8), json!("잔")), rec(2, "책 10쪽 읽었어", day, json!(null), "add", json!(10), json!("쪽"))]));
    assert_eq!((found.rows.len(), found.more), (30, true));
    assert_eq!(short(&found.rows[29]), "2 add 10 11-05");
    assert_eq!(rows(&told("ko", NOW, "물 두 잔. 물 두 잔", records(vec![rec(1, "물 두 잔", json!(null), json!(null), "add", json!(2), json!("잔")); 2]))).len(), 2);
}

#[test]
fn after_midnight() {
    let walk = |quote: &str| rec(4, quote, json!(null), json!(null), "add", json!(30), json!("분"));
    let at = |now: &str, text: &str| one(now, text, walk(text));
    assert_eq!(at("2026-12-29T00:30", "30분 걸었어"), ["4 add 30 12-29 ~date <"]);
    assert_eq!(at("2026-12-29T03:59", "아까 30분 걸었어"), ["4 add 30 12-29 ~date <"]);
    assert_eq!(at("2026-12-29T04:00", "30분 걸었어"), ["4 add 30 12-29"]);
    assert_eq!(at("2026-12-29T00:30", "오늘 30분 걸었어"), ["4 add 30 12-29"]);
    assert_eq!(at("2026-12-29T00:30", "밤 11시에 30분 걸었어"), ["4 add 30 12-28 ~date"]);
    assert_eq!(at("2026-12-29T00:30", "23시에 30분 걸었어"), ["4 add 30 12-28 ~date"]);
    // Half past twelve or noon: one of them is over.
    assert_eq!(at("2026-12-29T00:30", "12시에 30분 걸었어"), ["4 add 30 12-29 ~date <"]);
    assert_eq!(at("2026-12-29T00:30", "1시간 전에 30분 걸었어"), ["4 add 30 12-28 ~date"]);
    assert_eq!(at("2026-12-29T00:30", "23:30부터 00:00까지 걸었어"), ["4 add 30 12-28 ~date"]);
    assert_eq!(at("2026-12-29T00:30", "어제 밤 11시에 30분 걸었어"), ["4 add 30 12-28"]);
    assert_eq!(at(NOW, "저녁 8시에 30분 걸었어"), ["4 add 30 12-28 ~date"]);
    assert_eq!(at(NOW, "8시에 30분 걸었어"), ["4 add 30 12-29"]);
    assert_eq!(at(NOW, "11시에 30분 걸었어"), ["4 add 30 12-28 ~date"]);
    assert_eq!(one("2026-12-29T00:30", "밤 11시에 물 2잔 마시고 30분 걸었어", walk("30분 걸었어")), ["4 add 30 12-28 ~date"]);
}

#[test]
fn amounts_of_records() {
    let null = || json!(null);
    let water = |text: &str, action: &str, amount: Value, unit: Value| one(NOW, text, rec(1, text, null(), null(), action, amount, unit));
    assert_eq!(water("물 두 잔 마셨어", "add", json!(3), json!("잔")), ["1 add 2 12-29"]);
    assert_eq!(water("물 마셨어", "add", json!(8), json!("잔")), ["1 add - 12-29 !amount"]);
    assert_eq!(water("물 마셨어", "done", null(), null()), ["1 add 1 12-29 ~amount"]);
    assert_eq!(water("물 마셨어", "add", null(), null()), ["1 add 1 12-29 ~amount"]);
    assert_eq!(water("물 500ml 마셨어", "add", json!(500), json!("ml")), ["1 add - 12-29 !amount"]);
    assert_eq!(water("물 2 텀블러 마셨어", "add", json!(2), json!("텀블러")), ["1 add - 12-29 !amount"]);
    assert_eq!(water("물 -2잔", "add", json!(-2), json!("잔")), ["1 add - 12-29 !amount"]);
    assert_eq!(water("물 반 잔", "add", json!(0.5), json!("잔")), ["1 add 0.5 12-29 !amount"]);
    assert_eq!(water("오늘 총 6잔 마셨어", "total", json!(6), json!("잔")), ["1 total 6 12-29"]);
    assert_eq!(water("물 못 마셨어", "missed", json!(8), json!("잔")), ["1 missed - 12-29"]);
    assert_eq!(water("물 2잔, 또 3잔", "add", json!(3), json!("잔")), ["1 add 3 12-29"]);
    // The number is of the other habit in the same quote.
    let both = "물 마시고 30분 걸었어";
    let found = told("ko", NOW, both, records(vec![rec(1, both, null(), null(), "done", null(), null()), rec(4, both, null(), null(), "add", json!(0.5), json!("시간"))]));
    assert_eq!(rows(&found), ["1 add 1 12-29 ~amount", "4 add 30 12-29"]);
    assert_eq!(one(NOW, "스트레칭 20분 했어", rec(3, "스트레칭 20분 했어", null(), null(), "add", json!(20), json!("분"))), ["3 done - 12-29"]);
    assert_eq!(one(NOW, "7시부터 8시 반까지 걸었어", rec(4, "7시부터 8시 반까지 걸었어", null(), null(), "add", json!(90), json!("분"))), ["4 add 90 12-29"]);
}

#[test]
fn new_habits() {
    let text = "매일 책 10쪽 읽고 싶어. 일주일에 세 번 30분 걷기. 평일 아침 7시 반에 스트레칭";
    let daily = json!({ "type": "days", "days": [0, 1, 2, 3, 4, 5, 6], "n": null });
    let answer = json!({ "records": [], "unmatched": [], "habits": [
        { "quote": "매일 책 10쪽 읽고 싶어", "name": "책 읽기", "kind": "amount", "goal": 10, "unit": "pages", "freq": daily, "slot": "any", "reminders": [], "emoji": "📖" },
        { "quote": "일주일에 세 번 30분 걷기", "name": "걷기", "kind": "amount", "goal": 30, "unit": "min", "freq": { "type": "weekly", "days": [], "n": 3 }, "slot": "any", "reminders": [], "emoji": "🚶" },
        { "quote": "평일 아침 7시 반에 스트레칭", "name": "스트레칭", "kind": "check", "goal": null, "unit": "", "freq": { "type": "days", "days": [0, 1, 2, 3, 4], "n": null }, "slot": "morning", "reminders": ["07:30"], "emoji": "🧘" },
    ] });
    let found = told("ko", NOW, text, answer);
    let today = date("2026-12-29");
    let set = |name: &str, emoji: &str| Set { emoji: emoji.into(), ..Set::plain(name, today) };
    let amount = |of: Set, goal: i64, unit: &str| Set { counts: true, goal, step: goal, unit: unit.into(), ..of };
    let want = [
        amount(set("책 읽기", "📖"), 1000, "pages"),
        Set { freq: Freq::Weekly(3), ..amount(set("걷기", "🚶"), 3000, "min") },
        Set { freq: Freq::Days(0b1_1111), slot: "morning".into(), reminders: vec!["07:30".into()], ..set("스트레칭", "🧘") },
    ];
    for (got, want) in found.habits.iter().zip(want) {
        assert_eq!((&got.set, &got.guess), (&want, &vec![]));
    }
    assert_eq!((found.habits.len(), found.rows.len()), (3, 0));
}

#[test]
fn new_habits_out_of_range() {
    let new = |text: &str, change: Value| {
        let mut v = json!({ "quote": text, "name": "운동", "kind": "check", "goal": null, "unit": "", "freq": { "type": "days", "days": [0], "n": null }, "slot": "any", "reminders": [], "emoji": "💪" });
        v.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
        told("ko", NOW, text, json!({ "records": [], "habits": [v], "unmatched": [] })).habits.remove(0)
    };
    let amount = |goal: Value, unit: &str| json!({ "kind": "amount", "goal": goal, "unit": unit });
    let bad = new("운동", json!({ "name": " ", "freq": { "type": "weekly", "n": 9 }, "slot": "noon", "emoji": "🦄", "reminders": ["25:00"] }));
    assert_eq!(bad.set, Set::plain("운동", date("2026-12-29")));
    assert_eq!(bad.guess, ["name", "emoji", "freq", "slot", "reminders"]);
    assert_eq!(new("운동", json!({ "freq": null })).guess, ["freq"]);
    let daily = new("매주 7번 운동", json!({ "freq": { "type": "weekly", "days": [], "n": 7 } }));
    assert_eq!((daily.set.freq, daily.guess), (DAILY, vec![]));
    for goal in [json!(null), json!(0), json!(-3), json!(200_000)] {
        let got = new("운동", amount(goal, "min"));
        assert_eq!((got.set.counts, got.set.goal, got.guess), (false, 100, vec!["kind"]));
    }
    // The text wins over the model, and a number that it does not have is marked.
    let got = new("하루 한 시간 반 운동", amount(json!(60), "min"));
    assert_eq!((got.set.goal, got.guess.len()), (9000, 0));
    let got = new("운동 조금씩", amount(json!(20), "min"));
    assert_eq!((got.set.goal, got.guess), (2000, vec!["goal"]));
    let got = new("하루 물 2리터", amount(json!(2), "리터"));
    assert_eq!((got.set.goal, got.set.unit.as_str(), got.set.step), (200_000, "ml", 200_000));
    let got = new("스쿼트 5세트", amount(json!(5), "세트"));
    assert_eq!((got.set.goal, got.set.unit.as_str(), got.set.unit_name.as_str(), got.set.step), (500, "custom", "세트", 500));
    let got = new("하루에 다섯 번 스쿼트", amount(json!(5), "times"));
    assert_eq!((got.set.goal, got.set.unit.as_str(), got.set.step, got.guess.len()), (500, "times", 100, 0));
    let mut often = amount(json!(3), "times");
    often["freq"] = json!({ "type": "weekly", "days": [], "n": 3 });
    assert!(!new("일주일에 세 번 운동", often).set.counts);
    for (text, model, time, guess) in [
        ("7시에 운동", "19:00", "07:00", true), ("4시에 운동", "04:00", "16:00", true), ("12시에 운동", "12:00", "12:00", true), ("저녁 7시에 운동", "19:00", "19:00", false), ("21:30에 운동", "21:30", "21:30", false), ("5시에 운동", "05:00", "05:00", true),
    ] {
        let got = new(text, json!({ "reminders": [model] }));
        assert_eq!((got.set.reminders, got.guess.contains(&"reminders")), (vec![time.to_string()], guess), "{text}");
    }
    assert_eq!(new("아침 7시에 운동", json!({ "reminders": ["18:00"] })).set.reminders, ["07:00"]);
}

#[test]
fn rules_by_piece() {
    assert_eq!(rules("물 두 잔 마시고 스트레칭은 못 했어"), ["1 add 2 12-29", "3 missed - 12-29"]);
    assert_eq!(rules("스트레칭 안 했어, 화분은 쉬었어"), ["3 missed - 12-29", "5 skipped - 12-29"]);
    assert_eq!(rules("스트레칭 했어. 물 마셨어"), ["3 done - 12-29", "1 add 1 12-29 ~amount"]);
    assert_eq!(rules("어제 책 읽었는데 못 적었어"), ["2 add 10 12-28 ~amount"]);
    assert_eq!(rules("어제 물 두 잔 그리고 책 12쪽. 30분 걸었어"), ["1 add 2 12-28", "2 add 12 12-28", "4 add 30 12-29 ~habit"]);
    assert_eq!(rules("어제는, 물 두 잔 마셨어"), ["1 add 2 12-28"]);
    assert_eq!(rules("물 500ml 마셨어"), ["1 add - 12-29 !amount"]);
    assert_eq!(rules("오늘 물 총 6잔 마셨어"), ["1 total 6 12-29"]);
    assert_eq!(rules("물 1,200잔"), ["1 add 1200 12-29"]);
    assert_eq!(rules("이번 주 매일 스트레칭했어"), ["3 done - 12-28", "3 done - 12-29"]);
    assert_eq!(rows(&rules_at("ko", "2026-12-29T00:30", "밤 11시부터 12시까지 걸었어. 물 한 잔")), ["4 add 60 12-28 ~habit ~date", "1 add 1 12-29 ~date <"]);
    let found = rules_at("ko", NOW, "수영했어. 물 두 잔 마시고 책상 정리했어. 매일 명상하고 싶어, 물도 마시고 싶어. 3km 달렸어");
    assert_eq!(rows(&found), ["1 add 2 12-29"]);
    assert_eq!(quotes(&found), ["수영했어", "책상 정리했어", "매일 명상하고 싶어, 물도 마시고 싶어", "3km 달렸어"]);
    assert_eq!(found.unmatched[2].action, None);
    assert_eq!(found.rows[0].quote, "물 두 잔 마시고");
    // Two habits fit.
    let (app, ctx) = setup("ko", NOW);
    let two = [habit(1, "물 마시기", Some(("cups", 8)), DAILY), habit(2, "커피", Some(("cups", 2)), DAILY), habit(3, "찬 물 샤워", None, DAILY)];
    let found = read(&app, &ctx, &two, "두 잔 마셨어. 물 한 잔. 커피 한 잔");
    assert_eq!((rows(&found), quotes(&found)), (vec!["2 add 1 12-29".to_string()], vec!["두 잔 마셨어", "물 한 잔"]));
    let found = read(&app, &ctx, &[], "물 두 잔. 30분 걷기");
    assert_eq!((found.rows.len(), found.unmatched.len()), (0, 2));
}

#[test]
fn rules_in_other_languages() {
    for (lang, text, want) in [
        ("en", "Didn't stretch today, but drank a glass of water", vec!["3 missed - 12-29", "1 add 1 12-29"]),
        ("en", "Stretched for an hour and a half and read 1,200 pages", vec!["3 done - 12-29", "2 add 1200 12-29"]),
        ("en", "Read last night but didn't log it. Rest day for stretching", vec!["2 add 10 12-28 ~amount", "3 skipped - 12-29"]),
        ("ja", "昨日はストレッチできなかった。水を3杯飲んで本を20ページ読んだ", vec!["3 missed - 12-28", "1 add 3 12-29", "2 add 20 12-29"]),
        ("ja", "ストレッチは休んだ", vec!["3 skipped - 12-29"]),
        ("zh-Hans", "昨天没拉伸，喝水三杯", vec!["3 missed - 12-28", "1 add 3 12-28"]),
        ("zh-Hans", "今天拉伸休息", vec!["3 skipped - 12-29"]),
        ("es", "Ayer no pude estirar y bebí tres vasos de agua", vec!["3 missed - 12-28", "1 add 3 12-28"]),
        ("fr", "Je n'ai pas pu m'étirer hier. J'ai marché une heure et demie", vec!["3 missed - 12-28", "4 add 90 12-29 ~habit"]),
        ("pt-BR", "Ontem não consegui alongar e bebi três copos de água", vec!["3 missed - 12-28", "1 add 3 12-28"]),
        ("pt-BR", "Li no livro doze páginas", vec!["2 add 12 12-29"]),
    ] {
        assert_eq!(rows(&rules_at(lang, NOW, text)), want, "{lang} {text}");
    }
    for (lang, text) in [("en", "I want to read 10 pages every day"), ("ja", "毎日本を10ページ読みたい"), ("zh-Hans", "想每天看10页书"), ("es", "Quiero leer 10 páginas al día"), ("fr", "Je veux lire 10 pages par jour"), ("pt-BR", "Quero ler 10 páginas por dia")] {
        let found = rules_at(lang, NOW, text);
        assert_eq!((found.rows.len(), quotes(&found), found.unmatched[0].action), (0, vec![text], None));
    }
}

#[test]
fn odd_texts_do_not_break_it() {
    for text in ["", " ", "...", "半", "1", "1/", "7:", "-", "İİİ 물 2잔", "👍👍 물 2잔", "de l'", "a", "第", "9999999999999999쪽", "2026-", "부터 까지", "~~~", "7시부터", "한", "1½", "一", "十", "个半"] {
        for lang in crate::LANGS {
            let found = rules_at(lang, NOW, text);
            assert!(found.rows.len() < 3);
        }
    }
    assert_eq!(rules_at("ko", NOW, "İİİ 물 2잔").rows[0].quote, "İİİ 물 2잔");
    let thumb = rec(3, "👍", json!(null), json!(null), "done", json!(null), json!(null));
    assert_eq!(one(NOW, "👍", thumb), ["3 done - 12-29"]);
    let long = "어제 물 두 잔 마시고 7시부터 8시까지 걷고 책 12쪽 읽고 ".repeat(60).chars().take(2000).collect::<String>();
    let started = std::time::Instant::now();
    let found = rules_at("ko", NOW, &long);
    assert!(found.more && found.rows.len() == 30);
    assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
}

/// What the model answered to the sample text.
#[test]
fn sample_text_by_the_model() {
    let none = || json!(null);
    let found = told("ko", NOW, SAMPLES[3].1, records(vec![
        rec(1, "물 두 잔 마시고", none(), none(), "add", json!(2), json!("잔")),
        rec(4, "30분 걸었어", none(), none(), "add", json!(30), json!("분")),
        rec(2, "어제 책 12쪽 읽었는데", json!("어제"), json!("2026-12-28"), "add", json!(12), json!("쪽")),
    ]));
    assert_eq!(rows(&found), ["1 add 2 12-29", "4 add 30 12-29", "2 add 12 12-28"]);
    assert!(!found.by_rules && found.unmatched.is_empty());
}

#[test]
fn done_without_a_habit() {
    let both = |text: &str| {
        let found = rules_at("ko", NOW, text);
        (rows(&found), apart(&found))
    };
    let none = Vec::<String>::new;
    assert_eq!(both("물 한 잔 마시고 수영도 했어"), (vec!["1 add 1 12-29".into()], vec!["수영 done - 12-29".into()]));
    assert_eq!(both("어제 수영했어"), (none(), vec!["수영 done - 12-28".into()]));
    assert_eq!(both("수영은 못 했어"), (none(), vec!["수영 missed - 12-29".into()]));
    assert_eq!(both("수영은 쉬었어"), (none(), vec!["수영 skipped - 12-29".into()]));
    assert_eq!(both("수영 40분 했어"), (vec!["4 add 40 12-29 ~habit".into()], none()));
    assert_eq!(both("월요일부터 수요일까지 수영했어"), (none(), vec!["수영 done - 12-21".into(), "수영 done - 12-22".into(), "수영 done - 12-23".into()]));
    // Only what is about writing it down belongs to the piece before.
    assert_eq!(both("물 두 잔 마셨는데 깜빡하고 못 적었어. 기록하는 걸 잊었어"), (vec!["1 add 2 12-29".into()], none()));
    assert_eq!(both("수영했는데, 깜빡하고, 못 적었어"), (none(), vec!["수영 done - 12-29".into()]));
    assert_eq!(both("깜빡하고 못 적었어"), (none(), none()));
    assert_eq!(both("물 한 잔, 요가도 안 했어"), (vec!["1 add 1 12-29".into()], vec!["요가 missed - 12-29".into()]));
    let found = rules_at("ko", "2026-12-29T00:30", "수영했어. 밤 11시에 요가했어");
    assert_eq!(apart(&found), ["수영 done - 12-29 ~date <", "요가 done - 12-28 ~date"]);
    let (app, ctx) = setup("ko", NOW);
    for (text, want) in [
        ("3km 달렸어", "달렸어 add 3km 12-29"), ("수영 40분 했어", "수영 add 40min 12-29"), ("턱걸이 10개 했어", "턱걸이 add 10개 12-29"), ("수영 40 했어", "수영 add 40 12-29"), ("우유 2리터 마셨어", "우유 마셨어 add 2000ml 12-29"), ("수영 1시간 반 했어", "수영 add 1.5hours 12-29"),
        ("수영 1시간 20분 했어", "수영 add 80min 12-29"), ("오늘 7시부터 8시까지 수영했어", "수영 add 60min 12-29"), ("스쿼트 5세트 했어", "스쿼트 add 5세트 12-29"), ("약 2알을 먹었어", "약 먹었어 add 2알 12-29"), ("기도 세 번 했어", "기도 add 3times 12-29"), ("수영 두세 바퀴 했어", "수영 두세 바퀴 done - 12-29"),
        ("수영 2~3km 했어", "수영 add - 12-29 !amount"), ("오늘 총 팔굽혀펴기 50개 했어", "총 팔굽혀펴기 total 50개 12-29"), ("태권도 했어", "태권도 done - 12-29"), ("검도 했어", "검도 done - 12-29"), ("춤도 췄어", "춤 done - 12-29"), ("기타를 쳤어", "기타 done - 12-29"), ("영어 단어도 외웠어", "영어 단어 done - 12-29"), ("오늘은 명상하기", "명상 done - 12-29"),
        ("매일 책 10쪽 읽고 싶어", "책 읽기 wish 10pages 12-29"), ("일주일에 세 번 30분 걷기", "걷기 wish - 12-29"), ("2027년 1월 3일 수영했어", "수영 done - 01-03"), ("했어", "했어 done - 12-29"), ("아침에 수영했어", "수영 done - 12-29"), ("아침 산책했어", "아침 산책 done - 12-29"), ("매일 명상했어", "명상 done - 12-29 ~date"),
    ] {
        assert_eq!(apart(&read(&app, &ctx, &[], text)), [want], "{text}");
    }
    assert_eq!(read(&app, &ctx, &[], &format!("{}했어", "수영".repeat(50))).unmatched[0].name.chars().count(), NAME_MAX);
}

#[test]
fn done_without_a_habit_in_other_languages() {
    for (lang, text, want) in [
        ("en", "Ran 3 miles in the evening", "Ran add 3miles 12-29"), ("en", "Did 10 pull-ups", "Pull-ups add 10 12-29"), ("en", "Played guitar for half an hour", "Played guitar add 0.5hours 12-29"), ("en", "I want to swim every day", "Swim wish - 12-29"),
        ("en", "Walk 30 minutes three times a week", "Walk wish - 12-29"), ("ja", "水泳を40分した", "水泳 add 40min 12-29"), ("zh-Hans", "游泳40分钟", "游泳 add 40min 12-29"), ("es", "Hice yoga por la mañana", "Yoga done - 12-29"), ("fr", "J'ai fait 20 minutes de yoga", "Yoga add 20min 12-29"), ("pt-BR", "Fiz ioga à noite", "Ioga done - 12-29"),
    ] {
        let (app, ctx) = setup(lang, NOW);
        assert_eq!(apart(&read(&app, &ctx, &[], text)), [want], "{lang} {text}");
    }
    for (lang, both, yesterday, missed) in [
        ("en", ("Drank a glass of water and went swimming too", "Swimming"), ("Went swimming yesterday", "Swimming"), ("Didn't go swimming", "Swimming")),
        ("ja", ("水を1杯飲んで、水泳もした", "水泳"), ("昨日水泳した", "水泳"), ("水泳はできなかった", "水泳")),
        ("zh-Hans", ("喝了一杯水，还去游泳了", "游泳"), ("昨天去游泳了", "游泳"), ("没去游泳", "游泳")),
        ("es", ("Bebí un vaso de agua y también fui a nadar", "Nadar"), ("Ayer fui a nadar", "Nadar"), ("No fui a nadar", "Nadar")),
        ("fr", ("J'ai bu un verre d'eau et je suis aussi allé nager", "Nager"), ("Hier, j'ai fait de la natation", "Natation"), ("Je ne suis pas allé nager", "Nager")),
        ("pt-BR", ("Bebi um copo de água e também fui nadar", "Nadar"), ("Ontem fui nadar", "Nadar"), ("Não fui nadar", "Nadar")),
    ] {
        let found = rules_at(lang, NOW, both.0);
        assert!(rows(&found).len() == 1 && rows(&found)[0].starts_with("1 add 1 12-29"), "{lang} {found:?}");
        assert_eq!(apart(&found), [format!("{} done - 12-29", both.1)], "{lang}");
        let found = rules_at(lang, NOW, yesterday.0);
        assert_eq!((found.rows.len(), apart(&found)), (0, vec![format!("{} done - 12-28", yesterday.1)]), "{lang}");
        let found = rules_at(lang, NOW, missed.0);
        assert_eq!((found.rows.len(), apart(&found)), (0, vec![format!("{} missed - 12-29", missed.1)]), "{lang}");
    }
}

#[test]
fn the_models_unmatched_is_read_again() {
    let null = || json!(null);
    let one = |now: &str, text: &str, of: Value| apart(&told("ko", now, text, json!({ "records": [], "habits": [], "unmatched": [of] })));
    assert_eq!(one(NOW, "수영도 했어", far("수영도 했어", "수영", "done", null(), null(), null())), ["수영 done - 12-29"]);
    assert_eq!(one(NOW, "수영 40분 했어", far("수영 40분 했어", "수영", "done", null(), json!(40), json!("분"))), ["수영 add 40min 12-29"]);
    assert_eq!(one(NOW, "수영 40분 했어", far("수영 40분 했어", "수영", "add", null(), json!(50), json!("분"))), ["수영 add 40min 12-29"]);
    assert_eq!(one(NOW, "수영했어", far("수영했어", "수영", "add", null(), json!(50), json!("분"))), ["수영 add - 12-29 !amount"]);
    assert_eq!(one(NOW, "수영 2번 40분 했어", far("수영 2번 40분 했어", "수영", "add", null(), json!(40), json!("분"))), ["수영 add 40min 12-29"]);
    assert_eq!(one(NOW, "pull-up 10 pull-ups", far("10 pull-ups", "턱걸이", "add", null(), json!(10), json!("pull-ups"))), ["턱걸이 add 10pull-ups 12-29"]);
    assert_eq!(one(NOW, "어제 수영했어", far("수영했어", "수영", "done", json!("어제"), null(), null())), ["수영 done - 12-28"]);
    assert_eq!(one(NOW, "이번 주 매일 수영했어", far("이번 주 매일 수영했어", "수영", "done", json!("이번 주 매일"), null(), null())), ["수영 done - 12-28", "수영 done - 12-29"]);
    assert_eq!(one(NOW, "내일 수영", far("내일 수영", "", "done", json!("내일"), null(), null())), ["수영 done - 12-30"]);
    assert_eq!(one("2026-12-29T00:30", "수영했어", far("수영했어", "수영", "done", null(), null(), null())), ["수영 done - 12-29 ~date <"]);
    let text = "어제 물 두 잔 마시고 수영했어";
    let found = told("ko", NOW, text, json!({ "records": [rec(1, text, json!("어제"), null(), "add", json!(2), json!("잔")), rec(77, "수영했어", null(), null(), "done", null(), null())], "habits": [], "unmatched": [far(text, "수영", "done", json!("어제"), null(), null())] }));
    assert_eq!((rows(&found), apart(&found)), (vec!["1 add 2 12-28".to_string()], vec!["수영 done - 12-28".to_string(), "수영 done - 12-28".to_string()]));
    assert!(told("ko", NOW, "물 두 잔", json!({ "records": [], "habits": [], "unmatched": ["수영했어"] })).by_rules);
}

#[test]
fn new_habits_that_were_done() {
    let new = |now: &str, text: &str, kind: (&str, Value, &str), did: Value| {
        let every = json!({ "type": "days", "days": [0, 1, 2, 3, 4, 5, 6], "n": null });
        let v = json!({ "quote": text, "name": "수영", "kind": kind.0, "goal": kind.1, "unit": kind.2, "freq": every, "slot": "any", "reminders": [], "emoji": "💪", "did": did });
        let h = told("ko", now, text, json!({ "records": [], "habits": [v], "unmatched": [] })).habits.remove(0);
        let line = |d: &Did| {
            let marks: String = d.guess.iter().map(|g| format!(" ~{g}")).chain(d.check.iter().map(|c| format!(" !{c}"))).collect();
            format!("{} {}{marks}{}", &day::write(d.date)[5..], d.amount.map_or("-".into(), |n| num(n).to_string()), if d.offer_yesterday { " <" } else { "" })
        };
        (day::write(h.set.start)[5..].to_string(), h.did.iter().map(line).collect::<Vec<_>>().join(", "), h.set)
    };
    let did = |text: Value, amount: Value, unit: Value| json!({ "date_text": text, "date": null, "amount": amount, "unit": unit });
    let null = || json!(null);
    let check = || ("check", null(), "");
    let min = |goal: i64| ("amount", json!(goal), "min");
    let short = |x: (String, String, Set)| (x.0, x.1);
    let is = |start: &str, did: &str| (start.to_string(), did.to_string());
    assert_eq!(short(new(NOW, "수영 매일 할래", check(), null())), is("12-29", ""));
    assert_eq!(short(new(NOW, "수영 시작했어, 어제도 했어", check(), did(json!("어제"), null(), null()))), is("12-28", "12-28 -"));
    assert_eq!(short(new(NOW, "월요일마다 수영할래, 오늘도 했어", check(), did(json!("오늘"), null(), null()))), is("12-29", "12-29 -"));
    assert_eq!(short(new(NOW, "매일 40분 수영할래. 오늘은 30분 했어", min(40), did(json!("오늘"), json!(30), json!("분")))), is("12-29", "12-29 30"));
    assert_eq!(short(new(NOW, "매일 40분 수영할래. 오늘도 했어", min(40), did(json!("오늘"), null(), null()))), is("12-29", "12-29 40 ~amount"));
    assert_eq!(short(new(NOW, "매일 40분 수영할래. 오늘도 했어", min(40), did(json!("오늘"), json!(25), json!("분")))), is("12-29", "12-29 - !amount"));
    assert_eq!(short(new(NOW, "매일 1시간 수영할래. 월요일부터 수요일까지 30분씩 했어", ("amount", json!(1), "hours"), did(json!("월요일부터 수요일까지"), json!(30), json!("분")))), is("12-21", "12-21 0.5, 12-22 0.5, 12-23 0.5"));
    assert_eq!(short(new(NOW, "수영할래, 1월 3일에 했어", check(), did(json!("1월 3일"), null(), null()))), is("12-29", "01-03 -"));
    assert_eq!(short(new(NOW, "수영할래, 내일 했어", check(), did(json!("내일"), null(), null()))), is("12-29", "12-30 -"));
    assert_eq!(short(new("2026-12-29T00:30", "수영 시작했어, 방금 했어 말고 그냥 했어", check(), did(null(), null(), null()))).1, "12-29 - ~date");
    assert_eq!(short(new("2026-12-29T00:30", "수영 시작했어", check(), did(null(), null(), null()))), is("12-29", "12-29 - ~date <"));
    let (_, line, set) = new(NOW, "수영 시작했어, 오늘 30분 했어", check(), did(json!("오늘"), json!(30), json!("분")));
    assert_eq!((line.as_str(), set.counts, set.goal, set.unit.as_str()), ("12-29 30", true, 3000, "min"));
}

#[test]
fn amounts_go_to_the_unit_of_a_habit() {
    let named = |n: f64, unit: &str, of: &str| amount::named(n, unit, &habit(1, "x", Some((of, 10)), DAILY).set);
    for unit in ["times", "cups", "ml", "min", "hours", "km", "pages", "세트", "텀블러", "pull-ups"] {
        assert_eq!((named(2.5, unit, unit), named(2.5, "", unit)), (Some(250), Some(250)), "{unit}");
    }
    assert_eq!(named(40.0, "min", "hours"), Some(67));
    assert_eq!(named(1.5, "hours", "min"), Some(9000));
    assert_eq!(named(3.0, "times", "cups"), Some(300));
    assert_eq!(named(10.0, "개", "times"), Some(1000));
    assert_eq!(named(3.0, "hours", "시간"), Some(300));
    for (unit, of) in [("min", "cups"), ("cups", "ml"), ("ml", "km"), ("pages", "times"), ("세트", "times"), ("텀블러", "cups"), ("km", "세트"), ("세트", "텀블러")] {
        assert_eq!(named(40.0, unit, of), None, "{unit} {of}");
    }
}
