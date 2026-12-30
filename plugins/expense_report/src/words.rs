//! Names of shops compared, and the kinds of trade that may have nothing to do with work.

const HALF_KANA: &str = "。「」、・ヲァィゥェォャュョッーアイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン";

/// Lower case, without accents, and with the wide letters and half-width kana of statements in their usual form.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{3000}' => out.push(' '),
            '！'..='～' => out.extend(char::from_u32(c as u32 - 0xFEE0).into_iter().flat_map(char::to_lowercase)),
            '\u{FF61}'..='\u{FF9D}' => out.extend(HALF_KANA.chars().nth(c as usize - 0xFF61)),
            'ﾞ' | 'ﾟ' => {
                let last = out.pop();
                out.extend(last.map(|l| voiced(l, c == 'ﾞ')));
            }
            '\u{300}'..='\u{36F}' => {}
            _ => out.extend(c.to_lowercase().map(plain)),
        }
    }
    out
}

fn voiced(c: char, soft: bool) -> char {
    let up = match (c, soft) {
        ('ウ', true) => return 'ヴ',
        ('カ'..='ト' | 'ハ'..='ホ', true) => 1,
        ('ハ'..='ホ', false) => 2,
        _ => 0,
    };
    char::from_u32(c as u32 + up).unwrap_or(c)
}

fn plain(c: char) -> char {
    match c {
        'à'..='å' => 'a',
        'ç' => 'c',
        'è'..='ë' => 'e',
        'ì'..='ï' => 'i',
        'ñ' => 'n',
        'ò'..='ö' => 'o',
        'ù'..='ü' => 'u',
        'ý' | 'ÿ' => 'y',
        _ => c,
    }
}

const FORMS: [&str; 28] = [
    "유한책임회사", "주식회사", "유한회사", "합자회사", "합명회사", "재단법인", "사단법인", "(주)", "(유)", "(재)", "(사)", "(합)", "㈜", "株式会社", "有限会社", "合同会社", "合資会社", "(株)", "(有)", "(同)", "㈱", "㈲",
    "股份有限公司", "有限责任公司", "有限責任公司", "有限公司", "주)", "(주",
];
const LATIN_FORMS: [&str; 20] = [
    "inc", "incorporated", "ltd", "llc", "llp", "corp", "corporation", "gmbh", "ltda", "sarl", "srl", "eurl", "sasu", "eireli", "plc", "pty", "pte", "coltd", "sociedad anonima", "societe anonyme",
];
/// Also ordinary words or initials, so they only count at the end of a name.
const LAST_FORMS: [&str; 17] = ["co", "company", "limited", "sa", "sas", "sl", "slu", "ag", "kg", "ohg", "bv", "nv", "oy", "ab", "cv", "cia", "s.p.a."];

/// Without the form of the company, spaces and marks, in lower case. The name itself when nothing is left.
pub fn tidy(shop: &str) -> String {
    let mut name = fold(shop.trim());
    let whole = name.clone();
    for form in FORMS {
        name = match form {
            // Statements cut long names, and with them one half of the brackets.
            "주)" => name.trim_start().strip_prefix(form).map(String::from).unwrap_or(name),
            "(주" => name.trim_end().strip_suffix(form).map(String::from).unwrap_or(name),
            _ => name.replace(form, " "),
        };
    }
    let dotless = |w: &str| w.replace('.', "");
    let mut words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric() && c != '.' && c != '\'').filter(|w| w.chars().any(char::is_alphanumeric)).collect();
    words.retain(|w| !LATIN_FORMS.contains(&dotless(w).as_str()));
    while words.last().is_some_and(|w| LAST_FORMS.contains(w) || LAST_FORMS.contains(&dotless(w).as_str())) {
        words.pop();
        // As in `S.A. de C.V.`
        words.pop_if(|w| *w == "de");
    }
    let name: String = words.concat().chars().filter(|c| c.is_alphanumeric()).collect();
    if name.is_empty() { whole } else { name }
}

/// Same tidy name, one inside the other (two letters or more), or a Dice value of letter pairs of 0.6 and up.
pub fn alike(a: &str, b: &str) -> bool {
    let (a, b) = (tidy(a), tidy(b));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }
    let (short, long) = if a.chars().count() <= b.chars().count() { (&a, &b) } else { (&b, &a) };
    if short.chars().count() < 2 {
        return false;
    }
    if long.contains(short.as_str()) {
        return true;
    }
    let (x, mut y) = (pairs(&a), pairs(&b));
    let all = x.len() + y.len();
    let mut same = 0;
    for p in x {
        if let Some(at) = y.iter().position(|q| *q == p) {
            y.swap_remove(at);
            same += 1;
        }
    }
    same * 2 * 10 >= all * 6
}

fn pairs(name: &str) -> Vec<(char, char)> {
    name.chars().zip(name.chars().skip(1)).collect()
}

