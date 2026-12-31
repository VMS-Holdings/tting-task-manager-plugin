//! Reads the words people use for a day, in the app's language first and then in the other six.
use crate::day;
use chrono::{Datelike, Duration, Months, NaiveDate};
use regex_lite::{Captures, Regex};
use std::ops::Range;
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    /// The day a note is about: the nearest year.
    Note,
    /// The day something is due: this year, or the next when that is long gone.
    Due,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Day {
    On(NaiveDate),
    /// Words for a time that is no day, such as the next meeting.
    Unnamed,
    Unread,
}

#[derive(Clone, Copy)]
enum Rule {
    Plus(i64),
    /// As many days for each one counted.
    In(i64),
    InMonths,
    Ago(i64),
    /// The weekday of this week, or of one so many weeks on.
    Week(i64),
    /// The first such weekday from the base day on.
    Coming,
    Gone,
    WeekEnd(i64),
    MonthEnd(i64),
    YearEnd,
    EndOf,
    DayOf(i64),
    DayAlone,
    /// Looks like a day and is none.
    Skip,
}
use Rule::*;

struct Lang {
    id: &'static str,
    days: [&'static str; 7],
    /// Short or ambiguous names, read only when this is the app's language.
    short: [&'static str; 7],
    numbers: &'static [(&'static str, i64)],
    /// `{d}` is a weekday, `{n}` a number. The first rule that fits a place wins it.
    rules: &'static [(&'static str, Rule)],
    vague: &'static str,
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
            (r"\b{d},? (?:of )?next week\b", Week(1)),
            (r"\bnext week(?:'s)?,? (?:on )?{d}\b", Week(1)),
            (r"\bnext {d}\b", Week(1)),
            (r"\b{d},? (?:of )?this week\b", Week(0)),
            (r"\bthis week(?:'s)?,? (?:on )?{d}\b", Week(0)),
            (r"\b{d},? (?:of )?last week\b", Week(-1)),
            (r"\blast week(?:'s)?,? (?:on )?{d}\b", Week(-1)),
            (r"\blast {d}\b", Gone),
            (r"\b(?:this |coming )?{d}\b", Coming),
            (r"\bday after tomorrow\b", Plus(2)),
            (r"\bday before yesterday\b", Plus(-2)),
            (r"\b(?:tomorrow|tmrw?)\b", Plus(1)),
            (r"\b(?:today|tonight)\b", Plus(0)),
            (r"\byesterday\b", Plus(-1)),
            (r"\b(?:in|within) {n} days?\b", In(1)),
            (r"\b{n} days? (?:later|from now|after)\b", In(1)),
            (r"\b(?:in|within) {n} weeks?\b", In(7)),
            (r"\b{n} weeks? (?:later|from now|after)\b", In(7)),
            (r"\b(?:in|within) {n} months?\b", InMonths),
            (r"\b{n} months? (?:later|from now|after)\b", InMonths),
            (r"\b{n} days? ago\b", Ago(1)),
            (r"\b{n} weeks? ago\b", Ago(7)),
            (r"\bend of next month\b", MonthEnd(1)),
            (r"\b(?:end of (?:the |this )?month|month[- ]end|this month|eom)\b", MonthEnd(0)),
            (r"\b(?:end of (?:the |this )?year|year[- ]end|this year|eoy)\b", YearEnd),
            (r"\b(?:end of )?next week(?:end)?\b", WeekEnd(1)),
            (r"\b(?:end of (?:the |this )?week|this week(?:end)?|(?:the )?weekend|eow)\b", WeekEnd(0)),
        ],
        vague: r"\b(?:next (?:meeting|time|call|sync)|soon|later|some ?day|eventually|spring|summer|autumn|fall|winter|asap|as soon as possible|when possible|tbd|not (?:decided|set))\b",
    },
    Lang {
        id: "ja",
        days: ["月曜日?", "火曜日?", "水曜日?", "木曜日?", "金曜日?", "土曜日?", "日曜日?"],
        short: NONE,
        numbers: HAN,
        rules: &[
            (r"再来週の?\s*{d}", Week(2)),
            (r"来週の?\s*{d}", Week(1)),
            (r"今週の?\s*{d}", Week(0)),
            (r"先週の?\s*{d}", Week(-1)),
            (r"(?:前の|この前の){d}", Gone),
            (r"(?:次の|今度の)?{d}", Coming),
            (r"明々後日|しあさって", Plus(3)),
            (r"明後日|あさって", Plus(2)),
            (r"明日|あした", Plus(1)),
            (r"今日|本日|きょう|今晩|今夜", Plus(0)),
            (r"一昨日|おととい", Plus(-2)),
            (r"昨日|きのう", Plus(-1)),
            (r"{n}\s*日(?:後|以内)", In(1)),
            (r"{n}\s*週間?(?:後|以内)", In(7)),
            (r"{n}\s*[かヶヵカケ]月(?:後|以内)", InMonths),
            (r"{n}\s*日前", Ago(1)),
            (r"{n}\s*週間?前", Ago(7)),
            (r"来月の?\s*(\d{1,2})\s*日", DayOf(1)),
            (r"今月の?\s*(\d{1,2})\s*日", DayOf(0)),
            (r"(\d{1,2})\s*月末", EndOf),
            (r"来月(?:末|中)", MonthEnd(1)),
            (r"今月(?:末|中|いっぱい)|月末", MonthEnd(0)),
            (r"年末|年内|今年中", YearEnd),
            (r"来週(?:末|中|いっぱい)?", WeekEnd(1)),
            (r"今週(?:末|中|いっぱい)?|週末", WeekEnd(0)),
            (r"(\d{1,2})日まで", DayAlone),
            (r"^(\d{1,2})日$", DayAlone),
        ],
        vague: r"次回|次の(?:会議|打ち合わせ|ミーティング|機会)|近いうち|近々|そのうち|いつか|後で|あとで|後日|早めに|早く|未定|春|夏|秋|冬",
    },
    Lang {
        id: "zh-Hans",
        days: ["一", "二", "三", "四", "五", "六", "日|天"],
        short: NONE,
        numbers: HAN,
        rules: &[
            (r"[一二两三四五六七八九十\d]\s*[周週][一二两三][次回]", Skip),
            (r"下下个?(?:周|週|星期|礼拜){d}", Week(2)),
            (r"下个?(?:周|週|星期|礼拜){d}", Week(1)),
            (r"(?:本|这个?)(?:周|週|星期|礼拜){d}", Week(0)),
            (r"上个?(?:周|週|星期|礼拜){d}", Week(-1)),
            (r"(?:周|週|星期|礼拜){d}", Coming),
            (r"大[后後]天", Plus(3)),
            (r"[后後]天", Plus(2)),
            (r"明天|明日|明早|明晚", Plus(1)),
            (r"今天|今日|今晚", Plus(0)),
            (r"前天", Plus(-2)),
            (r"昨天|昨日|昨晚", Plus(-1)),
            (r"{n}\s*[天日](?:之[后後内]|以[后後内]|[后後内])", In(1)),
            (r"{n}\s*个?(?:周|週|星期|礼拜)(?:之[后後内]|以[后後内]|[后後内])", In(7)),
            (r"{n}\s*个?月(?:之[后後内]|以[后後内]|[后後内])", InMonths),
            (r"{n}\s*天(?:之|以)?前", Ago(1)),
            (r"{n}\s*个?(?:周|週|星期|礼拜)(?:之|以)?前", Ago(7)),
            (r"下个?月\s*(\d{1,2})\s*[日号]", DayOf(1)),
            (r"(?:本|这个?)月\s*(\d{1,2})\s*[日号]", DayOf(0)),
            (r"(\d{1,2})\s*月[底末]", EndOf),
            (r"下个?月[底末内]", MonthEnd(1)),
            (r"(?:本|这个?)月[底末内]|月[底末]", MonthEnd(0)),
            (r"年[底末内]", YearEnd),
            (r"下个?(?:周|週|星期)[末内]?", WeekEnd(1)),
            (r"(?:本|这个?)(?:周|週|星期)[末内]?|[周週]末", WeekEnd(0)),
            (r"(\d{1,2})[日号](?:之前|以前|前|截止|为止)", DayAlone),
            (r"^(\d{1,2})[日号]$", DayAlone),
        ],
        vague: r"下次|下个?会|下一次|尽快|尽早|改天|有空|近期|不久|以后|回头|待定|未定|春|夏|秋|冬",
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
            (r"다다음\s*주\s*{d}", Week(2)),
            (r"(?:다음\s*주|담\s*주|내주|차주)\s*{d}", Week(1)),
            (r"(?:이번\s*주|요번\s*주|금주)\s*{d}", Week(0)),
            (r"(?:지난\s*주|저번\s*주)\s*{d}", Week(-1)),
            (r"(?:지난|저번)\s*{d}", Gone),
            (r"(?:(?:오는|돌아오는|다음|이번)\s*)?{d}", Coming),
            (r"글피", Plus(3)),
            (r"내일\s*모레|낼모레|모레", Plus(2)),
            (r"내일|명일|익일", Plus(1)),
            (r"오늘|금일", Plus(0)),
            (r"그저께|그제|엊그제", Plus(-2)),
            (r"어제|전일", Plus(-1)),
            (r"일주일\s*(?:뒤|후|이내|안)", Plus(7)),
            (r"{n}\s*일\s*(?:뒤|후|이내|안에)", In(1)),
            (r"(하루|이틀|사흘|나흘|닷새|엿새|이레|여드레|아흐레|열흘|보름)\s*(?:뒤|후|이내|안에)", In(1)),
            (r"{n}\s*주일?\s*(?:뒤|후|이내|안에)", In(7)),
            (r"{n}\s*(?:달|개월)\s*(?:뒤|후|이내|안에)", InMonths),
            (r"{n}\s*일\s*전", Ago(1)),
            (r"(하루|이틀|사흘|나흘|닷새|엿새|이레|여드레|아흐레|열흘|보름)\s*전", Ago(1)),
            (r"{n}\s*주일?\s*전", Ago(7)),
            (r"다음\s*달\s*(\d{1,2})\s*일", DayOf(1)),
            (r"(?:이번\s*달|이달)\s*(\d{1,2})\s*일", DayOf(0)),
            (r"(\d{1,2})\s*월\s*(?:말일|말)", EndOf),
            (r"다음\s*달\s*(?:말일|말|까지|안에)", MonthEnd(1)),
            (r"(?:이번\s*달|이달)\s*(?:말일|말|까지|안에|안으로|중으로|내로)|월말|말일", MonthEnd(0)),
            (r"연말|올해\s*(?:말|안|까지)", YearEnd),
            (r"(?:다음\s*주|담\s*주|내주|차주)(?:\s*(?:주말|말|안|중|내))?", WeekEnd(1)),
            (r"(?:이번\s*주|요번\s*주|금주)(?:\s*(?:주말|말|안|중|내))?|(?:이번\s*)?주말", WeekEnd(0)),
            (r"(\d{1,2})일까지", DayAlone),
            (r"^(\d{1,2})일$", DayAlone),
        ],
        vague: r"(?:^|[^가-힣])(?:다음\s*(?:회의|미팅|모임|번|에|기회)|조만간|곧|나중|언젠가|추후|차후|빨리|빠른|가능한|되는\s*대로|시간\s*(?:될|날|되면|나면)|미정|봄|여름|가을|겨울)|(?:내년|올해|올)\s*(?:봄|여름|가을|겨울)",
    },
    Lang {
        id: "es",
        days: ["lunes", "martes", "miercoles", "jueves", "viernes", "sabados?", "domingos?"],
        short: NONE,
        numbers: &[
            ("una?", 1), ("dos", 2), ("tres", 3), ("cuatro", 4), ("cinco", 5), ("seis", 6), ("siete", 7), ("ocho", 8), ("nueve", 9), ("diez", 10), ("quince", 15),
        ],
        rules: &[
            (r"\b{d},? (?:de )?(?:la )?(?:proxima semana|semana (?:que viene|proxima|siguiente))\b", Week(1)),
            (r"\b(?:proxima semana|semana (?:que viene|proxima|siguiente)),? (?:el )?{d}\b", Week(1)),
            (r"\b{d},? (?:de )?esta semana\b", Week(0)),
            (r"\besta semana,? (?:el )?{d}\b", Week(0)),
            (r"\b{d},? (?:de )?la semana pasada\b", Week(-1)),
            (r"\b{d} pasado\b", Gone),
            (r"\b(?:este |proximo )?{d}(?: que viene| proximo)?\b", Coming),
            (r"\bpasado manana\b", Plus(2)),
            (r"\besta (?:manana|tarde|noche)\b", Plus(0)),
            (r"\b(?:por|de|en|a) la manana\b", Skip),
            (r"\bmanana\b", Plus(1)),
            (r"\bhoy\b", Plus(0)),
            (r"\b(?:anteayer|antes de ayer)\b", Plus(-2)),
            (r"\bayer\b", Plus(-1)),
            (r"\b(?:en|dentro de) {n} dias?\b", In(1)),
            (r"\b{n} dias? (?:despues|mas tarde)\b", In(1)),
            (r"\b(?:en|dentro de) {n} semanas?\b", In(7)),
            (r"\b{n} semanas? (?:despues|mas tarde)\b", In(7)),
            (r"\b(?:en|dentro de) {n} mes(?:es)?\b", InMonths),
            (r"\bhace {n} dias?\b", Ago(1)),
            (r"\bhace {n} semanas?\b", Ago(7)),
            (r"\bfin(?:al|ales|es)? del? (?:proximo mes|mes (?:que viene|proximo))\b", MonthEnd(1)),
            (r"\b(?:fin(?:al|ales|es)? de(?:l| este)? mes|este mes)\b", MonthEnd(0)),
            (r"\b(?:fin(?:al|ales|es)? de(?:l| este)? ano|este ano)\b", YearEnd),
            (r"\b(?:proxima semana|semana (?:que viene|proxima|siguiente))\b", WeekEnd(1)),
            (r"\b(?:(?:este )?fin(?:al|ales|es)? de (?:la |esta )?semana|esta semana)\b", WeekEnd(0)),
        ],
        vague: r"\b(?:proxim[ao] (?:reunion|vez|junta|encuentro)|pronto|mas adelante|mas tarde|luego|algun dia|primavera|verano|otono|invierno|cuanto antes|lo antes posible|por definir)\b",
    },
    Lang {
        id: "fr",
        days: ["lundis?", "mardis?", "mercredis?", "jeudis?", "vendredis?", "samedis?", "dimanches?"],
        short: NONE,
        numbers: &[
            ("une?", 1), ("deux", 2), ("trois", 3), ("quatre", 4), ("cinq", 5), ("six", 6), ("sept", 7), ("huit", 8), ("neuf", 9), ("dix", 10), ("quinze", 15),
        ],
        rules: &[
            (r"\b{d},? (?:de )?(?:la )?semaine prochaine\b", Week(1)),
            (r"\bsemaine prochaine,? (?:le )?{d}\b", Week(1)),
            (r"\b{d},? (?:de )?cette semaine\b", Week(0)),
            (r"\bcette semaine,? (?:le )?{d}\b", Week(0)),
            (r"\b{d},? (?:de )?(?:la )?semaine derniere\b", Week(-1)),
            (r"\b{d} dernier\b", Gone),
            (r"\b(?:ce )?{d}(?: prochain| qui vient)?\b", Coming),
            (r"\bapres[- ]demain\b", Plus(2)),
            (r"\bavant[- ]hier\b", Plus(-2)),
            (r"\bdemain\b", Plus(1)),
            (r"\baujourd'? ?hui\b|\bce (?:soir|matin)\b", Plus(0)),
            (r"\bhier\b", Plus(-1)),
            (r"\b(?:dans|d'ici|sous) {n} jours?\b", In(1)),
            (r"\b{n} jours? (?:plus tard|apres)\b", In(1)),
            (r"\b(?:dans|d'ici|sous) {n} semaines?\b", In(7)),
            (r"\b{n} semaines? (?:plus tard|apres)\b", In(7)),
            (r"\b(?:dans|d'ici) {n} mois\b", InMonths),
            (r"\bil y a {n} jours?\b", Ago(1)),
            (r"\bil y a {n} semaines?\b", Ago(7)),
            (r"\bfin (?:du )?mois prochain\b", MonthEnd(1)),
            (r"\b(?:fin (?:du |de ce |de |ce )?mois|ce mois(?:-ci)?)\b", MonthEnd(0)),
            (r"\b(?:fin (?:de |d')?(?:l'|cette )?annee|cette annee)\b", YearEnd),
            (r"\bsemaine prochaine\b", WeekEnd(1)),
            (r"\b(?:(?:ce )?week[- ]?end|fin de (?:la |cette )?semaine|cette semaine)\b", WeekEnd(0)),
        ],
        vague: r"\b(?:prochaine? (?:reunion|fois|rendez-vous)|bientot|plus tard|un jour|printemps|ete|automne|hiver|des que possible|au plus vite|au plus tot|a definir)\b",
    },
    Lang {
        id: "pt-BR",
        days: ["segundas?[- ]feiras?", "tercas?[- ]feiras?", "quartas?[- ]feiras?", "quintas?[- ]feiras?", "sextas?[- ]feiras?", "sabados?", "domingos?"],
        short: ["segunda", "terca", "quarta", "quinta", "sexta", "", ""],
        numbers: &[
            ("uma?", 1), ("dois|duas", 2), ("tres", 3), ("quatro", 4), ("cinco", 5), ("seis", 6), ("sete", 7), ("oito", 8), ("nove", 9), ("dez", 10), ("quinze", 15),
        ],
        rules: &[
            (r"\b{d},? (?:d?n?a )?(?:proxima semana|semana (?:que vem|seguinte))\b", Week(1)),
            (r"\b(?:proxima semana|semana (?:que vem|seguinte)),? (?:na )?{d}\b", Week(1)),
            (r"\b{d},? [dn]?es[st]a semana\b", Week(0)),
            (r"\b(?:n?esta|n?essa) semana,? (?:na )?{d}\b", Week(0)),
            (r"\b{d},? (?:d?n?a )?semana passada\b", Week(-1)),
            (r"\b{d} passad[ao]\b", Gone),
            (r"\b(?:esta |n?esta |essa |n?essa |proxim[ao] )?{d}(?: que vem| proxim[ao])?\b", Coming),
            (r"\bdepois de amanha\b", Plus(2)),
            (r"\bamanha\b", Plus(1)),
            (r"\bhoje\b", Plus(0)),
            (r"\b(?:anteontem|antes de ontem)\b", Plus(-2)),
            (r"\bontem\b", Plus(-1)),
            (r"\b(?:em|daqui a|dentro de) {n} dias?\b", In(1)),
            (r"\b{n} dias? (?:depois|mais tarde)\b", In(1)),
            (r"\b(?:em|daqui a|dentro de) {n} semanas?\b", In(7)),
            (r"\b{n} semanas? (?:depois|mais tarde)\b", In(7)),
            (r"\b(?:em|daqui a|dentro de) {n} mes(?:es)?\b", InMonths),
            (r"\b(?:ha {n} dias?)\b", Ago(1)),
            (r"\b{n} dias? atras\b", Ago(1)),
            (r"\b(?:ha {n} semanas?)\b", Ago(7)),
            (r"\b{n} semanas? atras\b", Ago(7)),
            (r"\b(?:fim|final) do (?:proximo mes|mes que vem)\b", MonthEnd(1)),
            (r"\b(?:(?:fim|final) d(?:o|e|este|esse) mes|n?este mes)\b", MonthEnd(0)),
            (r"\b(?:(?:fim|final) d(?:o|e|este|esse) ano|n?este ano)\b", YearEnd),
            (r"\b(?:proxima semana|semana (?:que vem|seguinte))\b", WeekEnd(1)),
            (r"\b(?:(?:fim|final) d(?:e|a|esta|essa) semana|n?esta semana|n?essa semana)\b", WeekEnd(0)),
        ],
        vague: r"\b(?:proxim[ao] (?:reuniao|vez|encontro)|em breve|logo|depois|mais tarde|algum dia|primavera|verao|outono|inverno|assim que (?:possivel|der)|quanto antes|a definir)\b",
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
    let rules = l.rules.iter().map(|(p, r)| (regex(&p.replace("{d}", &day).replace("{n}", &number)), *r)).collect();
    let months = MONTHS.iter().find(|m| m.0 == l.id).map(|(_, long, short)| {
        let names = long.iter().zip(short).map(|(a, b)| either(a, b)).collect::<Vec<_>>().join("|");
        (
            regex(&format!(r"\b(\d{{1,2}})(?:st|nd|rd|th|er|o|º)?,?\s*(?:de |of )?(?:{names})\b\.?(?:,?\s*(?:del? )?(\d{{4}})\b)?")),
            regex(&format!(r"\b(?:{names})\b\.?\s*(\d{{1,2}})(?:st|nd|rd|th)?(?:,?\s*(\d{{4}})\b)?")),
        )
    });
    Reader { id: l.id, own, rules, months }
}

