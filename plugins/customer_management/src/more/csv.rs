//! Tables as text: reading what a person pastes or a file holds, and writing a file every spreadsheet opens.
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};

pub const ROWS: usize = 5000;
pub const BYTES: usize = 10 * 1024 * 1024;
const COLUMNS: usize = 200;
/// A cell that starts with one of these is a formula to a spreadsheet.
const FORMULA: &[char] = &['=', '+', '-', '@', '\t', '\r'];

pub fn split(text: &str) -> Rpc {
    if text.len() > BYTES {
        return Err(user("error.import_size"));
    }
    let text = text.trim_start_matches('\u{feff}');
    let mut rows = cells(text, delimiter(text));
    while rows.last().is_some_and(|r| blank(r)) {
        rows.pop();
    }
    let skip = rows.iter().take_while(|r| blank(r)).count();
    let mut rows = rows.split_off(skip).into_iter();
    let head = rows.next().ok_or(user("error.nothing"))?;
    let rows: Vec<Vec<String>> = rows.collect();
    let width = rows.iter().map(Vec::len).max().unwrap_or(0).max(head.len()).min(COLUMNS);
    let fit = |mut row: Vec<String>| {
        row.resize(width, String::new());
        row
    };
    check(&rows)?;
    Ok(json!({ "head": fit(head), "rows": rows.into_iter().map(fit).collect::<Vec<_>>() }))
}

fn blank(row: &[String]) -> bool {
    row.iter().all(|c| c.trim().is_empty())
}

fn check(rows: &[Vec<String>]) -> Out<()> {
    if rows.len() > ROWS { Err(user("error.import_rows")) } else { Ok(()) }
}

/// The rows of a table the screen or an assistant sends back.
pub fn table(args: &Value) -> Out<Vec<Vec<String>>> {
    let text = |v: &Value| v.as_str().map_or_else(|| if v.is_null() { String::new() } else { v.to_string() }, String::from);
    let row = |v: &Value| v.as_array().map(|cells| cells.iter().map(text).collect()).unwrap_or_default();
    let rows: Vec<Vec<String>> = args["rows"].as_array().ok_or(user("error.nothing"))?.iter().map(row).collect();
    check(&rows)?;
    Ok(rows)
}

/// The sign that splits the first lines into the most columns, the same number in each.
fn delimiter(text: &str) -> char {
    let head: String = text.split_inclusive('\n').take(6).collect();
    let score = |d: char| {
        let widths: Vec<usize> = cells(&head, d).iter().filter(|r| !blank(r)).map(Vec::len).collect();
        let first = widths.first().copied().unwrap_or(1);
        (first > 1, widths.iter().filter(|w| **w == first).count(), first)
    };
    // The first of equals wins, so a comma is the last to look at for `max_by_key`.
    [';', '\t', ','].into_iter().max_by_key(|d| score(*d)).unwrap_or(',')
}

fn cells(text: &str, delimiter: char) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (vec![], vec![], String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => quoted = true,
            c if quoted => cell.push(c),
            c if c == delimiter => row.push(std::mem::take(&mut cell)),
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

/// A text a person wrote. The mark in front keeps a spreadsheet from running it.
pub fn safe(text: &str) -> String {
    if text.starts_with(FORMULA) { format!("'{text}") } else { text.to_string() }
}

/// Takes back the mark `safe` put there.
pub fn unsafe_mark(cell: &str) -> &str {
    cell.strip_prefix('\'').filter(|rest| rest.starts_with(FORMULA)).unwrap_or(cell)
}

/// UTF-8 with the mark at the start that tells spreadsheets so.
pub fn write(rows: &[Vec<String>]) -> String {
    let quote = |c: &String| if c.contains(['"', ',', '\n', '\r', ';', '\t']) || c.trim() != c { format!("\"{}\"", c.replace('"', "\"\"")) } else { c.clone() };
    let lines: Vec<String> = rows.iter().map(|r| r.iter().map(quote).collect::<Vec<_>>().join(",")).collect();
    format!("\u{feff}{}\r\n", lines.join("\r\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_sign_between_cells() {
        for text in ["이름,이메일\n김하늘,a@b.example", "이름\t이메일\n김하늘\ta@b.example", "이름;이메일\r\n김하늘;a@b.example\r\n\r\n"] {
            assert_eq!(split(text).unwrap(), json!({ "head": ["이름", "이메일"], "rows": [["김하늘", "a@b.example"]] }), "{text}");
        }
        let t = split("이름;금액\n가;\"1,200,300\"\n나;\"4,500,600\"").unwrap();
        assert_eq!(t["rows"][1], json!(["나", "4,500,600"]));
        assert_eq!(split("이름\n김하늘").unwrap()["rows"], json!([["김하늘"]]));
    }

    #[test]
    fn keeps_quotes_breaks_and_short_rows() {
        let t = split("\u{feff}a,b,c\n\"그는 \"\"네\"\"라고, 했다\n다음 줄\",2\n\n3,4,5").unwrap();
        assert_eq!(t["rows"], json!([["그는 \"네\"라고, 했다\n다음 줄", "2", ""], ["", "", ""], ["3", "4", "5"]]));
    }

    #[test]
    fn says_when_it_is_too_much() {
        assert_eq!(split(&"a\n".repeat(ROWS + 2)).unwrap_err(), user("error.import_rows"));
        assert!(split(&"a\n".repeat(ROWS + 1)).is_ok());
        assert_eq!(split(&"a".repeat(BYTES + 1)).unwrap_err(), user("error.import_size"));
        assert_eq!(split(" \n").unwrap_err(), user("error.nothing"));
    }

    #[test]
    fn writes_what_it_reads_without_formulas() {
        let rows = vec![vec!["이름".to_string(), "메모".into()], vec![safe("=1+1"), safe("그는 \"네\", 했다\n끝")], vec![safe("+82 10"), "-5".into()]];
        let text = write(&rows);
        assert!(text.starts_with('\u{feff}') && text.contains("\r\n'=1+1,\"그는 \"\"네\"\", 했다\n끝\"\r\n'+82 10,-5\r\n"), "{text}");
        assert_eq!(split(&text).unwrap()["rows"][0][0], "'=1+1");
        assert_eq!((unsafe_mark("'=1+1"), unsafe_mark("'tis")), ("=1+1", "'tis"));
    }
}
