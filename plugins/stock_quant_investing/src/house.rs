//! Trades the members of the US House report (periodic transaction reports): the Clerk's yearly index and one PDF per filing.
use crate::collect::{Http, num};
use chrono::{DateTime, Datelike, NaiveDate, Timelike, Utc, Weekday};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::io::{Cursor, Read};
use std::panic::catch_unwind;

const SITE: &str = "https://disclosures-clerk.house.gov/public_disc";
/// A trade has to be reported within 45 days, so this window holds every filing that can still be news.
pub const FIRST_DAYS: i64 = 45;
/// A full line of the PDF. Text this long goes on in the next line.
const FULL_LINE: usize = 100;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Filing {
    pub id: String,
    pub year: i32,
    pub filed: String,
    pub member: String,
    pub seat: String,
    /// The PDF is a scan: there is no text to read, only the original to open.
    pub scanned: bool,
    pub trades: Vec<Trade>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Trade {
    /// SP spouse, JT joint, DC dependent child, empty for the member.
    pub owner: String,
    pub asset: String,
    pub ticker: Option<String>,
    /// The Clerk's asset type code: ST stock, OP option, GS government security.
    pub code: String,
    /// buy, sell, exchange
    pub side: String,
    pub partial: bool,
    pub date: String,
    pub amount: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub note: String,
    pub account: String,
    pub amended: bool,
}

impl Filing {
    pub fn url(&self) -> String {
        format!("{SITE}/ptr-pdfs/{}/{}.pdf", self.year, self.id)
    }

    pub fn count(&self, side: &str) -> usize {
        self.trades.iter().filter(|t| t.side == side).count()
    }

    /// Tickers in the order of the filing, each once.
    pub fn tickers(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for t in self.trades.iter().filter_map(|t| t.ticker.as_deref()) {
            if !out.contains(&t) {
                out.push(t);
            }
        }
        out
    }
}

/// 9/3/2026 → 2026-09-03
fn iso_date(s: &str) -> Option<String> {
    NaiveDate::parse_from_str(s.trim(), "%m/%d/%Y")
        .ok()
        .map(|d| d.to_string())
}

/// The transaction reports of the yearly index, newest first.
fn parse_index(xml: &str, year: i32) -> Result<Vec<Filing>, String> {
    let doc = roxmltree::Document::parse(xml.trim_start_matches('\u{feff}'))
        .map_err(|e| e.to_string())?;
    let mut out: Vec<Filing> = doc
        .descendants()
        .filter(|n| n.has_tag_name("Member"))
        .filter_map(|m| {
            let get = |tag: &str| {
                m.children()
                    .find(|n| n.has_tag_name(tag))
                    .and_then(|n| n.text())
                    .unwrap_or_default()
                    .trim()
                    .to_string()
            };
            if get("FilingType") != "P" {
                return None;
            }
            let member = [get("First"), get("Last"), get("Suffix")];
            let title = |w: &str| {
                ["mr", "mrs", "ms", "dr", "hon"]
                    .contains(&w.trim_end_matches('.').to_ascii_lowercase().as_str())
            };
            let member: Vec<&str> = member
                .iter()
                .flat_map(|s| s.split_whitespace())
                .filter(|w| !title(w))
                .collect();
            Some(Filing {
                id: Some(get("DocID"))
                    .filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))?,
                year,
                filed: iso_date(&get("FilingDate"))?,
                member: member.join(" "),
                seat: get("StateDst"),
                ..Filing::default()
            })
        })
        .collect();
    out.sort_by(|a, b| (&b.filed, &b.id).cmp(&(&a.filed, &a.id)));
    Ok(out)
}

fn unzip_index(zip: Vec<u8>) -> Result<String, String> {
    let mut files = zip::ZipArchive::new(Cursor::new(zip)).map_err(|e| e.to_string())?;
    let name = files
        .file_names()
        .flatten()
        .find(|n| n.to_ascii_lowercase().ends_with(".xml"))
        .map(|n| n.into_owned())
        .ok_or("no index in the archive")?;
    let mut text = String::new();
    files
        .by_name(&name)
        .map_err(|e| e.to_string())?
        .take(64 << 20)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    Ok(text)
}

