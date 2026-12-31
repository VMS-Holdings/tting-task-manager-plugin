//! What can be read out of a request without a model: lines of a name, a quantity and a price, days, and a few labelled values.
use super::days::{self, Near};
use super::figures::{self, tidy};
use super::{Draft, Found, Off, Piece};
use chrono::NaiveDate;
use regex_lite::Regex;
use std::ops::Range;
use std::sync::OnceLock;

pub struct Patterns {
    pub email: Regex,
    pub phone: Regex,
    pub tax_no: Regex,
    url: Regex,
    account: Regex,
    hour: Regex,
    clock: Regex,
    bullet: Regex,
    order: Regex,
    order_code: Regex,
    reference: Regex,
    ship_to: Regex,
    customer: Regex,
}

pub fn patterns() -> &'static Patterns {
    static ALL: OnceLock<Patterns> = OnceLock::new();
    ALL.get_or_init(|| {
        let r = |p: &str| Regex::new(p).expect("a pattern of this file");
        Patterns {
            email: r(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+"),
            url: r(r"(?i)(?:https?://|www\.)\S+"),
            phone: r(r"(?:\+\d{1,3}[ .-]?)?(?:\(0?\d{1,4}\)|0\d{1,3}|\d{3})[ .-]\d{3,4}[ .-]\d{4}|\+\d{1,3}(?:[ .-]?\d{2,4}){3,5}|0\d(?:[ .]\d{2}){4}|\b01\d{8,9}\b"),
            tax_no: r(r"\d{3}-\d{2}-\d{5}|\d{2}\.\d{3}\.\d{3}/\d{4}-\d{2}|\bT\d{13}\b|\bFR ?\d{2} ?\d{9}\b|\b[A-HJNP-SUVW]-?\d{8}\b|\b\d{2}-\d{7}\b|\b[0-9A-HJ-NPQRTUWXY]{2}\d{6}[0-9A-HJ-NPQRTUWXY]{10}\b"),
            account: r(r"\d{2,6}(?:-\d{2,8}){2,}|\d[\d-]*\*+[\d*-]*|\*+\d+[\d*-]*"),
            hour: r(r"\d{1,2}\s*[시時时点](간|間|间)?(?:\s*\d{1,2}\s*[분分])?"),
            clock: r(r"\d{1,2}:\d{2}(?::\d{2})?"),
            bullet: r(r"^\s*(?:[-•·*▶●○◦■□]+\s*|\(?\d{1,2}[.)]\s+|[①-⑳]\s*)"),
            order: r(r"(?i)(?:주문\s*번호|발주\s*번호|발주서|\bp\.?o\.?\s*(?:number|no\.?)|\border\s*(?:number|no\.?|#)|注文番号|発注番号|订单号|采购单号|n[úu]mero de pedido|pedido n[.ºo°]*|bon de commande|commande n[.ºo°]*)\s*[:#]?\s*([A-Za-z0-9][A-Za-z0-9/-]*\d[A-Za-z0-9/-]*)"),
            order_code: r(r"\bPO[- ]?\d[\d-]*"),
            reference: r(r"(?i)(?:참조(?:\s*번호)?|문의\s*번호|견적\s*번호|\bref(?:erence)?\.?|参照番号|参考号|referencia|r[ée]f[ée]rence|refer[êe]ncia)\s*(?:no\.?|#)?\s*:?\s*([A-Za-z0-9][A-Za-z0-9/-]*\d[A-Za-z0-9/-]*)"),
            ship_to: r(r"(?i)(?:배송지|납품처|납품\s*장소|받는\s*곳|배송\s*주소|\bship(?:ping)?\s*(?:to|address)|\bdeliver(?:y)?\s*(?:to|address)|お届け先|納品先|送货地址|收货地址|direcci[óo]n de (?:env[íi]o|entrega)|adresse de livraison|endere[çc]o de entrega)\s*[:：]?\s*(\S.*)"),
            customer: r(r"(?i)^\s*(?:고객|업체|회사|상호|거래처|수신|발주처|client|customer|company|会社名?|お客様|客户|公司|empresa|cliente|soci[ée]t[ée])\s*(?:명|이름|name|名称?)?\s*[:：]\s*(\S.*)"),
        }
    })
}

