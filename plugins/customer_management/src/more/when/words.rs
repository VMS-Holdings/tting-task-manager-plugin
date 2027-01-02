//! The words for dates and times in the seven languages, folded: lower case and without accents.
use super::scan::{Fact, Near, Part, Unit};
use Fact::*;

pub const PHRASES: &[(&str, Fact)] = &[
    ("오늘", Away(Unit::Day, 0)), ("금일", Away(Unit::Day, 0)), ("내일", Away(Unit::Day, 1)), ("명일", Away(Unit::Day, 1)), ("모레", Away(Unit::Day, 2)), ("내일모레", Away(Unit::Day, 2)),
    ("글피", Away(Unit::Day, 3)), ("어제", Away(Unit::Day, -1)), ("그제", Away(Unit::Day, -2)), ("그저께", Away(Unit::Day, -2)), ("엊그제", Away(Unit::Day, -2)),
    ("今日", Away(Unit::Day, 0)), ("本日", Away(Unit::Day, 0)), ("きょう", Away(Unit::Day, 0)), ("明日", Away(Unit::Day, 1)), ("あした", Away(Unit::Day, 1)), ("明後日", Away(Unit::Day, 2)),
    ("あさって", Away(Unit::Day, 2)), ("昨日", Away(Unit::Day, -1)), ("きのう", Away(Unit::Day, -1)), ("一昨日", Away(Unit::Day, -2)), ("おととい", Away(Unit::Day, -2)),
    ("今天", Away(Unit::Day, 0)), ("明天", Away(Unit::Day, 1)), ("后天", Away(Unit::Day, 2)), ("大后天", Away(Unit::Day, 3)), ("昨天", Away(Unit::Day, -1)), ("前天", Away(Unit::Day, -2)), ("大前天", Away(Unit::Day, -3)),
    ("today", Away(Unit::Day, 0)), ("tonight", Tonight), ("今晚", Tonight), ("今夜", Tonight), ("今晩", Tonight), ("tomorrow", Away(Unit::Day, 1)), ("day after tomorrow", Away(Unit::Day, 2)),
    ("yesterday", Away(Unit::Day, -1)), ("day before yesterday", Away(Unit::Day, -2)),
    ("hoy", Away(Unit::Day, 0)), ("manana", Away(Unit::Day, 1)), ("pasado manana", Away(Unit::Day, 2)), ("ayer", Away(Unit::Day, -1)), ("anteayer", Away(Unit::Day, -2)), ("antes de ayer", Away(Unit::Day, -2)),
    ("aujourd'hui", Away(Unit::Day, 0)), ("demain", Away(Unit::Day, 1)), ("apres-demain", Away(Unit::Day, 2)), ("hier", Away(Unit::Day, -1)), ("avant-hier", Away(Unit::Day, -2)),
    ("hoje", Away(Unit::Day, 0)), ("amanha", Away(Unit::Day, 1)), ("depois de amanha", Away(Unit::Day, 2)), ("ontem", Away(Unit::Day, -1)), ("anteontem", Away(Unit::Day, -2)),
    ("이번 주", Shift(Unit::Week, 0)), ("금주", Shift(Unit::Week, 0)), ("다음 주", Shift(Unit::Week, 1)), ("내주", Shift(Unit::Week, 1)), ("차주", Shift(Unit::Week, 1)), ("다다음 주", Shift(Unit::Week, 2)),
    ("지난 주", Shift(Unit::Week, -1)), ("저번 주", Shift(Unit::Week, -1)), ("지지난 주", Shift(Unit::Week, -2)),
    ("今週", Shift(Unit::Week, 0)), ("来週", Shift(Unit::Week, 1)), ("再来週", Shift(Unit::Week, 2)), ("先週", Shift(Unit::Week, -1)), ("先々週", Shift(Unit::Week, -2)),
    ("本周", Shift(Unit::Week, 0)), ("这周", Shift(Unit::Week, 0)), ("这个星期", Shift(Unit::Week, 0)), ("这星期", Shift(Unit::Week, 0)), ("下周", Shift(Unit::Week, 1)), ("下个星期", Shift(Unit::Week, 1)),
    ("下星期", Shift(Unit::Week, 1)), ("下下周", Shift(Unit::Week, 2)), ("上周", Shift(Unit::Week, -1)), ("上个星期", Shift(Unit::Week, -1)), ("上星期", Shift(Unit::Week, -1)),
    ("this week", Shift(Unit::Week, 0)), ("next week", Shift(Unit::Week, 1)), ("week after next", Shift(Unit::Week, 2)), ("last week", Shift(Unit::Week, -1)),
    ("esta semana", Shift(Unit::Week, 0)), ("proxima semana", Shift(Unit::Week, 1)), ("semana proxima", Shift(Unit::Week, 1)), ("semana que viene", Shift(Unit::Week, 1)), ("semana que vem", Shift(Unit::Week, 1)),
    ("semana pasada", Shift(Unit::Week, -1)), ("semana passada", Shift(Unit::Week, -1)), ("cette semaine", Shift(Unit::Week, 0)), ("semaine prochaine", Shift(Unit::Week, 1)), ("semaine derniere", Shift(Unit::Week, -1)),
    ("이번 달", Shift(Unit::Month, 0)), ("이달", Shift(Unit::Month, 0)), ("금월", Shift(Unit::Month, 0)), ("다음 달", Shift(Unit::Month, 1)), ("내달", Shift(Unit::Month, 1)), ("익월", Shift(Unit::Month, 1)), ("다다음 달", Shift(Unit::Month, 2)),
    ("지난 달", Shift(Unit::Month, -1)), ("저번 달", Shift(Unit::Month, -1)), ("今月", Shift(Unit::Month, 0)), ("来月", Shift(Unit::Month, 1)), ("再来月", Shift(Unit::Month, 2)), ("先月", Shift(Unit::Month, -1)),
    ("本月", Shift(Unit::Month, 0)), ("这个月", Shift(Unit::Month, 0)), ("下个月", Shift(Unit::Month, 1)), ("下月", Shift(Unit::Month, 1)), ("上个月", Shift(Unit::Month, -1)), ("上月", Shift(Unit::Month, -1)),
    ("this month", Shift(Unit::Month, 0)), ("next month", Shift(Unit::Month, 1)), ("last month", Shift(Unit::Month, -1)), ("este mes", Shift(Unit::Month, 0)), ("proximo mes", Shift(Unit::Month, 1)),
    ("mes que viene", Shift(Unit::Month, 1)), ("mes que vem", Shift(Unit::Month, 1)), ("mes pasado", Shift(Unit::Month, -1)), ("mes passado", Shift(Unit::Month, -1)),
    ("ce mois", Shift(Unit::Month, 0)), ("mois prochain", Shift(Unit::Month, 1)), ("mois dernier", Shift(Unit::Month, -1)),
    ("올해", Shift(Unit::Year, 0)), ("금년", Shift(Unit::Year, 0)), ("내년", Shift(Unit::Year, 1)), ("작년", Shift(Unit::Year, -1)), ("지난해", Shift(Unit::Year, -1)), ("今年", Shift(Unit::Year, 0)), ("来年", Shift(Unit::Year, 1)),
    ("去年", Shift(Unit::Year, -1)), ("昨年", Shift(Unit::Year, -1)), ("明年", Shift(Unit::Year, 1)), ("this year", Shift(Unit::Year, 0)), ("next year", Shift(Unit::Year, 1)), ("last year", Shift(Unit::Year, -1)),
    ("proximo ano", Shift(Unit::Year, 1)), ("ano que viene", Shift(Unit::Year, 1)), ("ano que vem", Shift(Unit::Year, 1)), ("ano pasado", Shift(Unit::Year, -1)), ("ano passado", Shift(Unit::Year, -1)),
    ("annee prochaine", Shift(Unit::Year, 1)), ("an prochain", Shift(Unit::Year, 1)), ("annee derniere", Shift(Unit::Year, -1)),
    ("월말", MonthEnd), ("말일", MonthEnd), ("月末", MonthEnd), ("月底", MonthEnd), ("end of the month", MonthEnd), ("end of month", MonthEnd), ("fin de mes", MonthEnd), ("finales de mes", MonthEnd),
    ("fin du mois", MonthEnd), ("fin de mois", MonthEnd), ("fim do mes", MonthEnd), ("final do mes", MonthEnd), ("end of", EndOf), ("fin de", EndOf), ("finales de", EndOf), ("fim de", EndOf), ("final de", EndOf), ("fin", EndOf),
    ("오전", Said(Part::Am)), ("아침", Said(Part::Am)), ("午前", Said(Part::Am)), ("朝", Said(Part::Am)), ("上午", Said(Part::Am)), ("早上", Said(Part::Am)), ("早晨", Said(Part::Am)), ("am", Said(Part::Am)), ("a.m", Said(Part::Am)),
    ("morning", Said(Part::Am)), ("la manana", Said(Part::Am)), ("matin", Said(Part::Am)), ("manha", Said(Part::Am)),
    ("오후", Said(Part::Pm)), ("낮", Said(Part::Pm)), ("저녁", Said(Part::Pm)), ("午後", Said(Part::Pm)), ("夕方", Said(Part::Pm)), ("下午", Said(Part::Pm)), ("傍晚", Said(Part::Pm)), ("pm", Said(Part::Pm)), ("p.m", Said(Part::Pm)),
    ("afternoon", Said(Part::Pm)), ("evening", Said(Part::Pm)), ("tarde", Said(Part::Pm)), ("apres-midi", Said(Part::Pm)), ("soir", Said(Part::Pm)),
    ("새벽", Said(Part::Dawn)), ("未明", Said(Part::Dawn)), ("凌晨", Said(Part::Dawn)), ("madrugada", Said(Part::Dawn)),
    ("밤", Said(Part::Night)), ("夜", Said(Part::Night)), ("深夜", Said(Part::Night)), ("晚上", Said(Part::Night)), ("夜里", Said(Part::Night)), ("at night", Said(Part::Night)), ("noche", Said(Part::Night)), ("nuit", Said(Part::Night)), ("noite", Said(Part::Night)),
    ("정오", Noon), ("正午", Noon), ("中午", Noon), ("noon", Noon), ("midday", Noon), ("mediodia", Noon), ("midi", Noon), ("meio-dia", Noon), ("meio dia", Noon),
    ("자정", Midnight), ("午夜", Midnight), ("midnight", Midnight), ("medianoche", Midnight), ("minuit", Midnight), ("meia-noite", Midnight), ("meia noite", Midnight),
    ("반시간", Length(30)), ("半小时", Length(30)), ("半个小时", Length(30)), ("half an hour", Length(30)), ("half hour", Length(30)), ("media hora", Length(30)), ("demi-heure", Length(30)), ("meia hora", Length(30)),
    ("~", To), ("-", To), ("부터", To), ("에서", To), ("から", To), ("到", To), ("至", To), ("to", To), ("until", To), ("till", To), ("hasta", To), ("jusqu'a", To), ("ate", To),
];

