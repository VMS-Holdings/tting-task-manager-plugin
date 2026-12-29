//! Finds plain records without the model: a piece of the text with the name or the unit of one habit. New habits are left to the person.
use crate::amount::{self, Kind, Measure};
use crate::model::{Action, Found, Habit};
use crate::reader::{Apart, Line, Page};
use crate::words::{any_word, joins, longest, plain, skip_spaces, starts, word_at};

/// "And" between two things that were done.
const AND: [&str; 18] = ["그리고", "그리고 나서", "그다음", "そして", "それから", "あと", "然后", "还有", "and", "and then", "then", "y", "luego", "et", "puis", "e", "depois", "also"];
/// Endings like `-고`. Not when the sentence goes on with these letters.
const JA_ENDS: [&str; 8] = ["んで", "って", "いて", "して", "けて", "べて", "きて", "めて"];
/// A wish is not a record.
const WISH: [&str; 38] = [
    "고 싶", "고싶", "하려고 해", "할 거야", "할래", "したい", "みたい", "べたい", "きたい", "りたい", "けたい", "つもり", "想要", "想每天", "每天想", "想看", "想读", "想喝", "想走", "想跑", "想做", "想去", "打算", "计划", "want to", "i'll", "would like to", "i'd like to", "going to", "quiero", "quisiera", "me gustaría",
    "je veux", "je voudrais", "j'aimerais", "quero", "queria", "gostaria",
];
const NOT: [&str; 40] = [
    "못", "안", "않", "안했", "안읽", "안걸", "안마", "안먹", "なかった", "ません", "できず", "サボ", "さぼ", "忘れ", "没", "沒", "未能", "忘了", "didn't", "did not", "couldn't", "could not", "wasn't able", "not", "never", "missed", "skipped", "forgot", "no", "olvidé", "tampoco", "salté",
    "pas", "raté", "oublié", "não", "nao", "esqueci", "faltei", "pulei",
];
const REST: [&str; 29] = [
    "쉬었", "쉬어", "쉬는", "쉬기", "쉬고", "쉼", "쉰", "쉴", "休ん", "休み", "お休み", "休む", "休息", "歇", "rested", "resting", "took a rest", "rest day", "day off", "took a break", "descansé", "descanso", "descansar", "repos", "reposé", "reposée", "descansei", "folga", "pausa",
];
/// "Did not write it down" says nothing about the habit. The first is the word that a habit of writing has in its own name.
const NOT_WRITTEN: [(&str, &[&str]); 12] = [
    ("적", &["못 적", "안 적", "못적", "안적", "적지 못", "적지 않", "적는 걸 깜빡", "적는 걸 잊"]),
    ("기록", &["기록을 못", "기록 못", "기록은 못", "기록을 안", "기록 안", "기록하지 못", "기록을 깜빡", "기록하는 걸"]),
    ("記録", &["記録し忘れ", "記録するのを忘れ", "記録を忘れ", "記録してなかった", "記録していなかった", "記録できなかった", "記録しなかった"]),
    ("書", &["書き忘れ", "書くのを忘れ", "つけ忘れ", "つけるのを忘れ", "書いてなかった", "書けなかった"]),
    ("记", &["忘了记", "忘记记", "没记", "忘了写", "没写", "忘记写", "没有记", "没来得及记", "忘了打卡"]),
    ("log", &["to log", "log it", "to record", "to track", "logged", "recorded it"]),
    ("write", &["to write", "write it", "write that", "to note", "note it", "to jot", "written"]),
    ("anotar", &["anotar", "anotarlo", "anotarla", "anoté", "lo anoté", "apuntar", "apuntarlo", "apuntarla", "apunté"]),
    ("registrar", &["registrar", "registrarlo", "registré", "registrei", "marcar"]),
    ("noter", &["noter", "noté", "notée"]),
    ("écrire", &["l'écrire", "écrire", "écrit"]),
    ("anotar", &["anotar isso", "anotei"]),
];
/// Words in the name of a habit that name nothing.
const SMALL: [&str; 24] = ["the", "and", "for", "take", "with", "some", "del", "las", "los", "con", "para", "por", "una", "les", "des", "une", "mon", "mes", "ses", "pour", "avec", "dos", "das", "uma"];

