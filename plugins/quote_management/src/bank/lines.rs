//! Money that came in, out of what a bank shows: a table with a heading, a file, or messages.
use crate::reader::days::{self, Near};
use crate::reader::figures::{self, Figure, tidy};
use crate::reader::rules::{self, blank, has, without_accounts, without_codes};
use chrono::NaiveDate;
use regex_lite::Regex;
use std::ops::Range;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub date: NaiveDate,
    pub payer: String,
    /// Ten-thousandths of the usual unit.
    pub amount: i64,
    /// The text says that it came in, or went out.
    pub told: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Statement {
    pub rows: Vec<Row>,
    /// What went out. It is only counted.
    pub out: Vec<Row>,
    pub zero: usize,
    /// Lines that hold money and could not be read.
    pub unread: Vec<String>,
    /// It had a heading, so nothing of it is a guess.
    pub table: bool,
}

const IN: &[&str] = &["입금", "받음", "받았", "credit", "deposit", "received", "paid in", "money in", "入金", "振込", "お預り", "預り", "收入", "到账", "转入", "收款", "贷方", "存入", "abono", "haber", "ingreso", "recibido", "recibida", "crédit", "credit", "reçu", "crédito", "credito", "recebido", "recebida", "depósito", "deposito", "entrada"];
const OUT: &[&str] = &["출금", "찾으신", "지급", "인출", "결제", "승인", "debit", "withdrawal", "paid out", "money out", "purchase", "sent", "出金", "お引出", "引落", "支払", "支出", "付款", "转出", "借方", "cargo", "debe", "retiro", "compra", "débit", "retrait", "prélèvement", "achat", "débito", "debito", "saque", "enviado", "saída", "saida"];
const BALANCE: &[&str] = &["잔액", "잔고", "balance", "bal", "残高", "余额", "saldo", "solde"];
const DATE: &[&str] = &["거래일", "입금일", "일자", "날짜", "일시", "date", "日付", "取引日", "入金日", "日期", "时间", "fecha", "data"];
const AMOUNT: &[&str] = &["금액", "amount", "金額", "金额", "importe", "montant", "valor", "monto"];
const TYPE: &[&str] = &["구분", "type", "区分", "收/支", "tipo", "sens"];
/// The best one first.
const PAYER: &[&str] = &["입금자", "보낸분", "보낸 분", "보낸사람", "의뢰인", "예금주", "기재내용", "거래내용", "내용", "거래처", "적요", "payer", "sender", "name", "description", "details", "振込人", "お取引内容", "内容", "摘要", "对方", "付款人", "ordenante", "concepto", "descripción", "libellé", "libelle", "descrição", "histórico", "memo", "메모"];
/// Words around a payer that are no part of the name.
const NOISE: &[&str] = &[
    "이체", "타행이체", "인터넷뱅킹", "인터넷", "전자금융", "폰뱅킹", "모바일", "오픈뱅킹", "보낸분", "입금자", "님", "님이", "원", "계좌", "으로", "에서", "from", "to", "by", "transfer", "wire", "ach", "payment", "account", "acct", "de", "du", "transferencia", "transferência",
    "virement", "pix", "ted", "様", "より", "向您", "转账", "来自", "krw", "usd", "eur", "jpy", "cny", "brl",
];

fn cells(text: &str, delimiter: u8) -> Vec<Vec<String>> {
    let reader = csv::ReaderBuilder::new().delimiter(delimiter).has_headers(false).flexible(true).quoting(delimiter != b'\t').from_reader(text.as_bytes());
    reader.into_records().map_while(Result::ok).map(|r| r.iter().map(|c| c.trim().to_string()).collect()).collect()
}

struct Columns {
    date: usize,
    payer: Option<usize>,
    into: Option<usize>,
    out: Option<usize>,
    amount: Option<usize>,
    kind: Option<usize>,
}