/// `F S: New` → ("FS", "New"). The PDF drops the small letters of its labels and leaves NUL characters in their place.
fn label(line: &str) -> Option<(String, &str)> {
    let (head, value) = line.split_once(':')?;
    let words: String = head
        .split(|c: char| c == '\0' || c.is_whitespace())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let key = match words.as_str() {
        "F S" | "Filing Status" => "FS",
        "S O" | "Subholding Of" => "SO",
        "D" | "Description" => "D",
        "L" | "Location" => "L",
        "C" | "Comments" => "C",
        _ => return None,
    };
    (head.contains('\0') || words.len() > 3).then(|| (key.to_string(), value.trim()))
}

fn is_date(s: &str) -> bool {
    s.len() == 10 && iso_date(s).is_some()
}

struct Head {
    asset: String,
    side: &'static str,
    partial: bool,
    date: String,
    amount: String,
}

/// `Common Stock (AEIS) [ST] S (partial) 11/12/2026 12/11/2026 $1,001 - $15,000`
fn transaction(line: &str) -> Option<Head> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let at =
        (1..words.len().saturating_sub(1)).find(|i| is_date(words[*i]) && is_date(words[i + 1]))?;
    let partial = words[at - 1] == "(partial)";
    let kind = at.checked_sub(if partial { 2 } else { 1 })?;
    let side = match words[kind] {
        "P" => "buy",
        "S" => "sell",
        "E" => "exchange",
        _ => return None,
    };
    Some(Head {
        asset: words[..kind].join(" "),
        side,
        partial,
        date: iso_date(words[at])?,
        amount: words[at + 2..].join(" "),
    })
}

fn amounts(text: &str) -> (Option<f64>, Option<f64>) {
    let found: Vec<f64> = text
        .split('$')
        .skip(1)
        .filter_map(|p| num(&json!(p.split_whitespace().next()?)))
        .collect();
    let over = text.to_ascii_lowercase().contains("over");
    match found.as_slice() {
        [] => (None, None),
        [one] if over => (Some(*one), None),
        [one] => (Some(*one), Some(*one)),
        [low, high, ..] => (Some(*low), Some(*high)),
    }
}

/// The last `(AAPL)` and `[ST]` of an asset, and its name without them.
fn asset_of(text: &str) -> (String, Option<String>, String) {
    let mut name = text.to_string();
    let mut code = String::new();
    if let (Some(a), Some(b)) = (name.rfind('['), name.rfind(']'))
        && a < b
    {
        code = name[a + 1..b].trim().to_string();
        name.replace_range(a..=b, "");
    }
    let mut ticker = None;
    if let (Some(a), Some(b)) = (name.rfind('('), name.rfind(')'))
        && a < b
    {
        let inner = name[a + 1..b].trim();
        let looks = !inner.is_empty()
            && inner.len() <= 8
            && inner.chars().any(|c| c.is_ascii_uppercase())
            && inner.chars().all(|c| {
                c.is_ascii_uppercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '/')
            });
        if looks {
            ticker = Some(inner.replace(['.', '/'], "-"));
            name.replace_range(a..=b, "");
        }
    }
    (
        name.split_whitespace().collect::<Vec<_>>().join(" "),
        ticker,
        code,
    )
}

#[derive(Default)]
struct Block {
    before: Vec<String>,
    head: Option<Head>,
    after: Vec<String>,
}