pub const WEEKDAYS: &[(&str, u32)] = &[
    ("월요일", 0), ("화요일", 1), ("수요일", 2), ("목요일", 3), ("금요일", 4), ("토요일", 5), ("일요일", 6), ("월욜", 0), ("화욜", 1), ("수욜", 2), ("목욜", 3), ("금욜", 4), ("토욜", 5), ("일욜", 6),
    ("月曜", 0), ("火曜", 1), ("水曜", 2), ("木曜", 3), ("金曜", 4), ("土曜", 5), ("日曜", 6), ("月曜日", 0), ("火曜日", 1), ("水曜日", 2), ("木曜日", 3), ("金曜日", 4), ("土曜日", 5), ("日曜日", 6),
    ("monday", 0), ("tuesday", 1), ("wednesday", 2), ("thursday", 3), ("friday", 4), ("saturday", 5), ("sunday", 6), ("tue", 1), ("tues", 1), ("wed", 2), ("thu", 3), ("thur", 3), ("thurs", 3), ("fri", 4),
    ("lunes", 0), ("martes", 1), ("miercoles", 2), ("jueves", 3), ("viernes", 4), ("sabado", 5), ("domingo", 6), ("lundi", 0), ("mardi", 1), ("mercredi", 2), ("jeudi", 3), ("vendredi", 4), ("samedi", 5), ("dimanche", 6),
    ("segunda-feira", 0), ("terca-feira", 1), ("quarta-feira", 2), ("quinta-feira", 3), ("sexta-feira", 4), ("segunda feira", 0), ("terca feira", 1), ("quarta feira", 2), ("quinta feira", 3), ("sexta feira", 4),
];
/// Words that mean something else in another language.
pub const WEEKDAYS_EN: &[(&str, u32)] = &[("mon", 0), ("sat", 5), ("sun", 6)];
pub const WEEKDAYS_PT: &[(&str, u32)] = &[("segunda", 0), ("terca", 1), ("quarta", 2), ("quinta", 3), ("sexta", 4)];
/// After 周, 星期 or 礼拜.
pub const WEEKDAYS_ZH: &str = "一二三四五六日天";
pub const WEEK_ZH: &[(&str, ())] = &[("周", ()), ("星期", ()), ("礼拜", ())];