fn regex(p: &str) -> Regex {
    Regex::new(p).unwrap_or_else(|e| panic!("{p}: {e}"))
}

static READERS: LazyLock<Vec<Reader>> = LazyLock::new(|| TABLE.iter().flat_map(|l| [reader(l, true), reader(l, false)]).collect());
static VAGUE: LazyLock<Vec<Regex>> = LazyLock::new(|| TABLE.iter().map(|l| regex(l.vague)).collect());
static YEAR_FIRST: LazyLock<Regex> = LazyLock::new(|| regex(r"(\d{4})\s*(?:[-./]|[年년])\s*(\d{1,2})\s*(?:[-./]|[月월])\s*(\d{1,2})(?:\s*[日일号號])?"));
static YEAR_LAST: LazyLock<Regex> = LazyLock::new(|| regex(r"(\d{1,2})[-./](\d{1,2})[-./](\d{4})"));
static HAN_DAY: LazyLock<Regex> = LazyLock::new(|| regex(r"(내년\s*|来年の?|明年)?(\d{1,2})\s*[月월]\s*(\d{1,2})\s*[日일号號]"));
static SLASH: LazyLock<Regex> = LazyLock::new(|| regex(r"(\d{1,2})/(\d{1,2})"));
static UNTIL_AFTER: LazyLock<Regex> = LazyLock::new(|| regex(r"^\s*(?:\([^)]{1,4}\)\s*)?(?:까지|まで|之前|以前|前|截止|为止)"));
static UNTIL_IN: LazyLock<Regex> = LazyLock::new(|| regex(r"(?:까지|まで|前|截止|为止)$"));
static UNTIL_BEFORE: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?:\b(?:by|until|before|due|due on|due by|deadline:?)\s+(?:the\s+)?|\b(?:para|hasta|antes de)\s+(?:el\s+|la\s+)?|\bantes del\s+|\b(?:pour|avant|jusqu'a|d'ici|d'ici a)\s+(?:le\s+|la\s+)?|\bjusqu'au\s+|\bate\s+(?:o\s+|a\s+)?|\bpara\s+(?:o\s+|a\s+)?|\bantes d[oa]\s+|截止到?)$",
    )
});