/// The same text with what is found in blanks, so that every other place stays where it was.
pub fn blank(text: &str, ranges: &[Range<usize>]) -> String {
    let mut out = text.to_string();
    for at in ranges {
        out.replace_range(at.clone(), &" ".repeat(at.len()));
    }
    out
}

/// Without what holds numbers that count nothing: addresses, phone and account numbers, times.
pub fn without_codes(text: &str) -> String {
    let p = patterns();
    let mut out = text.to_string();
    for (pattern, _) in [(&p.email, 0), (&p.url, 0), (&p.tax_no, 0), (&p.phone, 0), (&p.clock, 0)] {
        let found: Vec<_> = pattern.find_iter(&out).map(|m| m.range()).collect();
        out = blank(&out, &found);
    }
    let hours: Vec<_> = p.hour.captures_iter(&out).filter(|c| c.get(1).is_none()).filter_map(|c| c.get(0)).map(|m| m.range()).collect();
    blank(&out, &hours)
}

pub fn without_accounts(text: &str) -> String {
    let found: Vec<_> = patterns().account.find_iter(text).map(|m| m.range()).collect();
    blank(text, &found)
}

pub fn has(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| {
        text.match_indices(w).any(|(at, _)| {
            let edge = |c: Option<char>| c.is_none_or(|c| !c.is_ascii_alphanumeric());
            !w.is_ascii() || (edge(text[..at].chars().next_back()) && edge(text[at + w.len()..].chars().next()))
        })
    })
}

const DUE: &[&str] = &["까지", "만료", "유효", "기한", "납기", "이내", "안에", "by", "until", "due", "valid", "deadline", "まで", "期限", "以内", "截止", "之前", "有效", "antes", "hasta", "vence", "plazo", "avant", "échéance", "echeance", "jusqu'au", "até", "ate", "prazo"];
const DATED: &[&str] = &["견적일", "작성일", "거래일", "납품일", "청구일", "발행일", "일자", "date", "issued", "発行日", "納品日", "請求日", "日付", "日期", "fecha", "data", "datum"];
const DISCOUNT: &[&str] = &["할인", "네고", "discount", "off", "割引", "値引", "折扣", "优惠", "descuento", "remise", "rabais", "réduction", "reduction", "desconto"];
const SHIPPING: &[&str] = &["배송비", "운송비", "택배비", "운임", "배송료", "shipping", "freight", "delivery fee", "送料", "配送料", "运费", "gastos de envío", "gastos de envio", "envio", "frais de port", "frete"];
const TOTAL: &[&str] = &["합계", "총액", "총금액", "총", "total", "合計", "合计", "总计", "总价", "montant"];
const EACH: &[&str] = &["단가", "개당", "대당", "장당", "시간당", "건당", "인당", "하나에", "각", "@", "at", "each", "per", "price", "単価", "单价", "每", "a", "à", "por", "cada", "precio", "prix", "l'unité", "preço", "preco"];
const COUNTED: &[&str] = &["수량", "qty", "quantity", "数量", "cantidad", "cant", "quantité", "qté", "quantidade", "qtd"];
const NOT_ITEMS: &[&str] = &["예산", "입금", "계약금", "선금", "잔금", "budget", "deposit", "予算", "预算", "presupuesto", "orçamento"];
const EXCLUSIVE: &[&str] = &["부가세 별도", "부가세별도", "vat 별도", "vat별도", "세금 별도", "세 별도", "税抜", "税別", "不含税", "未税", "iva no incluido", "mas iva", "+ iva", "hors taxe", "hors taxes", "excl. vat", "excluding vat", "excluding tax", "plus vat", "plus tax", "+ vat", "before tax", "sem impostos", "ht"];
const INCLUSIVE: &[&str] = &["부가세 포함", "부가세포함", "vat 포함", "vat포함", "세금 포함", "세 포함", "税込", "含税", "iva incluido", "tva incluse", "ttc", "vat included", "tax included", "incl. vat", "including vat", "including tax", "impostos inclusos", "com impostos"];

pub fn speaks_of_discount(text: &str) -> bool {
    text.contains('折') || has(&text.to_lowercase(), DISCOUNT)
}

pub fn speaks_of_shipping(text: &str) -> bool {
    let text = text.to_lowercase();
    has(&text, SHIPPING) || ["배송", "택배", "운송", "용달", "deliver", "shipping", "配送", "发货", "envío", "envio", "livraison", "entrega"].iter().any(|w| text.contains(w))
}