pub const NEAR: &[(&str, Near)] = &[
    ("next", Near::NextWeek), ("다음", Near::Next), ("오는", Near::Next), ("次の", Near::Next), ("coming", Near::Next), ("proximo", Near::Next), ("proxima", Near::Next), ("prochain", Near::Next), ("que viene", Near::Next), ("que vem", Near::Next),
    ("지난", Near::Last), ("저번", Near::Last), ("前の", Near::Last), ("last", Near::Last), ("pasado", Near::Last), ("passado", Near::Last), ("passada", Near::Last), ("dernier", Near::Last), ("ultimo", Near::Last), ("ultima", Near::Last),
];

pub const MONTHS: &[(&str, u32)] = &[
    ("january", 1), ("february", 2), ("march", 3), ("april", 4), ("may", 5), ("june", 6), ("july", 7), ("august", 8), ("september", 9), ("october", 10), ("november", 11), ("december", 12),
    ("jan", 1), ("feb", 2), ("mar", 3), ("apr", 4), ("jun", 6), ("jul", 7), ("aug", 8), ("sep", 9), ("sept", 9), ("oct", 10), ("nov", 11), ("dec", 12),
    ("enero", 1), ("febrero", 2), ("marzo", 3), ("abril", 4), ("mayo", 5), ("junio", 6), ("julio", 7), ("agosto", 8), ("septiembre", 9), ("setiembre", 9), ("octubre", 10), ("noviembre", 11), ("diciembre", 12),
    ("janvier", 1), ("fevrier", 2), ("mars", 3), ("avril", 4), ("mai", 5), ("juin", 6), ("juillet", 7), ("aout", 8), ("septembre", 9), ("octobre", 10), ("novembre", 11), ("decembre", 12),
    ("janeiro", 1), ("fevereiro", 2), ("marco", 3), ("maio", 5), ("junho", 6), ("julho", 7), ("setembro", 9), ("outubro", 10), ("novembro", 11), ("dezembro", 12),
];

