//! The writing in a file: PDF with letters in it, tables, plain text and electronic invoices. Pictures have none.
use super::{files, sheet};
use pdf_extract::{Dictionary, Document, MediaBox, Object, OutputDev, OutputError, Transform, output_doc_page};
use plugin_kit::App;
use plugin_kit::rpc::{Fault, Out, user};
use std::sync::mpsc;
use std::time::Duration;

/// Characters read at once.
pub const MOST: usize = 20_000;
const PAGES: usize = 50;
/// Some files keep a reader busy for ever.
const WAIT: Duration = Duration::from_secs(40);

/// The text of an upload. The file itself is gone afterwards.
pub fn of_upload(app: &App, upload: &str) -> Out<String> {
    let path = files::upload_path(app, upload)?;
    let bytes = std::fs::read(&path).map_err(files::disk);
    files::forget(app, upload);
    let end = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let (tx, rx) = mpsc::channel();
    let bytes = bytes?;
    std::thread::spawn(move || {
        let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read(bytes, &end)));
        let _ = tx.send(read.unwrap_or_else(|_| Err(broken())));
    });
    clean(&rx.recv_timeout(WAIT).unwrap_or_else(|_| Err(broken()))?)
}

fn broken() -> Fault {
    user("error.file_broken")
}

/// One way to end a line, nothing invisible, and no more than fits into one reading.
pub fn clean(text: &str) -> Out<String> {
    let text = text.replace("\r\n", "\n").replace(['\r', '\u{c}'], "\n");
    let lines: Vec<String> = text.split('\n').map(|l| l.split('\t').map(|c| super::fonts::tidy(c).trim().to_string()).collect::<Vec<_>>().join("\t").trim_end().to_string()).collect();
    let text = lines.join("\n");
    let text = text.trim_matches(|c: char| c == '\n' || c == ' ');
    if text.trim().is_empty() {
        return Err(user("error.read_empty"));
    }
    if text.chars().count() > MOST { Err(user("error.read_long")) } else { Ok(text.to_string()) }
}

fn read(bytes: Vec<u8>, end: &str) -> Out<String> {
    if bytes[..bytes.len().min(1024)].windows(5).any(|w| w == b"%PDF-") {
        return pdf(&bytes);
    }
    match end {
        "xlsx" | "xls" | "xlsm" | "ods" => sheet::text(bytes, MOST),
        "xml" => xml(&decode(&bytes)?),
        "csv" => Ok(tabbed(&decode(&bytes)?)),
        "txt" | "tsv" | "md" | "" => decode(&bytes),
        "pdf" => Err(broken()),
        "png" | "jpg" | "jpeg" | "heic" | "webp" | "gif" | "tif" | "tiff" | "bmp" => Err(user("error.no_letters")),
        _ => Err(user("error.file_kind")),
    }
}

/// Syllables that make up more than half of any Korean text.
const USUAL: &str = "이다는을를의에가하고한은로서지해요기니자사대시도인리나수정부전일어상과스제보세주구장원관안녕합습드라면성명금액번호";

/// Text in whatever encoding a program wrote it.
fn decode(bytes: &[u8]) -> Out<String> {
    let text = if let Some((encoding, _)) = encoding_rs::Encoding::for_bom(bytes) {
        encoding.decode(bytes).0.into_owned()
    } else if let Ok(text) = std::str::from_utf8(bytes) {
        text.to_string()
    } else {
        // The bytes of one often mean something in the others: the one with the most common characters of its language is right.
        let score = |text: &str, korean: bool| -> i64 {
            text.chars().map(|c| match c as u32 {
                0xFFFD => -50,
                0xAC00..=0xD7A3 if USUAL.contains(c) => 5,
                0xAC00..=0xD7A3 => if encoding_rs::EUC_KR.encode(&c.to_string()).0.iter().all(|b| *b > 0xA0) { 1 } else { -3 },
                0x3002 | 0xFF0C if korean => -3,
                0x4E00..=0x9FFF => if korean { -4 } else { 1 },
                0x3041..=0x30FF => 3,
                0xFF61..=0xFF9F | 0xE000..=0xF8FF => -4,
                _ => 0,
            }).sum()
        };
        let all = [encoding_rs::GBK, encoding_rs::EUC_JP, encoding_rs::SHIFT_JIS, encoding_rs::EUC_KR].map(|e| {
            let text = e.decode_without_bom_handling(bytes).0.into_owned();
            (score(&text, e == encoding_rs::EUC_KR), text)
        });
        let latin = encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes).0.into_owned();
        all.into_iter().max_by_key(|(score, _)| *score).filter(|(score, _)| *score > 0).map_or(latin, |(_, text)| text)
    };
    if text.contains('\0') { Err(user("error.file_kind")) } else { Ok(text) }
}

