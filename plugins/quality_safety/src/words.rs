//! What words mean without a model, in seven languages: kinds of dangerous work, and "the rest is fine".
pub const KINDS: [&str; 6] = ["high", "hot", "confined", "isolation", "dig", "live"];

/// Beginnings of words. In languages that write spaces a word must begin with it, else it may stand anywhere. `$` marks a whole word.
const DANGER: [(&str, &[&str]); 6] = [
    (
        "high",
        &[
            "고소", "사다리", "지붕", "옥상", "비계", "발판", "추락", "고공", "난간", "ladder", "roof", "scaffold", "at height", "work platform", "はしご", "脚立", "屋根", "屋上", "足場", "高所", "梯子", "屋顶", "脚手架", "高处", "高空", "登高", "escalera", "tejado",
            "techo", "azotea", "andamio", "altura", "échelle", "toit", "échafaudage", "hauteur", "nacelle", "escada", "telhado", "andaime",
        ],
    ),
    (
        "hot",
        &[
            "화기", "용접", "절단", "연마", "그라인더", "그라인딩", "토치", "납땜", "불꽃", "weld", "torch", "grind", "solder", "brazing", "hot work", "flame", "cutting", "溶接", "溶断", "研磨", "グラインダ", "火気", "はんだ", "焊", "切割", "打磨", "动火", "明火", "气割", "soldar",
            "soldadura", "corte", "amolad", "soplete", "llama$", "llamas$", "soudure", "souder", "soudage", "découpe", "meulage", "chalumeau", "flamme", "solda", "esmeril", "maçarico", "chama$", "chamas$",
        ],
    ),
    (
        "confined",
        &[
            "밀폐", "탱크", "맨홀", "사일로", "폐수조", "정화조", "피트 안", "confined", "tank", "manhole", "silo", "sewer", "vessel entry", "タンク", "マンホール", "サイロ", "酸欠", "密閉", "ピット", "罐内", "储罐", "人孔", "筒仓", "密闭", "受限空间", "有限空间", "污水池", "confinado",
            "tanque", "depósito", "alcantarilla", "espace confiné", "espaces confinés", "cuve", "citerne", "égout", "bueiro", "esgoto", "reservatório",
        ],
    ),
    (
        "isolation",
        &[
            "차단", "잠금", "밸브", "분전반", "압력 배출", "에너지원", "lockout", "tagout", "loto", "isolat", "de-energi", "valve", "breaker", "遮断", "施錠", "バルブ", "電源", "分電盤", "隔离", "上锁", "挂牌", "阀", "断电", "配电箱",
            "bloqueo", "etiquetado", "aislamiento", "válvula", "consignation", "cadenassage", "vanne", "bloqueio", "isolamento",
        ],
    ),
    (
        "dig",
        &[
            "굴착", "땅파기", "터파기", "굴삭", "흙막이", "매설", "excavat", "trench", "digging", "dig ", "掘削", "掘る", "溝掘", "開削", "挖掘", "开挖", "挖沟", "基坑", "动土", "excava", "zanja", "tranchée", "terrassement", "creuse", "escava", "vala$", "valas$",
        ],
    ),
    (
        "live",
        &[
            "활선", "통전", "살아 있는 전기", "전기가 흐르", "live wire", "live electric", "live work", "live line", "live panel", "energized", "energised", "活線", "通電", "带电", "带电作业", "en tensión", "con tensión", "sous tension", "energizado", "energizada", "linha viva",
        ],
    ),
];

/// Words with "live" or "power off" in them that say the opposite.
const NOT_LIVE: [&str; 6] = ["de-energized", "de-energised", "desenergizado", "desenergizada", "se llama", "se chama"];

/// `전원` is the power supply and also "everyone". It is power only with one of these behind it, and with no people in front.
const POWER: &[&str] = &[
    "차단", "끄", "끈", "꺼", "끊", "내리", "내려", "내린", "켜", "켠", "공급", "인가", "투입", "분리", "연결", "코드", "케이블", "스위치", "박스", "장치", "설비", "계통", "단자", "플러그", "콘센트", "버튼", "잠그", "잠금", "뽑", "빼", "뺀", "해제", "복구", "복전", "교체", "점검", "확인", "off", "on ",
];
const POWER_GLUED: &[&str] = &["선", "반", "함", "부", "측", "단"];
const PEOPLE: &[&str] = &["작업자", "인원", "직원", "팀원", "근로자", "참석자", "조원", "반원", "우리", "팀", "인부", "관계자", "담당자", "종사자"];

fn spaced(c: char) -> bool {
    c.is_alphabetic() && (c as u32) < 0x2e80
}

/// Where the word begins, when it begins there as a word.
fn at(text: &str, word: &str) -> Option<usize> {
    let whole = word.chars().next().is_some_and(spaced);
    if let Some(word) = word.strip_suffix('$') {
        let ends = |i: usize| !text[i + word.len()..].chars().next().is_some_and(spaced);
        return text.match_indices(word).map(|(i, _)| i).find(|i| ends(*i) && !text[..*i].chars().next_back().is_some_and(spaced));
    }
    text.match_indices(word).map(|(i, _)| i).find(|i| !whole || !text[..*i].chars().next_back().is_some_and(spaced))
}

fn power(text: &str) -> Option<usize> {
    text.match_indices("전원").map(|(i, _)| i).find(|i| {
        let (before, behind) = (text[..*i].trim_end(), &text[i + "전원".len()..]);
        let plain = ["을", "이", "은", "를", "도", "의", "만"].iter().find_map(|p| behind.strip_prefix(p)).unwrap_or(behind);
        let does = |s: &str| POWER.iter().any(|w| s.trim_start().starts_with(w));
        let glued = POWER_GLUED.iter().any(|w| behind.strip_prefix(w).is_some_and(|r| r.chars().next().is_none_or(|c| !c.is_alphanumeric() || "을를이은의에".contains(c))));
        let whole = before.ends_with('주') && before.len() == *i;
        !PEOPLE.iter().any(|p| before.ends_with(p)) && (glued || whole || does(behind) || does(plain))
    })
}