struct Piece {
    at: usize,
    end: usize,
}

/// Cuts a sentence at commas, "and" and `-고`, but never inside an amount or a time.
fn pieces(page: &Page, (from, to): (usize, usize)) -> Vec<Piece> {
    let text = &page.text[..to];
    let scan = page.scan(from, to);
    let inside = |i: usize| scan.measures.iter().any(|m| (from + m.at + 1..from + m.end).contains(&i));
    let mut out = vec![];
    let (mut at, mut i) = (from, from);
    while i < to {
        let c = text[i];
        let digits = i > 0 && text[i - 1].is_ascii_digit() && text.get(i + 1).is_some_and(char::is_ascii_digit);
        let ends_word = text.get(i + 1).is_none_or(|c| !c.is_alphanumeric());
        // Where the piece ends and where the next one starts.
        let cut = if inside(i) {
            None
        } else if c == '、' || (c == ',' && !digits) {
            Some((i, i + 1))
        } else if c == '고' && ends_word && i > from && text[i - 1].is_alphanumeric() && !"려다라냐자".contains(text[i - 1]) {
            Some((i + 1, i + 1))
        } else if let Some(((), n)) = longest(text, i, &[((), &AND)]) {
            Some((i, i + n))
        } else {
            let end = JA_ENDS.iter().find(|w| starts(text, i, w)).map(|w| i + w.chars().count());
            end.filter(|e| text.get(*e).is_some_and(|c| !('ぁ'..='ん').contains(c))).map(|e| (e, e))
        };
        match cut {
            Some((end, next)) => {
                out.push(Piece { at, end });
                (at, i) = (next, next);
            }
            None => i += 1,
        }
    }
    out.push(Piece { at, end: to });
    out.retain(|p| text[p.at..p.end].iter().any(|c| c.is_alphanumeric()));
    for p in &mut out {
        p.at = skip_spaces(text, p.at);
    }
    out
}

/// Letters of one kind that stand together. Endings are left out where the script tells them from the word: `水を` has 水.
fn script(c: char) -> u8 {
    match c {
        c if joins(c) => 1,
        '가'..='힣' => 2,
        'ァ'..='ヺ' | 'ー' => 3,
        '一'..='鿿' | '々' => 4,
        _ => 0,
    }
}

fn runs(text: &[char]) -> Vec<Vec<char>> {
    let mut out: Vec<Vec<char>> = vec![];
    let mut last = 0;
    for c in text {
        let kind = script(*c);
        match out.last_mut().filter(|_| kind == last) {
            Some(run) if kind > 0 => run.push(*c),
            _ if kind > 0 => out.push(vec![*c]),
            _ => {}
        }
        last = kind;
    }
    out
}

/// Whether a word of the habit's name is in the piece. A word of one letter has to stand alone.
fn has_name(text: &[char], runs_of: &[Vec<char>], name: &str) -> bool {
    runs(&plain(name)).iter().any(|word| {
        let text_word: String = word.iter().collect();
        match (script(word[0]), word.len()) {
            (1, n) => {
                let begins = |at: usize| at.checked_sub(1).is_none_or(|i| !joins(text[i])) && starts(text, at, &text_word);
                n > 2 && !SMALL.contains(&text_word.as_str()) && (0..text.len()).any(|at| if n > 3 { begins(at) } else { word_at(text, at, &text_word).is_some() })
            }
            (2, 1) => runs_of.iter().any(|r| r[0] == word[0] && (r.len() == 1 || (r.len() == 2 && "을를은는도만".contains(r[1])))),
            (_, 1) => runs_of.contains(word),
            _ => (0..text.len()).any(|at| starts(text, at, &text_word)),
        }
    })
}