/// Small letters without accents, so that a word typed in a hurry is still read.
pub fn fold(text: &str) -> String {
    let one = |c: char| match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        '’' | '‘' => '\'',
        '\u{3000}' | '\u{a0}' | '\u{202f}' => ' ',
        '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        _ => c,
    };
    text.chars().map(|c| one(c.to_lowercase().next().unwrap_or(c))).map(|c| one(c.to_lowercase().next().unwrap_or(c))).collect()
}

fn hangul(c: char) -> bool {
    ('가'..='힣').contains(&c)
}

fn month_first(lang: &str) -> bool {
    !["es", "fr", "pt-BR"].contains(&lang)
}

struct Found {
    at: Range<usize>,
    /// Empty when the words name no real day, such as February 30.
    day: Option<NaiveDate>,
    written: bool,
    skip: bool,
}

struct Ask {
    base: NaiveDate,
    mode: Mode,
}

impl Ask {
    /// A day written without its year.
    fn yearless(&self, on: impl Fn(i32) -> Option<NaiveDate>) -> Option<NaiveDate> {
        let y = self.base.year();
        match self.mode {
            Mode::Due => on(y).filter(|d| *d >= self.base - Duration::days(30)).or_else(|| on(y + 1)),
            Mode::Note => [y, y - 1, y + 1].into_iter().filter_map(on).min_by_key(|d| (*d - self.base).num_days().abs()),
        }
    }