fn kind(text: &str) -> Option<&'static str> {
    let first = |words: &[&str]| words.iter().filter_map(|w| text.find(w)).min();
    let found = [
        ("delivery", first(&["거래명세", "납품서", "delivery note", "納品書", "送货单", "albarán", "albaran", "bon de livraison", "nota de entrega"])),
        ("quote", first(&["견적", "quote", "quotation", "estimate", "見積", "报价", "presupuesto", "cotización", "cotizacion", "devis", "orçamento", "orcamento", "cotação"])),
        ("invoice", first(&["청구서", "세금계산서", "청구", "invoice", "請求書", "发票", "账单", "factura", "facture", "fatura"])),
    ];
    found.into_iter().filter_map(|(k, at)| Some((at?, k))).min().map(|(_, k)| k)
}

pub fn tax_mode(text: &str) -> Option<&'static str> {
    let text = text.to_lowercase();
    if has(&text, EXCLUSIVE) {
        Some("exclusive")
    } else if has(&text, INCLUSIVE) {
        Some("inclusive")
    } else {
        None
    }
}

/// `9折` leaves nine tenths.
fn chinese_off(text: &str) -> Option<i64> {
    let at = text.find('折')?;
    let n = figures::all(&text[..at], "en").pop().filter(|f| f.at.end == at && f.value < 10 * crate::money::QTY)?;
    Some(crate::money::WHOLE - n.value)
}

/// The discount a text speaks of.
pub fn discount(text: &str, lang: &str) -> Option<Off> {
    if let Some(off) = chinese_off(text) {
        return Some(Off::Percent(off));
    }
    let found = figures::all(text, lang);
    let percent = found.iter().find(|f| f.percent).map(|f| Off::Percent(f.value / 10));
    percent.or_else(|| found.iter().find(|f| f.money).map(|f| Off::Amount(f.value)))
}

#[derive(Clone, Copy, PartialEq)]
enum Column {
    Qty,
    Price,
    Amount,
}

/// The order of the numbers when the text has a table with a heading.
fn columns(line: &str) -> Option<Vec<Column>> {
    let find = |words: &[&str]| words.iter().filter_map(|w| line.find(w)).min();
    let mut found: Vec<(usize, Column)> = [
        (find(&["수량", "qty", "quantity", "数量", "cantidad", "cant.", "quantité", "qté", "quantidade", "qtd"]), Column::Qty),
        (find(&["단가", "unit price", "price", "単価", "单价", "precio", "prix", "preço"]), Column::Price),
        (find(&["금액", "공급가액", "amount", "total", "金額", "金额", "importe", "montant", "valor"]), Column::Amount),
    ]
    .into_iter()
    .filter_map(|(at, c)| Some((at?, c)))
    .collect();
    found.sort_by_key(|(at, _)| *at);
    (found.len() >= 2).then(|| found.into_iter().map(|(_, c)| c).collect())
}

/// What stands before a count without a unit: "we need 8 desks and 3 chairs".
const ASKS: &[&str] = &["need", "want", "order", "like", "get", "quote", "for", "of", "and", "with", "plus", "necesitamos", "necesito", "queremos", "quiero", "y", "de", "voudrais", "voudrions", "et", "pour", "precisamos", "preciso", "quero", "e"];
const JOINS: &[&str] = &["와", "과", "랑", "하고", "및", "그리고", "또", "and", "y", "et", "e", "と", "和", "of", "de", "d'", "x", "for", "plus"];
const TAILS: &[&str] = &["and", "y", "et", "및", "그리고", "수량", "단가", "총", "각", "약", "개당", "대당", "합계", "금액", "qty", "quantity", "at", "each", "for", "x", "×", "a", "à", "de", "por", "cada", "chacun", "price", "total", "数量", "単価", "单价", "を", "は"];