/// The one habit that is counted in a unit of the piece. The same word wins over one that can be turned into it.
fn by_unit<'a>(habits: &'a [Habit], measures: &[Measure]) -> Vec<&'a Habit> {
    let counted = |h: &&Habit| h.set.counts && measures.iter().any(|m| m.kind != Some(Kind::Other) && amount::in_unit(m, &h.set).is_some());
    let all: Vec<&Habit> = habits.iter().filter(counted).collect();
    let exact = |h: &&&Habit| measures.iter().any(|m| matches!((m.kind, h.set.unit.as_str()), (Some(Kind::Cups), "cups") | (Some(Kind::Times), "times")));
    let same: Vec<&Habit> = all.iter().filter(exact).copied().collect();
    if same.is_empty() { all } else { same }
}

fn action(text: &[char], habit: Option<&Habit>, amount: bool, lang: &str) -> Action {
    let name: String = habit.map(|h| plain(&h.set.name).into_iter().collect()).unwrap_or_default();
    let unwritten = NOT_WRITTEN.iter().any(|(own, words)| !name.contains(own) && any_word(text, words).is_some());
    let begins = |w: &str| (0..text.len()).any(|i| starts(text, i, w) && (i == 0 || !text[i - 1].is_alphanumeric()));
    let not = NOT.iter().any(|w| match *w {
        "안" => (0..text.len()).any(|i| text[i] == '안' && (i == 0 || text[i - 1].is_whitespace()) && text.get(i + 1).is_none_or(|c| c.is_whitespace())),
        w if w.starts_with(['못', '안']) => begins(w),
        // "In the" in Portuguese.
        "no" if lang == "pt-BR" => false,
        w => any_word(text, &[w]).is_some(),
    });
    let rest = REST.iter().any(|w| if w.starts_with('쉬') || w.starts_with(['쉼', '쉰', '쉴']) { begins(w) } else { any_word(text, &[w]).is_some() });
    match (amount, not && !unwritten, rest) {
        (true, ..) if any_word(text, &["총", "합쳐", "합쳐서", "합계", "合計", "全部で", "总共", "一共", "合计", "in total", "total", "altogether", "en total", "au total", "no total"]).is_some() => Action::Total,
        (true, ..) => Action::Add,
        (_, true, _) => Action::Missed,
        (_, _, true) => Action::Skipped,
        _ => Action::Done,
    }
}

/// Words of a piece that only tells of writing things down. The first ones have to be there, the others may.
const WRITING: [(&[&str], &[&str]); 4] = [
    (&["forgot", "log", "logged", "write", "wrote", "written", "record", "recorded", "track", "note"], &["but", "i", "it", "to", "that", "this", "down", "didn't", "did", "not", "just", "then", "totally", "completely", "them", "in", "was", "my", "the", "have", "haven't", "couldn't", "never"]),
    (&["olvidé", "olvidó", "olvidado", "anotar", "anotarlo", "anoté", "apuntar", "apuntarlo", "apunté", "registrar", "registrarlo", "registré"], &["pero", "se", "me", "lo", "la", "no", "de", "que", "había", "he", "ha", "pude"]),
    (&["oublié", "noter", "noté", "l'écrire", "écrire", "écrit", "enregistrer"], &["mais", "j'ai", "je", "n'ai", "ne", "l'ai", "pas", "de", "le", "la", "pu", "avais", "l'avais"]),
    (&["esqueci", "esquecido", "anotar", "anotei", "registrar", "registrei", "marcar"], &["mas", "eu", "de", "não", "nao", "isso", "me", "o", "a", "tinha", "consegui"]),
];