fn heading(row: &[String]) -> Option<Columns> {
    if row.iter().any(|c| c.chars().filter(char::is_ascii_digit).count() > 2) {
        return None;
    }
    let low: Vec<String> = row.iter().map(|c| c.to_lowercase()).collect();
    let at = |words: &[&str], not: &[Option<usize>]| words.iter().find_map(|w| low.iter().enumerate().position(|(n, c)| !not.contains(&Some(n)) && c.contains(w)));
    let balance = at(BALANCE, &[]);
    let payer = at(PAYER, &[balance]);
    let date = at(DATE, &[balance, payer]);
    let kind = at(TYPE, &[balance, payer, date]);
    let taken = [balance, payer, date, kind];
    let (into, out) = (at(IN, &taken), at(OUT, &taken));
    let amount = at(AMOUNT, &[balance, payer, date, kind, into, out]);
    (into.is_some() || amount.is_some()).then_some(())?;
    Some(Columns { date: date?, payer, into, out, amount, kind })
}

struct Reader<'a> {
    today: NaiveDate,
    lang: &'a str,
}

impl Reader<'_> {
    fn days(&self, text: &str) -> Vec<days::Found> {
        days::all(text, &days::Asked { today: self.today, base: self.today, lang: self.lang, near: Near::Last })
    }

    /// None: there is something and it is no amount.
    fn amount(&self, cell: Option<&String>) -> Option<i64> {
        let cell = cell.map(|c| tidy(c)).unwrap_or_default();
        let text = cell.trim().trim_start_matches('+');
        if text.is_empty() || text == "-" {
            return Some(0);
        }
        match figures::all(text, self.lang).as_slice() {
            [one] => Some(if text.starts_with('(') { -one.value } else { one.value }),
            _ => None,
        }
    }

    fn table(&self, text: &str) -> Option<Statement> {
        for delimiter in *b"\t,;|" {
            let all = cells(text, delimiter);
            let Some((top, columns)) = all.iter().take(30).enumerate().find_map(|(n, r)| Some((n, heading(r)?))) else { continue };
            let mut out = Statement { table: true, ..Statement::default() };
            for row in all.iter().skip(top + 1).filter(|r| r.iter().any(|c| !c.is_empty())) {
                self.table_row(row, &columns, &mut out);
            }
            return Some(out);
        }
        None
    }

    fn table_row(&self, row: &[String], columns: &Columns, out: &mut Statement) {
        let cell = |n: Option<usize>| n.and_then(|n| row.get(n));
        let date = cell(Some(columns.date)).and_then(|c| self.days(&tidy(c)).first().and_then(|d| d.day));
        let kind = cell(columns.kind).map(|k| k.to_lowercase()).unwrap_or_default();
        let (into, gone) = match columns.into {
            Some(_) => (self.amount(cell(columns.into)), self.amount(cell(columns.out))),
            None => (self.amount(cell(columns.amount)), Some(0)),
        };
        let (Some(date), Some(into), Some(gone)) = (date, into, gone) else {
            out.unread.push(row.iter().filter(|c| !c.is_empty()).cloned().collect::<Vec<_>>().join(" "));
            return;
        };
        let payer = cell(columns.payer).map(|p| p.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
        let went = has(&kind, OUT) || kind.contains('출') || kind.contains('支');
        if into < 0 || (went && into != 0) || (into == 0 && gone != 0) {
            out.out.push(Row { date, payer, amount: if into == 0 { gone.abs() } else { into.abs() }, told: true });
        } else if into == 0 {
            out.zero += 1;
        } else {
            out.rows.push(Row { date, payer, amount: into, told: true });
        }
    }
}

struct Line {
    text: String,
    words: String,
    day: Option<NaiveDate>,
    named_day: bool,
    amounts: Vec<Figure>,
    into: bool,
    out: bool,
}

fn brackets() -> &'static Regex {
    static ALL: OnceLock<Regex> = OnceLock::new();
    ALL.get_or_init(|| Regex::new(r"\[[^\]]*\]|【[^】]*】").expect("a pattern of this file"))
}

fn contains(low: &str, words: &[&str]) -> bool {
    words.iter().any(|w| if w.is_ascii() { has(low, &[w]) } else { low.contains(w) })
}

