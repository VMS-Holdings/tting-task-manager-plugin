//! Reads the words people use for a day, a time and how often, in the app's language first and then in the other six.
use crate::repeat::{Repeat, Unit};
use chrono::{Datelike, Duration, Months, NaiveDate};
use regex_lite::{Captures, Regex};
use std::ops::Range;
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Days {
    /// The text names no day.
    Unread,
    /// It names one that does not exist, such as February 30.
    Impossible,
    /// The first day and the last.
    On(NaiveDate, NaiveDate),
}

#[derive(Debug, Clone, PartialEq)]
pub struct When {
    pub days: Days,
    /// Minutes from midnight of the first day, and of the last. 1440 and over is the day after.
    pub time: Option<(i64, Option<i64>)>,
    pub repeat: Option<Repeat>,
    /// Morning or afternoon was not written.
    pub guess: bool,
    /// The text without the words that were read.
    pub rest: String,
}

#[derive(Clone, Copy)]
enum Rule {
    Plus(i64),
    /// As many days for each one counted.
    In(i64),
    InMonths,
    /// The weekday of this week, or of one so many weeks on.
    OfWeek(i64),
    /// The first such weekday from today on.
    Coming,
    /// The first one after today.
    After,
    /// Such a weekday every so many weeks.
    Each(i64),
    DayOf(i64),
    DayNo,
    /// A day number so bare that it is read only in the app's own language.
    OwnDayNo,
    /// 0 is the number in the text.
    Every(i64, Unit),
    /// One-letter weekdays in a row, every so many weeks.
    Short(i64),
    /// `금~일요일`: two of them, the last day after the first.
    Span,
    Set(&'static [i64]),
    AllDay,
    /// Looks like a day and is none, or is one gone by.
    Skip,
}
use Rule::*;
use Unit::{Day, Month, Week, Year};

const WORKDAYS: &[i64] = &[1, 2, 3, 4, 5];
const WEEKEND: &[i64] = &[6, 7];

struct Lang {
    id: &'static str,
    days: [&'static str; 7],
    /// Short or ambiguous names, read only when this is the app's language.
    short: [&'static str; 7],
    numbers: &'static [(&'static str, i64)],
    /// `{d}` is a weekday, `{n}` a number. The first rule that fits a place wins it.
    rules: &'static [(&'static str, Rule)],
}

const NONE: [&str; 7] = [""; 7];
const HAN: &[(&str, i64)] = &[("一", 1), ("二", 2), ("两", 2), ("三", 3), ("四", 4), ("五", 5), ("六", 6), ("七", 7), ("八", 8), ("九", 9), ("十", 10)];