/// Words that say enough wherever they stand in a name written without spaces.
const INSIDE: [&str; 78] = [
    "유흥", "단란주점", "룸살롱", "룸싸롱", "나이트클럽", "카바레", "콜라텍", "노래방", "노래연습", "노래주점", "노래바", "노래타운", "노래클럽", "가라오케", "칵테일바", "골프", "마사지", "안마시술", "안마방", "스포츠안마", "사우나", "찜질방", "카지노", "복권", "로또",
    "스포츠토토", "경마장", "경마공원", "경륜장", "경정장", "마권", "게임", "오락실", "pc방", "피시방", "귀금속", "금은방", "보석상", "주얼리", "쥬얼리", "성인용품",
    "キャバクラ", "ナイトクラブ", "ホストクラブ", "カラオケ", "ゴルフ", "マッサージ", "カジノ", "宝くじ", "ゲーム", "パチンコ", "スロット", "麻雀", "雀荘", "宝石", "貴金属", "ジュエリー", "競馬", "競輪", "競艇", "風俗",
    "酒吧", "夜总会", "卡拉ok", "歌厅", "舞厅", "高尔夫", "按摩", "足疗", "足浴", "洗浴", "桑拿", "赌场", "彩票", "游戏", "网吧", "珠宝", "首饰",
];
/// Words too short to be looked for in names, but clear in the trade.
const TRADES: [&str; 9] = ["주점", "노래", "오락", "보석", "안마", "娱乐", "スナック", "バー", "パブ"];
/// Whole words of kana: `バー` is also in `ハンバーガー`.
const KANA: [&str; 11] = ["バー", "パブ", "スナック", "サウナ", "ガールズバー", "ワインバー", "カクテルバー", "ショットバー", "スナックバー", "ミュージックバー", "メンズエステ"];
/// Words and phrases of the languages that put spaces between words, without accents.
const WORDS: [&str; 91] = [
    "pub", "bars", "pubs", "nightclub", "nightclubs", "night club", "night clubs", "strip club", "gentlemen s club", "cocktail", "cocktails", "cocktail lounge", "karaoke", "ktv", "golf", "massage", "massages", "day spa", "spa massage", "sauna", "casino", "casinos", "gambling", "betting",
    "bookmaker", "bookmakers", "lottery", "lotteries", "lotto", "bingo", "racetrack", "arcade", "arcades", "gaming", "video game", "video games", "videogame", "videogames", "game shop", "game store", "games", "jewel", "jewels", "jewelry", "jewellery", "jeweler", "jewelers", "jeweller", "jewellers",
    "discotheque", "discotheques", "disco", "boite de nuit", "boites de nuit", "loterie", "loteries", "paris sportifs", "jeux video", "jeux d argent", "salle de jeux", "bijouterie", "bijouteries", "bijoutier", "joaillerie", "joaillier",
    "discoteca", "discotecas", "club nocturno", "masaje", "masajes", "loteria", "loterias", "apuestas", "videojuegos", "juegos de azar", "salon de juegos", "joyeria", "joyerias", "joyero",
    "boate", "casa noturna", "golfe", "massagem", "massagens", "cassino", "lotericas", "loterica", "apostas", "joalheria", "joalherias", "fliperama",
];
/// Next to one of these a bar is a place to eat, or no place at all.
const NOT_A_BAR: [&str; 40] = [
    "salad", "snack", "coffee", "espresso", "juice", "sushi", "sandwich", "tea", "milk", "candy", "chocolate", "nail", "brow", "breakfast", "code", "association", "exam", "stool", "grill", "restaurant", "restaurants", "restaurante", "restaurantes", "bistro", "brasserie", "cafe", "cafes", "cafeteria",
    "lanchonete", "lanches", "padaria", "tapas", "salades", "jus", "ongles", "sucos", "zumos", "steel", "tabac", "tapioca",
];

/// The trade or the shop is one of the words for bars, karaoke, golf, massage, casinos, lotteries, games, jewels … in seven languages.
pub fn off_work(shop: &str, trade: &str) -> bool {
    let trade_text = fold(trade).replace("스낵바", "");
    TRADES.iter().any(|w| match *w {
        "バー" | "パブ" | "スナック" => false,
        _ => trade_text.contains(w),
    }) || [fold(shop), trade_text].iter().any(|t| says(t))
}

fn says(text: &str) -> bool {
    let close: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if INSIDE.iter().any(|w| close.contains(w)) {
        return true;
    }
    if runs(text, |c| ('ァ'..='ヺ').contains(&c) || c == 'ー').iter().any(|r| KANA.contains(&r.as_str())) {
        return true;
    }
    let words = runs(text, |c| c.is_alphanumeric() && (c as u32) < 0x250);
    // A chain of food shops in French carries the word for a casino.
    let food = words.iter().any(|w| w.starts_with("supermarch") || w == "supermarket" || w == "hypermarche");
    let line = format!(" {} ", words.join(" "));
    if WORDS.iter().any(|w| line.contains(&format!(" {w} ")) && !(food && *w == "casino")) {
        return true;
    }
    words.iter().any(|w| w == "bar") && !words.iter().any(|w| NOT_A_BAR.contains(&w.as_str()))
}

