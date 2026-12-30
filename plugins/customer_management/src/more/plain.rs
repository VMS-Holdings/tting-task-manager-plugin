//! Text made comparable: one width, lower case, no accents.

fn fold_char(c: char) -> char {
    let c = match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        '\u{3000}' | '\u{a0}' | '\u{202f}' | '\u{2009}' | '\t' | '\n' | '\r' => ' ',
        '〜' | '∼' => '~',
        '–' | '—' | '−' | '‐' | '‑' => '-',
        '’' | '‘' => '\'',
        c => c,
    };
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        c => c,
    }
}

/// As many characters as `text` has.
pub fn fold(text: &str) -> Vec<char> {
    text.chars().map(fold_char).collect()
}

/// Only letters and digits of the folded text.
pub fn key(text: &str) -> String {
    text.chars().map(fold_char).filter(|c| c.is_alphanumeric()).collect()
}

pub fn digits(text: &str) -> String {
    text.chars().map(fold_char).filter(char::is_ascii_digit).collect()
}

/// Is `part` written in `whole`, whatever its spaces, signs and case?
pub fn holds(whole: &str, part: &str) -> bool {
    let part = key(part);
    !part.is_empty() && key(whole).contains(&part)
}

/// The whole number a cell holds, with or without signs between its thousands: 1,200, 1.200, 1 200명. None for 1.5 and 10~20.
pub fn whole(cell: &str) -> Option<i64> {
    let folded: String = fold(cell.trim()).into_iter().collect();
    let end = folded.find(|c: char| !c.is_ascii_digit() && !"., ".contains(c)).unwrap_or(folded.len());
    let (number, rest) = (folded[..end].trim_end_matches(['.', ',', ' ']), &folded[end..]);
    if number.is_empty() || rest.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let sign = number.find(|c: char| !c.is_ascii_digit()).and_then(|i| number[i..].chars().next());
    let groups: Vec<&str> = sign.map_or(vec![number], |s| number.split(s).collect());
    let thousands = groups[0].len() <= 3 && groups[1..].iter().all(|g| g.len() == 3);
    if groups.len() == 1 || thousands {
        return groups.concat().parse().ok();
    }
    // Tables of other programs write 120.0.
    let zeros = groups.len() == 2 && sign != Some(' ') && !groups[1].is_empty() && groups[1].bytes().all(|b| b == b'0');
    zeros.then(|| groups[0].parse().ok())?
}

/// A chance in a cell: 40, 40% or, as spreadsheets keep it, 0.4. None when it is no whole percent.
pub fn percent(cell: &str) -> Option<i64> {
    let folded: String = fold(cell.trim()).into_iter().collect();
    let number: f64 = folded.trim_end_matches(['%', ' ']).replace(',', ".").parse().ok()?;
    let share = !folded.contains('%') && number > 0.0 && number < 1.0;
    let hundredths = if share { number * 100.0 } else { number };
    ((hundredths - hundredths.round()).abs() < 1e-6).then_some(hundredths.round() as i64)
}

pub fn clip(text: &str, most: usize) -> String {
    text.trim().chars().take(most).collect()
}

/// A person's name in the order of the language. A name in Latin letters keeps its own.
pub fn person(lang: &str, last: &str, first: &str) -> String {
    let name = if ["ko", "ja", "zh-Hans"].contains(&lang) && !last.is_ascii() { format!("{last}{first}") } else { format!("{first} {last}") };
    name.trim().to_string()
}