impl Reader<'_> {
    fn line(&self, text: &str) -> Line {
        let days = self.days(text);
        let ranges = |all: &[days::Found]| all.iter().map(|d| d.at.clone()).collect::<Vec<Range<usize>>>();
        let bare = without_accounts(&without_codes(&blank(text, &ranges(&days))));
        let found: Vec<_> = brackets().find_iter(&bare).map(|m| m.range()).collect();
        let bare = blank(&bare, &found);
        let low = bare.to_lowercase();
        let figs = figures::all(&bare, self.lang);
        let balance = |f: &Figure| {
            let lead = low.get(..f.at.start).unwrap_or_default().trim_end_matches([' ', ':', '\u{a0}']);
            BALANCE.iter().any(|w| lead.ends_with(w))
        };
        let words = blank(&bare, &figs.iter().map(|f| f.at.clone()).collect::<Vec<_>>());
        let amounts: Vec<Figure> = figs.into_iter().filter(|f| !balance(f) && f.unit.is_empty() && !f.percent).collect();
        Line { day: days.first().and_then(|d| d.day), named_day: !days.is_empty(), words: payer(&words), amounts, into: contains(&low, IN), out: contains(&low, OUT), text: text.trim().to_string() }
    }

    fn messages(&self, text: &str) -> Statement {
        let mut out = Statement::default();
        let mut block: Vec<Line> = vec![];
        for text in text.lines() {
            if text.trim().is_empty() {
                self.block(std::mem::take(&mut block), &mut out);
                continue;
            }
            let line = self.line(text);
            let full = block.iter().any(|l| l.named_day);
            if (line.named_day && full) || text.contains("[Web발신]") {
                self.block(std::mem::take(&mut block), &mut out);
            }
            block.push(line);
        }
        self.block(block, &mut out);
        out
    }

    fn block(&self, block: Vec<Line>, out: &mut Statement) {
        // The amount stands on the line that says in or out, else on the first that has one.
        let place = block.iter().position(|l| !l.amounts.is_empty() && (l.into || l.out)).or_else(|| block.iter().position(|l| !l.amounts.is_empty()));
        let Some(place) = place else { return };
        let line = &block[place];
        let large = |f: &&Figure| f.value.abs() >= 100 * crate::money::QTY;
        let Some(amount) = line.amounts.iter().find(|f| f.money).or(line.amounts.iter().find(large)).or(line.amounts.first()).map(|f| f.value) else { return };
        let Some(date) = block.iter().find_map(|l| l.day) else {
            out.unread.extend(block.into_iter().filter(|l| !l.amounts.is_empty()).map(|l| l.text));
            return;
        };
        let (into, went) = (block.iter().any(|l| l.into), block.iter().any(|l| l.out));
        let payer = if line.words.is_empty() { block.iter().map(|l| &l.words).find(|w| !w.is_empty()).cloned().unwrap_or_default() } else { line.words.clone() };
        let row = Row { date, payer, amount: amount.abs(), told: into != went };
        for (n, other) in block.iter().enumerate() {
            // A second amount without a day of its own belongs to nothing.
            if n != place && !other.amounts.is_empty() && !other.named_day && other.amounts.iter().any(|f| f.money && f.value.abs() != row.amount) {
                out.unread.push(other.text.clone());
            }
        }
        if amount == 0 {
            out.zero += 1;
        } else if amount < 0 || (went && !into) {
            out.out.push(Row { told: true, ..row });
        } else {
            out.rows.push(row);
        }
    }
}

/// What is left of a line when the numbers and the words of a bank are taken away.
fn payer(words: &str) -> String {
    let mut words = words.to_string();
    for w in IN.iter().chain(OUT).chain(BALANCE).filter(|w| !w.is_ascii()) {
        words = words.replace(w, " ");
    }
    let known = |w: &str| {
        let low = w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        low.is_empty() || NOISE.contains(&low.as_str()) || IN.contains(&low.as_str()) || OUT.contains(&low.as_str()) || BALANCE.contains(&low.as_str()) || low.ends_with("은행") || low.ends_with("銀行") || low.ends_with("银行")
    };
    let all: Vec<&str> = words.split_whitespace().collect();
    let (Some(first), Some(last)) = (all.iter().position(|w| !known(w)), all.iter().rposition(|w| !known(w))) else { return String::new() };
    let name = all[first..=last].join(" ");
    let name = name.trim_matches(|c: char| matches!(c, ':' | ',' | '/' | '|' | '-' | '+' | '*' | ';' | '.' | '~'));
    let name = ["님이", "님께서", "님", "様"].iter().find_map(|w| name.strip_suffix(w)).unwrap_or(name);
    name.trim().chars().take(200).collect()
}

pub fn read(text: &str, today: NaiveDate, lang: &str) -> Statement {
    let (text, reader) = (tidy(text), Reader { today, lang });
    reader.table(&text).unwrap_or_else(|| reader.messages(&text))
}