/// "깜빡하고 못 적었어", with nothing of a habit in it.
fn only_writing(text: &[char]) -> bool {
    let whole: String = text.iter().collect();
    let words: Vec<&str> = whole.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).collect();
    let all = |core: &[&str], more: &[&str], fits: fn(&str, &str) -> bool| {
        let has = |w: &str, of: &[&str]| of.iter().any(|x| fits(w, x));
        words.iter().any(|w| has(w, core)) && words.iter().all(|w| has(w, core) || has(w, more))
    };
    let han: Vec<char> = whole.chars().filter(|c| script(*c) >= 3).collect();
    let other = whole.chars().any(|c| matches!(script(c), 1 | 2));
    WRITING.iter().any(|(core, more)| all(core, more, |w, x| w == x))
        || all(&["깜빡", "깜박", "적", "기록", "까먹", "잊"], &["못", "안", "그만", "근데", "그런데", "미처", "하는", "걸", "것", "또", "했", "하지", "썼"], |w, x| w.starts_with(x))
        || (!other && !han.is_empty() && han.iter().all(|c| "記録書忘付何残但却我还就也把它得没有记下来写了去及时都录".contains(*c)) && han.iter().any(|c| "記録書忘付记写录".contains(*c)))
}

const OFTEN: [&str; 30] = [
    "매일", "매주", "평일", "주말마다", "일주일에", "한 주에", "하루에", "毎日", "毎週", "平日", "週に", "每天", "每周", "工作日", "every day", "every week", "a week", "a day", "per week", "weekday", "weekdays", "al día", "por semana", "a la semana", "par jour", "par semaine", "en semaine", "por dia", "todos os dias", "tous les jours",
];

/// How often something is planned, without a word that it was done: "일주일에 세 번 30분 걷기".
fn plan(text: &[char], lang: &str) -> bool {
    let whole: String = text.iter().collect();
    let past = match lang {
        // The last letter of 했, 갔 and 읽었 is ㅆ.
        "ko" => text.iter().any(|c| script(*c) == 2 && (u32::from(*c) - 0xAC00) % 28 == 20),
        "ja" => whole.contains('た') || whole.contains("んだ"),
        "zh-Hans" => whole.contains(['了', '过']),
        "en" => whole.split_whitespace().any(|w| w.ends_with("ed") || ["did", "went", "ran", "read", "drank", "swam", "slept", "ate", "was", "had"].contains(&w)),
        _ => whole.split_whitespace().any(|w| w.ends_with(['é', 'í', 'ó']) || w.starts_with("j'ai") || w.ends_with("ei") || ["fui", "fiz", "hice", "he", "li", "bebi", "corri", "suis", "ai"].contains(&w)),
    };
    !past && any_word(text, &OFTEN).is_some()
}

const LEAD: &[&str] = &[
    "i", "i've", "i'd", "also", "and", "but", "then", "went", "did", "do", "done", "had", "have", "didn't", "couldn't", "wasn't", "was", "not", "no", "able", "to", "go", "going", "get", "got", "some", "a", "an", "the", "for", "my", "started", "start", "on", "at", "in", "missed", "skipped", "forgot", "just", "finally", "want", "would", "like", "too", "again", "today",
    "yo", "también", "tampoco", "fui", "al", "hice", "he", "hecho", "ido", "pude", "un", "una", "el", "la", "los", "las", "de", "y", "pero", "ir", "hacer", "quiero", "quisiera", "me", "gustaría",
    "je", "j'ai", "n'ai", "ne", "pas", "suis", "allé", "allée", "aller", "fait", "faire", "du", "des", "le", "les", "une", "à", "aussi", "et", "mais", "veux", "voudrais", "j'aimerais", "pu",
    "eu", "também", "fiz", "não", "nao", "consegui", "fazer", "da", "do", "um", "uma", "quero",
];
const TRAIL: [&str; 34] = ["too", "also", "again", "today", "for", "on", "at", "in", "of", "and", "as", "well", "it", "either", "but", "también", "tampoco", "de", "por", "durante", "y", "a", "en", "aussi", "non", "plus", "pendant", "et", "mais", "également", "também", "e", "em", "mas"];
const KO_DONE: [&str; 20] = ["했", "하고", "하기", "하는", "하지", "할래", "할거", "하러", "해서", "해야", "함", "못", "안", "않", "싶", "시작", "좀", "또", "쉬었", "쉬어"];
/// Verbs that say no more than "did": 기타 쳤어, 자전거 탔어.
const KO_LIGHT: [&str; 9] = ["쳤", "탔", "췄", "갔", "다녀", "배웠", "가지", "치지", "타지"];
/// They end like the ending 도, as most words of two letters do: 기도, 검도, 유도.
const KO_DO: [&str; 2] = ["태권도", "합기도"];
const KO_ONE_LETTER: &str = "춤책물잠약일글밥차";
const JA_DONE: [&str; 32] = [
    "しようと思う", "できませんでした", "できなかった", "しませんでした", "しなかった", "に行きました", "に行けなかった", "に行かなかった", "に行った", "へ行った", "やらなかった", "やりました", "やった", "やって", "休みました", "休んだ", "しました", "してた", "して", "した", "したい", "する", "も", "を", "は", "に", "が", "へ", "で", "、", "。", "と",
];
const ZH_LEAD: [&str; 16] = ["我", "也", "还", "又", "但", "去", "没有", "没能", "没", "想要", "想", "做", "开始", "练", "的", "是"];

