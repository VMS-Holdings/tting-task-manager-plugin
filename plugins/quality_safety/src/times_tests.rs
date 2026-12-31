use super::*;

const NOW: &str = "2026-12-30T19:00";

fn read_at(now: &str, text: &str, lang: &str) -> (String, String, bool) {
    let w = when(text, clock::typed(now).unwrap(), lang, 4, 12);
    let show = |t: Option<NaiveDateTime>| t.map(|t| t.format("%m-%d %H:%M").to_string()).unwrap_or_default();
    (show(w.start), if w.over { "over".into() } else { show(w.end) }, w.sure)
}

fn at(start: &str, end: &str, sure: bool) -> (String, String, bool) {
    (start.into(), end.into(), sure)
}

/// Collects what is read wrongly, so that one run shows all of it.
fn hold(name: &str, text: &str, lang: &str, want: &(String, String, bool), wrong: &mut Vec<String>) {
    let got = read_at(NOW, text, lang);
    if got != *want {
        wrong.push(format!("{name}: {text}\n  got {got:?}\n want {want:?}"));
    }
}

#[test]
fn spoken_times_follow_the_rules() {
    for (text, want) in [
        ("내일 14시부터 3시간 2호 보일러 배관 용접, 김하늘", at("12-31 14:00", "12-31 17:00", true)),
        ("14시부터", at("12-30 14:00", "12-30 18:00", true)),
        ("9시부터 2시간", at("12-31 09:00", "12-31 11:00", true)),
        ("3시부터 5시까지 배관 작업", at("12-30 15:00", "12-30 17:00", false)),
        ("내일 새벽 2시", at("12-31 02:00", "12-31 06:00", true)),
        ("내일 밤 12시부터 1시간 30분", at("01-01 00:00", "01-01 01:30", true)),
        ("모레 오전 9시 30분부터 90분", at("01-01 09:30", "01-01 11:00", true)),
        ("오후 2시 반부터", at("12-30 14:30", "12-30 18:30", true)),
        ("22:00~02:00", at("12-30 22:00", "12-31 02:00", true)),
        ("12월 31일 13시", at("12-31 13:00", "12-31 17:00", true)),
        ("1월 3일 9시부터 17시", at("01-03 09:00", "01-03 17:00", true)),
        ("2월 30일 14시", at("", "", false)),
        ("금요일 10시", at("01-01 10:00", "01-01 14:00", true)),
        ("2호 보일러 배관 용접", at("", "", true)),
    ] {
        assert_eq!(read_at("2026-12-30T10:00", text, "ko"), want, "{text}");
    }
}