fn has(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| at(text, w).is_some())
}

/// The kinds of dangerous work the words speak of, each with the word as it was written.
pub fn dangers(text: &str) -> Vec<(&'static str, String)> {
    let mut low = text.to_lowercase();
    for w in NOT_LIVE {
        low = low.replace(w, " ");
    }
    let of = |(kind, words): &(&'static str, &[&str])| {
        let supply = (*kind == "isolation").then(|| power(&low)).flatten().map(|i| (i, "전원"));
        let (i, w) = words.iter().filter_map(|w| at(&low, w).map(|i| (i, w.trim_end_matches('$')))).chain(supply).min()?;
        let end = low[i + w.len()..].char_indices().find(|(_, c)| !spaced(*c)).map_or(low.len(), |(n, _)| i + w.len() + n);
        let end = if w.chars().next().is_some_and(spaced) { end } else { i + w.len() };
        Some((*kind, low[i..end].trim().to_string()))
    };
    DANGER.iter().filter_map(of).collect()
}

const REST: &[&str] = &[
    "나머지", "나머진", "그 외", "그외", "이외", "이 외", "그 밖", "그밖", "다른 건", "다른 것", "다른 항목", "다른 곳", "다른 데", "말고는", "말고 다", "말고 모두", "말고 전부", "빼고", "제외하고", "제외하면", "외에는", "외엔", "밖에는", "전부 이상", "모두 이상", "다 이상", "모두 정상", "전부 정상", "다 정상",
    "모두 괜찮", "전부 괜찮", "다 괜찮", "모두 양호", "전부 양호", "다 양호", "다 좋", "rest", "everything else", "everything other", "others", "all other", "other items", "all ok", "all good", "all fine", "other than", "apart from", "aside from", "except", "otherwise", "besides", "残り", "その他", "ほか",
    "他は", "他に", "他の", "それ以外", "以外は", "あとは", "すべて異常なし", "全て異常なし", "全部異常なし", "其余", "其他", "其它", "剩下", "剩余", "别的", "除了", "除此", "以外", "全部正常", "都正常", "一切正常", "都没问题", "都没有问题", "resto", "lo demás", "los demás", "las demás", "todo lo demás", "lo restante",
    "los otros", "las otras", "excepto", "salvo", "aparte de", "demais", "restante", "os outros", "as outras", "exceto", "fora isso", "tirando", "reste", "autres", "tout le reste", "sauf", "à part", "hormis", "sinon",
];

/// The person said something about everything they did not name.
pub fn speaks_of_the_rest(text: &str) -> bool {
    has(&text.to_lowercase(), REST)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_name_the_dangerous_work() {
        for (text, want) in [
            ("2호 보일러 배관 용접", vec![("hot", "용접")]),
            ("옥상 환풍기를 사다리로 청소", vec![("high", "옥상")]),
            ("Welding inside the tank", vec![("hot", "welding"), ("confined", "tank")]),
            ("Repair the roof with a ladder", vec![("high", "roof")]),
            ("屋根の上で溶接する", vec![("high", "屋根"), ("hot", "溶接")]),
            ("在储罐内焊接", vec![("hot", "焊"), ("confined", "储罐")]),
            ("Excavar una zanja junto al tejado", vec![("high", "tejado"), ("dig", "excavar")]),
            ("Travaux sous tension dans l'armoire", vec![("live", "sous tension")]),
            ("Limpar o tanque e soldar", vec![("hot", "soldar"), ("confined", "tanque")]),
            ("The panel is de-energized", vec![]),
            ("전원 차단 후 밸브 교체", vec![("isolation", "전원")]),
            ("작업자 전원이 모여 창고 바닥을 쓸고 정리해요", vec![]),
            ("전원 안전모를 쓰고 전원이 함께 확인", vec![]),
            ("직원 전원 점검 참석", vec![]),
            ("펌프 전원을 끄고 청소", vec![("isolation", "전원")]),
            ("주전원 내린 뒤 전원선 교체", vec![("isolation", "전원")]),
            ("Llamar al supervisor", vec![]),
            ("Trabajo con llama abierta", vec![("hot", "llama")]),
            ("Chamar o supervisor", vec![]),
            ("Badge valable une journée", vec![]),
            ("Abrir uma vala", vec![("dig", "vala")]),
            ("책상 정리", vec![]),
            ("Thank you", vec![]),
        ] {
            let got: Vec<(&str, String)> = dangers(text);
            assert_eq!(got.iter().map(|(k, w)| (*k, w.as_str())).collect::<Vec<_>>(), want, "{text}");
        }
    }

    #[test]
    fn the_rest_is_only_what_was_said_so() {
        for text in ["나머지 이상 없음", "the rest is fine", "その他は異常なし", "其余正常", "el resto bien", "le reste est bon", "o restante está ok", "나머진 다 괜찮아요", "말고는 다 정상이에요", "빼고 이상 없음", "everything apart from that is fine", "それ以外は問題なし", "除了灭火器都正常", "todo bien salvo el extintor", "sauf l'extincteur", "tudo certo exceto o extintor"] {
            assert!(speaks_of_the_rest(text), "{text}");
        }
        assert!(!speaks_of_the_rest("소화기 압력 낮음") && !speaks_of_the_rest("arrested") && !speaks_of_the_rest("2번 통로 막힘"));
    }
}