/// What a habit made of a piece would be called: the piece without the places in `skip`, "도 했어" and the like.
pub fn name(raw: &[char], skip: &[(usize, usize)], lang: &str) -> String {
    let mut left = raw.to_vec();
    for (at, end) in skip {
        left[*at..*end].fill(' ');
    }
    let text: Vec<char> = plain(&left.iter().collect::<String>());
    for i in 0..left.len() {
        if let Some(((), n)) = longest(&text, i, &[((), &OFTEN)]) {
            left[i..i + n].fill(' ');
        }
    }
    let whole: String = left.iter().map(|c| if c.is_alphanumeric() || "'’-ー".contains(*c) { *c } else { ' ' }).collect();
    let words: Vec<&str> = whole.split_whitespace().collect();
    let latin = !words.is_empty() && whole.chars().all(|c| script(c) < 2);
    if latin {
        return latin_name(&words);
    }
    if whole.chars().any(|c| script(c) == 2) || lang == "ko" {
        return korean_name(words);
    }
    let mut name: String = words.concat();
    if lang == "zh-Hans" {
        name = name.replace(['了', '过'], "");
        while let Some(rest) = ZH_LEAD.iter().find_map(|w| name.strip_prefix(w)).filter(|r| !r.is_empty()) {
            name = rest.into();
        }
        return name;
    }
    while let Some(rest) = ["は", "も", "に", "で", "を", "間", "また", "あと"].iter().find_map(|w| name.strip_prefix(w)).or_else(|| JA_DONE.iter().find_map(|w| name.strip_suffix(w))).filter(|r| !r.is_empty()) {
        name = rest.into();
    }
    name
}