    fn month_day(&self, m: u32, d: u32) -> Option<NaiveDate> {
        self.yearless(|y| NaiveDate::from_ymd_opt(y, m, d))
    }

    fn week(&self, weeks: i64, weekday: i64) -> NaiveDate {
        self.base + Duration::days(weekday - self.base.weekday().num_days_from_monday() as i64 + weeks * 7)
    }

    fn month(&self, n: i64) -> NaiveDate {
        let first = self.base.with_day(1).unwrap_or(self.base);
        first + Months::new(n as u32)
    }

    fn by(&self, rule: Rule, weekday: i64, n: i64) -> Option<NaiveDate> {
        let due = self.mode == Mode::Due;
        let ahead = (weekday - self.base.weekday().num_days_from_monday() as i64).rem_euclid(7);
        match rule {
            Plus(n) => Some(self.base + Duration::days(n)),
            In(days) => Some(self.base + Duration::days(n * days)),
            InMonths => self.base.checked_add_months(Months::new(n as u32)),
            Ago(days) => (!due).then(|| self.base - Duration::days(n * days)),
            Week(weeks) => Some(self.week(weeks, weekday)),
            Coming => Some(self.base + Duration::days(ahead)),
            Gone => Some(self.base + Duration::days(if ahead == 0 { -7 } else { ahead - 7 })),
            WeekEnd(weeks) => due.then(|| self.week(weeks, 6)),
            MonthEnd(n) => due.then(|| day::last_of(self.month(n))),
            YearEnd => due.then(|| NaiveDate::from_ymd_opt(self.base.year(), 12, 31)).flatten(),
            EndOf => due.then(|| self.yearless(|y| NaiveDate::from_ymd_opt(y, n as u32, 1).map(day::last_of))).flatten(),
            DayOf(months) => self.month(months).with_day(n as u32),
            DayAlone if due => (0..3).filter_map(|m| self.month(m).with_day(n as u32)).find(|d| *d >= self.base),
            DayAlone => {
                let before = self.month(0) - Months::new(1);
                (0..3).filter_map(|m| (before + Months::new(m)).with_day(n as u32)).min_by_key(|d| (*d - self.base).num_days().abs())
            }
            Skip => None,
        }
    }
}

