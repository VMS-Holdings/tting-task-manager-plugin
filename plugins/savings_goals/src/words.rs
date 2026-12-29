//! Words people use, in every language of the app. Patterns are in lower case without accents. `#` is a number of one or two
//! digits, a last `*` takes the rest of the word, and a space may be missing next to `#`, `/` and in languages that write without spaces.
use std::ops::Range;

pub const TODAY: &[&str] = &["오늘", "today", "本日", "今日", "今天", "hoy", "aujourd'hui", "hoje"];
pub const TOMORROW: &[&str] = &["내일", "tomorrow", "明日", "明天", "manana", "demain", "amanha"];
pub const YESTERDAY: &[&str] = &["어제", "yesterday", "昨日", "昨天", "ayer", "hier", "ontem"];

pub fn months(lang: &str) -> &'static [&'static [&'static str]; 12] {
    match lang {
        "es" => &[&["enero", "ene"], &["febrero", "feb"], &["marzo", "mar"], &["abril", "abr"], &["mayo", "may"], &["junio", "jun"], &["julio", "jul"], &["agosto", "ago"], &["septiembre", "setiembre", "sept", "sep"], &["octubre", "oct"], &["noviembre", "nov"], &["diciembre", "dic"]],
        "fr" => &[&["janvier", "janv", "jan"], &["fevrier", "fevr", "fev"], &["mars"], &["avril", "avr"], &["mai"], &["juin"], &["juillet", "juil"], &["aout"], &["septembre", "sept"], &["octobre", "oct"], &["novembre", "nov"], &["decembre", "dec"]],
        "pt-BR" => &[&["janeiro", "jan"], &["fevereiro", "fev"], &["marco", "mar"], &["abril", "abr"], &["maio", "mai"], &["junho", "jun"], &["julho", "jul"], &["agosto", "ago"], &["setembro", "set"], &["outubro", "out"], &["novembro", "nov"], &["dezembro", "dez"]],
        _ => &[&["january", "jan"], &["february", "feb"], &["march", "mar"], &["april", "apr"], &["may"], &["june", "jun"], &["july", "jul"], &["august", "aug"], &["september", "sept", "sep"], &["october", "oct"], &["november", "nov"], &["december", "dec"]],
    }
}

fn plain(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        '’' => '\'',
        c => c,
    }
}

/// The text the patterns are held against, letter for letter.
pub fn low(c: &[char]) -> Vec<char> {
    c.iter().map(|x| plain(x.to_lowercase().next().unwrap_or(*x))).collect()
}

/// A letter of a language that writes with spaces between words.
pub fn latin(c: char) -> bool {
    c.is_alphabetic() && (c as u32) < 0x250
}

pub fn hangul(c: char) -> bool {
    ('가'..='힣').contains(&c)
}

/// The pattern at `i`: where it ends, and the number in it.
pub fn at(low: &[char], i: usize, pattern: &str) -> Option<(usize, Option<u32>)> {
    let digit = |j: usize| low.get(j).is_some_and(char::is_ascii_digit);
    let first = pattern.chars().next()?;
    if first != '#' && low.get(i) != Some(&first) {
        return None;
    }
    let before = i.checked_sub(1).map(|b| low[b]);
    if first == '#' && (before.is_some_and(|b| b.is_ascii_digit()) || (i > 1 && digit(i - 2) && before.is_some_and(|b| ".,/-:".contains(b)))) {
        return None;
    }
    if latin(first) && before.is_some_and(latin) {
        return None;
    }
    if "월연년주月年週周".contains(first) && before.is_some_and(|b| b.is_ascii_digit() || hangul(b)) {
        return None;
    }
    if "월연년주月年週周".contains(pattern) && before.is_some_and(char::is_alphabetic) {
        return None;
    }
    let (mut j, mut number, mut last, mut open) = (i, None, ' ', false);
    let mut pattern = pattern.chars().peekable();
    while let Some(p) = pattern.next() {
        match p {
            '#' => {
                let len = low[j.min(low.len())..].iter().take_while(|x| x.is_ascii_digit()).count();
                if !(1..=2).contains(&len) {
                    return None;
                }
                number = Some(low[j..j + len].iter().collect::<String>().parse().ok()?);
                j += len;
                if [".", ","].iter().any(|s| low.get(j).is_some_and(|x| s.contains(*x))) && digit(j + 1) {
                    return None;
                }
                let tail: String = low[j..].iter().take_while(|x| latin(**x) || "ºª°".contains(**x)).collect();
                if ["st", "nd", "rd", "th", "er", "º", "ª", "°"].contains(&tail.as_str()) {
                    j += tail.chars().count();
                }
            }
            ' ' => {
                let from = j;
                while low.get(j).is_some_and(|x| x.is_whitespace() || *x == '-') {
                    j += 1;
                }
                let next = pattern.peek().copied().unwrap_or(' ');
                if j == from && latin(last) && (latin(next) || next == '#') {
                    return None;
                }
            }
            '*' => open = true,
            _ => {
                if low.get(j) != Some(&p) {
                    return None;
                }
                j += 1;
            }
        }
        last = p;
    }
    if open {
        while low.get(j).is_some_and(|x| latin(*x)) {
            j += 1;
        }
    } else if latin(last) && low.get(j).is_some_and(|x| latin(*x)) {
        return None;
    }
    Some((j, number))
}