/// The day and the amount a piece of text names.
pub fn day(piece: &str, today: NaiveDate, lang: &str) -> Option<NaiveDate> {
    Reader { today, lang }.days(&tidy(piece)).first().and_then(|d| d.day)
}

/// Every amount of the text, for holding against it what a model says.
pub fn amounts(text: &str, lang: &str) -> Vec<i64> {
    figures::all(&rules::without_codes(&tidy(text)), lang).iter().map(|f| f.value.abs()).collect()
}

#[cfg(test)]
mod tests {
    fn read(text: &str, lang: &str) -> (Vec<String>, usize, usize, usize) {
        let s = super::read(text, crate::dates::parse("2027-01-02").unwrap(), lang);
        (s.rows.iter().map(|r| format!("{} {} {}", crate::dates::text(r.date), r.payer, crate::money::text(r.amount, 4))).collect(), s.out.len(), s.zero, s.unread.len())
    }

    #[test]
    fn messages_of_a_bank() {
        let sms = "[Web발신]\n[국민은행]12/30 14:22\n110***1234\n(주)나래로지스\n입금 4,620,000원\n잔액 10,234,567원";
        assert_eq!(read(sms, "ko"), (vec!["2026-12-30 (주)나래로지스 4620000".into()], 0, 0, 0));
        for (text, want) in [
            ("12/30 00:10 입금 4,620,000원 나래로지스 잔액 1,234,567원", "2026-12-30 나래로지스 4620000"),
            ("[신한] 01/02 09:00 별빛카페 80만원 입금", "2027-01-02 별빛카페 800000"),
            ("12/29 이도윤 500,000", "2026-12-29 이도윤 500000"),
            ("2026.12.29 이도윤 500,000 1,500,000", "2026-12-29 이도윤 500000"),
            ("12/30 14:22 입금 4,620,000원\n나래로지스", "2026-12-30 나래로지스 4620000"),
        ] {
            assert_eq!(read(text, "ko"), (vec![want.into()], 0, 0, 0), "{text}");
        }
        assert_eq!(read("Dec 30 deposit $1,200.50 from Acme Trading balance $9,000.00", "en"), (vec!["2026-12-30 Acme Trading 1200.5".into()], 0, 0, 0));
    }

    #[test]
    fn what_went_out_and_nothing_are_counted() {
        assert_eq!(read("12/30 출금 50,000원 전기요금\n12/30 나래로지스 입금 0원\n12/29 별빛 입금 800,000원\n그 밖에 300,000원", "ko"), (vec!["2026-12-29 별빛 800000".into()], 1, 1, 1));
        assert_eq!(read("입금 300,000원 나래", "ko"), (vec![], 0, 0, 1));
    }

    #[test]
    fn tables_with_a_heading() {
        let copied = "거래일시\t적요\t보낸분/받는분\t출금액(원)\t입금액(원)\t잔액(원)\n2026.12.30 14:22:10\t타행이체\t(주)나래로지스\t0\t4,620,000\t9,000,000\n2026.12.30 11:00:00\t체크카드\t문구점\t12,000\t0\t4,380,000\n2026.12.29 10:00:00\t이자\t\t0\t0\t4,392,000";
        assert_eq!(read(copied, "ko"), (vec!["2026-12-30 (주)나래로지스 4620000".into()], 1, 1, 0));
        let csv = "계좌번호: 110-123-456789\n날짜,구분,내용,금액\n20261230,입금,\"나래, 로지스\",\"4,620,000\"\n20261230,출금,임대료,\"1,000,000\"\n2026-13-45,입금,별빛,100";
        assert_eq!(read(csv, "ko"), (vec!["2026-12-30 나래, 로지스 4620000".into()], 1, 0, 1));
        assert_eq!(read("Date,Description,Amount,Balance\n12/30/2026,ACME INC,\"1,200.50\",5000\n12/30/2026,Rent,-900,4100", "en"), (vec!["2026-12-30 ACME INC 1200.5".into()], 1, 0, 0));
        assert_eq!(read("Fecha;Concepto;Importe\n30/12/2026;Muebles Sol;1.200,50", "es"), (vec!["2026-12-30 Muebles Sol 1200.5".into()], 0, 0, 0));
    }
}