/// The same twelve things said in each language.
#[test]
fn seven_languages_mean_the_same() {
    let mut wrong = vec![];
    let want = [
        at("12-31 14:00", "12-31 17:00", true),
        at("12-31 14:00", "12-31 17:00", true),
        at("", "12-31 17:00", false),
        at("12-31 14:00", "12-31 16:00", true),
        at("01-01 14:00", "01-01 18:00", true),
        at("01-02 14:00", "01-02 18:00", true),
        at("01-02 14:00", "01-02 18:00", true),
        at("01-05 14:00", "01-05 18:00", true),
        at("01-08 10:00", "01-08 14:00", true),
        at("12-31 01:00", "12-31 03:00", true),
        at("12-31 14:00", "over", true),
        at("12-31 14:00", "12-31 17:00", true),
    ];
    for (lang, texts) in [
        ("ko", ["내일 14~17시", "내일 오후 2~5시", "내일 17시까지", "내일 14시부터 두 시간", "내일모레 14시", "3일 뒤 14시", "사흘 뒤 14시", "5일 14시", "다음 주 금요일 10시", "오늘 밤 1시부터 2시간", "내일 14시부터 30시간", "내일 오후 두 시부터 다섯 시까지"]),
        ("en", ["tomorrow 14-17h", "tomorrow 2-5pm", "tomorrow until 5 pm", "tomorrow at 14:00 for two hours", "the day after tomorrow at 14:00", "in 3 days at 14:00", "three days from now at 2 pm", "on the 5th at 2 pm", "Friday next week at 10 am", "tonight at 1 am for 2 hours", "tomorrow from 14:00 for 30 hours", "tomorrow from two to five pm"]),
        ("ja", ["明日14〜17時", "明日の午後2〜5時", "明日17時まで", "明日14時から二時間", "明後日14時", "3日後の14時", "三日後の14時", "5日14時", "来週の金曜日10時", "今夜1時から2時間", "明日14時から30時間", "明日の午後二時から五時まで"]),
        ("zh-Hans", ["明天14到17点", "明天下午2-5点", "明天17点之前", "明天14点开始两个小时", "后天14点", "3天后14点", "三天后14点", "5号14点", "下周五10点", "今晚1点开始2小时", "明天14点开始30小时", "明天下午两点到五点"]),
        ("es", ["mañana de 14 a 17 h", "mañana de 2 a 5 de la tarde", "mañana hasta las 17", "mañana a las 14 durante dos horas", "pasado mañana a las 14:00", "en 3 días a las 14", "dentro de tres días a las 14 h", "el 5 a las 14", "el viernes de la próxima semana a las 10", "esta noche a la 1 durante 2 horas", "mañana desde las 14 durante 30 horas", "mañana de las dos a las cinco de la tarde"]),
        ("fr", ["demain de 14 à 17 h", "demain de 2 à 5 h de l'après-midi", "demain jusqu'à 17h", "demain à 14h pendant deux heures", "après-demain à 14h", "dans 3 jours à 14h", "dans trois jours à 14 heures", "le 5 à 14h", "vendredi de la semaine prochaine à 10h", "cette nuit à 1h pendant 2 heures", "demain à partir de 14h pendant 30 heures", "demain de deux à cinq heures de l'après-midi"]),
        ("pt-BR", ["amanhã das 14 às 17h", "amanhã das 2 às 5 da tarde", "amanhã até as 17h", "amanhã às 14h por duas horas", "depois de amanhã às 14h", "em 3 dias às 14h", "daqui a três dias às 14h", "dia 5 às 14h", "sexta-feira da próxima semana às 10h", "hoje à noite à 1h por 2 horas", "amanhã às 14h por 30 horas", "amanhã das duas às cinco da tarde"]),
    ] {
        for (text, want) in texts.iter().zip(&want) {
            for app in [lang, "ko", "en"] {
                hold(&format!("{lang} in {app}"), text, app, want, &mut wrong);
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn more_ways_to_say_a_time() {
    let mut wrong = vec![];
    for (lang, text, want) in [
        ("en", "Weld the pipe of boiler 2 tomorrow at 2 pm for 3 hours", at("12-31 14:00", "12-31 17:00", true)),
        ("ja", "明日14時から3時間、2号ボイラーの配管溶接", at("12-31 14:00", "12-31 17:00", true)),
        ("zh-Hans", "明天下午2点开始3个小时焊接2号锅炉管道", at("12-31 14:00", "12-31 17:00", true)),
        ("es", "Soldar la tubería mañana a las 14:00 durante 3 horas", at("12-31 14:00", "12-31 17:00", true)),
        ("es", "mañana a las 2 de la tarde, 3 horas", at("12-31 14:00", "12-31 17:00", true)),
        ("fr", "Souder le tuyau demain à 14h pendant 3 heures", at("12-31 14:00", "12-31 17:00", true)),
        ("fr", "demain à 14 heures pendant 3h", at("12-31 14:00", "12-31 17:00", true)),
        ("fr", "3h de soudage demain à 14h", at("12-31 14:00", "12-31 17:00", true)),
        ("fr", "demain 14h", at("12-31 14:00", "12-31 18:00", true)),
        ("pt-BR", "Soldar o tubo amanhã às 14h por 3 horas", at("12-31 14:00", "12-31 17:00", true)),
        ("en", "Dec 31, 9 am to 5 pm", at("12-31 09:00", "12-31 17:00", true)),
        ("es", "31 de diciembre a las 9 de la mañana", at("12-31 09:00", "12-31 13:00", true)),
        ("fr", "demain de 14h30 à 16h", at("12-31 14:30", "12-31 16:00", true)),
        ("pt-BR", "31/12 às 9h", at("12-31 09:00", "12-31 13:00", true)),
        ("ko", "1/5 14시", at("01-05 14:00", "01-05 18:00", true)),
        ("ko", "1.5(화) 14:00~17:00", at("01-05 14:00", "01-05 17:00", true)),
        ("ko", "2027-01-05 14:00-17:00", at("01-05 14:00", "01-05 17:00", true)),
        ("ko", "다음 달 5일 14시", at("01-05 14:00", "01-05 18:00", true)),
        ("ko", "2주 뒤 14시", at("01-13 14:00", "01-13 18:00", true)),
        ("ko", "내일 14~17시까지", at("12-31 14:00", "12-31 17:00", true)),
        ("ko", "내일 14시에서 17시 사이", at("12-31 14:00", "12-31 17:00", true)),
        ("ko", "내일 한 시간 반, 14시부터", at("12-31 14:00", "12-31 15:30", true)),
        ("ko", "내일 14시부터 1.5시간", at("12-31 14:00", "12-31 15:30", true)),
        ("ko", "내일 14:00(오후 2시)부터 2시간", at("12-31 14:00", "12-31 16:00", true)),
        ("ko", "내일 22시부터 다음 날 6시까지", at("12-31 22:00", "01-01 06:00", true)),
        ("ko", "내일 밤 10시부터 새벽 2시까지", at("12-31 22:00", "01-01 02:00", true)),
        ("ko", "내일 14시부터 모레 17시까지", at("12-31 14:00", "over", true)),
        ("ko", "내일 14시부터 3일간", at("12-31 14:00", "over", true)),
        ("ko", "내일 14시 전원 차단", at("12-31 14:00", "12-31 18:00", true)),
        ("ko", "어제 새던 밸브를 내일 14시에 교체", at("12-31 14:00", "12-31 18:00", true)),
        ("ko", "내일 14~17시, 30분마다 측정", at("12-31 14:00", "12-31 17:00", true)),
        ("ko", "지금부터 2시간", at("12-30 19:00", "12-30 21:00", true)),
        ("ko", "2시간 뒤", at("12-30 21:00", "12-31 01:00", true)),
        ("en", "tomorrow between 9 and 11 am", at("12-31 09:00", "12-31 11:00", true)),
        ("en", "tomorrow 11-2pm", at("12-31 11:00", "12-31 14:00", true)),
        ("en", "from 2 to 5 pm tomorrow", at("12-31 14:00", "12-31 17:00", true)),
        ("en", "tomorrow at 2:30 pm for an hour and a half", at("12-31 14:30", "12-31 16:00", true)),
        ("en", "Fri 10 am", at("01-01 10:00", "01-01 14:00", true)),
        ("en", "next Monday 10 am", at("01-04 10:00", "01-04 14:00", true)),
        ("es", "mañana entre las 14 y las 17", at("12-31 14:00", "12-31 17:00", true)),
        ("es", "mañana a las dos y media de la tarde", at("12-31 14:30", "12-31 18:30", true)),
        ("fr", "demain entre 14h et 17h", at("12-31 14:00", "12-31 17:00", true)),
        ("fr", "demain de 14 h à 15 h 30", at("12-31 14:00", "12-31 15:30", true)),
        ("ja", "明日の14時半から2時間半", at("12-31 14:30", "12-31 17:00", true)),
        ("en", "tomorrow 9 until 12", at("12-31 09:00", "12-31 12:00", true)),
        ("en", "from 2 pm for one and a half hours tomorrow", at("12-31 14:00", "12-31 15:30", true)),
        ("en", "Weld 3 pipes on the 5th floor tomorrow at 14:00", at("12-31 14:00", "12-31 18:00", true)),
        ("en", "Use 1/2 inch pipe tomorrow at 14:00", at("12-31 14:00", "12-31 18:00", true)),
        ("es", "el viernes a las 10 de la mañana", at("01-01 10:00", "01-01 14:00", true)),
        ("pt-BR", "sexta às 10h", at("01-01 10:00", "01-01 14:00", true)),
        ("zh-Hans", "2号锅炉焊接，明天14点，两个半小时", at("12-31 14:00", "12-31 16:30", true)),
        ("zh-Hans", "明天晚上10点到第二天早上6点", at("12-31 22:00", "01-01 06:00", true)),
        ("zh-Hans", "明天14点半到17点", at("12-31 14:30", "12-31 17:00", true)),
    ] {
        hold(lang, text, lang, &want, &mut wrong);
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn what_cannot_be_read_stays_empty() {
    let mut wrong = vec![];
    for (lang, text, want) in [
        ("ko", "주말 14시", at("", "", false)),
        ("ko", "다음 주 14시", at("", "", false)),
        ("ko", "내일 또는 모레 14시", at("", "", false)),
        ("ko", "내일 25시", at("", "", false)),
        ("ko", "내일 9~12시, 13~17시", at("", "", false)),
        ("ko", "내일까지 14시부터", at("", "", false)),
        ("ko", "내일 14시부터 몇 시간", at("12-31 14:00", "", false)),
        ("ko", "내일 14시부터 하루 종일", at("12-31 14:00", "", false)),
        ("ko", "내일 14시부터 2~3시간", at("12-31 14:00", "", false)),
        ("ko", "내일 14시부터 퇴근 전까지", at("12-31 14:00", "", false)),
        ("ko", "내일 14시쯤", at("12-31 14:00", "12-31 18:00", false)),
        ("en", "next Friday at 10 am", at("", "", false)),
        ("ko", "매주 금요일 14시", at("", "", false)),
        ("ko", "내일 14시부터 17시까지 2시간", at("12-31 14:00", "", false)),
        ("ko", "내일 14시부터 17시, 금요일 보고", at("", "", false)),
        ("en", "a week from Friday at 10 am", at("", "", false)),
        ("en", "next month at 10 am", at("", "", false)),
        ("en", "tomorrow at 2 pm for a few hours", at("12-31 14:00", "", false)),
        ("en", "tomorrow at 2 pm until lunch", at("12-31 14:00", "", false)),
        ("en", "tomorrow, move valve 1 to 2 at 2 places", at("", "", false)),
        ("es", "el fin de semana a las 10", at("", "", false)),
        ("fr", "demain à 14h, 2 à 3 heures", at("12-31 14:00", "", false)),
        ("pt-BR", "amanhã às 14h, o dia todo", at("12-31 14:00", "", false)),
        ("ja", "週末14時", at("", "", false)),
        ("ja", "ポンプの一時停止", at("", "", true)),
        ("zh-Hans", "有一点漏水", at("", "", true)),
    ] {
        hold(lang, text, lang, &want, &mut wrong);
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// Pieces of all languages in every order: nothing may stop the program, and what is given stays in order.
#[test]
fn any_words_can_be_read() {
    let pieces = [
        "내일", "다음 주", "금요일", "14", "2", "시", "시간", "~", "-", " ", ":30", "부터", "까지", "오후", "밤", "pm", "until", "to", "de", "a las", "à", "h", "30", "9999", "0", "31", "/", ".", "월", "일", "뒤", "하루", "三", "十", "点", "半", "下周", "五", "día", "next", "½", "🙂", "İ", "'", "(", "2027-02-30", "分", "every", "week",
    ];
    let mut seed = 7usize;
    for _ in 0..4_000 {
        let text: String = (0..6).map(|_| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) & 0x7fff_ffff;
            pieces[(seed >> 8) % pieces.len()]
        }).collect::<Vec<_>>().join(if seed & 512 == 0 { "" } else { " " });
        for lang in ["ko", "es"] {
            let w = when(&text, clock::typed(NOW).unwrap(), lang, 4, 12);
            assert!(w.start.zip(w.end).is_none_or(|(a, b)| a < b && b - a <= Duration::hours(12)), "{text}: {w:?}");
            assert!(w.end.is_none() || !w.over, "{text}: {w:?}");
        }
        crate::words::dangers(&text);
    }
}