fn latin_name(words: &[&str]) -> String {
    let is = |w: &str, of: &[&str]| of.contains(&w.to_lowercase().replace('’', "'").as_str());
    let from = words.iter().position(|w| !is(w, LEAD)).unwrap_or(words.len());
    let to = words.iter().rposition(|w| !is(w, &TRAIL)).map_or(0, |n| n + 1);
    let name = words.get(from..to).unwrap_or_default().join(" ");
    let bare = ["l'", "d'", "l’", "d’"].iter().find_map(|w| name.strip_prefix(w)).unwrap_or(&name);
    let mut letters = bare.chars();
    letters.next().map(|c| c.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

fn korean_name(mut words: Vec<&str>) -> String {
    // Endings that stood behind a day or an amount.
    words.retain(|w| !["은", "는", "에", "에는", "엔", "도", "을", "를", "동안", "쯤", "정도", "까지", "부터", "씩", "만", "마다", "그리고", "나는", "난"].contains(w));
    let begins = |w: &str, of: &[&str]| of.iter().any(|x| w.starts_with(x));
    let mut cut = false;
    let mut wish = false;
    while let Some(last) = words.last().copied() {
        let object = words.len() > 1 && words[words.len() - 2].ends_with(['을', '를', '도']);
        if begins(last, &KO_DONE) || (words.len() > 1 && begins(last, &KO_LIGHT)) || (object && last.chars().any(|c| script(c) == 2 && (u32::from(c) - 0xAC00) % 28 == 20)) {
            wish |= last.starts_with('싶');
            cut = true;
            words.pop();
            continue;
        }
        let Some(at) = KO_DONE[..11].iter().find_map(|w| last.find(w)).filter(|at| *at > 0) else { break };
        words.pop();
        words.push(&last[..at]);
        cut = true;
        break;
    }
    let Some(last) = words.pop() else { return String::new() };
    let long = last.chars().count() > 1;
    let bare = match last {
        w if wish && w.ends_with('고') && long => format!("{}기", w.trim_end_matches('고')),
        w if cut && long && !KO_DO.contains(&w) && !(w.ends_with('도') && w.chars().count() == 2 && !w.starts_with(|c| KO_ONE_LETTER.contains(c))) => w.strip_suffix("이랑").or_else(|| w.strip_suffix(['은', '는', '도', '을', '를', '만'])).unwrap_or(w).into(),
        w => w.into(),
    };
    words.into_iter().chain([bare.as_str()]).collect::<Vec<_>>().join(" ")
}

enum Is<'a> {
    Row(Line<'a>),
    Apart(Apart<'a>),
}

pub fn read(page: &Page) -> Found {
    let mut out: Vec<Is> = vec![];
    let apart = |at: usize, end: usize, action: Option<Action>| Is::Apart(Apart { at, end, quote_end: end, action, name: None, shared: false, model: None });
    let lang = &page.ctx.lang;
    for sentence in &page.sentences {
        let whole = &page.text[sentence.0..sentence.1];
        let like = |i: usize| ["な", "に", "だ"].iter().any(|w| starts(whole, i, &format!("みたい{w}")));
        if (0..whole.len()).any(|i| !like(i) && WISH.iter().any(|w| word_at(whole, i, w).is_some())) {
            out.push(apart(sentence.0, sentence.1, None));
            continue;
        }
        for p in pieces(page, *sentence) {
            let text = &page.text[p.at..p.end];
            let scan = page.scan(p.at, p.end);
            let words = runs(text);
            let amount = !scan.measures.is_empty();
            let named: Vec<&Habit> = page.habits.iter().filter(|h| has_name(text, &words, &h.set.name)).collect();
            let by_unit = if named.is_empty() { by_unit(page.habits, &scan.measures) } else { vec![] };
            match (&named[..], &by_unit[..]) {
                ([habit], _) | ([], [habit]) => {
                    let action = action(text, Some(habit), amount, lang);
                    out.push(Is::Row(Line { habit, at: p.at, end: p.end, quote_end: p.end, action, by_unit: named.is_empty(), model: None }));
                }
                ([], []) if !amount && only_a_day(page, &p) => {}
                ([], []) if !amount && only_writing(text) => match out.last_mut() {
                    Some(Is::Row(line)) => line.quote_end = p.end,
                    Some(Is::Apart(of)) => of.quote_end = p.end,
                    None => {}
                },
                _ => out.push(apart(p.at, p.end, (!plan(text, lang)).then(|| action(text, None, amount, lang)))),
            }
        }
    }
    let mut found = Found { by_rules: true, ..Found::default() };
    for is in &out {
        match is {
            Is::Row(line) => found.rows.extend(page.rows(line)),
            Is::Apart(of) => found.unmatched.extend(page.loose(of)),
        }
    }
    found
}

/// "어제는," only tells the day of what comes next.
fn only_a_day(page: &Page, p: &Piece) -> bool {
    let days = crate::words::days(&page.text[p.at..p.end], page.ctx);
    let letters = |at: usize, end: usize| page.text[p.at + at..p.at + end].iter().filter(|c| c.is_alphanumeric()).count();
    let named: usize = days.iter().map(|d| letters(d.at, d.end)).sum();
    let all = letters(0, p.end - p.at);
    named > 0 && all <= named + 2
}