impl Block {
    fn trade(self) -> Option<Trade> {
        let head = self.head?;
        let (mut amount, mut rest) = (vec![head.amount], Vec::new());
        for line in self.after {
            match line.find('$') {
                Some(i) => {
                    rest.push(line[..i].to_string());
                    amount.push(line[i..].to_string());
                }
                None => rest.push(line),
            }
        }
        let mut asset = self.before.join(" ") + " " + &head.asset + " " + &rest.join(" ");
        asset = asset.trim().to_string();
        // An amended trade starts with the number of the one it corrects.
        if let Some((first, more)) = asset.split_once(' ')
            && first.len() >= 8
            && first.bytes().all(|b| b.is_ascii_digit())
        {
            asset = more.to_string();
        }
        let mut owner = String::new();
        if let Some((first, more)) = asset.split_once(' ')
            && ["SP", "JT", "DC"].contains(&first)
        {
            owner = first.to_string();
            asset = more.to_string();
        }
        let (asset, ticker, code) = asset_of(&asset);
        let amount = amount
            .join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let (min, max) = amounts(&amount);
        Some(Trade {
            owner,
            asset,
            ticker,
            code,
            side: head.side.into(),
            partial: head.partial,
            date: head.date,
            amount,
            min,
            max,
            ..Trade::default()
        })
    }
}

/// The head of the table, printed again on every page.
const TABLE_HEAD: [&str; 4] = [
    "ID Owner Asset Transaction",
    "Type Date Notification",
    "Date Amount Cap.",
    "Gains >",
];

/// The text of a report, line by line, without what the form prints on every page.
fn table_lines(pages: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in pages.iter().flat_map(|p| p.lines()) {
        let line = line.trim();
        match line {
            "" => {}
            "$200?" => inside = true,
            _ if line.starts_with("Filing ID #") => inside = false,
            _ if TABLE_HEAD.contains(&line) => {}
            _ if line.starts_with("* For the complete list") => break,
            _ if inside => out.push(line.to_string()),
            _ => {}
        }
    }
    out
}

/// Every trade of a report. A trade is the block of lines around the one with two dates, up to its "Filing Status" line;
/// a page break may fall in the middle of it.
pub fn parse_report(pages: &[String]) -> Vec<Trade> {
    let mut out: Vec<Trade> = Vec::new();
    let mut block = Block::default();
    let mut wraps: Option<&'static str> = None;
    for line in table_lines(pages) {
        if let Some((key, value)) = label(&line) {
            if key == "FS" {
                out.extend(std::mem::take(&mut block).trade());
            }
            let Some(t) = out.last_mut() else { continue };
            wraps = None;
            let long = line.chars().count() >= FULL_LINE;
            match key.as_str() {
                "FS" => t.amended = value.eq_ignore_ascii_case("amended"),
                "SO" => {
                    t.account = value.to_string();
                    wraps = long.then_some("SO");
                }
                "D" => {
                    t.note = value.to_string();
                    wraps = long.then_some("D");
                }
                _ => wraps = long.then_some(""),
            }
            continue;
        }
        if let Some(to) = wraps
            && !["SP ", "JT ", "DC "].iter().any(|o| line.starts_with(o))
        {
            if let Some(t) = out.last_mut() {
                match to {
                    "D" => t.note = format!("{} {line}", t.note),
                    "SO" => t.account = format!("{} {line}", t.account),
                    _ => {}
                }
            }
            if line.chars().count() < FULL_LINE {
                wraps = None;
            }
            continue;
        }
        wraps = None;
        match transaction(&line) {
            Some(head) if block.head.is_none() => block.head = Some(head),
            Some(head) => {
                out.extend(std::mem::take(&mut block).trade());
                block.head = Some(head);
            }
            None if block.head.is_none() => block.before.push(line),
            None => block.after.push(line),
        }
    }
    out.extend(block.trade());
    out
}

/// The pages of a PDF as text. A broken file must not take the plugin down with it.
fn pdf_pages(pdf: Vec<u8>) -> Vec<String> {
    catch_unwind(|| pdf_extract::extract_text_from_mem_by_pages(&pdf).unwrap_or_default())
        .unwrap_or_default()
}

pub fn is_scan(pages: &[String]) -> bool {
    pages.iter().all(|p| p.trim().is_empty())
}