const TABLE: [Lang; 7] = [
    Lang {
        id: "en",
        days: ["mondays?", "tuesdays?", "wednesdays?", "thursdays?", "fridays?", "saturdays?", "sundays?"],
        short: ["mon", "tues?", "wed", "thu(?:rs?)?", "fri", "sat", "sun"],
        numbers: &[("an?", 1), ("one", 1), ("two", 2), ("three", 3), ("four", 4), ("five", 5), ("six", 6), ("seven", 7), ("eight", 8), ("nine", 9), ("ten", 10)],
        rules: &[
            (r"\b(?:first|second|third|fourth|last|1st|2nd|3rd|4th) {d} (?:of|in)\b", Skip),
            (r"\b(?:every|each) (?:other|second) {d}\b", Each(2)),
            (r"\b(?:every|each) {d}\b", Each(1)),
            (r"\b(?:every weekday|on weekdays|weekdays)\b", Set(WORKDAYS)),
            (r"\b(?:every weekend|on weekends|weekends)\b", Set(WEEKEND)),
            (r"\b(?:every other day)\b", Every(2, Day)),
            (r"\b(?:every ?day|each day|daily)\b", Every(1, Day)),
            (r"\b(?:every (?:other|second) week|every fortnight|fortnightly|bi-?weekly)\b", Every(2, Week)),
            (r"\b(?:(?:every|each) week|weekly on)\b", Every(1, Week)),
            (r"\b(?:every other month)\b", Every(2, Month)),
            (r"\b(?:(?:of )?(?:every|each) month|monthly on)\b", Every(1, Month)),
            (r"\b(?:(?:of )?(?:every|each) year|yearly|annually)\b", Every(1, Year)),
            (r"\bevery {n} days\b", Every(0, Day)),
            (r"\bevery {n} weeks\b", Every(0, Week)),
            (r"\bevery {n} months\b", Every(0, Month)),
            (r"\bevery {n} years\b", Every(0, Year)),
            (r"\b{d},? (?:of )?next week\b", OfWeek(1)),
            (r"\bnext week(?:'s)?,? (?:on )?{d}\b", OfWeek(1)),
            (r"\bnext {d}\b", OfWeek(1)),
            (r"\b{d},? (?:of )?this week\b", OfWeek(0)),
            (r"\bthis week(?:'s)?,? (?:on )?{d}\b", OfWeek(0)),
            (r"\b{d},? (?:of )?last week\b|\blast week(?:'s)?,? (?:on )?{d}\b|\blast {d}\b", Skip),
            (r"\b(?:this |coming )?{d}\b", Coming),
            (r"\bday after tomorrow\b", Plus(2)),
            (r"\b(?:tomorrow|tmrw?)\b", Plus(1)),
            (r"\b(?:today|tonight|this (?:morning|afternoon|evening))\b", Plus(0)),
            (r"\b(?:in|within) {n} days?\b", In(1)),
            (r"\b{n} days? (?:later|from now|from today)\b", In(1)),
            (r"\b(?:in|within) {n} weeks?\b", In(7)),
            (r"\b{n} weeks? (?:later|from now|from today)\b", In(7)),
            (r"\b(?:in|within) {n} months?\b", InMonths),
            (r"\b{n} months? (?:later|from now|from today)\b", InMonths),
            (r"\b(?:(?:on|by|until|till|before|from|every|each) (?:the )?|the )(\d{1,2})(?:st|nd|rd|th)\b", DayNo),
            (r"\ball[- ]day\b", AllDay),
        ],
    },
    Lang {
        id: "ja",
        days: ["月曜日?", "火曜日?", "水曜日?", "木曜日?", "金曜日?", "土曜日?", "日曜日?"],
        short: NONE,
        numbers: HAN,
        rules: &[
            (r"第\s*[1-5一二三四五]\s*(?:週の?)?\s*{d}", Skip),
            (r"隔週の?\s*({s}(?:\s*[,・、/~と-]?\s*{s})*)(?:曜日?()|([^一-龥]|$))", Short(2)),
            (r"毎週の?\s*({s}(?:\s*[,・、/~と-]?\s*{s})*)(?:曜日?()|([^一-龥]|$))", Short(1)),
            (r"({s})\s*~\s*({s})(?:曜日?()|([^一-龥]|$))", Span),
            (r"毎週末", Set(WEEKEND)),
            (r"平日", Set(WORKDAYS)),
            (r"毎日", Every(1, Day)),
            (r"隔週", Every(2, Week)),
            (r"毎週", Every(1, Week)),
            (r"毎月", Every(1, Month)),
            (r"毎年", Every(1, Year)),
            (r"{n}\s*日(?:ごと|毎|おき)に?", Every(0, Day)),
            (r"{n}\s*週間?(?:ごと|毎|おき)に?", Every(0, Week)),
            (r"{n}\s*[かヶヵカケ]月(?:ごと|毎|おき)に?", Every(0, Month)),
            (r"再来週の?\s*{d}", OfWeek(2)),
            (r"来週の?\s*{d}", OfWeek(1)),
            (r"今週の?\s*{d}", OfWeek(0)),
            (r"(?:先週の?\s*|前の|この前の){d}", Skip),
            (r"次の{d}", After),
            (r"(?:今度の)?{d}", Coming),
            (r"明々後日|しあさって", Plus(3)),
            (r"明後日|あさって", Plus(2)),
            (r"明日|あした|明朝|明晩", Plus(1)),
            (r"今日|本日|きょう|今晩|今夜", Plus(0)),
            (r"{n}\s*日(?:後|以内)", In(1)),
            (r"{n}\s*週間?(?:後|以内)", In(7)),
            (r"{n}\s*[かヶヵカケ]月(?:後|以内)", InMonths),
            (r"\d{1,2}\s*(?:日|週間?)前", Skip),
            (r"来月の?\s*(\d{1,2})\s*日", DayOf(1)),
            (r"今月の?\s*(\d{1,2})\s*日", DayOf(0)),
            (r"(\d{1,2})\s*日", DayNo),
            (r"終日", AllDay),
        ],
    },
    Lang {
        id: "zh-Hans",
        days: ["一", "二", "三", "四", "五", "六", "日|天"],
        short: NONE,
        numbers: HAN,
        rules: &[
            (r"[一二两三四五六七八九十\d]\s*[周週][一二两三][次回]", Skip),
            (r"第\s*[1-5一二三四五]\s*个?(?:周|週|星期|礼拜){d}", Skip),
            (r"(?:隔|每两个?|每2个?)(?:周|週|星期|礼拜)的?\s*(?:周|星期|礼拜)?({s}(?:\s*[,、/~至到和与-]?\s*(?:周|星期|礼拜)?{s})*)([^起次个点時时语本常程]|$)", Short(2)),
            (r"每个?(?:周|週|星期|礼拜)\s*({s}(?:\s*[,、/~至到和与-]?\s*(?:周|星期|礼拜)?{s})*)([^起次个点時时语本常程]|$)", Short(1)),
            (r"每个?周末", Set(WEEKEND)),
            (r"工作日", Set(WORKDAYS)),
            (r"每隔一天|每两天", Every(2, Day)),
            (r"每天|每日|天天", Every(1, Day)),
            (r"(?:隔|每隔一个?|每两个?)(?:周|週|星期|礼拜)的?", Every(2, Week)),
            (r"每个?(?:周|週|星期|礼拜)", Every(1, Week)),
            (r"每个?月的?", Every(1, Month)),
            (r"每年的?", Every(1, Year)),
            (r"每{n}天", Every(0, Day)),
            (r"每{n}个?(?:周|週|星期|礼拜)的?", Every(0, Week)),
            (r"每{n}个月的?", Every(0, Month)),
            (r"下下个?(?:周|週|星期|礼拜){d}", OfWeek(2)),
            (r"下个?(?:周|週|星期|礼拜){d}", OfWeek(1)),
            (r"(?:本|这个?)(?:周|週|星期|礼拜){d}", OfWeek(0)),
            (r"上个?(?:周|週|星期|礼拜){d}", Skip),
            (r"(?:周|週|星期|礼拜){d}", Coming),
            (r"大[后後]天", Plus(3)),
            (r"[后後]天", Plus(2)),
            (r"明天|明日|明早|明晚", Plus(1)),
            (r"今天|今日|今早|今晚", Plus(0)),
            (r"{n}\s*[天日](?:之[后後内]|以[后後内]|[后後内])", In(1)),
            (r"{n}\s*个?(?:周|週|星期|礼拜)(?:之[后後内]|以[后後内]|[后後内])", In(7)),
            (r"{n}\s*个?月(?:之[后後内]|以[后後内]|[后後内])", InMonths),
            (r"\d{1,2}\s*(?:天|个?(?:周|星期|礼拜))(?:之|以)?前", Skip),
            (r"下个?月\s*(\d{1,2})\s*[日号]", DayOf(1)),
            (r"(?:本|这个?)月\s*(\d{1,2})\s*[日号]", DayOf(0)),
            (r"(\d{1,2})\s*[日号]", DayNo),
            (r"全天", AllDay),
        ],
    },
    Lang {
        id: "ko",
        days: ["월(?:요일|욜)", "화(?:요일|욜)", "수(?:요일|욜)", "목(?:요일|욜)", "금(?:요일|욜)", "토(?:요일|욜)", "일(?:요일|욜)"],
        short: NONE,
        numbers: &[
            ("하루", 1), ("이틀", 2), ("사흘", 3), ("나흘", 4), ("닷새", 5), ("엿새", 6), ("이레", 7), ("여드레", 8), ("아흐레", 9), ("열흘", 10), ("보름", 15), ("한", 1), ("두", 2),
            ("세", 3), ("네", 4), ("다섯", 5), ("여섯", 6), ("일곱", 7), ("여덟", 8), ("아홉", 9), ("열", 10),
        ],
        rules: &[
            (r"(?:첫|첫째|둘째|셋째|넷째|다섯째|마지막|[1-5]\s*째)\s*(?:주\s*)?{d}", Skip),
            (r"(?:격주(?:로|마다)?|2\s*주\s*마다)\s*({s}(?:\s*(?:[,·・/&~-]|와|과|및)?\s*{s})*)(?:요일)?(?:마다|에)?([^가-힣]|$)", Short(2)),
            (r"매주\s*({s}(?:\s*(?:[,·・/&~-]|와|과|및)?\s*{s})*)(?:요일)?(?:마다|에)?([^가-힣]|$)", Short(1)),
            (r"({s})\s*~\s*({s})(?:요일)?([^가-힣]|$)", Span),
            (r"{d}\s*마다", Each(1)),
            (r"매주\s*주말(?:마다)?|주말마다", Set(WEEKEND)),
            (r"(?:매주\s*)?평일(?:마다)?", Set(WORKDAYS)),
            (r"매일(?:마다)?|날마다", Every(1, Day)),
            (r"격주(?:로|마다)?", Every(2, Week)),
            (r"매주(?:마다)?", Every(1, Week)),
            (r"매[월달](?:마다)?", Every(1, Month)),
            (r"매년(?:마다)?|해마다", Every(1, Year)),
            (r"격일(?:로|마다)?", Every(2, Day)),
            (r"{n}\s*일\s*(?:마다|간격으로)", Every(0, Day)),
            (r"{n}\s*주\s*(?:마다|간격으로)", Every(0, Week)),
            (r"{n}\s*(?:개월|달)\s*(?:마다|간격으로)", Every(0, Month)),
            (r"{n}\s*년\s*마다", Every(0, Year)),
            (r"다다음\s*주\s*{d}", OfWeek(2)),
            (r"(?:다음\s*주|담\s*주|내주|차주)\s*{d}", OfWeek(1)),
            (r"(?:이번\s*주|요번\s*주|금주)\s*{d}", OfWeek(0)),
            (r"(?:지난|저번)\s*주?\s*{d}", Skip),
            (r"다음\s*{d}", After),
            (r"(?:(?:오는|돌아오는|이번)\s*)?{d}", Coming),
            (r"글피", Plus(3)),
            (r"내일\s*모레|낼모레|모레", Plus(2)),
            (r"내일|명일|익일", Plus(1)),
            (r"오늘|금일", Plus(0)),
            (r"일주일\s*(?:뒤|후|이내|안에)", Plus(7)),
            (r"{n}\s*일\s*(?:뒤|후|이내|안에)", In(1)),
            (r"(하루|이틀|사흘|나흘|닷새|엿새|이레|여드레|아흐레|열흘|보름)\s*(?:뒤|후|이내|안에)", In(1)),
            (r"{n}\s*주일?\s*(?:뒤|후|이내|안에)", In(7)),
            (r"{n}\s*(?:달|개월)\s*(?:뒤|후|이내|안에)", InMonths),
            (r"\d{1,3}\s*(?:일|주일?|달|개월)\s*전", Skip),
            (r"다음\s*달\s*(\d{1,2})\s*일", DayOf(1)),
            (r"(?:이번\s*달|이달)\s*(\d{1,2})\s*일", DayOf(0)),
            (r"(\d{1,2})\s*일", DayNo),
            (r"하루\s*종일|종일", AllDay),
        ],
    },
    Lang {
        id: "es",
        days: ["lunes", "martes", "miercoles", "jueves", "viernes", "sabados?", "domingos?"],
        short: NONE,
        numbers: &[
            ("una?", 1), ("dos", 2), ("tres", 3), ("cuatro", 4), ("cinco", 5), ("seis", 6), ("siete", 7), ("ocho", 8), ("nueve", 9), ("diez", 10), ("quince", 15),
        ],
        rules: &[
            (r"\b(?:primer|segundo|tercer|cuarto|ultimo) {d} (?:de|del)\b", Skip),
            (r"\bde lunes a viernes\b|\bentre semana\b|\b(?:los )?dias laborables\b", Set(WORKDAYS)),
            (r"\b(?:todos )?los fines de semana\b|\bcada fin de semana\b", Set(WEEKEND)),
            (r"\bun {d} si y otro no\b|\bun {d} de cada dos\b", Each(2)),
            (r"\b(?:cada|(?:todos )?los) {d}\b", Each(1)),
            (r"\b(?:cada dos dias|un dia si y otro no)\b", Every(2, Day)),
            (r"\b(?:todos los dias|cada dia|a diario|diariamente)\b", Every(1, Day)),
            (r"\b(?:cada dos semanas|cada quince dias|quincenalmente)\b", Every(2, Week)),
            (r"\b(?:cada semana|todas las semanas|semanalmente)\b", Every(1, Week)),
            (r"\b(?:(?:de )?cada mes|todos los meses|mensualmente)\b", Every(1, Month)),
            (r"\b(?:(?:de )?cada ano|todos los anos|anualmente)\b", Every(1, Year)),
            (r"\bcada {n} dias\b", Every(0, Day)),
            (r"\bcada {n} semanas\b", Every(0, Week)),
            (r"\bcada {n} meses\b", Every(0, Month)),
            (r"\bcada {n} anos\b", Every(0, Year)),
            (r"\b{d},? (?:de )?(?:la )?(?:proxima semana|semana (?:que viene|proxima|siguiente))\b", OfWeek(1)),
            (r"\b(?:proxima semana|semana (?:que viene|proxima|siguiente)),? (?:el )?{d}\b", OfWeek(1)),
            (r"\b{d},? (?:de )?esta semana\b", OfWeek(0)),
            (r"\besta semana,? (?:el )?{d}\b", OfWeek(0)),
            (r"\b{d},? (?:(?:de )?la semana pasada|pasado)\b", Skip),
            (r"\bproximo {d}\b|\b{d} (?:que viene|proximo)\b", After),
            (r"\b(?:este )?{d}\b", Coming),
            (r"\bpasado manana\b", Plus(2)),
            (r"\besta (?:manana|tarde|noche)\b", Plus(0)),
            (r"\b(?:por|de|en|a) la manana\b", Skip),
            (r"\bmanana\b", Plus(1)),
            (r"\bhoy\b", Plus(0)),
            (r"\b(?:en|dentro de) {n} dias?\b", In(1)),
            (r"\b{n} dias? (?:despues|mas tarde)\b", In(1)),
            (r"\b(?:en|dentro de) {n} semanas?\b", In(7)),
            (r"\b{n} semanas? (?:despues|mas tarde)\b", In(7)),
            (r"\b(?:en|dentro de) {n} mes(?:es)?\b", InMonths),
            (r"\bdia (\d{1,2})\b", DayNo),
            (r"\bel (\d{1,2})\b", OwnDayNo),
            (r"\btodo el dia\b", AllDay),
        ],
    },
    Lang {
        id: "fr",
        days: ["lundis?", "mardis?", "mercredis?", "jeudis?", "vendredis?", "samedis?", "dimanches?"],
        short: NONE,
        numbers: &[
            ("une?", 1), ("deux", 2), ("trois", 3), ("quatre", 4), ("cinq", 5), ("six", 6), ("sept", 7), ("huit", 8), ("neuf", 9), ("dix", 10), ("quinze", 15),
        ],
        rules: &[
            (r"\b(?:premier|deuxieme|troisieme|quatrieme|dernier|2e|3e|4e) {d} (?:du|de)\b", Skip),
            (r"\b(?:en semaine|(?:tous )?les jours (?:ouvres|ouvrables))\b", Set(WORKDAYS)),
            (r"\b(?:tous les|chaque) week[- ]?ends?\b", Set(WEEKEND)),
            (r"\bun {d} sur deux\b", Each(2)),
            (r"\b(?:tous les|chaque|les) {d}\b", Each(1)),
            (r"\b(?:tous les deux jours|un jour sur deux)\b", Every(2, Day)),
            (r"\b(?:tous les jours|chaque jour|quotidiennement)\b", Every(1, Day)),
            (r"\b(?:toutes les deux semaines|une semaine sur deux|tous les quinze jours)\b", Every(2, Week)),
            (r"\b(?:chaque semaine|toutes les semaines)\b", Every(1, Week)),
            (r"\b(?:(?:de )?chaque mois|tous les mois)\b", Every(1, Month)),
            (r"\b(?:(?:de )?chaque annee|tous les ans|toutes les annees)\b", Every(1, Year)),
            (r"\btous les {n} jours\b", Every(0, Day)),
            (r"\btoutes les {n} semaines\b", Every(0, Week)),
            (r"\btous les {n} mois\b", Every(0, Month)),
            (r"\btous les {n} ans\b", Every(0, Year)),
            (r"\b{d},? (?:de )?(?:la )?semaine prochaine\b", OfWeek(1)),
            (r"\bsemaine prochaine,? (?:le )?{d}\b", OfWeek(1)),
            (r"\b{d},? (?:de )?cette semaine\b", OfWeek(0)),
            (r"\bcette semaine,? (?:le )?{d}\b", OfWeek(0)),
            (r"\b{d},? (?:(?:de )?(?:la )?semaine derniere|dernier)\b", Skip),
            (r"\b{d} (?:prochain|qui vient)\b", After),
            (r"\b(?:ce )?{d}\b", Coming),
            (r"\bapres[- ]demain\b", Plus(2)),
            (r"\bdemain\b", Plus(1)),
            (r"\baujourd'? ?hui\b|\bce (?:soir|matin)\b|\bcet apres[- ]midi\b", Plus(0)),
            (r"\b(?:dans|d'ici|sous) {n} jours?\b", In(1)),
            (r"\b{n} jours? (?:plus tard|apres)\b", In(1)),
            (r"\b(?:dans|d'ici|sous) {n} semaines?\b", In(7)),
            (r"\b{n} semaines? (?:plus tard|apres)\b", In(7)),
            (r"\b(?:dans|d'ici) {n} mois\b", InMonths),
            (r"\ble (\d{1,2})\b", OwnDayNo),
            (r"\btoute la journee\b", AllDay),
        ],
    },
    Lang {
        id: "pt-BR",
        days: ["segundas?[- ]feiras?", "tercas?[- ]feiras?", "quartas?[- ]feiras?", "quintas?[- ]feiras?", "sextas?[- ]feiras?", "sabados?", "domingos?"],
        short: ["segundas?", "tercas?", "quartas?", "quintas?", "sextas?", "", ""],
        numbers: &[
            ("uma?", 1), ("dois|duas", 2), ("tres", 3), ("quatro", 4), ("cinco", 5), ("seis", 6), ("sete", 7), ("oito", 8), ("nove", 9), ("dez", 10), ("quinze", 15),
        ],
        rules: &[
            (r"\b(?:primeir[ao]|segund[ao]|terceir[ao]|ultim[ao]) {d} d[eo]\b", Skip),
            (r"\bde segunda(?:[- ]feira)? a sexta(?:[- ]feira)?\b|\b(?:nos |em )?dias uteis\b", Set(WORKDAYS)),
            (r"\b(?:todos os|nos) fins de semana\b|\btodo fim de semana\b", Set(WEEKEND)),
            (r"\b{d} sim,? {d} nao\b", Each(2)),
            (r"\b(?:cada|todos os|todas as|tod[oa]|aos|as|nos|nas) {d}\b", Each(1)),
            (r"\bdia (\d{1,2})\b", DayNo),
            (r"\b(?:dia sim,? dia nao|a cada dois dias)\b", Every(2, Day)),
            (r"\b(?:todos os dias|todo dia|diariamente)\b", Every(1, Day)),
            (r"\b(?:(?:a )?cada duas semanas|semana sim,? semana nao|quinzenalmente|a cada quinze dias)\b", Every(2, Week)),
            (r"\b(?:toda semana|todas as semanas|semanalmente)\b", Every(1, Week)),
            (r"\b(?:(?:de )?(?:cada|todo) mes|todos os meses|mensalmente)\b", Every(1, Month)),
            (r"\b(?:(?:de )?(?:cada|todo) ano|todos os anos|anualmente)\b", Every(1, Year)),
            (r"\b(?:a )?cada {n} dias\b", Every(0, Day)),
            (r"\b(?:a )?cada {n} semanas\b", Every(0, Week)),
            (r"\b(?:a )?cada {n} meses\b", Every(0, Month)),
            (r"\b(?:a )?cada {n} anos\b", Every(0, Year)),
            (r"\b{d},? (?:d?n?a )?(?:proxima semana|semana (?:que vem|seguinte))\b", OfWeek(1)),
            (r"\b(?:proxima semana|semana (?:que vem|seguinte)),? (?:na )?{d}\b", OfWeek(1)),
            (r"\b{d},? [dn]?es[st]a semana\b", OfWeek(0)),
            (r"\b(?:n?esta|n?essa) semana,? (?:na )?{d}\b", OfWeek(0)),
            (r"\b{d},? (?:(?:d?n?a )?semana passada|passad[ao])\b", Skip),
            (r"\bproxim[ao] {d}\b|\b{d} (?:que vem|proxim[ao])\b", After),
            (r"\b(?:segunda|terca|quarta|quinta|sexta) (?:via|vez|parte|etapa|fase|dose|turma)\b", Skip),
            (r"\b(?:n?es[st][ae] )?{d}\b", Coming),
            (r"\bdepois de amanha\b", Plus(2)),
            (r"\bamanha\b", Plus(1)),
            (r"\bhoje(?: a (?:tarde|noite))?\b", Plus(0)),
            (r"\b(?:em|daqui a|dentro de) {n} dias?\b", In(1)),
            (r"\b{n} dias? (?:depois|mais tarde)\b", In(1)),
            (r"\b(?:em|daqui a|dentro de) {n} semanas?\b", In(7)),
            (r"\b{n} semanas? (?:depois|mais tarde)\b", In(7)),
            (r"\b(?:em|daqui a|dentro de) {n} mes(?:es)?\b", InMonths),
            (r"\b(?:o dia todo|dia inteiro)\b", AllDay),
        ],
    },
];

