//! Lines of a pasted text with a day of the week and a time that nothing in the draft was taken from. They are shown as they are.
use crate::form::{clip, same};

const LINES: usize = 20;
const LETTERS: usize = 200;
/// Of the languages with spaces between words. Korean, Japanese and Chinese are told by their letters.
const DAYS: &str = " mon monday mondays tue tues tuesday tuesdays wed weds wednesday wednesdays thu thur thurs thursday thursdays fri friday fridays sat saturday saturdays sun sunday sundays mw mwf wf tth tuth \
    lun lunes mar martes mié mie miércoles miercoles jue jueves vie viernes sáb sab sábado sabado dom domingo \
    lundi mardi mer mercredi jeu jeudi ven vendredi sam samedi dim dimanche \
    seg segunda ter terça terca qua quarta qui quinta sex sexta ";

/// A day by itself, as `화`, `월수금`, `火` and `周二`. The 일 of `12일` is a date.
fn cjk_day(word: &str, after_digit: bool) -> bool {
    let only = |s: &str, of: &str| !s.is_empty() && s.chars().all(|c| of.contains(c));
    let zh = ["周", "星期", "礼拜", "週"].iter().any(|w| word.split_once(w).is_some_and(|(_, rest)| rest.starts_with(['一', '二', '三', '四', '五', '六', '日', '天'])));
    zh || word.contains("요일") || word.contains('曜') || (!after_digit && (only(word, "월화수목금토일") || only(word, "月火水木金土日")))
}

pub fn is_day(word: &str) -> bool {
    cjk_day(word, false) || DAYS.contains(&format!(" {} ", word.to_lowercase()))
}

/// `rest` follows a number of at most two digits.
fn is_clock(rest: &str) -> bool {
    let near = rest.trim_start().to_lowercase();
    let minutes = rest.strip_prefix([':', '：', 'h', 'H']).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
    let hour = ['시', '時', '时', '点'].iter().any(|c| rest.strip_prefix(*c).is_some_and(|r| !r.starts_with(['간', '間'])));
    let word = |w: &str| near.strip_prefix(w).is_some_and(|r| !r.starts_with(char::is_alphanumeric));
    minutes || hour || ["am", "pm", "h", "a.m", "p.m"].iter().any(|w| word(w)) || ["교시", "限", "节", "節"].iter().any(|w| near.starts_with(w))
}

/// Whether a line says both a day of the week and a time.
fn weekly(line: &str) -> bool {
    let (mut day, mut time) = (false, false);
    let mut rest = line;
    let (mut before, mut cjk) = (' ', false);
    while let Some(c) = rest.chars().next() {
        let same: fn(char) -> bool = if c.is_ascii_digit() { |x| x.is_ascii_digit() } else { char::is_alphabetic };
        if !same(c) {
            cjk &= c == ' ';
            (before, rest) = (c, &rest[c.len_utf8()..]);
            continue;
        }
        let end = rest.find(|x| !same(x)).unwrap_or(rest.len());
        let (word, after) = rest.split_at(end);
        if c.is_ascii_digit() {
            // `월3,4` and `화 10-12`, but not the date of `월 9/14`.
            time |= word.len() <= 2 && (is_clock(after) || (cjk && !after.starts_with(['/', '.', '월', '月'])));
            cjk = false;
        } else {
            cjk = cjk_day(word, before.is_ascii_digit());
            day |= cjk || DAYS.contains(&format!(" {} ", word.to_lowercase()));
        }
        (before, rest) = (word.chars().last().unwrap_or(' '), after);
    }
    day && time
}

