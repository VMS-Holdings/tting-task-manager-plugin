//! Finds plain records without the model: a piece of the text with the name or the unit of one habit. New habits are left to the person.
use crate::amount::{self, Kind, Measure};
use crate::model::{Action, Found, Habit};
use crate::reader::{Line, Page};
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

fn action(text: &[char], habit: &Habit, amount: bool, lang: &str) -> Action {
    let name: String = plain(&habit.set.name).into_iter().collect();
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

enum Is<'a> {
    Row(Line<'a>),
    Apart(usize, usize),
}

pub fn read(page: &Page) -> Found {
    let mut out: Vec<Is> = vec![];
    for sentence in &page.sentences {
        let whole = &page.text[sentence.0..sentence.1];
        let like = |i: usize| ["な", "に", "だ"].iter().any(|w| starts(whole, i, &format!("みたい{w}")));
        if (0..whole.len()).any(|i| !like(i) && WISH.iter().any(|w| word_at(whole, i, w).is_some())) {
            out.push(Is::Apart(sentence.0, sentence.1));
            continue;
        }
        let mut first = true;
        for p in pieces(page, *sentence) {
            let text = &page.text[p.at..p.end];
            let scan = page.scan(p.at, p.end);
            let words = runs(text);
            let named: Vec<&Habit> = page.habits.iter().filter(|h| has_name(text, &words, &h.set.name)).collect();
            let by_unit = if named.is_empty() { by_unit(page.habits, &scan.measures) } else { vec![] };
            match (&named[..], &by_unit[..]) {
                ([habit], _) | ([], [habit]) => {
                    let action = action(text, habit, !scan.measures.is_empty(), &page.ctx.lang);
                    out.push(Is::Row(Line { habit, at: p.at, end: p.end, quote_end: p.end, action, by_unit: named.is_empty(), model: None }));
                }
                ([], []) if scan.measures.is_empty() => match out.last_mut() {
                    _ if only_a_day(page, &p) => {}
                    Some(Is::Row(line)) => line.quote_end = p.end,
                    Some(Is::Apart(_, end)) if !first => *end = p.end,
                    _ => out.push(Is::Apart(p.at, p.end)),
                },
                _ => out.push(Is::Apart(p.at, p.end)),
            }
            first = false;
        }
    }
    let mut found = Found { by_rules: true, ..Found::default() };
    for is in &out {
        match is {
            Is::Row(line) => found.rows.extend(page.rows(line)),
            Is::Apart(at, end) => found.unmatched.push(page.quote(*at, *end)),
        }
    }
    found
}

/// "어제는," only tells the day of what comes next.
fn only_a_day(page: &Page, p: &Piece) -> bool {
    let days = crate::words::days(&page.text[p.at..p.end], page.ctx);
    let named: usize = days.iter().map(|d| d.end - d.at).sum();
    let all = page.text[p.at..p.end].iter().filter(|c| c.is_alphanumeric()).count();
    named > 0 && all <= named + 2
}