pub fn all(low: &[char], patterns: &[&str]) -> Vec<(Range<usize>, Option<u32>)> {
    let mut out: Vec<(Range<usize>, Option<u32>)> = vec![];
    for i in 0..low.len() {
        out.extend(patterns.iter().filter_map(|p| at(low, i, p)).max_by_key(|f| f.0).map(|(end, n)| (i..end, n)));
    }
    out
}

pub fn has(low: &[char], patterns: &[&str]) -> bool {
    (0..low.len()).any(|i| patterns.iter().any(|p| at(low, i, p).is_some()))
}

/// At most `max` letters, without half a word at the end.
pub fn clip(text: &str, max: usize) -> String {
    let c: Vec<char> = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().collect();
    if c.len() <= max {
        return c.into_iter().collect();
    }
    let cut = if c[max] == ' ' { max } else { c[..max].iter().rposition(|x| *x == ' ').filter(|n| *n > 0).unwrap_or(max) };
    c[..cut].iter().collect::<String>().trim_end_matches([' ', ',', '、', '，']).into()
}

/// A year said without its number, as years from this one.
pub const YEARS: &[(&str, i32)] = &[
    ("내년", 1), ("내후년", 2), ("올해", 0), ("작년", -1), ("지난해", -1), ("next year", 1), ("of next year", 1), ("this year", 0), ("last year", -1), ("来年", 1), ("再来年", 2), ("今年", 0), ("去年", -1), ("明年", 1), ("后年", 2), //
    ("ano que viene", 1), ("del ano que viene", 1), ("el ano que viene", 1), ("proximo ano", 1), ("del proximo ano", 1), ("el proximo ano", 1), ("este ano", 0), ("de este ano", 0), ("ano pasado", -1), ("del ano pasado", -1), //
    ("annee prochaine", 1), ("l'annee prochaine", 1), ("de l'annee prochaine", 1), ("l'an prochain", 1), ("de l'an prochain", 1), ("cette annee", 0), ("de cette annee", 0), ("l'annee derniere", -1), ("de l'annee derniere", -1), //
    ("ano que vem", 1), ("do ano que vem", 1), ("no ano que vem", 1), ("do proximo ano", 1), ("deste ano", 0), ("do ano passado", -1), ("ano passado", -1),
];
pub const YEAR_END: &[&str] = &["연말", "end of the year", "end of year", "year end", "年末", "年底", "fin de ano", "finales de ano", "fin d'annee", "fin de l'annee", "fim do ano", "fim de ano", "final do ano"];
pub const MONTHS_ON: &[&str] = &["#개월 뒤", "#개월 후", "#개월 안", "#달 뒤", "#달 후", "in # months", "# months from now", "#か月後", "#ヶ月後", "#カ月後", "#个月后", "#个月之后", "en # meses", "dentro de # meses", "dans # mois", "d'ici # mois", "em # meses", "daqui a # meses"];
pub const YEARS_ON: &[&str] = &["#년 뒤", "#년 후", "in # years", "#年後", "#年后", "en # anos", "dentro de # anos", "dans # ans", "em # anos", "daqui a # anos"];
pub const NEXT_MONTH: &[&str] = &["다음 달", "next month", "来月", "下个月", "mes que viene", "el mes que viene", "proximo mes", "mois prochain", "le mois prochain", "mes que vem", "no mes que vem"];
/// Before a month that something is due in.
pub const DUE_BEFORE: &[&str] = &[
    "by", "in", "until", "till", "before", "for", "next", "by next", "by the end of", "before the end of", "by early", "en", "para", "hasta", "antes de", "para finales de", "a finales de", "pour", "avant", "d'ici", "d'ici a", "jusqu'en", "jusqu'a", "pour fin", "d'ici fin", "em", "ate", "ate o fim de",
];
/// After a month in languages that put it there.
pub const DUE_AFTER: &[&str] = &["까지", "말까지", "초까지", "중순까지", "전까지", "안에", "말에", "초에", "말", "초", "에", "쯤", "までに", "まで", "末までに", "末まで", "末", "に", "底之前", "底前", "底", "之前", "以前", "前"];
/// Around a month that something starts in, or that is over.
pub const NOT_DUE_BEFORE: &[&str] = &["지난", "from", "since", "starting", "last", "先", "去", "上", "desde", "a partir de", "a partir", "depuis", "a partir de"];
pub const NOT_DUE_AFTER: &[&str] = &["부터", "から", "起", "开始", "以来"];