impl Http {
    /// The reports of one year. `None`: nothing changed since `since`, or the year has no index yet.
    pub fn house_index(
        &self,
        year: i32,
        since: Option<&str>,
    ) -> Result<Option<(Vec<Filing>, String)>, String> {
        let url = format!("{SITE}/financial-pdfs/{year}FD.zip");
        let head: Vec<(&str, &str)> = since
            .map(|s| ("If-Modified-Since", s))
            .into_iter()
            .collect();
        let r = match self.get(&url, &head) {
            Ok(r) if r.status() == 304 => return Ok(None),
            Ok(r) => r,
            Err(e) if e == "HTTP 404" => return Ok(None),
            Err(e) => return Err(e),
        };
        let stamp = r.header("Last-Modified").unwrap_or_default().to_string();
        let text = unzip_index(crate::collect::body(r)?)?;
        Ok(Some((parse_index(&text, year)?, stamp)))
    }

    pub fn house_report(&self, mut f: Filing) -> Result<Filing, String> {
        let pages = pdf_pages(crate::collect::body(self.get(&f.url(), &[])?)?);
        f.scanned = is_scan(&pages);
        f.trades = parse_report(&pages);
        Ok(f)
    }
}

/// The years whose index can hold a filing of the last weeks.
pub fn years(now: DateTime<Utc>) -> Vec<i32> {
    let today = now
        .with_timezone(&chrono_tz::America::New_York)
        .date_naive();
    let from = today - chrono::Duration::days(FIRST_DAYS);
    (from.year()..=today.year()).collect()
}