/// Count only in front of a unit.
pub const NUMBERS: &[(&str, i64)] = &[
    ("한", 1), ("두", 2), ("세", 3), ("네", 4), ("다섯", 5), ("여섯", 6), ("일곱", 7), ("여덟", 8), ("아홉", 9), ("열", 10), ("열한", 11), ("열두", 12), 
    ("一", 1), ("二", 2), ("两", 2), ("三", 3), ("四", 4), ("五", 5), ("六", 6), ("七", 7), ("八", 8), ("九", 9), ("十", 10), ("十一", 11), ("十二", 12),
    ("a", 1), ("an", 1), ("one", 1), ("two", 2), ("three", 3), ("four", 4), ("five", 5), ("six", 6), ("seven", 7), ("eight", 8), ("nine", 9), ("ten", 10), ("eleven", 11), ("twelve", 12),
    ("un", 1), ("una", 1), ("dos", 2), ("tres", 3), ("cuatro", 4), ("cinco", 5), ("seis", 6), ("siete", 7), ("ocho", 8), ("nueve", 9), ("diez", 10), ("once", 11), ("doce", 12), ("quince", 15),
    ("une", 1), ("deux", 2), ("trois", 3), ("quatre", 4), ("cinq", 5), ("sept", 7), ("huit", 8), ("neuf", 9), ("dix", 10), ("onze", 11), ("douze", 12), ("quinze", 15),
    ("um", 1), ("uma", 1), ("dois", 2), ("duas", 2), ("quatro", 4), ("sete", 7), ("oito", 8), ("nove", 9), ("dez", 10), ("doze", 12),
];
/// A count and its unit in one word: only with 뒤 or 전.
pub const SPANS: &[(&str, i64)] = &[("하루", 1), ("이틀", 2), ("사흘", 3), ("나흘", 4), ("닷새", 5), ("열흘", 10), ("보름", 15), ("일주일", 7)];