/// `quotes`: the pieces of the text the draft was made from, each with the name of what was made. The same day and time can stand in
/// the line of something else, so a quote covers the lines that say its name, or else one line that no other quote has.
pub fn lines(text: &str, quotes: &[(String, &str)]) -> Vec<String> {
    let mut left: Vec<char> = text.chars().collect();
    // Without spaces, as quotes are compared, with where each letter stands.
    let at: Vec<usize> = (0..left.len()).filter(|n| !left[*n].is_whitespace()).collect();
    let solid: Vec<char> = at.iter().map(|n| left[*n]).collect();
    let plain: Vec<String> = text.split('\n').map(same).collect();
    // The line each solid letter stands in.
    let mut line = 0;
    let line_of: Vec<usize> = text.chars().filter_map(|c| { line += usize::from(c == '\n'); (!c.is_whitespace()).then_some(line) }).collect();
    let mut all: Vec<(String, Vec<char>)> = quotes.iter().map(|(name, q)| (same(name), q.chars().filter(|c| !c.is_whitespace()).collect())).filter(|(_, q): &(_, Vec<char>)| !q.is_empty()).collect();
    all.sort_unstable();
    // `Tue, Thu 10:00` is quoted for each of its days, but `10:00` alone stands in one line for each.
    let says_day = |q: &[char]| q.split(|c| !c.is_alphabetic()).any(|w| is_day(&w.iter().collect::<String>()));
    all.dedup_by(|a, b| a == b && says_day(&a.1));
    let found = |q: &[char]| -> Vec<usize> { solid.windows(q.len()).enumerate().filter(|(_, w)| *w == q).map(|(from, _)| from).collect() };
    let says = |from: usize, name: &str| !name.is_empty() && plain[line_of[from]].contains(name);
    let (named, others): (Vec<_>, Vec<_>) = all.iter().partition(|(name, q)| found(q).iter().any(|from| says(*from, name)));
    let mut had: Vec<usize> = vec![];
    for (name, q) in named.into_iter().chain(others) {
        let places = found(q);
        let mut lines: Vec<usize> = places.iter().filter(|from| says(**from, name)).map(|from| line_of[*from]).collect();
        if lines.is_empty() {
            let free = places.iter().find(|from| !had.contains(&line_of[**from])).or(places.first());
            lines.extend(free.map(|from| line_of[*from]));
        }
        for from in places.into_iter().filter(|from| lines.iter().any(|n| plain[*n] == plain[line_of[*from]])) {
            at[from..from + q.len()].iter().for_each(|n| left[*n] = ' ');
        }
        had.extend(lines);
    }
    let left: String = left.into_iter().collect();
    text.split('\n').zip(left.split('\n')).filter(|(_, l)| weekly(l)).take(LINES).map(|(line, _)| clip(line.trim(), LETTERS)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_lines_with_a_day_and_a_time() {
        for yes in ["과외 화 17:00-18:30", "알바 토요일 10시~14시", "채플 월3,4", "동아리 수 5교시", "Club, Tuesdays 4 pm", "Coro jueves 18:00", "Chorale mardi 18h30", "Coral seg 19:00", "部活 火曜日 17:00", "ゼミ 木3限", "社团 周五 16:00"] {
            assert!(weekly(yes), "{yes}");
        }
        for no in ["과제 1 12월 10일 23:59", "월 9/14 1장", "수업 자료 3시간", "Office 201", "Monday is a holiday", "10月12日 14:00 試験", "성적 토론 20%"] {
            assert!(!weekly(no), "{no}");
        }
    }

    #[test]
    fn a_line_is_missed_when_a_day_and_time_of_it_were_not_quoted() {
        let text = "미술사 교101 화 15:00-16:30\n과외 화 17:00-18:30, 금 14:00-15:00\n알바  토 10:00-14:00";
        let of = |quotes: &[&str]| lines(text, &quotes.iter().map(|q| (String::new(), *q)).collect::<Vec<_>>());
        assert_eq!(of(&["미술사 교101 화 15:00-16:30", "과외 화 17:00-18:30"]), ["과외 화 17:00-18:30, 금 14:00-15:00", "알바  토 10:00-14:00"]);
        assert_eq!(of(&["화 15:00-16:30", "과외 화 17:00-18:30, 금 14:00-15:00 알바 토 10:00-14:00"]), Vec::<String>::new());
    }
}