/// A comma between cells and one inside an amount look the same later on: a table goes on with tabs.
fn tabbed(text: &str) -> String {
    let split = |by: u8| -> Vec<Vec<String>> {
        let mut reader = csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(by).from_reader(text.as_bytes());
        reader.records().map_while(Result::ok).map(|r| r.iter().map(|c| c.split_whitespace().collect::<Vec<_>>().join(" ")).collect()).collect()
    };
    let even = |rows: &[Vec<String>]| {
        let most = rows.iter().map(Vec::len).max().unwrap_or(0);
        rows.iter().filter(|r| r.len() == most && most > 1).count() * most
    };
    // What a spreadsheet program puts before a text that would run.
    let bare = |c: &String| c.strip_prefix('\'').unwrap_or(c).to_string();
    let rows = (*b"\t;|,").into_iter().map(split).max_by_key(|r| even(r)).unwrap_or_default();
    rows.iter().map(|r| r.iter().map(bare).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n")
}

/// What an electronic invoice calls things, and the words this plugin finds them by.
type Names = [(&'static str, &'static str); 7];
const KOREAN: Names = [("IssueID", "청구 번호"), ("IssueDateTime", "청구일"), ("InvoicerParty", "공급처"), ("DueDate", "지급 기한"), ("ChargeTotalAmount", "공급가"), ("TaxTotalAmount", "세액"), ("GrandTotalAmount", "합계")];
const UBL: Names = [("ID", "Invoice number"), ("IssueDate", "Invoice date"), ("AccountingSupplierParty", "Supplier"), ("DueDate", "Due date"), ("TaxExclusiveAmount", "Net"), ("TaxAmount", "Tax"), ("PayableAmount", "Total")];

/// An invoice as lines a person can read. Any other file gives its values, a line for each.
fn xml(text: &str) -> Out<String> {
    fn named<'a, 'i>(n: roxmltree::Node<'a, 'i>, name: &str) -> Option<roxmltree::Node<'a, 'i>> {
        n.descendants().find(|d| d.tag_name().name() == name)
    }
    let doc = roxmltree::Document::parse(text).map_err(|e| {
        eprintln!("xml: {e}");
        broken()
    })?;
    let root = doc.root_element();
    let said = |n: roxmltree::Node| n.text().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
    let first = |n: roxmltree::Node, names: &[&str]| names.iter().find_map(|name| named(n, name)).map(said).unwrap_or_default();
    let many = |name: &str| root.descendants().filter(|n| n.tag_name().name() == name).collect::<Vec<_>>();
    let mut out = vec![];
    let (names, lines) = match (many("TaxInvoiceTradeLineItem"), many("InvoiceLine")) {
        (lines, _) if !lines.is_empty() => (KOREAN, lines),
        (_, lines) if !lines.is_empty() => (UBL, lines),
        _ => {
            let leaves = root.descendants().filter(|n| n.is_element() && n.children().all(|c| !c.is_element())).map(|n| (n.tag_name().name(), said(n)));
            return Ok(leaves.filter(|(_, t)| !t.is_empty()).map(|(name, t)| format!("{name}\t{t}")).collect::<Vec<_>>().join("\n"));
        }
    };
    let korean = names[0] == KOREAN[0];
    for (tag, label) in names {
        // In the other form the parts of a line have numbers and amounts of the same names.
        let of_paper = |n: &roxmltree::Node| n.tag_name().name() == tag && n.ancestors().all(|a| !lines.contains(&a));
        let Some(found) = root.descendants().find(of_paper) else { continue };
        let value = if found.children().any(|c| c.is_element()) { [first(found, &["NameText", "Name", "RegistrationName"]), if korean { first(found, &["ID"]) } else { first(found, &["CompanyID"]) }].join(" ").trim().to_string() } else { said(found) };
        if !value.is_empty() {
            out.push(format!("{label}\t{value}"));
        }
    }
    out.push(if korean { "품목\t수량\t단위\t단가\t금액\t세액" } else { "Item\tQuantity\tUnit\tUnit price\tAmount\tTax" }.to_string());
    for l in lines {
        let quantity = named(l, if korean { "ChargeableUnitQuantity" } else { "InvoicedQuantity" });
        let unit = quantity.and_then(|q| q.attribute("unitCode")).unwrap_or_default().to_string();
        // C62 is what the standard writes for "one piece".
        let unit = if unit == "C62" { String::new() } else { unit };
        let cells = if korean {
            [first(l, &["NameText"]), quantity.map(said).unwrap_or_default(), unit, named(l, "UnitPrice").map(|p| first(p, &["UnitAmount"])).unwrap_or_default(), first(l, &["InvoiceAmount"]), named(l, "TotalTax").map(|p| first(p, &["CalculatedAmount"])).unwrap_or_default()]
        } else {
            [first(l, &["Name"]), quantity.map(said).unwrap_or_default(), unit, first(l, &["PriceAmount"]), first(l, &["LineExtensionAmount"]), first(l, &["TaxAmount"])]
        };
        out.push(cells.join("\t").trim_end().to_string());
    }
    Ok(out.join("\n"))
}

fn pdf(bytes: &[u8]) -> Out<String> {
    let load = Document::load_mem(bytes);
    let locked = matches!(&load, Err(pdf_extract::Error::Decryption(_) | pdf_extract::Error::InvalidPassword));
    let mut doc = load.map_err(|_| if locked { user("error.file_locked") } else { broken() })?;
    if doc.is_encrypted() && doc.decrypt("").is_err() {
        return Err(user("error.file_locked"));
    }
    let pages: Vec<u32> = doc.get_pages().into_keys().collect();
    if pages.is_empty() {
        return Err(broken());
    }
    if pages.len() > PAGES {
        return Err(user("error.file_pages"));
    }
    spell_out_widths(&mut doc);
    let mut text = String::new();
    for n in pages {
        let read = std::panic::AssertUnwindSafe(|| {
            let mut page = Lines::default();
            let failed = output_doc_page(&doc, &mut page, n).err();
            page.end();
            (page.text, failed)
        });
        match std::panic::catch_unwind(read) {
            Ok((page, None)) => text += &page,
            // Half a page must not pass for a whole one.
            Ok((_, Some(e))) => {
                eprintln!("pdf page {n}: {e}");
                return Err(broken());
            }
            Err(_) => return Err(broken()),
        }
        text.push('\n');
    }
    if text.chars().filter(|c| c.is_alphanumeric()).count() < 10 { Err(user("error.no_letters")) } else { Ok(text) }
}

/// The reader takes `first last width` of a font's widths for something else, and every letter lands on the one before.
/// `first [width …]` says the same and is read right.
fn spell_out_widths(doc: &mut Document) {
    let widths = |d: &Dictionary| -> Option<Vec<Object>> { d.get(b"W").ok().and_then(|w| doc.dereference(w).ok()).and_then(|(_, w)| w.as_array().ok()).cloned() };
    let spelled = |w: Vec<Object>| {
        let (mut out, mut i) = (vec![], 0);
        while i + 1 < w.len() {
            match (&w[i], &w[i + 1], w.get(i + 2)) {
                (first, list, _) if doc.dereference(list).is_ok_and(|(_, l)| l.as_array().is_ok()) => {
                    out.extend([first.clone(), doc.dereference(list).map_or(Object::Null, |(_, l)| l.clone())]);
                    i += 2;
                }
                (Object::Integer(a), Object::Integer(b), Some(width)) => {
                    let n = (b - a + 1).clamp(0, 65_536) as usize;
                    out.extend([Object::Integer(*a), Object::Array(vec![width.clone(); n])]);
                    i += 3;
                }
                _ => break,
            }
        }
        out
    };
    let fixed: Vec<_> = doc.objects.iter().filter_map(|(id, o)| Some((*id, spelled(widths(o.as_dict().ok()?)?)))).collect();
    for (id, w) in fixed {
        if let Some(d) = doc.objects.get_mut(&id).and_then(|o| o.as_dict_mut().ok()) {
            d.set("W", w);
        }
    }
}

/// Letters that follow each other without a gap.
struct Run {
    x: f64,
    end: f64,
    text: String,
}

/// Puts the letters of a page back into lines: an amount at the right edge stays on the line of its item, behind a tab.
#[derive(Default)]
struct Lines {
    text: String,
    runs: Vec<Run>,
    y: f64,
    size: f64,
}

impl Lines {
    fn end(&mut self) {
        self.runs.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut end = None;
        for r in self.runs.drain(..) {
            if let Some(e) = end {
                self.text.push(if r.x - e > self.size * 1.2 { '\t' } else { ' ' });
            }
            self.text.push_str(&r.text);
            end = Some(r.end);
        }
        self.text.push('\n');
    }
}

impl OutputDev for Lines {
    fn begin_page(&mut self, _: u32, _: &MediaBox, _: Option<(f64, f64, f64, f64)>) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn output_character(&mut self, at: &Transform, width: f64, _: f64, font_size: f64, c: &str) -> Result<(), OutputError> {
        let size = (at.m22 * font_size).abs().max(1.0);
        let (x, y, end) = (at.m31, at.m32, at.m31 + width * (at.m11 * font_size).abs());
        if !self.runs.is_empty() && (y - self.y).abs() > size.max(self.size) * 0.5 {
            self.end();
        }
        if self.runs.is_empty() {
            (self.y, self.size) = (y, size);
        }
        match self.runs.last_mut() {
            Some(r) if (x - r.end).abs() < size * 0.15 => {
                r.text.push_str(c);
                r.end = end;
            }
            _ => self.runs.push(Run { x, end, text: c.into() }),
        }
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_korean_tax_invoice_becomes_a_table() {
        let text = xml("<TaxInvoice xmlns='urn:kr'><TaxInvoiceDocument><IssueID>2026123010000001</IssueID><IssueDateTime>20261230</IssueDateTime></TaxInvoiceDocument>
            <TaxInvoiceTradeSettlement><InvoicerParty><ID>0000000002</ID><NameText>초록 유업</NameText></InvoicerParty><InvoiceeParty><NameText>바다길 카페</NameText></InvoiceeParty>
            <SpecifiedMonetarySummation><ChargeTotalAmount>216000</ChargeTotalAmount><TaxTotalAmount>21600</TaxTotalAmount><GrandTotalAmount>237600</GrandTotalAmount></SpecifiedMonetarySummation></TaxInvoiceTradeSettlement>
            <TaxInvoiceTradeLineItem><SequenceNumeric>1</SequenceNumeric><InvoiceAmount>216000</InvoiceAmount><ChargeableUnitQuantity>60</ChargeableUnitQuantity><NameText>바리스타 우유 1L</NameText>
            <TotalTax><CalculatedAmount>21600</CalculatedAmount></TotalTax><UnitPrice><UnitAmount>3600</UnitAmount></UnitPrice></TaxInvoiceTradeLineItem></TaxInvoice>").unwrap();
        assert!(text.contains("공급처\t초록 유업 0000000002") && text.contains("합계\t237600"), "{text}");
        assert!(text.ends_with("바리스타 우유 1L\t60\t\t3600\t216000\t21600"), "{text}");
    }

    #[test]
    fn an_european_invoice_keeps_the_numbers_of_the_paper_apart_from_those_of_a_line() {
        let text = xml("<Invoice xmlns:cbc='c'><cbc:ID>F-77</cbc:ID><cbc:IssueDate>2026-12-01</cbc:IssueDate><InvoiceLine><cbc:ID>1</cbc:ID><cbc:InvoicedQuantity unitCode='KGM'>4</cbc:InvoicedQuantity><cbc:LineExtensionAmount>48.00</cbc:LineExtensionAmount>
            <Item><cbc:Name>Beans</cbc:Name></Item><Price><cbc:PriceAmount>12.00</cbc:PriceAmount></Price></InvoiceLine></Invoice>").unwrap();
        assert!(text.starts_with("Invoice number\tF-77\nInvoice date\t2026-12-01") && text.ends_with("Beans\t4\tKGM\t12.00\t48.00"), "{text}");
        assert_eq!(xml("<a><b>").unwrap_err().1, "error.file_broken");
    }

    #[test]
    fn tables_go_on_with_tabs() {
        assert_eq!(tabbed("품목,수량,단가\n\"종이컵, 큰 것\",10,\"1,100\"\n"), "품목\t수량\t단가\n종이컵, 큰 것\t10\t1,100");
        assert_eq!(tabbed("a;b\n1,5;'=2"), "a\tb\n1,5\t=2");
        assert_eq!(decode(&encoding_rs::EUC_KR.encode("초록 유업 청구서 금액").0).unwrap(), "초록 유업 청구서 금액");
    }

    #[test]
    fn what_cannot_be_read_says_why() {
        assert_eq!(read(vec![0x89, b'P'], "png").unwrap_err().1, "error.no_letters");
        assert_eq!(read(b"%PDF-1.4 nothing".to_vec(), "pdf").unwrap_err().1, "error.file_broken");
        assert_eq!(read(vec![1], "exe").unwrap_err().1, "error.file_kind");
        assert_eq!((clean(" \n").unwrap_err().1, clean(&"가".repeat(MOST + 1)).unwrap_err().1), ("error.read_empty".into(), "error.read_long".into()));
    }
}