/// English, Spanish, French and Portuguese names. The short ones are read only in the app's own language.
const MONTHS: [(&str, [&str; 12], [&str; 12]); 4] = [
    (
        "en",
        ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"],
        ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sept?", "oct", "nov", "dec"],
    ),
    (
        "es",
        ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "sep?tiembre", "octubre", "noviembre", "diciembre"],
        ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept?", "oct", "nov", "dic"],
    ),
    (
        "fr",
        ["janvier", "fevrier", "mars", "avril", "mai", "juin", "juillet", "aout", "septembre", "octobre", "novembre", "decembre"],
        ["janv?", "fevr?", "mars", "avr", "mai", "juin", "juil", "aout", "sept?", "oct", "nov", "dec"],
    ),
    (
        "pt-BR",
        ["janeiro", "fevereiro", "marco", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"],
        ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"],
    ),
];

struct Reader {
    id: &'static str,
    own: bool,
    rules: Vec<(Regex, Rule)>,
    /// Day before the month's name, and after it.
    months: Option<(Regex, Regex)>,
}

fn reader(l: &Lang, own: bool) -> Reader {
    let either = |a: &str, b: &str| if own && !b.is_empty() { format!("({a}|{b})") } else { format!("({a})") };
    let days: Vec<String> = l.days.iter().zip(l.short).map(|(a, b)| either(a, b)).collect();
    let day = format!("(?:{})", days.join("|"));
    let number = format!(r"(\d{{1,3}}|{})", l.numbers.iter().map(|(w, _)| *w).collect::<Vec<_>>().join("|"));
    let letters = match l.id {
        "ja" => "[月火水木金土日]",
        "zh-Hans" => "[一二三四五六日天]",
        _ => "[월화수목금토일]",
    };
    let rules = l.rules.iter().map(|(p, r)| (regex(&p.replace("{d}", &day).replace("{n}", &number).replace("{s}", letters)), *r)).collect();
    let months = MONTHS.iter().find(|m| m.0 == l.id).map(|(_, long, short)| {
        let names = long.iter().zip(short).map(|(a, b)| either(a, b)).collect::<Vec<_>>().join("|");
        (
            regex(&format!(r"\b(\d{{1,2}})(?:st|nd|rd|th|er|o|º)?,?\s*(?:de |of )?(?:{names})\b\.?(?:,?\s*(?:del? )?(\d{{4}})\b)?")),
            regex(&format!(r"\b(?:{names})\b\.?\s*(\d{{1,2}})(?:st|nd|rd|th)?\b(?:,?\s*(\d{{4}})\b)?")),
        )
    });
    Reader { id: l.id, own, rules, months }
}

fn regex(p: &str) -> Regex {
    Regex::new(p).unwrap_or_else(|e| panic!("{p}: {e}"))
}