pub const UNITS: &[(&str, Unit)] = &[
    ("일", Unit::Day), ("日", Unit::Day), ("天", Unit::Day), ("day", Unit::Day), ("days", Unit::Day), ("dia", Unit::Day), ("dias", Unit::Day), ("jour", Unit::Day), ("jours", Unit::Day),
    ("주", Unit::Week), ("주일", Unit::Week), ("週", Unit::Week), ("週間", Unit::Week), ("周", Unit::Week), ("个星期", Unit::Week), ("星期", Unit::Week), ("week", Unit::Week), ("weeks", Unit::Week), ("semana", Unit::Week), ("semanas", Unit::Week), ("semaine", Unit::Week), ("semaines", Unit::Week),
    ("달", Unit::Month), ("개월", Unit::Month), ("か月", Unit::Month), ("ヶ月", Unit::Month), ("カ月", Unit::Month), ("ヵ月", Unit::Month), ("个月", Unit::Month), ("month", Unit::Month), ("months", Unit::Month), ("mes", Unit::Month), ("meses", Unit::Month), ("mois", Unit::Month),
    ("년", Unit::Year), ("年", Unit::Year), ("year", Unit::Year), ("years", Unit::Year), ("ano", Unit::Year), ("anos", Unit::Year), ("an", Unit::Year), ("ans", Unit::Year),
    ("시간", Unit::Hour), ("時間", Unit::Hour), ("小时", Unit::Hour), ("个小时", Unit::Hour), ("个半小时", Unit::HourHalf), ("hour", Unit::Hour), ("hours", Unit::Hour), ("hr", Unit::Hour), ("hrs", Unit::Hour), ("hora", Unit::Hour), ("horas", Unit::Hour), ("heure", Unit::Hour), ("heures", Unit::Hour),
    ("분", Unit::Minute), ("分", Unit::Minute), ("分間", Unit::Minute), ("分钟", Unit::Minute), ("minute", Unit::Minute), ("minutes", Unit::Minute), ("min", Unit::Minute), ("mins", Unit::Minute), ("minuto", Unit::Minute), ("minutos", Unit::Minute),
];
pub const AFTER: &[(&str, i64)] = &[
    ("뒤", 1), ("후", 1), ("있다가", 1), ("後", 1), ("后", 1), ("之后", 1), ("以后", 1), ("later", 1), ("from now", 1), ("전", -1), ("前", -1), ("之前", -1), ("以前", -1), ("ago", -1), ("atras", -1), ("depois", 1), ("despues", 1), ("plus tard", 1),
];
pub const BEFORE: &[(&str, i64)] = &[
    ("in", 1), ("within", 1), ("dentro de", 1), ("en", 1), ("dans", 1), ("d'ici", 1), ("daqui a", 1), ("em", 1), ("hace", -1), ("il y a", -1), ("ha", -1), ("faz", -1),
];
/// A number after these is an hour. After the ones marked false only with a word for hours.
pub const AT: &[(&str, bool)] = &[("at", true), ("a las", true), ("a la", true), ("vers", true), ("around", true), ("de las", true), ("a", false)];
pub const AT_PT: &[(&str, bool)] = &[("as", true), ("das", true)];
/// A bare number after these is a day of the month.
pub const ON: &[(&str, ())] = &[("el", ()), ("el dia", ()), ("le", ()), ("dia", ()), ("no dia", ())];
/// Between 3 and "de la tarde".
pub const OF_DAY: &[&str] = &["de la", "de", "da", "du", "in the", "in", "de l'", "do"];
/// Says that a count of days is how long, not which day.
pub const LONG: &[(&str, ())] = &[("간", ()), ("동안", ()), ("이내", ()), ("間", ()), ("以内", ()), ("내내", ())];