fn runs(text: &str, of: impl Fn(char) -> bool) -> Vec<String> {
    text.split(|c| !of(c)).filter(|r| !r.is_empty()).map(String::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_lose_the_form_of_the_company() {
        for (from, to) in [
            ("(주)한빛 식당", "한빛식당"), ("주식회사 한빛식당", "한빛식당"), ("한빛식당㈜", "한빛식당"), ("（주）한빛-식당", "한빛식당"), ("주)한빛식당", "한빛식당"), ("한빛식당(주", "한빛식당"),
            ("Hanbit Foods, Inc.", "hanbitfoods"), ("Hanbit Foods Co., Ltd.", "hanbitfoods"), ("Hanbit GmbH & Co. KG", "hanbit"), ("Luz Azul S.A.", "luzazul"), ("Luz Azul, S.A. de C.V.", "luzazul"),
            ("Pão Bom Ltda.", "paobom"), ("Café Lune SARL", "cafelune"), ("Forno S.p.A.", "forno"), ("Morning Spa", "morningspa"), ("Coop Limited Books", "cooplimitedbooks"),
            ("株式会社ひかり", "ひかり"), ("ひかり商店（株）", "ひかり商店"), ("ﾋｶﾘ ﾃﾞﾝｷ", "ヒカリデンキ"), ("光明贸易有限公司", "光明贸易"), ("ＡＢＣ　Books", "abcbooks"),
            ("(주)", "(주)"), ("Inc.", "inc."), ("***", "***"), ("  ", ""),
        ] {
            assert_eq!(tidy(from), to, "{from}");
        }
    }

    #[test]
    fn names_that_are_alike() {
        for (a, b, yes) in [
            ("(주)한빛 식당", "한빛식당", true), ("한빛식당", "한빛식당성수점", true), ("한빛식당성수점", "한빛식당서울점", false), ("푸른카페", "푸른식당", false),
            ("한", "한빛", false), ("한", "한", true), ("", "", false), ("", "한빛", false), ("CAFE LUNE", "Café Lune", true), ("Hanbit Books Seoul", "Hanbit Book Seoul", true),
        ] {
            assert_eq!(alike(a, b), yes, "{a} / {b}");
            assert_eq!(alike(b, a), yes, "{b} / {a}");
        }
        assert!(alike("abcd", "abce") && !alike("abcd", "abef"), "0.67 and 0.33");
        assert!(alike("abcdef", "abcdxy"), "0.6 is enough");
    }

    #[test]
    fn trades_that_may_have_nothing_to_do_with_work() {
        for (shop, trade) in [
            ("달빛", "유흥주점"), ("달빛노래방", ""), ("", "노래연습장"), ("달빛 스크린골프", ""), ("", "안마시술소"), ("", "귀금속"), ("별 PC방", ""), ("", "일반주점"), ("행운 복권방", ""),
            ("Moon Bar", ""), ("The Moon Pub", ""), ("", "Drinking places (bars, taverns)"), ("Moon Karaoke", ""), ("", "Golf courses"), ("", "Video Games"), ("Moon Jewelers", ""),
            ("ｶﾗｵｹ月", ""), ("ガールズバー月", ""), ("", "パチンコ店"), ("バー 月", ""), ("月光KTV", ""), ("月光酒吧", ""), ("", "珠宝首饰"), ("月光卡拉OK", ""),
            ("", "Boîte de nuit"), ("Bijouterie Lune", ""), ("Lotería Luna", ""), ("", "Casa de apuestas"), ("Boate Lua", ""), ("", "Lotérica"), ("Joalheria Lua", ""), ("Casino Lune", ""),
        ] {
            assert!(off_work(shop, trade), "{shop} / {trade}");
        }
        for (shop, trade) in [
            ("카페 온새미", "커피전문점"), ("마루전자", "가전제품"), ("성안 마을식당", "한식"), ("안마을 식당", "한식"), ("다온주유소", "주유소"), ("남경마트", "슈퍼마켓"), ("새 경정비", "자동차정비"), ("한빛분식", "일반음식점"),
            ("Moon Barber", "Barber shop"), ("Barcelona Tiles", ""), ("Public Library", ""), ("Salad Bar Green", ""), ("Bar Association", ""), ("Bar Restaurante Sol", ""), ("Café Bar Sol", ""), ("Republic Print", ""), ("Barista Coffee", ""),
            ("Forno SpA", ""), ("ハンバーガー月", "飲食店"), ("パブリック書店", ""), ("バーベキュー月", ""), ("月光书店", "图书"), ("Supermarché du Casino", ""), ("", ""), ("\u{0}\u{FFFD}", "%%"),
        ] {
            assert!(!off_work(shop, trade), "{shop} / {trade}");
        }
    }
}