fn num(c: &Captures, i: usize) -> u32 {
    c.get(i).and_then(|m| m.as_str().parse().ok()).unwrap_or(0)
}

fn find(low: &str, ask: &Ask, lang: &str) -> Vec<Found> {
    let mut out: Vec<Found> = vec![];
    let free = |out: &[Found], at: &Range<usize>| out.iter().all(|f| at.end <= f.at.start || f.at.end <= at.start);
    let edge = |at: &Range<usize>, bad: fn(char) -> bool| !low[..at.start].chars().next_back().is_some_and(bad) && !low[at.end..].chars().next().is_some_and(bad);
    let ymd = NaiveDate::from_ymd_opt;
    let either = |a: u32, b: u32, on: &dyn Fn(u32, u32) -> Option<NaiveDate>| if month_first(lang) { on(a, b).or_else(|| on(b, a)) } else { on(b, a).or_else(|| on(a, b)) };
    let mut written = |re: &Regex, bad: fn(char) -> bool, on: &dyn Fn(&Captures) -> Option<NaiveDate>| {
        for c in re.captures_iter(low) {
            let at = c.get(0).map_or(0..0, |m| m.range());
            if edge(&at, bad) && free(&out, &at) {
                out.push(Found { at, day: on(&c), written: true, skip: false });
            }
        }
    };
    let digit = |c: char| c.is_ascii_digit();
    written(&YEAR_FIRST, digit, &|c| ymd(num(c, 1) as i32, num(c, 2), num(c, 3)));
    written(&YEAR_LAST, digit, &|c| either(num(c, 1), num(c, 2), &|m, d| ymd(num(c, 3) as i32, m, d)));
    written(&HAN_DAY, digit, &|c| {
        let (m, d) = (num(c, 2), num(c, 3));
        if c.get(1).is_some() { ymd(ask.base.year() + 1, m, d) } else { ask.month_day(m, d) }
    });
    written(&SLASH, |c| c.is_ascii_digit() || c == '/', &|c| either(num(c, 1), num(c, 2), &|m, d| ask.month_day(m, d)));

    let mut order: Vec<&Reader> = READERS.iter().filter(|r| r.own && r.id == lang).collect();
    order.extend(READERS.iter().filter(|r| !r.own && r.id != lang));
    let before = out.len();
    for r in order {
        if let Some((day_first, name_first)) = &r.months {
            for (re, name_at, day_at) in [(day_first, 2, 1), (name_first, 1, 13)] {
                for c in re.captures_iter(low) {
                    let at = c.get(0).map_or(0..0, |m| m.range());
                    let Some(m) = (0..12).find(|i| c.get(name_at + i).is_some()) else { continue };
                    if edge(&at, digit) && free(&out, &at) {
                        let (m, d) = (m as u32 + 1, num(&c, day_at));
                        let day = if c.get(14).is_some() { ymd(num(&c, 14) as i32, m, d) } else { ask.month_day(m, d) };
                        out.push(Found { at, day, written: true, skip: false });
                    }
                }
            }
        }
        let numbers = TABLE.iter().find(|l| l.id == r.id).map_or(&[][..], |l| l.numbers);
        for (re, rule) in &r.rules {
            for c in re.captures_iter(low) {
                let at = c.get(0).map_or(0..0, |m| m.range());
                // 안내일정 holds the word for tomorrow.
                let inside = r.id == "ko" && low[at.clone()].starts_with(hangul) && low[..at.start].ends_with(hangul);
                if inside || !free(&out, &at) {
                    continue;
                }
                let weekday = (0..7).find(|i| c.get(i + 1).is_some()).unwrap_or(0) as i64;
                let word = c.get(1).map_or("", |m| m.as_str());
                let n = word.parse().ok().or_else(|| numbers.iter().find(|(w, _)| whole(w, word)).map(|(_, n)| *n)).unwrap_or(0);
                out.push(Found { at, day: ask.by(*rule, weekday, n), written: false, skip: matches!(rule, Skip) });
            }
        }
        if out[before..].iter().any(|f| !f.skip) {
            break;
        }
    }
    out.retain(|f| !f.skip);
    out
}

