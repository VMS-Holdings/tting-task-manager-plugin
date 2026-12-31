//! Which drawing stands for a machine or a part without a photo.

const WORDS: &[(&str, &[&str])] = &[
    ("motor", &["motor", "モーター", "モータ", "電動機", "电机", "电动机", "马达", "모터", "전동기", "moteur"]),
    ("pump", &["pump", "펌프", "ポンプ", "泵", "bomba", "pompe"]),
    (
        "conveyor",
        &["conveyor", "conveyer", "컨베이어", "컨베어", "コンベヤ", "コンベア", "输送机", "输送线", "传送带", "输送带", "transportador", "transportadora", "cinta transportadora", "convoyeur", "esteira"],
    ),
    ("compressor", &["compressor", "압축기", "컴프레서", "콤프레서", "콤프레샤", "コンプレッサ", "圧縮機", "压缩机", "空压机", "compresor", "compresseur"]),
    ("forklift", &["forklift", "fork lift", "지게차", "フォークリフト", "叉车", "montacargas", "carretilla elevadora", "chariot élévateur", "empilhadeira"]),
    ("press", &["press", "프레스", "プレス", "冲床", "压力机", "油压机", "液压机", "prensa", "presse"]),
    ("tool", &["tool", "wrench", "drill", "공구", "렌치", "스패너", "드릴", "工具", "レンチ", "ドリル", "扳手", "电钻", "herramienta", "llave", "taladro", "outil", "clé", "perceuse", "ferramenta", "chave", "furadeira"]),
    ("belt", &["belt", "벨트", "ベルト", "皮带", "correa", "courroie", "correia"]),
    ("bolt", &["bolt", "screw", "볼트", "나사", "ボルト", "ねじ", "ネジ", "螺栓", "螺丝", "perno", "tornillo", "boulon", "vis", "parafuso"]),
    ("filter", &["filter", "필터", "여과기", "フィルタ", "过滤器", "滤芯", "滤网", "滤清器", "filtro", "filtre"]),
    ("bearing", &["bearing", "베어링", "ベアリング", "軸受", "轴承", "rodamiento", "cojinete", "roulement", "rolamento"]),
    ("oil", &["oil", "grease", "lubricant", "오일", "윤활유", "그리스", "기름", "オイル", "潤滑油", "グリース", "机油", "润滑油", "润滑脂", "aceite", "grasa", "huile", "graisse", "óleo", "graxa"]),
    ("sensor", &["sensor", "센서", "감지기", "センサ", "传感器", "capteur"]),
];
/// Between the words of a name in the languages that put the main word first: "filtro de aceite" is a filter.
const MAIN_WORD_FIRST: &[&str] = &[" de ", " del ", " du ", " da ", " do ", " des ", " d'", " d’", " para ", " pour ", " à "];

/// The name of the drawing for a machine or a part, from the words in its name and types. A line break in `words` parts the name
/// from the types: a line is asked only when the ones before it name no drawing.
pub fn art(own: &str, words: &str) -> String {
    if !own.is_empty() {
        return own.into();
    }
    words.lines().find_map(of_line).unwrap_or("other").into()
}

fn of_line(line: &str) -> Option<&'static str> {
    let line = line.to_lowercase();
    // (start, end, drawing)
    let mut found: Vec<(usize, usize, &str)> = vec![];
    for (art, words) in WORDS {
        for word in *words {
            found.extend(line.match_indices(word).map(|(at, w)| (at, at + w.len(), *art)).filter(|(at, end, _)| whole(&line, *at, *end)));
        }
    }
    let inside = |a: &(usize, usize, &str)| found.iter().any(|b| b.0 <= a.0 && a.1 <= b.1 && b.1 - b.0 > a.1 - a.0);
    let kept = found.iter().filter(|f| !inside(f));
    let first = MAIN_WORD_FIRST.iter().any(|w| line.contains(w));
    if first { kept.min_by_key(|f| f.0) } else { kept.max_by_key(|f| f.0) }.map(|f| f.2)
}

/// Words of alphabets with spaces must stand alone, plural or not: "boiler" holds no oil and "pressure" no press.
fn whole(line: &str, at: usize, end: usize) -> bool {
    let spaced = |c: char| c.is_alphabetic() && (c as u32) < 0x250;
    if !line[at..end].starts_with(spaced) {
        return true;
    }
    let rest = &line[end..];
    let rest = rest.strip_prefix("es").or_else(|| rest.strip_prefix('s')).filter(|r| !r.starts_with(spaced)).unwrap_or(rest);
    !line[..at].ends_with(spaced) && !rest.starts_with(spaced)
}