pub const SAVED: &[&str] = &["이미", "모은", "모았", "모아 둔", "모아둔", "있음", "있어", "있고", "already", "have", "saved", "set aside", "ある", "あり", "貯まって", "貯めた", "已有", "已经", "已存", "现在有", "目前有", "tengo", "ya", "ahorrados", "j'ai", "deja", "tenho", "ja", "guardados"];
pub const NOW: &[&str] = &["지금", "현재", "now", "right now", "so far", "今", "現在", "现在", "目前", "ahora", "maintenant", "agora"];
pub const MONTHLY: &[&str] = &["매달", "달마다", "매월", "한 달에", "a month", "per month", "every month", "each month", "monthly", "毎月", "月々", "ひと月に", "月に", "每月", "每个月", "一个月", "al mes", "cada mes", "por mes", "mensuales", "par mois", "chaque mois", "mensuels"];
/// Says how much can be saved, not what for.
pub const CAPACITY: &[&str] = &["모을 수 있", "저축할 수 있", "저금할 수 있", "can save", "can put", "can set aside", "貯められ", "貯金でき", "能存", "可以存", "puedo ahorrar", "puedo guardar", "peux economiser", "peux epargner", "peux mettre", "consigo guardar", "consigo juntar", "consigo economizar", "posso guardar", "posso juntar"];
pub const SPENT: &[&str] = &["썼어", "썼다", "썼음", "쓴 돈", "샀어", "샀다", "결제했", "spent", "bought", "paid", "使った", "買った", "花了", "买了", "gaste", "compre", "j'ai depense", "j'ai achete", "gastei", "comprei"];
/// Words around a goal that are not its name.
pub const FILL: &[&str] = &[
    "모으고 싶어요", "모으고 싶어", "모으고 싶다", "모으기", "모으는 중", "모으자", "모을래", "모을 거야", "모아야 해", "모아야", "모았어요", "모았어", "모았음", "있어요", "까지", "천천히", "언젠가", "하고 싶어요", "하고 싶어", "가고 싶어요", "가고 싶어", "사고 싶어요", "사고 싶어", "위해서", "위해", "필요해요", "필요해", "따로", //
    "save up for", "saving up for", "saving for", "save for", "i want to", "i need", "no rush", "no hurry", "slowly", "someday", "ゆっくり", "いつか", "貯めたい", "貯める", "貯金する", "貯金", "ずつ", "欲しい", "慢慢存", "慢慢", "不急", "存钱", "存够", "攒够", "攒", "总有一天", "想要", "想买", "想去", //
    "ahorrar para", "ahorrar", "sin prisa", "algun dia", "economiser pour", "epargner pour", "economiser", "epargner", "tranquillement", "sans me presser", "sans urgence", "un jour", "juntar para", "guardar para", "economizar para", "juntar", "sem pressa", "algum dia",
];
/// Words that a name neither starts nor ends with.
pub const EDGE: &[&str] = &[
    "씩", "을", "를", "은", "는", "이", "가", "에", "도", "정도", "쯤", "약", "총", "안에", "전에", "돈", "목표", "해", "하기", "할", "용", "금액은", "목표는", "for", "a", "an", "the", "by", "to", "of", "in", "on", "with", "at", "and", "i", "want", "need", "my", "about", "goal", "save", "saving", //
    "para", "un", "una", "unos", "de", "del", "en", "por", "y", "el", "la", "los", "las", "quiero", "necesito", "pour", "une", "des", "le", "les", "du", "d", "et", "je", "veux", "environ", "um", "uma", "o", "os", "as", "do", "da", "em", "e", "ate", "quero", "preciso", "ahora", "maintenant", "agora", "or", "but", "pero", "mais", "mas",
];