/// Whether the word is one of the small pattern `w`, which is made of `|` and `x?` only.
fn whole(w: &str, word: &str) -> bool {
    w.split('|').any(|w| match w.strip_suffix('?') {
        Some(long) => long == word || long.char_indices().next_back().is_some_and(|(i, _)| &long[..i] == word),
        None => w == word,
    })
}

/// Reads one expression, such as the words a model took out of a line.
pub fn read(text: &str, base: NaiveDate, mode: Mode, lang: &str) -> Day {
    let low = fold(text.trim());
    if low.is_empty() {
        return Day::Unnamed;
    }
    let found = find(&low, &Ask { base, mode }, lang);
    let written: Vec<Option<NaiveDate>> = found.iter().filter(|f| f.written).map(|f| f.day).collect();
    if written.windows(2).any(|w| w[0] != w[1]) {
        return Day::Unread;
    }
    match found.iter().find(|f| f.written).or(found.first()) {
        Some(f) => f.day.map_or(Day::Unread, Day::On),
        None if VAGUE.iter().any(|v| v.is_match(&low)) => Day::Unnamed,
        None => Day::Unread,
    }
}

/// The first day named anywhere in a line.
pub fn first_in(line: &str, base: NaiveDate, mode: Mode, lang: &str) -> Option<NaiveDate> {
    let mut found = find(&fold(line), &Ask { base, mode }, lang);
    found.sort_by_key(|f| f.at.start);
    found.iter().find_map(|f| f.day)
}

/// The day a line says something has to be done by.
pub fn until(line: &str, base: NaiveDate, lang: &str) -> Option<NaiveDate> {
    let low = fold(line);
    let by = |f: &&Found| UNTIL_IN.is_match(&low[f.at.clone()]) || UNTIL_AFTER.is_match(&low[f.at.end..]) || UNTIL_BEFORE.is_match(&low[..f.at.start]);
    find(&low, &Ask { base, mode: Mode::Due }, lang).iter().filter(by).find_map(|f| f.day)
}