fn clean(name: &str) -> String {
    let edge = |c: char| c.is_whitespace() || matches!(c, ':' | '-' | '–' | '·' | ',' | '|' | '/' | '=' | '@' | '*' | '•' | '.' | ';' | '"' | '、');
    let mut name = name.trim_matches(edge);
    loop {
        let before = name;
        for w in JOINS {
            if let Some(rest) = name.strip_prefix(w).filter(|r| r.starts_with(char::is_whitespace)) {
                name = rest.trim_start_matches(edge);
            }
        }
        for w in TAILS {
            if let Some(rest) = name.strip_suffix(w).filter(|r| r.is_empty() || r.ends_with(|c: char| c.is_whitespace() || matches!(c, ':' | ','))) {
                name = rest.trim_end_matches(edge);
            }
        }
        for open in ['(', '['] {
            name = name.strip_suffix(open).unwrap_or(name).trim_end_matches(edge);
        }
        for closed in [')', ']'] {
            name = name.strip_prefix(closed).unwrap_or(name).trim_start_matches(edge);
        }
        if name == before {
            break;
        }
    }
    for w in ["을", "를", "은", "는"] {
        if let Some(rest) = name.strip_suffix(w).filter(|r| r.chars().count() >= 2) {
            name = rest;
        }
    }
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The end of a sentence and not the name of a thing.
fn is_talk(name: &str) -> bool {
    ["요", "니다", "세요", "십시오", "ます", "ください", "please", "thanks"].iter().any(|w| name.ends_with(w)) || !name.chars().any(char::is_alphabetic)
}

/// The line a remark such as `책상은 5% 할인` is about.
fn spoken_of(remark: &str, lines: &[Piece]) -> Option<usize> {
    let words: Vec<&str> = remark.split_whitespace().map(|w| ["은", "는", "만", "도"].iter().find_map(|end| w.strip_suffix(end)).unwrap_or(w)).filter(|w| w.chars().count() >= 2 && w.chars().all(char::is_alphabetic)).collect();
    lines.iter().position(|l| l.name.to_lowercase().split_whitespace().any(|w| words.contains(&w)))
}

/// Splits at the ends of sentences and at commas that are not inside a number.
fn segments(line: &str) -> Vec<Range<usize>> {
    if line.contains(['\t', '|']) {
        return std::iter::once(0..line.len()).collect();
    }
    let b = line.as_bytes();
    let digit = |n: Option<usize>| n.and_then(|n| b.get(n)).is_some_and(u8::is_ascii_digit);
    let mut out = vec![];
    let mut from = 0;
    for (at, c) in line.char_indices() {
        let sentence = c == '.' && line[at + 1..].starts_with(' ') && line[..at].ends_with(|c: char| c.is_lowercase() || !c.is_ascii());
        let cut = sentence || matches!(c, ';' | '、' | '。') || (c == ',' && !(digit(at.checked_sub(1)) && digit(Some(at + 1))));
        if cut {
            out.push(from..at);
            from = at + c.len_utf8();
        }
    }
    out.push(from..line.len());
    out
}

fn items(text: &str, lang: &str, order: &[Column], out: &mut Vec<Piece>) {
    let figs = figures::all(text, lang);
    let low = text.to_lowercase();
    let gap = |n: usize| {
        let from = figs[n].at.end;
        let to = figs.get(n + 1).map_or(text.len(), |f| f.at.start);
        &text[from..to]
    };
    let blank = |s: &str| !s.chars().any(char::is_alphanumeric);
    // The numbers at the end of a row, with nothing between them.
    let mut tail = figs.len();
    while tail > 0 && blank(gap(tail - 1)) && !figs[tail - 1].percent {
        tail -= 1;
    }
    // "책상 1400 / 8 EA": a number before the quantity is a part of the name, unless the heading puts the price there.
    if order[0] == Column::Qty && let Some(n) = figs[tail..].iter().position(|f| !f.unit.is_empty() || f.times) {
        tail += n;
    }
    let row = figs.len() - tail >= 2 && figs[tail..].iter().any(|f| !f.money && f.unit.is_empty());
    let (mut now, mut from, mut told): (Option<Piece>, usize, bool) = (None, 0, false);
    let discounted = has(&low, DISCOUNT) || text.contains('折');
    for (n, f) in figs.iter().enumerate() {
        let lead = low.get(from..f.at.start).unwrap_or_default().trim_end().to_string();
        let ends = |words: &[&str]| words.iter().any(|w| lead.strip_suffix(w).or_else(|| lead.strip_suffix(':')?.trim_end().strip_suffix(w)).is_some_and(|r| !w.is_ascii() || r.is_empty() || r.ends_with(|c: char| !c.is_ascii_alphanumeric())));
        if f.percent {
            continue;
        }
        if row && n >= tail {
            if now.is_none() {
                let name = clean(&text[from..f.at.start]);
                if is_talk(&name) {
                    return;
                }
                now = Some(Piece::named(name));
            }
            let piece = now.get_or_insert_with(Piece::default);
            // A quantity that is told by its unit leaves the rest of the row to the other columns.
            if n == tail {
                told = piece.qty.is_some() || figs[tail..].iter().any(|f| !f.unit.is_empty() || f.times);
            }
            let mut columns = order.iter().filter(|c| !(told && **c == Column::Qty));
            let place = figs[tail..n].iter().filter(|f| f.unit.is_empty() && !f.times).count();
            match if !f.unit.is_empty() || f.times { Some(&Column::Qty) } else { columns.nth(place) } {
                Some(Column::Qty) => (piece.qty, piece.unit) = (Some(Found::sure(f.value)), f.unit.clone()),
                Some(Column::Price) => piece.price = Some(Found::sure(f.value)),
                Some(Column::Amount) => piece.total = Some(Found::sure(f.value)),
                None => {}
            }
            from = f.at.end;
            continue;
        }
        let priced = f.money || (ends(EACH) && f.unit.is_empty() && !lead.is_empty()) || now.as_ref().is_some_and(|p| p.qty.is_some() && p.price.is_none() && f.unit.is_empty() && !f.times && blank(&lead));
        if priced {
            if discounted && now.is_some() && DISCOUNT.iter().any(|w| gap(n).trim_start().to_lowercase().starts_with(w) || lead.ends_with(w)) {
                from = f.at.end;
                continue;
            }
            match &mut now {
                Some(p) if ends(TOTAL) || p.price.is_some() => p.total = p.total.or(Some(Found::sure(f.value))),
                Some(p) => p.price = Some(Found::sure(f.value)),
                None => {
                    let name = clean(&text[from..f.at.start]);
                    // In the middle of a sentence it is a budget or a remark, not a line.
                    if n + 1 == figs.len() && !blank(gap(n)) && !name.is_empty() && !has(&gap(n).to_lowercase(), EACH) {
                        return;
                    }
                    let mut p = Piece::named(name);
                    if ends(TOTAL) { p.total = Some(Found::sure(f.value)) } else { p.price = Some(Found::sure(f.value)) }
                    now = Some(p);
                }
            }
            from = f.at.end;
        } else if !f.unit.is_empty() || f.times || ends(COUNTED) {
            if let Some(p) = now.as_mut().filter(|p| p.qty.is_none()) {
                (p.qty, p.unit) = (Some(Found::sure(f.value)), f.unit.clone());
            } else {
                let mut name = clean(&text[from..f.at.start]);
                out.extend(now.take());
                if !name.chars().any(char::is_alphabetic) {
                    name = clean(gap(n));
                }
                if is_talk(&name) {
                    name = String::new();
                }
                let mut p = Piece::named(name);
                (p.qty, p.unit) = (Some(Found::sure(f.value)), f.unit.clone());
                now = Some(p);
            }
            from = f.at.end;
        } else if (blank(&lead) || ends(ASKS)) && gap(n).trim_start().starts_with(|c: char| c.is_alphabetic() && c.len_utf8() < 3) && !gap(n).starts_with(|c: char| c.is_alphabetic()) {
            // "8 standing desks at $450"
            out.extend(now.take());
            let name = clean(gap(n));
            if !is_talk(&name) {
                let mut p = Piece::named(name);
                p.qty = Some(Found::sure(f.value));
                now = Some(p);
            }
            from = f.at.end;
        }
    }
    if let Some(p) = &mut now {
        if let (Some(q), Some(price), Some(total)) = (&p.qty, &p.price, &p.total)
            && i128::from(q.value) * i128::from(price.value) == i128::from(total.value) * i128::from(crate::money::QTY)
        {
            p.total = None;
        }
        if discounted {
            p.discount = discount(text, lang);
        }
    }
    out.extend(now);
}

/// `base` is the day of the document, for `3일 안에`.
pub fn read(text: &str, today: NaiveDate, base: NaiveDate, lang: &str) -> Draft {
    let text = tidy(text);
    let p = patterns();
    let mut draft = Draft { kind: kind(&text.to_lowercase()), tax: tax_mode(&text), ..Draft::default() };
    let mut order = vec![Column::Qty, Column::Price, Column::Amount];
    let mut commas = false;
    let mut last_label = String::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        if let Some(found) = columns(&line.to_lowercase()).filter(|_| figures::all(line, lang).is_empty()) {
            order = found;
            commas = line.matches(',').count() >= 2;
            continue;
        }
        let tabs = commas.then(|| line.replace(',', "\t"));
        let line = tabs.as_deref().unwrap_or(line);
        let mut quote = false;
        for (pattern, value) in [(&p.order, &mut draft.order_no), (&p.reference, &mut draft.reference), (&p.customer, &mut draft.customer), (&p.ship_to, &mut draft.ship_to)] {
            if value.is_empty() && let Some(m) = pattern.captures(line).and_then(|c| c.get(1)) {
                *value = m.as_str().trim().to_string();
                quote = true;
            }
        }
        if draft.order_no.is_empty() && let Some(m) = p.order_code.find(line) {
            draft.order_no = m.as_str().to_string();
            quote = true;
        }
        let place = p.ship_to.captures(line).and_then(|c| c.get(0)).map(|m| m.range());
        let line_kept = line;
        let line = without_codes(&blank(line, &place.into_iter().collect::<Vec<_>>()));
        let bullet = p.bullet.find(&line).map_or(0, |m| m.end());
        let line = blank(&line, std::slice::from_ref(&(0..bullet)));
        let low = line.to_lowercase();

        let found = days::all(&line, &days::Asked { today, base, lang, near: Near::Next });
        for d in &found {
            // The word is on the same line, or is the heading above it.
            let dated = has(&low, DATED) || has(&last_label, DATED);
            let due = d.ends || has(&low, DUE) || has(&last_label, DUE);
            if due && draft.due.is_none() {
                draft.due = Some(Found::sure(d.day));
                quote = true;
            } else if dated && !due && draft.date.is_none() {
                let own = days::one(&line, &days::Asked { today, base, lang, near: Near::Closest });
                draft.date = Some(Found::sure(own.and_then(|o| o.day)));
                quote = true;
            }
        }
        let line = blank(&line, &found.into_iter().map(|d| d.at).collect::<Vec<_>>());
        last_label = if line.chars().count() <= 14 { low.clone() } else { String::new() };

        let before = draft.lines.len();
        for at in segments(&line) {
            let part = &line[at.clone()];
            let low = part.to_lowercase();
            let money = figures::all(part, lang).into_iter().filter(|f| !f.percent).max_by_key(|f| (f.money, f.at.start));
            if has(&low, SHIPPING) && let Some(f) = money.as_ref().filter(|f| f.money || f.unit.is_empty()) {
                draft.shipping = Some(Found::sure(f.value));
                quote = true;
                continue;
            }
            let mut found = vec![];
            items(part, lang, &order, &mut found);
            found.retain(|i| !has(&i.name.to_lowercase(), NOT_ITEMS));
            let only_total = found.iter().all(|i| i.qty.is_none()) && has(&low, TOTAL) && !low.contains('\t');
            if only_total && let Some(f) = money.as_ref().filter(|f| f.money || f.unit.is_empty()) {
                draft.total = Some(Found::sure(f.value));
                quote = true;
                continue;
            }
            if found.iter().all(|i| i.qty.is_none()) && (has(&low, DISCOUNT) || low.contains('折')) && let Some(off) = discount(part, lang) {
                let here = draft.lines.len() > before;
                let of = spoken_of(&low, &draft.lines).or(draft.lines.len().checked_sub(1).filter(|_| here));
                match of.and_then(|n| draft.lines.get_mut(n)) {
                    Some(last) => last.discount = Some(off),
                    None => draft.discount = Some(Found::sure(off)),
                }
                quote = true;
                continue;
            }
            for i in found {
                if !i.name.is_empty() {
                    draft.lines.push(i);
                } else if let Some(last) = draft.lines.last_mut() {
                    // "의자 8개, 개당 180,000원"
                    last.price = last.price.or(i.price);
                    last.total = last.total.or(i.total);
                    last.qty = last.qty.or(i.qty);
                } else if i.total.is_some() {
                    draft.total = i.total;
                }
            }
        }
        if quote || draft.lines.len() > before {
            draft.quotes.push(line_kept.trim().to_string());
        }
    }
    draft
}