/// Once an hour on weekdays in Washington, where the Clerk publishes.
pub fn due(last: Option<DateTime<Utc>>, now: DateTime<Utc>) -> bool {
    let local = now.with_timezone(&chrono_tz::America::New_York);
    let weekday = !matches!(local.weekday(), Weekday::Sat | Weekday::Sun);
    let same_hour = |l: DateTime<Utc>| {
        let l = l.with_timezone(&chrono_tz::America::New_York);
        l.date_naive() == local.date_naive() && l.hour() == local.hour()
    };
    weekday && !last.is_some_and(same_hour)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE_1: &str = "P\0\0 T\0\0 R\0\0\nName: Hon. Alex Sample\nID Owner Asset Transaction\nType Date Notification\nDate Amount Cap.\nGains >\n$200?\n\
Sample Pumps, Inc. - Common Stock\n(SPMP) [ST] S (partial) 11/12/2026 12/11/2026 $15,001 -\n$50,000\nF\0\0\0\0 S\0\0\0: New\nS\0\0\0\0 O\0: Main Street Trust > Example Bank\n\
2000000001 SP Example Corp. Class B (EXM.B)\n[OP] P 11/20/2026 12/11/2026 $1,001 - $15,000\nF\0\0\0\0 S\0\0\0: Amended\n\
D\0\0\0\0\0: Exercised 50 call options purchased 1/14/25 (5,000 shares) at a strike price of $150 with an expiration date of\n1/16/26.\n\
Village of Sample Bonds 5% due 2031\n[GS] P 11/21/2026 12/11/2026 $100,001 -\n$250,000\nF\0\0\0\0 S\0\0\0: New\n\
JT Halves AI, Inc. - Class A Common P 11/22/2026 12/11/2026 $50,001 -\n";
    const PAGE_2: &str = "ID Owner Asset Transaction\nType Date Notification\nDate Amount Cap.\nGains >\n$200?\n\
Stock (HLV) [ST] $100,000\nF\0\0\0\0 S\0\0\0: New\n Filing ID #20000001\nPage 3 of 3\nID Owner Asset Transaction\nType Date Notification\nDate Amount Cap.\nGains >\n$200?\nDC Spun Media Group (SPUN) [ST] E 11/23/2026 12/11/2026 $15.00\nF\0\0\0\0 S\0\0\0: New\n\
Big Fund LP [PE] P 11/24/2026 12/11/2026 Spouse/DC Over\n$1,000,000\nF\0\0\0\0 S\0\0\0: New\n* For the complete list of asset type abbreviations, see the site.\nI CERTIFY 11/24/2026 12/11/2026\n";

    #[test]
    fn reads_every_shape_of_trade() {
        let t = parse_report(&[PAGE_1.into(), PAGE_2.into()]);
        assert_eq!(t.len(), 6, "{t:#?}");
        assert_eq!(
            (
                t[0].asset.as_str(),
                t[0].ticker.as_deref(),
                t[0].code.as_str()
            ),
            ("Sample Pumps, Inc. - Common Stock", Some("SPMP"), "ST")
        );
        assert_eq!(
            (t[0].side.as_str(), t[0].partial, t[0].date.as_str()),
            ("sell", true, "2026-11-12")
        );
        assert_eq!(
            (t[0].amount.as_str(), t[0].min, t[0].max),
            ("$15,001 - $50,000", Some(15001.0), Some(50000.0))
        );
        assert_eq!(t[0].account, "Main Street Trust > Example Bank");
        assert_eq!(t[1].asset, "Example Corp. Class B");
        assert_eq!(
            (
                t[1].owner.as_str(),
                t[1].ticker.as_deref(),
                t[1].code.as_str(),
                t[1].amended
            ),
            ("SP", Some("EXM-B"), "OP", true)
        );
        assert!(
            t[1].note.ends_with("expiration date of 1/16/26."),
            "{}",
            t[1].note
        );
        assert_eq!(
            (t[2].asset.as_str(), t[2].ticker.as_ref()),
            ("Village of Sample Bonds 5% due 2031", None)
        );
        assert_eq!(
            (
                t[3].asset.as_str(),
                t[3].ticker.as_deref(),
                t[3].amount.as_str()
            ),
            (
                "Halves AI, Inc. - Class A Common Stock",
                Some("HLV"),
                "$50,001 - $100,000"
            )
        );
        assert_eq!(
            (t[4].side.as_str(), t[4].min, t[4].max),
            ("exchange", Some(15.0), Some(15.0))
        );
        assert_eq!((t[5].min, t[5].max), (Some(1_000_000.0), None));
    }

    #[test]
    fn index_keeps_transaction_reports_only() {
        let xml = "\u{feff}<FinancialDisclosure><Member><Prefix>Hon.</Prefix><Last>Sample</Last><First>Alex Mr.</First><Suffix /><FilingType>P</FilingType><StateDst>CA99</StateDst><Year>2026</Year><FilingDate>9/3/2026</FilingDate><DocID>20000001</DocID></Member>\
<Member><Last>Other</Last><First>B</First><Suffix>Jr.</Suffix><FilingType>P</FilingType><StateDst>TX01</StateDst><Year>2026</Year><FilingDate>12/1/2026</FilingDate><DocID>20000002</DocID></Member>\
<Member><Last>Annual</Last><First>C</First><Suffix /><FilingType>O</FilingType><StateDst>NY01</StateDst><Year>2026</Year><FilingDate>5/1/2026</FilingDate><DocID>10000003</DocID></Member></FinancialDisclosure>";
        let f = parse_index(xml, 2026).unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!(
            (f[0].member.as_str(), f[0].filed.as_str()),
            ("B Other Jr.", "2026-12-01")
        );
        assert_eq!(
            f[1].url(),
            "https://disclosures-clerk.house.gov/public_disc/ptr-pdfs/2026/20000001.pdf"
        );
    }

    #[test]
    fn checks_once_an_hour_on_weekdays() {
        let at = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc);
        assert!(due(None, at("2026-12-11T15:00:00Z")));
        assert!(!due(
            Some(at("2026-12-11T15:01:00Z")),
            at("2026-12-11T15:59:00Z")
        ));
        assert!(due(
            Some(at("2026-12-11T15:59:00Z")),
            at("2026-12-11T16:00:00Z")
        ));
        assert!(!due(None, at("2026-12-12T15:00:00Z")));
        assert_eq!(years(at("2027-01-20T15:00:00Z")), [2026, 2027]);
        assert_eq!(years(at("2026-12-29T15:00:00Z")), [2026]);
    }

    #[test]
    fn a_broken_pdf_is_a_scan_not_a_crash() {
        let pages = pdf_pages(b"%PDF-1.4 nothing here".to_vec());
        assert!(is_scan(&pages));
        assert!(parse_report(&pages).is_empty());
    }
}