macro_rules! patterns {
    ($($(#[$doc:meta])* $name:ident = $p:expr;)*) => { $($(#[$doc])* static $name: LazyLock<Regex> = LazyLock::new(|| regex(&$p.to_string()));)* };
}

static READERS: LazyLock<Vec<Reader>> = LazyLock::new(|| TABLE.iter().flat_map(|l| [reader(l, true), reader(l, false)]).collect());

const PRE: &str = "오전|아침|새벽|오후|저녁|한밤|밤|한낮|낮|점심|午前|早朝|朝|未明|午後|夕方|深夜|夜中|夜|晩|昼|上午|早上|早晨|清晨|凌晨|中午|下午|傍晚|晚上|夜里|晚|早|[ap]\\.?m\\b\\.?";
const POST: &str =
    r"in the (?:morning|afternoon|evening)|at night|(?:de|por) la (?:manana|tarde|noche|madrugada)|du (?:matin|soir)|de l'apres-midi|da (?:manha|tarde|noite|madrugada)";
const HALF: &str = "y media|et demie|e meia|y cuarto|et quart";
const CONN: &str = "부터|에서|から|~|-|到|至|to|through|thru|until|till|al?|au|as|jusqu'au|jusqu'a|hasta|ate";
const HOUR: &str = "열한|열두|한|두|세|네|다섯|여섯|일곱|여덟|아홉|열|二?十[一二三四]?|[一二两三四五六七八九]";

patterns! {
    LINK = r"https?://\S+|www\.\S+|\S+@\S+\.\S+";
    YEAR_FIRST = r"(\d{4})\s*(?:[-./]|[年년])\s*(\d{1,2})\s*(?:[-./]|[月월])\s*(\d{1,2})(?:\s*[日일号號])?";
    YEAR_LAST = r"(\d{1,2})[-./](\d{1,2})[-./](\d{4})";
    SHORT_YEAR = r"(\d{1,2})([/.])\s?(\d{1,2})([/.])\s?(\d{1,2})";
    HAN_DAY = r"(내년\s*|来年の?|明年)?(\d{1,2}|十[一二]?|[一二三四五六七八九])\s*[月월]\s*(\d{1,2}|[二三]?十[一二三四五六七八九]?|[一二三四五六七八九])\s*[日일号號]";
    SLASH = r"(\d{1,2})/(\d{1,2})";
    DOT = r"(\d{1,2})\.\s?(\d{1,2})\.?";
    NIGHTS = r"(\d{1,2})\s*[박泊](?:\s*\d{1,2}\s*[일日])?";
    IN_BRACKETS = r"^\s*[(\[]\s*(?:[월화수목금토일月火水木金土日一二三四五六天]|[周週][一二三四五六日天]|星期[一二三四五六日天]|[月火水木金土日]曜日?|[월화수목금토일]요일|(?:mon|tue|wed|thu|fri|sat|sun|lun|mar|mie|jue|vie|sab|dom|mer|jeu|ven|sam|dim|seg|ter|qua|qui|sex)[a-z-]*\.?)\s*[)\]]";
    /// What makes `1/2` an amount and not a day.
    AMOUNT = r"^\s*(?:잔|컵|개|인분|스푼|큰술|작은술|쪽|장|판|정도|크기|지점|이상|이하|확률|분기|점|배|价|杯|个|份|勺|カップ|個|人前|枚|の確率|%|cups?\b|tsp|tbsp|teaspoons?|tablespoons?|inch|price|off\b|of\b|tasses?\b|tazas?\b|xicaras?\b|cucharad|colher|page|kg|lb|oz|ml|l\b|g\b)";
    NO_DAY = r"^\s*(?:간|째|동안|연속|이상|이하|치|짜리|정도|만에|차|분|내내|\d+\s*[회번식알]|間|目|分|連続|中|楼|线|门|厅|桌|馆|院|房|%|:|/|h\b|heures?\b|horas?\b|[.,]\d|euros?\b|por ciento|personas?\b|personnes?\b|pessoas?\b|(?:floor|grade|street|st|avenue|ave|time|place|anniversary|birthday|edition|century|quarter|draft|round)\b)";
    CJK_TIME = format!(r"(?:({PRE})(?:의|の|的)?\s*)?(\d{{1,2}}|{HOUR})\s*(?:시|時|时|点|點)(?:\s*(\d{{1,2}}|[二三四五]?十[一二三四五六七八九]?|[一二三四五六七八九])\s*[분分]|\s*(반|半)|([一三])刻|(\d{{2}}))?(?:钟|整|\s*정각|ちょうど)?");
    NO_TIME = r"^(?:간|間|间|리즈|스템|점|建议|意见|内容|要求|原因|注意|儿)";
    COLON = format!(r"(?:({PRE})\s*)?(\d{{1,2}}):(\d{{2}})(?::\d{{2}})?(?:\s*([ap])\.?m\b\.?|\s+({POST}))?(?:\s*h(?:rs?)?\b)?");
    AM_PM = r"\b(\d{1,2})(?:[:.](\d{2}))?\s?([ap])\.?\s?m\b\.?";
    H = format!(r"(\d{{1,2}})\s?h(?:\s?(\d{{2}}))?(?:min|mn)?\b(?:\s+({POST}))?");
    HOURS = format!(r"\b(?:a|des|vers|de|jusqu'a|a las?|las|as)\s+(\d{{1,2}})\s*(?:heures?|horas?)\b(?:\s+({HALF}|\d{{2}}))?(?:\s+({POST}))?");
    NUMBER_POST = format!(r"\b(\d{{1,2}})(?:\s+({HALF}))?\s+({POST})");
    AT = format!(r"\b(at|a las?|las|as)\s+(\d{{1,2}})(?:\s+({HALF}))?\b");
    CLOCK = r"\b(?:at )?(half past |quarter past )?(\d{1,2})( o'clock)?\b";
    NOON = r"정오|正午|\b(?:12 )?noon\b|\bmidday\b|\bmediodia\b|\bmidi\b|\bmeio[- ]dia\b";
    MIDNIGHT = r"자정|午夜|真夜中|\bmidnight\b|\bmedianoche\b|\bminuit\b|\bmeia[- ]noite\b";
    LOOSE = r"오전|아침|새벽|오후|저녁|밤|점심|午前|朝|午後|夕方|夜|晩|上午|早|下午|晚|\bmorning\b|\bafternoon\b|\bevening\b|\b(?:to)?night\b|\b(?:(?:por|en) la|esta) (?:manana|tarde|noche)\b|\bmatin\b|\bsoir\b|\bapres[- ]midi\b|\b(?:de |a )?manha\b|\b(?:[ad]|de|esta|essa) (?:tarde|noite)\b";
    LENGTH = r"^\s*(?:부터|から|开始|,|\(|for|durante|pendant|por|x)?\s*(\d{1,2}(?:\.5)?|한|두|세|네|两|一|二|三|an?|one|two|three|una|dos|tres|une|deux|trois|uma|duas)\s*(시간|時間|个?小时|(?:hours?|hrs?|horas?|heures?)\b)(?:\s*(반|半|(\d{1,2})\s*(?:분|分)))?(?:\s*(?:동안|間|钟))?";
    LENGTH_MINUTES = r"^\s*(?:부터|から|开始|,|\(|for|durante|pendant|por|x)?\s*(\d{1,3})\s*(?:분간|분\s*동안|分間|分钟|(?:minutes?|mins?|minutos?)\b)";
    /// `10` in `10 au 12 janvier`, before the day that names the month.
    NUMBER_BEFORE = format!(r"(\d{{1,2}})(?:st|nd|rd|th|er|o|º)?\s*(?:{CONN})\s*$");
    NUMBER_AFTER = format!(r"^\s*(?:{CONN})\s*(?:the |el |le |dia )?(?:(\d{{1,2}})[./-])?(\d{{1,2}})(?:st|nd|rd|th|일|日|号)?");
    HOUR_BEFORE = format!(r"(?:({PRE})\s*)?(\d{{1,2}})(?::(\d{{2}}))?\s*(?:{CONN})\s*$");
    RANGE = format!(r"^\s*(?:{CONN})\s*(?:the |el |la |le |o |a |dia )?\s*$");
    ALSO = r"^\s*(?:[,·・、/&]|and|y|et|e|와|과|및|랑|하고|と|和)?\s*(?:on |el |le |los |les |as |a |aos )?\s*$";
    BESIDE = r"^[\s,(]*(?:the |el |le |o |dia |de )?$";
    BETWEEN = r"^[\s,]*(?:at|a|a las?|las|as|de|em)?\s*$";
    CSV_GAP = r"^[,;\t]$";
    EACH_BEFORE = r"(?:^|\s)((?:every|each|cada|chaque|tod[oa](?: dia)?)\s+(?:the |el |le )?)$";
    UNTIL_AFTER = r"^\s*(?:까지|まで|之前|以前|前|截止|为止)";
    UNTIL_BEFORE = r"(?:\b(?:by|until|till|before|hasta|ate|antes de|avant|jusqu'au|jusqu'a|d'ici|antes d[oa])\s+(?:the\s+|el\s+|la\s+|le\s+|o\s+|a\s+|dia\s+)*|\bantes del\s+|截止到?|~\s*)$";
    LEAD = r"(?:^|[\s,(\[:;|])((?:on|at|by|from|until|till|before|due|due on|due by|starting|beginning|since|the|el|los|la|las|al|del|de|desde|hasta|para|antes|en|a|le|les|du|au|des|pour|avant|jusqu'au|jusqu'a|d'ici|partir|vers|no|na|nos|nas|em|dia|ate|das|as|aos|o)\s+)$";
    LEAD_HAN = r"(截止到?|从|于|在|自)$";
    TRAIL = r"^(까지|부터|이후로?|이전|전까지|쯤|경|마다|までの|までに|まで|から|以降|頃|ごろ|より|之前|以前|截止|为止|左右|开始|\s+(?:onwards?|sharp|en punto|pile|em ponto)\b)";
    TRAIL_KO = r"^(?:에는|에|은|는|엔|의|날|중|안에)([^가-힣]|$)";
    TRAIL_JA = r"^(?:には|に|は|の|で)([^ぁ-ん]|$)";
    TRAIL_ZH = r"^[前起的]([^往床]|$)";
    EMPTY = r#"[(\[{「『【<"“（]\s*[,·~:;/\-\s]*[)\]}」』】>"”）]"#;
    REPEATED = r"([,;|/、\t])(?:\s*[,;|、\t])+";
    LOOSE_POINT = r"\s+([,.;:!?、。])";
    BULLET = r"^(?:#+|\d{1,2}[.)])\s+";
}

/// Small letters without accents, and where each byte came from in the text.
struct Low {
    text: String,
    from: Vec<usize>,
}

fn fold(text: &str) -> Low {
    let one = |c: char| match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        '’' | '‘' => '\'',
        '\u{3000}' | '\u{a0}' | '\u{202f}' | '\u{2000}'..='\u{200b}' => ' ',
        '〜' | '∼' => '~',
        '‐'..='―' | '−' => '-',
        '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        _ => c,
    };
    let mut low = Low { text: String::with_capacity(text.len()), from: Vec::with_capacity(text.len() + 1) };
    for (i, c) in text.char_indices().filter(|(_, c)| !('\u{300}'..='\u{36f}').contains(c)) {
        let c = one(one(c).to_lowercase().next().unwrap_or(c));
        low.text.push(c);
        low.from.resize(low.text.len(), i);
    }
    low.from.push(text.len());
    low
}

fn hangul(c: char) -> bool {
    ('가'..='힣').contains(&c)
}

fn month_first(lang: &str) -> bool {
    !["es", "fr", "pt-BR"].contains(&lang)
}

#[derive(Debug, Clone, PartialEq)]
enum What {
    /// Written with its year, or counted from today. Empty when there is no such day.
    Full(Option<NaiveDate>),
    Counted(NaiveDate),
    MonthDay(u32, u32),
    DayNo(u32),
    /// 1 is Monday.
    Weekday(i64),
    /// Weekdays that come round every so many weeks.
    Days(Vec<i64>, i64),
    Every(i64, Unit),
    Nights(i64),
    AllDay,
    Skip,
}
use What::{Counted, Full, MonthDay, Nights, Weekday};

#[derive(Debug, Clone)]
struct Mark {
    at: Range<usize>,
    what: What,
    /// The day number comes first and the month's name after it.
    day_first: bool,
}

impl Mark {
    /// How well it pins a day down; 0 is not a day.
    fn rank(&self) -> u8 {
        match self.what {
            Full(_) | MonthDay(..) => 4,
            Counted(_) => 3,
            What::DayNo(_) => 2,
            Weekday(_) => 1,
            _ => 0,
        }
    }
}

fn num(c: &Captures, i: usize) -> u32 {
    c.get(i).map_or(0, |m| digits(m.as_str()))
}

/// `12`, `十二`, `열두`; 0 when it is none.
fn digits(s: &str) -> u32 {
    if let Ok(n) = s.parse() {
        return n;
    }
    const KO: [&str; 12] = ["한", "두", "세", "네", "다섯", "여섯", "일곱", "여덟", "아홉", "열", "열한", "열두"];
    if let Some(i) = KO.iter().position(|w| *w == s) {
        return i as u32 + 1;
    }
    let one = |s: &str| HAN.iter().find(|(w, _)| *w == s).map_or(0, |(_, n)| *n as u32);
    match s.split_once('十') {
        Some((tens, ones)) => (if tens.is_empty() { 1 } else { one(tens) }) * 10 + one(ones),
        None => one(s),
    }
}

/// Whether the word is one of the small pattern `w`, which is made of `|` and `x?` only.
fn whole(w: &str, word: &str) -> bool {
    w.split('|').any(|w| match w.strip_suffix('?') {
        Some(long) => long == word || long.char_indices().next_back().is_some_and(|(i, _)| &long[..i] == word),
        None => w == word,
    })
}

fn range(c: &Captures) -> Range<usize> {
    c.get(0).map_or(0..0, |m| m.range())
}

fn free(marks: &[Mark], at: &Range<usize>) -> bool {
    marks.iter().all(|f| at.end <= f.at.start || f.at.end <= at.start)
}

/// Not a piece of a longer number, version or path.
fn alone(low: &str, at: &Range<usize>) -> bool {
    let before = low[..at.start].chars().next_back();
    let mut after = low[at.end..].chars();
    let next = after.next();
    let part = |c: char| c.is_ascii_alphanumeric() || "/.,".contains(c);
    let glued = match before {
        Some(',' | '.') => low[..at.start - 1].ends_with(|c: char| c.is_ascii_digit()) && !low[at.clone()].contains(['/', '-']),
        Some(c) => part(c) || c == '_',
        None => false,
    };
    !glued && !next.is_some_and(|c| c.is_ascii_digit() || (c == '/' || c == '.') && after.next().is_some_and(|d| d.is_ascii_digit()))
}

fn day_range(m: u32, d: u32) -> bool {
    (1..=12).contains(&m) && (1..=31).contains(&d)
}

/// The month and the day, in the order of the language unless only the other can be.
fn order(a: u32, b: u32, lang: &str) -> Option<(u32, u32)> {
    let (first, second) = if month_first(lang) { ((a, b), (b, a)) } else { ((b, a), (a, b)) };
    [first, second].into_iter().find(|(m, d)| day_range(*m, *d))
}

/// The weekdays of `화·목` or `一至五`.
fn letters(list: &str) -> Vec<i64> {
    let mut out: Vec<i64> = vec![];
    let mut through = false;
    for c in list.chars() {
        let day = ["월月一", "화火二", "수水三", "목木四", "금金五", "토土六", "일日天"].iter().position(|s| s.contains(c));
        match day {
            Some(d) => add_day(&mut out, d as i64 + 1, std::mem::take(&mut through)),
            None => through |= "~-至到".contains(c),
        }
    }
    out
}

fn add_day(days: &mut Vec<i64>, day: i64, through: bool) {
    let mut from = if through { days.last().copied() } else { None };
    while let Some(d) = from.map(|d| d % 7 + 1).filter(|d| *d != day) {
        days.push(d);
        from = Some(d);
    }
    days.push(day);
}

fn find(low: &str, today: NaiveDate, lang: &str) -> Vec<Mark> {
    let mut out: Vec<Mark> = LINK.find_iter(low).map(|m| Mark { at: m.range(), what: What::Skip, day_first: false }).collect();
    let mut written = |re: &Regex, on: &dyn Fn(&Captures, &str) -> Option<What>| {
        for c in re.captures_iter(low) {
            let mut at = range(&c);
            if alone(low, &at) && free(&out, &at) && let Some(what) = on(&c, &low[at.end..]) {
                // 2027-01-08T14:00
                at.end += usize::from(low[at.end..].starts_with('t') && low[at.end + 1..].starts_with(|c: char| c.is_ascii_digit()));
                out.push(Mark { at, what, day_first: false });
            }
        }
    };
    let ymd = |y: u32, m: u32, d: u32| ((2000..2100).contains(&y) && day_range(m, d)).then(|| Full(NaiveDate::from_ymd_opt(y as i32, m, d)));
    written(&YEAR_FIRST, &|c, _| ymd(num(c, 1), num(c, 2), num(c, 3)));
    written(&YEAR_LAST, &|c, _| order(num(c, 1), num(c, 2), lang).and_then(|(m, d)| ymd(num(c, 3), m, d)));
    written(&SHORT_YEAR, &|c, _| {
        let (a, b, z) = (num(c, 1), num(c, 3), num(c, 5));
        let near = |y: u32| (today.year() - 1..today.year() + 10).contains(&(2000 + y as i32));
        if ["ko", "ja", "zh-Hans"].contains(&lang) {
            near(a).then(|| ymd(2000 + a, b, z)).flatten()
        } else {
            order(a, b, lang).filter(|_| near(z) && &c[2] == "/").and_then(|(m, d)| ymd(2000 + z, m, d))
        }
    });
    written(&HAN_DAY, &|c, _| {
        let (m, d) = (num(c, 2), num(c, 3));
        if c.get(1).is_some() { ymd(today.year() as u32 + 1, m, d) } else { day_range(m, d).then_some(MonthDay(m, d)) }
    });
    written(&SLASH, &|c, after| {
        let (m, d) = order(num(c, 1), num(c, 2), lang)?;
        (&c[0] != "24/7" && !AMOUNT.is_match(after)).then_some(MonthDay(m, d))
    });
    written(&DOT, &|c, after| order(num(c, 1), num(c, 2), lang).filter(|_| IN_BRACKETS.is_match(after)).map(|(m, d)| MonthDay(m, d)));
    written(&NIGHTS, &|c, _| Some(Nights(i64::from(num(c, 1)))));

    let mut order: Vec<&Reader> = READERS.iter().filter(|r| r.own && r.id == lang).collect();
    order.extend(READERS.iter().filter(|r| !r.own && r.id != lang));
    let before = out.len();
    for r in order {
        by_language(r, low, today, &mut out);
        if out.len() > before {
            break;
        }
    }
    for m in out.iter_mut().filter(|m| m.rank() > 0) {
        if let Some(b) = IN_BRACKETS.find(&low[m.at.end..]) {
            m.at.end += b.end();
        }
    }
    out.sort_by_key(|m| m.at.start);
    let mut end = 0;
    out.retain(|m| {
        let apart = m.at.start >= end;
        end = end.max(m.at.end);
        apart
    });
    out
}

fn by_language(r: &Reader, low: &str, today: NaiveDate, out: &mut Vec<Mark>) {
    if let Some((day_first, name_first)) = &r.months {
        for (re, name_at, day_at) in [(day_first, 2, 1), (name_first, 1, 13)] {
            for c in re.captures_iter(low) {
                let at = range(&c);
                let Some(m) = (0..12).find(|i| c.get(name_at + i).is_some()) else { continue };
                let (m, d) = (m as u32 + 1, num(&c, day_at));
                if day_range(m, d) && alone(low, &at) && free(out, &at) {
                    let what = if c.get(14).is_some() { Full(NaiveDate::from_ymd_opt(num(&c, 14) as i32, m, d)) } else { MonthDay(m, d) };
                    out.push(Mark { at, what, day_first: day_at == 1 });
                }
            }
        }
    }
    let numbers = TABLE.iter().find(|l| l.id == r.id).map_or(&[][..], |l| l.numbers);
    let monday = today - Duration::days(i64::from(today.weekday().num_days_from_monday()));
    let first = today.with_day(1).unwrap_or(today);
    for (re, rule) in &r.rules {
        for c in re.captures_iter(low) {
            let mut at = range(&c);
            let digit = low[at.clone()].starts_with(|c: char| c.is_ascii_digit());
            // 안내일정 holds the word for tomorrow.
            let inside = r.id == "ko" && low[at.clone()].starts_with(hangul) && low[..at.start].ends_with(hangul);
            if inside || digit && !alone(low, &at) || !free(out, &at) {
                continue;
            }
            // A pattern with alternatives holds the seven groups more than once.
            let weekday = (1..c.len()).find(|i| c.get(*i).is_some()).map_or(0, |i| (i as i64 - 1) % 7);
            let word = c.get(1).map_or("", |m| m.as_str());
            let n = word.parse().ok().or_else(|| numbers.iter().find(|(w, _)| whole(w, word)).map(|(_, n)| *n)).unwrap_or(0);
            // A plural weekday is one that comes round.
            let plural = match r.id {
                "en" => low[at.clone()].ends_with("days"),
                "es" => low[at.clone()].ends_with("os"),
                "fr" | "pt-BR" => low[at.clone()].ends_with('s'),
                _ => false,
            };
            let what = match *rule {
                Plus(n) => Counted(today + Duration::days(n)),
                In(days) => Counted(today + Duration::days(n * days)),
                InMonths => today.checked_add_months(Months::new(n as u32)).map_or(What::Skip, Counted),
                OfWeek(weeks) => Counted(monday + Duration::days(weekday + weeks * 7)),
                Coming if plural => What::Days(vec![weekday + 1], 1),
                Coming => Weekday(weekday + 1),
                After => Counted(today + Duration::days((weekday - i64::from(today.weekday().num_days_from_monday()) - 1).rem_euclid(7) + 1)),
                Each(every) => What::Days(vec![weekday + 1], every),
                DayOf(months) => Full((first + Months::new(months as u32)).with_day(n as u32)),
                OwnDayNo if !r.own => continue,
                Rule::DayNo | OwnDayNo if !(1..=31).contains(&n) || NO_DAY.is_match(&low[at.end..]) => continue,
                Rule::DayNo | OwnDayNo => What::DayNo(n as u32),
                Rule::Every(0, _) if !(1..=99).contains(&n) => What::Skip,
                Rule::Every(0, unit) => What::Every(n, unit),
                Rule::Every(n, unit) => What::Every(n, unit),
                Short(every) => {
                    // The last group is the character after the list.
                    at.end = (2..c.len()).rev().find_map(|i| c.get(i)).map_or(at.end, |m| m.start());
                    What::Days(letters(word), every)
                }
                Span => {
                    let (Some(a), Some(b)) = (c.get(1), c.get(2)) else { continue };
                    let end = (3..c.len()).rev().find_map(|i| c.get(i)).map_or(at.end, |m| m.start());
                    out.push(Mark { at: a.range(), what: Weekday(letters(a.as_str())[0]), day_first: false });
                    at = b.start()..end;
                    Weekday(letters(b.as_str())[0])
                }
                Set(days) => What::Days(days.to_vec(), 1),
                Rule::AllDay => What::AllDay,
                Rule::Skip => What::Skip,
            };
            out.push(Mark { at, what, day_first: false });
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    Morning,
    Noon,
    Afternoon,
    Night,
}

#[derive(Debug, Clone, Copy)]
struct Clock {
    hour: i64,
    minute: i64,
    part: Option<Part>,
    /// Written on the 24 hour clock, as far as one can tell.
    exact: bool,
    /// Even after a time that says afternoon.
    surely: bool,
}

#[derive(Debug, Clone)]
struct Time {
    at: Range<usize>,
    clock: Clock,
    colon: bool,
}

impl Clock {
    fn new(hour: u32, minute: u32, part: Option<Part>, zero: bool, colon: bool) -> Option<Clock> {
        let surely = zero || hour > 12 || hour == 0;
        let ok = hour < 24 && minute < 60 || hour == 24 && minute == 0;
        ok.then(|| Clock { hour: hour.into(), minute: minute.into(), part, exact: surely || colon && hour > 9, surely })
    }

    /// Minutes from midnight, and whether half the day was guessed.
    fn minutes(self) -> (i64, bool) {
        let h = self.hour;
        let hour = match self.part {
            _ if h > 12 || h == 0 => h,
            None if self.exact || h > 6 => h,
            None => h + 12,
            Some(Part::Morning) => h % 12,
            Some(Part::Noon) if h > 6 => h,
            Some(Part::Noon) => h + 12,
            Some(Part::Afternoon) => h % 12 + 12,
            Some(Part::Night) if h == 12 => 24,
            // One at night is after midnight.
            Some(Part::Night) if h < 5 => h + 24,
            Some(Part::Night) => h + 12,
        };
        (hour * 60 + self.minute, self.part.is_none() && !self.exact)
    }
}

fn part(word: &str) -> Option<Part> {
    let has = |list: &[&str]| list.iter().any(|w| word.contains(w));
    if has(&["오후", "午後", "下午", "after", "pm", "p.m", "tarde", "apres"]) {
        Some(Part::Afternoon)
    } else if has(&["오전", "아침", "새벽", "午前", "朝", "未明", "上午", "早", "清晨", "凌晨", "morning", "manana", "madrugada", "matin", "manha", "am", "a.m"]) {
        Some(Part::Morning)
    } else if has(&["낮", "점심", "昼", "中午"]) {
        Some(Part::Noon)
    } else if has(&["저녁", "밤", "夕", "夜", "晩", "晚", "evening", "night", "noche", "soir", "noite"]) {
        Some(Part::Night)
    } else {
        None
    }
}

fn times(low: &str, marks: &[Mark], lang: &str) -> Vec<Time> {
    let taken: Vec<&Mark> = marks.iter().filter(|m| m.what != What::Skip || LINK.is_match(&low[m.at.clone()])).collect();
    let mut out: Vec<Time> = vec![];
    // Groups of the part before, the hour, the minutes, the half and the part after.
    let mut add = |re: &Regex, [pre, hour, minute, half, post]: [usize; 5], ok: &dyn Fn(&Captures, &str) -> bool| {
        for c in re.captures_iter(low) {
            let mut at = range(&c);
            let Some(h) = c.get(hour) else { continue };
            // The evening of 今晚8点 is a part of the day already.
            if taken.iter().any(|m| (m.at.start..m.at.end).contains(&at.start) && m.at.end <= h.start()) {
                at.start = h.start();
            }
            let word = |i: usize| if i == 0 { "" } else { c.get(i).map_or("", |m| m.as_str()) };
            let before = low[..h.start()].chars().next_back();
            let next = low[at.end..].chars().next();
            let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
            let cut = digit(before) || before == Some(':') || low[..h.start()].ends_with(['.', '/']) && digit(low[..h.start() - 1].chars().next_back()) || digit(next) || next == Some(':');
            // 다시 and 역시 end in the word for an hour.
            let inside = h.as_str().starts_with(hangul) && before.is_some_and(hangul) && word(pre).is_empty();
            let used = out.iter().any(|t: &Time| at.start < t.at.end && t.at.start < at.end) || taken.iter().any(|m| at.start < m.at.end && m.at.start < at.end);
            if cut || inside || used || !ok(&c, &low[at.end..]) {
                continue;
            }
            let m = match word(half) {
                "" => digits(word(minute)),
                "y cuarto" | "et quart" | "quarter past " | "一" => 15,
                "三" => 45,
                _ => 30,
            };
            let day_part = part(word(pre)).or_else(|| match word(post) {
                "a" => Some(Part::Morning),
                "p" => Some(Part::Afternoon),
                w => part(w),
            });
            let zero = h.as_str().len() == 2 && h.as_str().starts_with('0');
            let colon = low[at.clone()].contains(':');
            // 9h is on the 24 hour clock, 2h may still be the afternoon.
            let zero = zero || std::ptr::eq(re, &*H) && digits(h.as_str()) > 6;
            if let Some(clock) = Clock::new(digits(h.as_str()), m, day_part, zero, colon) {
                out.push(Time { at, clock, colon });
            }
        }
    };
    let any = |_: &Captures, _: &str| true;
    add(&COLON, [1, 2, 3, 0, 4], &|c, _| c.get(5).is_none());
    add(&COLON, [1, 2, 3, 0, 5], &any);
    add(&AM_PM, [0, 1, 2, 0, 3], &any);
    add(&CJK_TIME, [1, 2, 3, 4, 0], &|c, after| {
        let points = lang == "ja" && c[0].contains('点') || &c[0] == "一点";
        !points && c.get(5).is_none() && c.get(6).is_none() && !NO_TIME.is_match(after)
    });
    add(&CJK_TIME, [1, 2, 0, 5, 0], &|c, _| c.get(5).is_some());
    add(&CJK_TIME, [1, 2, 6, 0, 0], &|c, _| c.get(6).is_some());
    let latin = ["es", "fr", "pt-BR"].contains(&lang);
    add(&H, [0, 1, 2, 0, 3], &|c, _| num(c, 1) < 24 && (latin || num(c, 1) > 12 || c.get(3).is_some()));
    add(&HOURS, [0, 1, 2, 0, 3], &|c, _| c.get(2).is_none_or(|m| m.as_str().parse::<u32>().is_ok()));
    add(&HOURS, [0, 1, 0, 2, 3], &any);
    add(&NUMBER_POST, [0, 1, 0, 2, 3], &any);
    add(&AT, [0, 2, 0, 3, 0], &|c, after| {
        let own = if c[1].starts_with("at") { lang != "pt-BR" } else if &c[1] == "as" { lang == "pt-BR" } else { lang == "es" };
        own && !NO_DAY.is_match(after) && !AMOUNT.is_match(after)
    });
    add(&CLOCK, [0, 2, 0, 1, 0], &|c, _| c.get(1).is_some() || c.get(3).is_some());
    for (re, hour) in [(&NOON, 12), (&MIDNIGHT, 24)] {
        for m in re.find_iter(low) {
            let at = m.range();
            // 수정오류 holds the word for noon, and après-midi the French one.
            let inside = m.as_str().starts_with(hangul) && (low[..at.start].ends_with(hangul) || low[at.end..].starts_with(hangul) && !TRAIL.is_match(&low[at.end..]) && !TRAIL_KO.is_match(&low[at.end..]));
            let after = m.as_str() == "midi" && (lang != "fr" || low[..at.start].ends_with(['-', ' ']) && low[..at.start - 1].ends_with("apres"));
            if !inside && !after && !out.iter().any(|t| at.start < t.at.end && t.at.start < at.end) {
                out.extend(Clock::new(hour, 0, Some(Part::Noon), false, true).map(|clock| Time { at, clock, colon: false }));
            }
        }
    }
    out.sort_by_key(|t| t.at.start);
    out
}

/// The start and the end when the two times are written as one stretch of a day.
fn stretch(a: Clock, b: Clock) -> (i64, i64, bool) {
    let (mut start, mut guess) = a.minutes();
    let own_half = b.part.is_some() || b.exact && (b.surely || a.part.is_none() && !guess);
    let mut end = b.minutes().0;
    if own_half {
        if let (true, Some(_)) = (guess, b.part) {
            (start, guess) = (Clock { part: b.part, ..a }.minutes().0, false);
            if start >= end {
                start = (start - 720).max(0);
            }
        }
        if end <= start {
            end += 1440;
        }
    } else {
        let half = if start % 1440 >= 720 { 720 } else { 0 };
        end = start / 1440 * 1440 + half + b.hour % 12 * 60 + b.minute;
        if end <= start {
            end += 720;
        }
    }
    (start, end, guess)
}

fn length(after: &str) -> Option<(usize, i64)> {
    if let Some(c) = LENGTH.captures(after) {
        let hours = match &c[1] {
            "한" | "一" | "a" | "an" | "one" | "una" | "une" | "uma" => 1.0,
            "두" | "两" | "二" | "two" | "dos" | "deux" | "duas" => 2.0,
            "세" | "三" | "three" | "tres" | "trois" => 3.0,
            "네" => 4.0,
            n => n.parse::<f64>().unwrap_or(0.0),
        };
        let more = if c.get(4).is_some() { i64::from(num(&c, 4)) } else if c.get(3).is_some() { 30 } else { 0 };
        let n = (hours * 60.0) as i64 + more;
        return (1..=1440).contains(&n).then(|| (range(&c).end, n));
    }
    let c = LENGTH_MINUTES.captures(after)?;
    let n = i64::from(num(&c, 1));
    (1..=1440).contains(&n).then(|| (range(&c).end, n))
}

fn first_of(days: &[i64], from: NaiveDate) -> NaiveDate {
    (0..7).map(|i| from + Duration::days(i)).find(|d| days.contains(&crate::day::weekday(*d))).unwrap_or(from)
}

/// The day meant, the first from `from` on when that is given.
fn resolve(what: &What, today: NaiveDate, from: Option<NaiveDate>) -> Option<NaiveDate> {
    let base = from.unwrap_or(today);
    let on = match *what {
        Full(d) => d,
        Counted(d) => Some(d),
        MonthDay(m, d) => {
            let of = |y: i32| NaiveDate::from_ymd_opt(y, m, d);
            match from {
                Some(from) => (0..9).filter_map(|i| of(from.year() + i)).find(|d| *d >= from),
                None => of(today.year()).filter(|d| *d >= today - Duration::days(30)).or_else(|| of(today.year() + 1)),
            }
        }
        What::DayNo(d) => (0..13).filter_map(|m| (base.with_day(1)? + Months::new(m)).with_day(d)).find(|d| *d >= base),
        Weekday(w) => Some(first_of(&[w], base)),
        _ => None,
    };
    on.filter(|d| (2000..2100).contains(&d.year()))
}

struct Work<'a> {
    low: &'a str,
    marks: Vec<Mark>,
    times: Vec<Time>,
    today: NaiveDate,
    cuts: Vec<Range<usize>>,
}

struct Read {
    days: Days,
    repeat: Option<Repeat>,
    /// Where the words for the day are.
    at: Range<usize>,
    ranged: bool,
}

impl Work<'_> {
    /// The words from one place to another, without the times in between.
    fn gap(&self, from: usize, to: usize) -> String {
        let mut out = String::new();
        let mut at = from;
        for t in self.times.iter().filter(|t| t.at.start >= from && t.at.end <= to) {
            out += &self.low[at..t.at.start];
            at = t.at.end;
        }
        out + &self.low[at.min(to)..to]
    }

    /// The day named at the mark, with a weekday or the like written beside it, and the next mark to look at.
    fn day_at(&self, i: usize) -> (Mark, usize) {
        let mut one = self.marks[i].clone();
        let mut next = i + 1;
        while let Some(m) = self.marks.get(next).filter(|m| m.rank() > 0 && m.rank() != one.rank()) {
            if !(one.rank().min(m.rank()) <= 1 || one.rank().max(m.rank()) == 4) || !BESIDE.is_match(&self.low[one.at.end..m.at.start]) {
                break;
            }
            let (from, mut end) = (one.at.start, m.at.end);
            if self.low[one.at.end..m.at.start].contains('(') && self.low[end..].starts_with(')') {
                end += 1;
            }
            if m.rank() > one.rank() {
                one = m.clone();
            }
            one.at = from..end;
            next += 1;
        }
        (one, next)
    }

    /// The weekdays from the mark on that are said in one breath.
    fn list(&self, i: usize, days: &mut Vec<i64>) -> usize {
        let mut end = self.marks[i].at.end;
        for m in &self.marks[i + 1..] {
            let more = match &m.what {
                Weekday(d) => vec![*d],
                What::Days(d, 1) => d.clone(),
                _ => break,
            };
            let gap = &self.low[end..m.at.start];
            let through = RANGE.is_match(gap);
            if !through && !ALSO.is_match(gap) {
                break;
            }
            more.iter().for_each(|d| add_day(days, *d, through));
            end = m.at.end;
        }
        end
    }

    fn until(&self, m: &Mark) -> bool {
        UNTIL_AFTER.is_match(&self.low[m.at.end..]) || UNTIL_BEFORE.is_match(&self.low[..m.at.start])
    }

    fn days(&mut self) -> Read {
        let none = Read { days: Days::Unread, repeat: None, at: 0..0, ranged: false };
        let every = self.marks.iter().position(|m| matches!(m.what, What::Every(..)));
        let set = self.marks.iter().position(|m| matches!(m.what, What::Days(..)));
        let mut rule = every.map(|i| match self.marks[i].what {
            What::Every(n, unit) => (n, unit),
            _ => (1, Week),
        });
        let mut weekdays = vec![];
        let mut listed = 0..0;
        let chain = set.or_else(|| self.marks.iter().position(|m| matches!(m.what, Weekday(_))).filter(|_| matches!(rule, Some((_, Week)))));
        if let Some(i) = chain {
            let n = match &self.marks[i].what {
                What::Days(days, n) => {
                    weekdays.clone_from(days);
                    *n
                }
                Weekday(d) => {
                    weekdays.push(*d);
                    1
                }
                _ => 1,
            };
            listed = self.marks[i].at.start..self.list(i, &mut weekdays);
            rule = Some(match rule {
                Some((every, Week)) => (every, Week),
                Some((_, Month | Year)) => return none,
                _ => (n, Week),
            });
        }
        weekdays.sort_unstable();
        weekdays.dedup();
        let dates: Vec<Mark> = self.marks.iter().filter(|m| (m.rank() > 0 || matches!(m.what, Nights(_))) && (m.at.end <= listed.start || listed.end <= m.at.start)).cloned().collect();
        if let Some(i) = every {
            self.cuts.push(self.marks[i].at.clone());
        }
        if !weekdays.is_empty() {
            self.cuts.push(listed.clone());
        }

        let all = std::mem::replace(&mut self.marks, dates);
        let first = self.marks.iter().position(|m| m.rank() > 0);
        let read = match first {
            Some(i) => self.dated(i, rule, weekdays),
            None => match rule {
                Some((n, unit)) if unit == Day || !weekdays.is_empty() => {
                    let start = if unit == Day { self.today } else { first_of(&weekdays, self.today) };
                    let at = if listed.is_empty() { every.map_or(0..0, |i| all[i].at.clone()) } else { listed };
                    Read { days: Days::On(start, start), repeat: Some(Repeat { every: n, unit, days: weekdays, until: None }), at, ranged: false }
                }
                _ => none,
            },
        };
        self.cuts.extend(all.iter().filter(|m| m.what == What::AllDay).map(|m| m.at.clone()));
        self.marks = all;
        read
    }

    fn dated(&mut self, i: usize, mut rule: Option<(i64, Unit)>, mut weekdays: Vec<i64>) -> Read {
        let (one, next) = self.day_at(i);
        let mut at = one.at.clone();
        let low = self.low;
        // "every 25th", "cada 2 de marzo"
        let each = EACH_BEFORE.captures(&low[..at.start]).and_then(|c| c.get(1)).map(|m| m.start());
        let each = each.or_else(|| (low[at.clone()].starts_with("every ") || low[at.clone()].starts_with("each ")).then_some(at.start));
        if let (Some(start), MonthDay(..) | What::DayNo(_)) = (each, &one.what) {
            rule = Some((1, if matches!(one.what, MonthDay(..)) { Year } else { Month }));
            weekdays.clear();
            at.start = start;
        }
        if let (Some((_, Month | Year)), Weekday(_)) = (rule, &one.what) {
            return Read { days: Days::Unread, repeat: None, at, ranged: false };
        }
        let from_today = matches!((rule, &one.what), (Some((_, Year)), MonthDay(..))).then_some(self.today);
        let Some(mut start) = resolve(&one.what, self.today, from_today) else {
            self.cuts.push(at.clone());
            return Read { days: Days::Impossible, repeat: None, at, ranged: false };
        };

        let mut end = start;
        let other = (next < self.marks.len()).then(|| self.day_at(next).0);
        let day_first_range = one.day_first.then(|| NUMBER_BEFORE.captures(&low[..one.at.start])).flatten().filter(|c| c.get(1).is_some_and(|m| alone(low, &m.range())));
        let csv = |a: &Mark, b: &Mark| matches!((&a.what, &b.what), (Full(_), Full(_))) && CSV_GAP.is_match(&low[a.at.end..b.at.start]);
        if let Some(m) = other.as_ref().filter(|m| m.rank() > 0 && (RANGE.is_match(&self.gap(at.end, m.at.start)) || csv(&one, m))) {
            if let Some(d) = resolve(&m.what, self.today, Some(start)).filter(|d| *d >= start) {
                end = d;
                at.end = m.at.end;
            }
        } else if let Some((n, words)) = self.marks.iter().find_map(|m| if let Nights(n) = m.what { Some((n, m.at.clone())) } else { None }) {
            end = start + Duration::days(n);
            self.cuts.push(words);
        } else if let Some(c) = day_first_range {
            let day = num(&c, 1);
            let same = start.with_day(day).filter(|d| *d <= start);
            if let Some(d) = same.or_else(|| (start.with_day(1)? - Months::new(1)).with_day(day)) {
                start = d;
                at.start = range(&c).start;
            }
        } else if matches!(one.what, Full(_) | MonthDay(..))
            && let Some(c) = NUMBER_AFTER.captures(&low[at.end..])
        {
            let stop = at.end + range(&c).end;
            let after = low[stop..].chars().next();
            let clock = NO_TIME_AFTER.is_match(&low[stop..]) || after.is_some_and(|c| c.is_ascii_alphanumeric());
            let what = if c.get(1).is_some() { MonthDay(num(&c, 1), num(&c, 2)) } else { What::DayNo(num(&c, 2)) };
            let last = resolve(&what, self.today, Some(start)).filter(|d| *d > start && *d - start < Duration::days(366));
            if let Some(d) = last.filter(|_| !clock) {
                end = d;
                at.end = stop;
            }
        }
        self.cuts.push(at.clone());

        let ranged = end > start;
        let Some((n, unit)) = rule else { return Read { days: Days::On(start, end), repeat: None, at, ranged } };
        let round = matches!(unit, Day | Week);
        let mut until = (round && ranged).then_some(end);
        if round && !ranged && self.until(&Mark { at: at.clone(), ..one }) {
            until = Some(start);
            start = self.today;
        }
        if unit == Week {
            if weekdays.is_empty() {
                weekdays.push(crate::day::weekday(start));
            }
            start = first_of(&weekdays, start);
        }
        if round {
            end = start;
        }
        let repeat = Repeat { every: n, unit, days: weekdays, until: until.filter(|d| *d >= start) };
        Read { days: Days::On(start, end), repeat: Some(repeat), at, ranged: ranged && !round }
    }

    fn time(&mut self, day: &Read) -> Option<(i64, Option<i64>, bool)> {
        let low = self.low;
        let mut a = self.times.first()?.clone();
        let second = self.times.get(1).cloned();
        // The first of two times may be a bare number: 2~4시, 2-4pm.
        let bare = HOUR_BEFORE.captures(&low[..a.at.start]).filter(|c| {
            let at = c.get(2).map_or(0..0, |m| m.start()..a.at.start);
            let before = low[..at.start].chars().next_back();
            self.marks.iter().all(|m| at.end <= m.at.start || m.at.end <= at.start) && !before.is_some_and(|c| c.is_ascii_alphanumeric() || ":/.-~,$#".contains(c))
        });
        if let Some(c) = bare
            && let Some(clock) = Clock::new(num(&c, 2), num(&c, 3), c.get(1).and_then(|m| part(m.as_str())), c[2].starts_with('0'), c.get(3).is_some())
        {
            let start = c.get(1).or(c.get(2)).map_or(0, |m| m.start());
            self.cuts.push(start..a.at.end);
            let (clock, loose) = self.with_hint(clock, a.clock.part.is_some(), start, day);
            let (from, to, guess) = stretch(clock, a.clock);
            return Some((from, Some(to), guess || loose));
        }
        let (clock, loose) = self.with_hint(a.clock, false, a.at.start, day);
        a.clock = clock;
        self.cuts.push(a.at.clone());
        if let Some(b) = second {
            let gap = &low[a.at.end..b.at.start];
            if RANGE.is_match(gap) || a.colon && b.colon && CSV_GAP.is_match(gap) {
                self.cuts.push(a.at.start..b.at.end);
                let (from, to, guess) = stretch(a.clock, b.clock);
                return Some((from, Some(to), guess || loose));
            }
            let split = day.ranged && day.at.contains(&a.at.start) && b.at.start >= day.at.end && BETWEEN.is_match(&low[day.at.end..b.at.start]);
            if split {
                self.cuts.push(b.at.clone());
                let ((from, g1), (to, g2)) = (a.clock.minutes(), b.clock.minutes());
                return Some((from, Some(to), g1 || g2 || loose));
            }
        }
        let (from, guess) = a.clock.minutes();
        let long = length(&low[a.at.end..]).filter(|_| !day.ranged);
        if let Some((n, _)) = long {
            self.cuts.push(a.at.start..a.at.end + n);
        }
        Some((from, long.map(|(_, n)| from + n), guess || loose))
    }

    /// Takes morning or evening from elsewhere in the line. The second value says that it stands apart, so it may be wrong.
    fn with_hint(&mut self, clock: Clock, told: bool, start: usize, day: &Read) -> (Clock, bool) {
        if told || clock.part.is_some() {
            return (clock, false);
        }
        let near = |m: &regex_lite::Match| {
            day.at.contains(&m.start()) || m.start() >= day.at.end && m.end() <= start && BETWEEN.is_match(&self.low[day.at.end..m.start()]) && BETWEEN.is_match(&self.low[m.end()..start])
        };
        let found: Vec<regex_lite::Match> = LOOSE.find_iter(self.low).collect();
        let beside = found.iter().find(|m| near(m));
        if clock.exact {
            self.cuts.extend(beside.map(|m| m.range()));
            return (clock, false);
        }
        let Some(p) = beside.or(found.first()).and_then(|m| part(m.as_str())) else { return (clock, false) };
        if p == Part::Morning && clock.hour < 5 && beside.is_none() {
            return (clock, false);
        }
        if let Some(m) = beside {
            self.cuts.push(m.range());
        }
        (Clock { part: Some(p), ..clock }, beside.is_none())
    }

    /// Widens what was read by the small words that go with it.
    fn trim(&mut self) {
        for i in 0..self.cuts.len() {
            let mut cut = self.cuts[i].clone();
            loop {
                let before = &self.low[..cut.start];
                let lead = LEAD.captures(before).or_else(|| LEAD_HAN.captures(before)).and_then(|c| c.get(1)).map(|m| m.start());
                let after = &self.low[cut.end..];
                let kept = |re: &Regex| re.captures(after).and_then(|c| c.get(1)).map(|m| m.start());
                let trail = TRAIL.find(after).map(|m| m.end()).or_else(|| kept(&TRAIL_KO)).or_else(|| kept(&TRAIL_JA)).or_else(|| kept(&TRAIL_ZH));
                if lead.is_none() && trail.is_none() {
                    break;
                }
                cut = lead.unwrap_or(cut.start)..cut.end + trail.unwrap_or(0);
            }
            self.cuts[i] = cut;
        }
        self.cuts.sort_by_key(|c| c.start);
    }
}

patterns! {
    NO_TIME_AFTER = r"^\s*(?::|[ap]\.?m\b|시|時|时|点|명|개|월|月|박|泊|%|heures|horas|people|personas|personnes|pessoas|/)|^[.,]\d";
}

fn letter(c: char) -> bool {
    matches!(c, 'ぁ'..='ヿ' | '一'..='龥')
}

fn rest(text: &str, low: &Low, cuts: &[Range<usize>]) -> String {
    let mut out = String::new();
    let mut at = 0;
    let add = |out: &mut String, piece: &str| {
        if !(out.ends_with(letter) && piece.starts_with(letter)) {
            out.push(' ');
        }
        out.push_str(piece);
    };
    for c in cuts {
        let (from, to) = (low.from[c.start], low.from[c.end]);
        if from > at {
            add(&mut out, &text[at..from]);
        }
        at = at.max(to);
    }
    add(&mut out, &text[at..]);
    tidy(&out)
}

/// What is left of a line without empty brackets, stray marks and bullets.
pub fn tidy(text: &str) -> String {
    let mut out = text.split_whitespace().collect::<Vec<_>>().join(" ");
    loop {
        let next = EMPTY.replace_all(&out, " ").into_owned();
        let next = REPEATED.replace_all(&next, "$1").into_owned();
        let next = LOOSE_POINT.replace_all(&next, "$1").into_owned();
        let next = next.trim_matches(|c: char| c.is_whitespace() || ",;:·・~〜～-–—|/\\、。，：；•*▪◦■□☐✓✔→>.".contains(c)).trim_start_matches([')', ']']).trim_end_matches(['(', '[']);
        let next = BULLET.replace(next, "").into_owned();
        let next = match next.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
            Some(s) if !s.contains('"') => s.to_string(),
            _ => next,
        };
        if next == out {
            return out.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        out = next;
    }
}

/// Reads the first day, time and repeat named in one line or expression.
pub fn read(text: &str, today: NaiveDate, lang: &str) -> When {
    let low = fold(text);
    let marks = find(&low.text, today, lang);
    let times = times(&low.text, &marks, lang);
    let mut work = Work { low: &low.text, marks, times, today, cuts: vec![] };
    let day = work.days();
    let time = work.time(&day);
    work.trim();
    When { days: day.days, time: time.map(|t| (t.0, t.1)), repeat: day.repeat, guess: time.is_some_and(|t| t.2), rest: rest(text, &low, &work.cuts) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        crate::day::read("2026-12-29").unwrap()
    }

    /// `2027-01-08~2027-01-10 14:00-16:00? week1[2]..2027-02-25 | what is left`
    fn show(lang: &str, text: &str) -> String {
        let w = read(text, today(), lang);
        let clock = |m: i64| format!("{:02}:{:02}", m / 60, m % 60);
        let mut out = match w.days {
            Days::Unread => "-".to_string(),
            Days::Impossible => "none".to_string(),
            Days::On(a, b) if a == b => a.to_string(),
            Days::On(a, b) => format!("{a}~{b}"),
        };
        if let Some((from, to)) = w.time {
            out += &format!(" {}{}{}", clock(from), to.map(|t| format!("-{}", clock(t))).unwrap_or_default(), if w.guess { "?" } else { "" });
        }
        if let Some(r) = w.repeat {
            out += &format!(" {}{}{:?}{}", r.unit.name(), r.every, r.days, r.until.map(|d| format!("..{d}")).unwrap_or_default());
        }
        format!("{out} | {}", w.rest)
    }

    fn all(lang: &str, cases: &[(&str, &str)]) {
        let wrong: Vec<String> =
            cases.iter().filter_map(|(text, want)| Some(show(lang, text)).filter(|got| got != want).map(|got| format!("{text}\n  got  {got}\n  want {want}"))).collect();
        assert!(wrong.is_empty(), "{lang}\n{}", wrong.join("\n"));
    }

    #[test]
    fn days_of_the_table() {
        all(
            "ko",
            &[
                ("오늘 회의", "2026-12-29 | 회의"),
                ("내일 회의", "2026-12-30 | 회의"),
                ("모레 회의", "2026-12-31 | 회의"),
                ("금요일 회의", "2027-01-01 | 회의"),
                ("금요일까지 회의", "2027-01-01 | 회의"),
                ("이번 주 금요일 회의", "2027-01-01 | 회의"),
                ("다음 주 금요일 회의", "2027-01-08 | 회의"),
                ("다음 화요일 회의", "2027-01-05 | 회의"),
                ("1/8 회의", "2027-01-08 | 회의"),
                ("1월 8일 회의", "2027-01-08 | 회의"),
                ("12/20 회의", "2026-12-20 | 회의"),
                ("11/28 회의", "2027-11-28 | 회의"),
                ("11/29 회의", "2026-11-29 | 회의"),
                ("2027-01-08 회의", "2027-01-08 | 회의"),
                ("2027.1.8 회의", "2027-01-08 | 회의"),
                ("2027년 1월 8일 회의", "2027-01-08 | 회의"),
                ("27.1.8 회의", "2027-01-08 | 회의"),
                ("25일 회의", "2027-01-25 | 회의"),
                ("29일 회의", "2026-12-29 | 회의"),
                ("3일 뒤 회의", "2027-01-01 | 회의"),
                ("2주 뒤 회의", "2027-01-12 | 회의"),
                ("1/10~1/12 회의", "2027-01-10~2027-01-12 | 회의"),
                ("1월 10일부터 12일까지 회의", "2027-01-10~2027-01-12 | 회의"),
                ("1/10-12 회의", "2027-01-10~2027-01-12 | 회의"),
                ("1/8(금)~1/10(일) 회의", "2027-01-08~2027-01-10 | 회의"),
                ("2027.1.10 ~ 1.12 회의", "2027-01-10~2027-01-12 | 회의"),
                ("12/30~1/2 회의", "2026-12-30~2027-01-02 | 회의"),
                ("금~일요일 캠핑", "2027-01-01~2027-01-03 | 캠핑"),
                ("1/10 2박 3일 여행", "2027-01-10~2027-01-12 | 여행"),
                ("12월 30일 수요일 회의", "2026-12-30 | 회의"),
                ("1월 말 이사", "- | 1월 말 이사"),
                ("조만간 만나기", "- | 조만간 만나기"),
                ("봄 소풍", "- | 봄 소풍"),
                ("어제 은행 다녀옴", "- | 어제 은행 다녀옴"),
            ],
        );
    }

    #[test]
    fn times_of_the_table() {
        all(
            "ko",
            &[
                ("1/8 오후 2시 회의", "2027-01-08 14:00 | 회의"),
                ("1/8 14:00 회의", "2027-01-08 14:00 | 회의"),
                ("1/8 14시 회의", "2027-01-08 14:00 | 회의"),
                ("1/8 2시 반 회의", "2027-01-08 14:30? | 회의"),
                ("1/8 오후 2시 반 회의", "2027-01-08 14:30 | 회의"),
                ("1/8 2시 회의", "2027-01-08 14:00? | 회의"),
                ("1/8 7시 회의", "2027-01-08 07:00? | 회의"),
                ("1/8 11시 회의", "2027-01-08 11:00? | 회의"),
                ("1/8 12시 회의", "2027-01-08 12:00? | 회의"),
                ("1/8 아침 7시 회의", "2027-01-08 07:00 | 회의"),
                ("1/8 낮 1시 회의", "2027-01-08 13:00 | 회의"),
                ("1/8 저녁 7시 회의", "2027-01-08 19:00 | 회의"),
                ("1/8 밤 9시 회의", "2027-01-08 21:00 | 회의"),
                ("1/8 밤 12시 회의", "2027-01-08 24:00 | 회의"),
                ("1/8 오전 12시 회의", "2027-01-08 00:00 | 회의"),
                ("1/8 오후 12시 회의", "2027-01-08 12:00 | 회의"),
                ("1/8 2시~4시 회의", "2027-01-08 14:00-16:00? | 회의"),
                ("1/8 오후 2시부터 4시까지 회의", "2027-01-08 14:00-16:00 | 회의"),
                ("1/8 오후 2~4시 회의", "2027-01-08 14:00-16:00 | 회의"),
                ("1/8 오전 11시~1시 회의", "2027-01-08 11:00-13:00 | 회의"),
                ("1/8 오후 10시~2시 회의", "2027-01-08 22:00-26:00 | 회의"),
                ("1/8 14:00~16:00 회의", "2027-01-08 14:00-16:00 | 회의"),
                ("1/8 오후 2시부터 2시간 회의", "2027-01-08 14:00-16:00 | 회의"),
                ("1/8 저녁 약속 7시", "2027-01-08 19:00? | 저녁 약속"),
                ("1/10 14:00 ~ 1/12 11:00 워크숍", "2027-01-10~2027-01-12 14:00-11:00 | 워크숍"),
                ("오후 3시 전화", "- 15:00 | 전화"),
            ],
        );
    }

    #[test]
    fn repeats_of_the_table() {
        all(
            "ko",
            &[
                ("매일 산책", "2026-12-29 day1[] | 산책"),
                ("매주 화요일 산책", "2026-12-29 week1[2] | 산책"),
                ("매주 화·목 산책", "2026-12-29 week1[2, 4] | 산책"),
                ("매주 월수금 산책", "2026-12-30 week1[1, 3, 5] | 산책"),
                ("매주 월요일부터 금요일까지 산책", "2026-12-29 week1[1, 2, 3, 4, 5] | 산책"),
                ("매주 화목한 산책", "- | 화목한 산책"),
                ("평일 산책", "2026-12-29 week1[1, 2, 3, 4, 5] | 산책"),
                ("격주 금요일 분리수거", "2027-01-01 week2[5] | 분리수거"),
                ("2주마다 금요일 산책", "2027-01-01 week2[5] | 산책"),
                ("매월 25일 산책", "2027-01-25 month1[] | 산책"),
                ("매년 3월 2일 산책", "2027-03-02 year1[] | 산책"),
                ("매년 12월 20일 산책", "2027-12-20 year1[] | 산책"),
                ("매년 2월 29일 산책", "2028-02-29 year1[] | 산책"),
                ("매주 목요일 1/7부터 2/25까지 산책", "2027-01-07 week1[4]..2027-02-25 | 산책"),
                ("1/31까지 매일 산책", "2026-12-29 day1[]..2027-01-31 | 산책"),
            ],
        );
        assert_eq!(read("매월 둘째 주 화요일 회의", today(), "ko").days, Days::Unread);
        assert_eq!(read("first Monday of every month", today(), "en").days, Days::Unread);
    }

    #[test]
    fn leaves_other_numbers_alone() {
        for text in [
            "설탕 1/2 잔", "고기 3.5kg", "10,000원 보내기", "010-1234-5678 전화", "02-123-4567", "v1.2 배포", "v2.10.3", "24/7 상담", "3/4분기 보고", "2시간 회의", "3일 동안 쉬기", "1일 1회 복용",
            "100일 잔치", "2026년 12월 결산", "안내일정 보기", "https://a.example/2027/01/08/x", "13/45 이름", "100/200", "0/0 1/0", "99999999999999일 뒤", "3099-12-31", "다시 역시 택시",
        ] {
            assert_eq!(show("ko", text), format!("- | {text}"));
        }
        for text in ["1/2 cup of sugar", "24h service", "April showers", "Check on the oven", "the 3rd floor"] {
            assert_eq!(show("en", text), format!("- | {text}"));
        }
        all("ko", &[("1/8 25시 회의", "2027-01-08 | 25시 회의"), ("2월 30일 회의", "none | 회의"), ("2/30 회의", "none | 회의")]);
        all("ja", &[("1点買う", "- | 1点買う"), ("3時間勉強", "- | 3時間勉強")]);
        all("zh-Hans", &[("买一点水果", "- | 买一点水果"), ("3号楼集合", "- | 3号楼集合")]);
        all("pt-BR", &[("segunda via do boleto", "- | segunda via do boleto")]);
    }

    #[test]
    fn leaves_a_clean_title() {
        all(
            "ko",
            &[
                ("일시: 12월 30일(수) 18:30", "2026-12-30 18:30 | 일시"),
                ("2027-01-08,14:00,미용실", "2027-01-08 14:00 | 미용실"),
                ("미용실,2027-01-08,14:00,15:30", "2027-01-08 14:00-15:30 | 미용실"),
                ("\"2027-01-08\",\"14:00\",\"미용실\"", "2027-01-08 14:00 | 미용실"),
                ("2027-01-08T14:00 미용실", "2027-01-08 14:00 | 미용실"),
                ("- [ ] 1/8에 미용실", "2027-01-08 | 미용실"),
                ("1. 1/8 미용실", "2027-01-08 | 미용실"),
                ("신청 마감: 1월 8일 23:59", "2027-01-08 23:59 | 신청 마감"),
                ("📌 1/8(금) 🎉 파티", "2027-01-08 | 📌 🎉 파티"),
                ("\u{ff11}\u{ff0f}\u{ff18}　오후 2시　미용실", "2027-01-08 14:00 | 미용실"),
            ],
        );
    }

    #[test]
    fn six_other_languages() {
        all(
            "en",
            &[
                ("Dinner with Sam on Friday, January 8 at 7:30 PM", "2027-01-08 19:30 | Dinner with Sam"),
                ("Meeting tomorrow 2-4pm", "2026-12-30 14:00-16:00 | Meeting"),
                ("9 to 5pm Monday training", "2027-01-04 09:00-17:00 | training"),
                ("Jan 10-12 ski trip", "2027-01-10~2027-01-12 | ski trip"),
                ("next Friday 3pm call", "2027-01-08 15:00 | call"),
                ("every other Friday recycling", "2027-01-01 week2[5] | recycling"),
                ("Tuesdays and Thursdays 6pm gym", "2026-12-29 18:00 week1[2, 4] | gym"),
                ("the 25th of every month pay rent", "2027-01-25 month1[] | pay rent"),
                ("every March 2 party", "2027-03-02 year1[] | party"),
                ("tonight at 8 movie", "2026-12-29 20:00 | movie"),
                ("see you at 3 tomorrow", "2026-12-30 15:00? | see you"),
                ("lunch at noon Friday", "2027-01-01 12:00 | lunch"),
            ],
        );
        all(
            "ja",
            &[
                ("明日15:30 会議", "2026-12-30 15:30 | 会議"),
                ("来週金曜日 午後3時半 面談", "2027-01-08 15:30 | 面談"),
                ("毎週火・木曜日 ジム", "2026-12-29 week1[2, 4] | ジム"),
                ("隔週金曜日 ゴミ出し", "2027-01-01 week2[5] | ゴミ出し"),
                ("1月10日から12日まで 旅行", "2027-01-10~2027-01-12 | 旅行"),
                ("毎月25日 家賃", "2027-01-25 month1[] | 家賃"),
                ("今晩8時 映画", "2026-12-29 20:00 | 映画"),
            ],
        );
        all(
            "zh-Hans",
            &[
                ("明天下午3点半开会", "2026-12-30 15:30 | 开会"),
                ("每周一到周五早上8点跑步", "2026-12-29 08:00 week1[1, 2, 3, 4, 5] | 跑步"),
                ("每周二一起吃饭", "2026-12-29 week1[2] | 一起吃饭"),
                ("隔周周五 倒垃圾", "2027-01-01 week2[5] | 倒垃圾"),
                ("1月8日两点到四点 培训", "2027-01-08 14:00-16:00? | 培训"),
                ("2027年1月8日(周五)14:00-16:00 会议", "2027-01-08 14:00-16:00 | 会议"),
                ("今晚8点看电影", "2026-12-29 20:00 | 看电影"),
                ("1月8日前往上海", "2027-01-08 | 前往上海"),
            ],
        );
        all(
            "es",
            &[
                ("mañana a las 7 de la tarde cena", "2026-12-30 19:00 | cena"),
                ("mañana por la mañana a las 9 médico", "2026-12-30 09:00 | médico"),
                ("del 10 al 12 de enero viaje", "2027-01-10~2027-01-12 | viaje"),
                ("los martes y jueves a las 18h gimnasio", "2026-12-29 18:00 week1[2, 4] | gimnasio"),
                ("el 25 de cada mes alquiler", "2027-01-25 month1[] | alquiler"),
                ("reserva para dos el viernes a las 21h", "2027-01-01 21:00 | reserva para dos"),
            ],
        );
        all(
            "fr",
            &[
                ("vendredi 8 janvier à 15h30 dentiste", "2027-01-08 15:30 | dentiste"),
                ("du 10 au 12 janvier vacances", "2027-01-10~2027-01-12 | vacances"),
                ("demain à 7h du soir dîner", "2026-12-30 19:00 | dîner"),
                ("réunion lundi de 14h à 16h", "2027-01-04 14:00-16:00 | réunion"),
                ("un vendredi sur deux poubelles", "2027-01-01 week2[5] | poubelles"),
                ("mardi prochain 10h dentiste", "2027-01-05 10:00 | dentiste"),
            ],
        );
        all(
            "pt-BR",
            &[
                ("amanhã às 7 da noite jantar", "2026-12-30 19:00 | jantar"),
                ("terças e quintas às 18h academia", "2026-12-29 18:00 week1[2, 4] | academia"),
                ("todo dia 25 aluguel", "2027-01-25 month1[] | aluguel"),
                ("todo dia 2 de março festa", "2027-03-02 year1[] | festa"),
                ("10 a 12 de janeiro viagem", "2027-01-10~2027-01-12 | viagem"),
            ],
        );
    }

    #[test]
    fn the_order_of_day_and_month() {
        assert_eq!(show("fr", "3/2 dentiste"), "2027-02-03 | dentiste");
        assert_eq!(show("en", "3/2 dentist"), "2027-03-02 | dentist");
        assert_eq!(show("en", "31/1 dentist"), "2027-01-31 | dentist");
        assert_eq!(show("es", "1/31 dentista"), "2027-01-31 | dentista");
        assert_eq!(show("ko", "Every Tuesday 7pm English"), "2026-12-29 19:00 week1[2] | English");
    }

    #[test]
    fn survives_anything() {
        let pieces = [
            "1/8", "~", "-", "(", ")", "(금)", "🎉", "é", "e\u{301}", "İ", "ß", " ", "　", "14:00", "2시", "25시", "반", "오후", "pm", "2", "30일", "2월", "까지", "부터", "매주", "화·목", "격주", "every", "Friday", "至", "周五", "每周一", "三点",
            "毎週", "金", "à", "15h", "de", "las", "7", "enero", "10 al", "todo dia", "3박 4일", ",", "T", "/", ".", "2027-01-08", "9999", "\"", "晚", "上", "1시간", "내년", "last", "2099-12-31", "자정",
        ];
        let mut seed = 7u64;
        for round in 0..400 {
            let mut text = String::new();
            for _ in 0..round % 9 + 1 {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                text += pieces[(seed >> 33) as usize % pieces.len()];
                text += if seed >> 62 == 0 { " " } else { "" };
            }
            for lang in ["ko", "en", "zh-Hans", "fr"] {
                read(&text, today(), lang);
            }
        }
        for long in ["1/8 ", "가", "🎉", "2시~", "((((", "every "] {
            read(&long.repeat(5000 / long.chars().count()), today(), "ko");
        }
    }
}