/// The first kind with a word in the text. An insurance for a car is a bill, not a car.
pub const KINDS: &[(&str, &[&str])] = &[
    ("bill", &["보험", "세금", "학비", "등록금", "재산세", "insurance", "tax", "taxes", "tuition", "保険", "税金", "学費", "車検", "保险", "税", "学费", "seguro", "impuesto", "impuestos", "matricula", "assurance", "impot", "impots", "taxe", "scolarite", "imposto", "impostos", "ipva", "iptu", "mensalidade"]),
    ("emergency", &["비상금", "비상", "emergency", "rainy day", "非常用", "緊急", "予備費", "应急", "备用金", "紧急", "emergencia", "emergencias", "imprevistos", "urgence", "imprevus", "precaution"]),
    ("event", &["결혼", "생신", "생일", "선물", "기념일", "주년", "환갑", "칠순", "돌잔치", "wedding", "birthday", "gift", "gifts", "present", "presents", "anniversary", "結婚", "誕生日", "プレゼント", "記念", "贈り物", "结婚", "婚礼", "生日", "礼物", "周年", "纪念", "boda", "cumpleanos", "regalo", "regalos", "aniversario", "mariage", "anniversaire", "cadeau", "cadeaux", "casamento", "presente", "presentes"]),
    ("gadget", &["노트북", "컴퓨터", "폰", "카메라", "태블릿", "장비", "laptop", "computer", "phone", "camera", "tablet", "gear", "ノートパソコン", "パソコン", "スマホ", "カメラ", "タブレット", "用品", "笔记本", "电脑", "手机", "相机", "平板", "装备", "portatil", "ordenador", "movil", "camara", "tableta", "equipo", "ordinateur", "telephone", "appareil photo", "tablette", "materiel", "notebook", "computador", "celular", "equipamento"]),
    ("travel", &["여행", "휴가", "항공권", "trip", "travel", "vacation", "holiday", "flight", "旅行", "航空券", "旅游", "度假", "机票", "viaje", "vacaciones", "voyage", "vacances", "viagem", "ferias"]),
    ("study", &["수업", "강의", "학원", "자격증", "유학", "course", "class", "lessons", "certificate", "study", "講座", "教室", "資格", "留学", "课程", "培训", "考证", "curso", "clases", "cours", "formation", "aulas"]),
    ("car", &["자동차", "중고차", "새 차", "차량", "car", "車", "汽车", "买车", "coche", "voiture", "carro"]),
    ("home", &["이사", "보증금", "전세", "월세", "내 집", "집 ", "인테리어", "house", "home", "deposit", "moving", "rent", "引っ越し", "敷金", "住宅", "マイホーム", "搬家", "押金", "买房", "房子", "首付", "casa", "mudanza", "fianza", "piso", "maison", "demenagement", "caution", "appartement", "mudanca", "apartamento", "imovel"]),
];

/// Not to be put off, although a word for putting off is in it.
pub const KEEP_NOT_LATE: &[&str] = &["미루면 안", "미루지", "늦으면 안", "늦어지면 안", "늦추지", "can't wait", "cannot wait", "can't be late", "can't move", "cannot move", "don't delay", "don't postpone", "not be late", "遅れられない", "遅らせない", "延ばせない", "不能推", "不能晚", "不能等", "别推", "no puede esperar", "no se puede aplazar", "no aplazar", "ne peut pas attendre", "ne pas reporter", "nao pode esperar", "nao pode atrasar", "nao adiar"];
pub const KEEP: &[&str] = &["꼭", "반드시", "제때", "그대로", "지켜", "must", "on time", "definitely", "for sure", "keep", "has to", "have to", "as it is", "as is", "必ず", "絶対", "間に合", "予定通り", "そのまま", "一定", "必须", "务必", "按时", "准时", "保持", "si o si", "sin falta", "a tiempo", "tiene que", "tal cual", "absolument", "imperativement", "a temps", "a l'heure", "doit", "tel quel", "sem falta", "a tempo", "no prazo", "tem que", "como esta"];
pub const LET: &[&str] = &["급하지", "안 급해", "늦어도 돼", "늦어도 괜찮", "늦어도 상관", "천천히", "미뤄", "미루", "나중에", "not urgent", "isn't urgent", "no rush", "no hurry", "can wait", "later", "postpone", "push back", "delay", "急がな", "急ぎではな", "急ぎじゃな", "急ぎませ", "遅れても", "遅くても", "ゆっくり", "後回し", "後でいい", "延ばして", "不急", "不着急", "不用急", "不用着急", "可以等", "可以晚", "推迟", "晚点", "慢慢", "以后再", "no es urgente", "no corre prisa", "no hay prisa", "sin prisa", "puede esperar", "mas tarde", "aplazar", "retrasar", "pas urgent", "pas presse", "pas pressee", "peut attendre", "plus tard", "reporter", "sans urgence", "nao e urgente", "sem pressa", "nao tem pressa", "pode esperar", "mais tarde", "adiar"];
/// Words in the name of a goal that do not tell it from another one.
pub const COMMON: &[&str] = &["new", "the", "for", "my", "our", "and", "of", "to", "in", "on", "fund", "de", "del", "la", "el", "los", "las", "para", "un", "una", "nuevo", "nueva", "le", "les", "des", "du", "une", "pour", "nouveau", "nouvel", "nouvelle", "novo", "nova", "um", "uma", "do", "da", "dos", "das", "os", "as"];
