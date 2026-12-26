//! Files of shops without an API connection: reading their order and inquiry files and writing the files they take.
mod columns;
mod out;
mod when;
mod words;

use crate::link::{Ask, Order, OrderLine, Person, Said};
use crate::sheet::{Cell, Table};
use crate::util::{digits, number};
use columns::{Columns, Names, courier, id, invoice_number, key, pick};
use std::collections::{HashMap, HashSet};
use when::{day_in, when};

pub use out::{goods_file, sent_file};

/// What one row of the file for sent orders needs.
#[derive(Debug, Clone, Default)]
pub struct SentRow {
    pub order_no: String,
    /// The shop's key of the order line.
    pub line_ext: String,
    pub courier: String,
    pub number: String,
    /// The row of the order file it came from, by header.
    pub raw: Vec<(String, String)>,
}

/// What one row of the product file needs.
#[derive(Debug, Clone, Default)]
pub struct GoodsRow {
    /// The shop's product number when it is already there.
    pub ext_id: String,
    pub code: String,
    pub name: String,
    pub html: String,
    pub price: f64,
    pub stock: i64,
    pub on_sale: bool,
    pub brand: String,
    pub origin: String,
    pub images: Vec<String>,
    pub ship_fee: f64,
    /// Option name, SKU, extra price, stock. One entry named like nothing means no options.
    pub options: Vec<(String, String, f64, i64)>,
}

#[derive(Debug)]
pub struct Out {
    pub sheet: String,
    pub head: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

/// What an inquiry file knows about an `Ask` and the `Ask` has no place for.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AskHint {
    /// `Ask::ext_id`.
    pub ext_id: String,
    pub order_no: String,
    /// The product name.
    pub goods: String,
}

const NOT_ORDERS: &str = "error.not_orders";
const NOT_ASKS: &str = "error.not_asks";
const NOT_INVOICES: &str = "error.not_invoices";
/// Excel turned the order numbers of a CSV into `2.02612E+15`: different orders look the same.
const ROUNDED: &str = "error.rounded_numbers";

// Header names by field, the more exact ones first.
const ORDER_NO: Names = &[
    "주문번호",
    "판매처주문번호",
    "쇼핑몰주문번호",
    "스토어주문번호",
    "플랫폼주문번호",
    "오더번호",
    "주문아이디",
    "주문ID",
    "주문코드",
];
const LINE_NO: Names = &["상품주문번호", "품목별 주문번호", "주문상품고유번호"];
const ORDERED: Names = &["주문일시", "주문일", "주문일자", "결제일시", "결제일"];
const STATUS: Names = &["주문상태"];
const STATUS_MORE: Names = &["주문세부상태", "상세주문상태"];
const BUYER: Names = &["구매자명", "구매자", "주문자명", "주문자", "주문인"];
const BUYER_ID: Names = &["구매자ID"];
const BUYER_TEL: Names = &[
    "구매자연락처",
    "구매자전화번호",
    "주문자 휴대전화",
    "주문자휴대폰",
    "주문자연락처",
    "주문자전화번호",
];
const EMAIL: Names = &["구매자이메일", "이메일", "메일"];
const TO: Names = &[
    "수취인명",
    "수취인이름",
    "수취인",
    "수령인명",
    "수령인",
    "수령자명",
    "수령자",
    "받는분성명",
    "받는분이름",
    "받는분",
    "받는사람",
    "받으시는분",
];
const TO_TEL: Names = &[
    "수취인연락처1",
    "수취인연락처",
    "수취인휴대폰",
    "수취인 이동통신",
    "수취인전화번호",
    "수령인 휴대폰",
    "수령인 휴대전화",
    "수령인연락처",
    "수령인 전화번호",
    "수령자휴대폰",
    "수령자연락처",
    "수령자전화번호",
    "받는분휴대폰",
    "받는분연락처",
    "받는분전화번호",
    "휴대폰번호",
    "휴대폰",
    "휴대전화",
    "핸드폰",
    "연락처",
    "전화번호",
    "수취인연락처2",
];
const ZIP: Names = &[
    "우편번호",
    "수취인우편번호",
    "수령인 우편번호",
    "받는분우편번호",
    "배송지우편번호",
];
/// Addresses that already have their details in them.
const ADDRESS_WHOLE: Names = &["통합배송지", "수령인 주소(전체)"];
const ADDRESS: Names = &[
    "통합배송지",
    "수취인 주소",
    "수령인 주소(전체)",
    "수령인 주소",
    "수령자주소",
    "받는분주소",
    "배송지 주소",
    "배송주소",
    "배송지",
    "주소",
    "기본배송지",
    "기본주소",
    "주소1",
];
const ADDRESS_MORE: Names = &["상세배송지", "상세주소", "나머지주소", "주소2"];
const PLACE: [Names; 3] = [&["도시"], &["시도"], &["국가"]];
const MEMO: Names = &[
    "배송메세지",
    "배송메시지",
    "배송메모",
    "배송시 요구사항",
    "배송시 요청사항",
    "배송 요청 사항",
    "주문 요청 사항",
    "요청사항",
    "상세요구사항",
];
const PRODUCT: Names = &["상품번호", "노출상품ID", "상품코드"];
const VARIANT: Names = &["옵션ID", "상품품목코드"];
const SKU: Names = &["옵션관리코드", "판매자 상품코드", "업체상품코드"];
const NAME: Names = &[
    "등록상품명",
    "상품명",
    "주문상품명",
    "노출상품명",
    "판매처상품명",
    "주문 상품",
    "제품명",
    "품목명",
    "품명",
];
const OPTION: Names = &[
    "옵션정보",
    "등록옵션명",
    "최초등록옵션명",
    "상품옵션",
    "주문옵션명",
    "고객선택옵션",
    "옵션명",
    "옵션",
    "선택사항",
];
const QTY: Names = &["수량", "구매수", "주문수량", "구매수량"];
const LINE_AMOUNT: Names = &[
    "최종 상품별 총 주문금액",
    "상품별 총 주문금액",
    "결제액",
    "품목별 결제금액",
    "판매금액",
    "주문금액",
    "상품금액",
    "공급금액",
    "금액",
];
const UNIT_PRICE: Names = &["판매가"];
const ORDER_AMOUNT: Names = &["결제금액", "총 주문금액", "총 실결제금액", "합계금액"];
const COURIER: Names = &["택배사", "택배사명"];
/// Filled or said once a line is sent, also when it goes without a courier.
const SENT_AT: Names = &["발송처리일", "출고일", "배송완료일"];
const SENT: Names = &["배송중", "배송완료", "구매확정", "발송처리완료"];
const UNPAID: &[&str] = &["입금전", "입금대기", "입금대기중", "결제대기", "결제전", "미결제", "미입금", "무통장입금대기"];
const INVOICE: Names = &["송장번호", "운송장번호", "운송장", "송장번호1", "등기번호"];

const ASK_NO: Names = &["문의번호", "상품문의번호", "고객문의번호"];
const ASKED: Names = &[
    "문의일시",
    "문의일",
    "접수일시",
    "접수일",
    "작성일시",
    "작성일",
    "등록일시",
    "등록일",
    "일시",
    "날짜",
];
const ASKER: Names = &["고객명", "구매자명", "구매자", "작성자", "고객", "이름"];
const ASKER_TEL: Names = &["연락처", "전화번호", "전화", "휴대폰"];
const TITLE: Names = &["문의제목", "제목"];
const QUESTION: Names = &["문의내용", "내용", "본문", "질문", "문의"];
const REPLY: Names = &["답변내용", "답변", "처리내용", "응대내용"];
const REPLIED: Names = &["답변일시", "답변일", "처리일시", "처리일"];
const ASK_STATE: Names = &["답변여부", "답변상태", "처리상태", "진행상태", "상태"];
const ASK_ORDER: Names = &["주문번호", "상품주문번호"];
const ASK_GOODS: Names = &["상품명", "상품"];

/// How many of these headers are ones a shop's or a supplier's file has.
pub fn known(head: &[String]) -> usize {
    const ALL: [Names; 24] = [
        ORDER_NO, LINE_NO, ORDERED, STATUS, BUYER, BUYER_TEL, TO, TO_TEL, ZIP, ADDRESS, MEMO, PRODUCT, SKU, NAME, OPTION, QTY, LINE_AMOUNT, UNIT_PRICE, COURIER, INVOICE, ASK_NO, ASKED,
        QUESTION, REPLY,
    ];
    let names = |h: &String| words::korean(h).next().is_some() || ALL.iter().any(|n| n.iter().any(|n| key(n) == key(h)));
    head.iter().filter(|h| names(h)).count()
}

/// `kind`: `naver`, `coupang` or `sheet` (any other shop: headers are guessed). Second value: the raw row of each line, by line key.
/// `currency`: what the shop sells in. `Order::at` is empty when the file does not say when, or says it in a way nobody can read.
/// Errors: `error.not_orders` when the needed columns are missing, `error.rounded_numbers` when Excel cut the order numbers short.
#[allow(clippy::type_complexity)]
pub fn orders(
    kind: &str,
    currency: &str,
    t: &Table,
) -> Result<(Vec<Order>, Vec<(String, Vec<(String, String)>)>), String> {
    let c = Columns::new(&t.head);
    let needed: &[Names] = match kind {
        "naver" => &[&["상품주문번호"], &["주문번호"], NAME, QTY],
        "coupang" => &[&["주문번호"], &["옵션ID"], NAME, QTY],
        _ => &[ORDER_NO, NAME],
    };
    if !needed.iter().all(|names| c.has(names)) {
        return Err(NOT_ORDERS.into());
    }
    let mut groups: Vec<(String, Vec<(String, &[String])>)> = vec![];
    let mut index = HashMap::new();
    let mut keys = HashSet::new();
    for row in &t.rows {
        let no = id(c.get(row, ORDER_NO)).ok_or(ROUNDED)?;
        // Without a product it is a total or a remark.
        if no.is_empty() || c.get(row, NAME).is_empty() {
            continue;
        }
        let own = id(c.get(row, LINE_NO)).ok_or(ROUNDED)?;
        let line = match kind {
            "coupang" => {
                let mut part = [VARIANT, SKU, OPTION].iter().map(|n| c.get(row, n));
                format!("{no}-{}", part.find(|p| !p.is_empty()).unwrap_or("0"))
            }
            "naver" => own,
            // Many shops count the lines of each order from 1.
            _ if !own.is_empty() && own.len() < 8 => format!("{no}-{own}"),
            _ if !own.is_empty() => own,
            _ => {
                let what = [PRODUCT, VARIANT, SKU, NAME, OPTION].map(|n| c.get(row, n));
                format!("{no}-{:08x}", hash(&what.join("|")) as u32)
            }
        };
        let mut unique = line.clone();
        let mut n = 1;
        while !keys.insert(unique.clone()) {
            n += 1;
            unique = format!("{line}-{n}");
        }
        // Naver's own number names one line, so a second row with it is the same line again.
        if kind == "naver" && n > 1 {
            continue;
        }
        let at = *index.entry(no.clone()).or_insert_with(|| {
            groups.push((no, vec![]));
            groups.len() - 1
        });
        groups[at].1.push((unique, row));
    }
    if groups.is_empty() {
        return Err(NOT_ORDERS.into());
    }
    let days = when::order(t.rows.iter().map(|r| c.get(r, ORDERED)), currency);
    let mut raw = vec![];
    let mut list = vec![];
    for (no, rows) in groups {
        list.push(order(&c, kind, no, &rows, days));
        raw.extend(rows.into_iter().map(|(key, row)| {
            (
                key,
                t.head.iter().cloned().zip(row.iter().cloned()).collect(),
            )
        }));
    }
    Ok((list, raw))
}

fn order(c: &Columns, kind: &str, no: String, rows: &[(String, &[String])], days: when::Order) -> Order {
    // Some shops fill the order's own columns on its first line only.
    let first = |names: Names| {
        let mut cells = rows.iter().map(|(_, r)| c.get(r, names));
        cells.find(|s| !s.is_empty()).unwrap_or("").to_string()
    };
    let mut address = first(ADDRESS);
    let whole = !first(ADDRESS_WHOLE).is_empty();
    let more = std::iter::once((first(ADDRESS_MORE), whole)).chain(PLACE.map(|n| (first(n), true)));
    for (i, (more, whole)) in more.enumerate() {
        if !has_part(&address, &more, i > 0, whole) {
            address = format!("{address} {more}").trim().to_string();
        }
    }
    let korean = address.chars().any(|c| ('가'..='힣').contains(&c));
    let mut zip = first(ZIP);
    if korean && (3..5).contains(&zip.len()) && digits(&zip) == zip {
        zip = format!("{zip:0>5}");
    }
    let tel = |names: Names| {
        let s = first(names);
        // A number cell drops the leading 0 of `01000001234`.
        let cut = korean && digits(&s) == s && (matches!(s.len(), 9 | 10) || (s.len() == 11 && s.starts_with("50"))) && !s.starts_with('0');
        if cut { format!("0{s}") } else { s }
    };
    let amounts = amounts(c, rows);
    let lines: Vec<OrderLine> = rows
        .iter()
        .zip(amounts)
        .map(|((line, row), amount)| {
            let get = |names: Names| c.get(row, names).to_string();
            let status = [STATUS, STATUS_MORE].map(|n| c.get(row, n));
            let sent = [INVOICE, SENT_AT].iter().any(|n| !c.get(row, n).is_empty())
                || status.iter().any(|s| SENT.contains(s) || words::sent(s));
            OrderLine {
                ext_id: line.clone(),
                product_ext: get(PRODUCT),
                variant_ext: get(VARIANT),
                sku: get(SKU),
                name: get(NAME),
                option: get(OPTION),
                qty: qty(c.get(row, QTY)),
                amount,
                canceled: status.iter().any(|s| is_canceled(s)) || number(c.get(row, QTY)) == Some(0.0),
                sent: sent.then(|| (get(COURIER), invoice_number(c.get(row, INVOICE)))),
            }
        })
        .collect();
    Order {
        ext_id: no.clone(),
        at: when(&first(ORDERED), days).or_else(|| day_in(&no)).unwrap_or_default(),
        currency: if kind == "sheet" { String::new() } else { "KRW".into() },
        canceled: lines.iter().all(|l| l.canceled),
        unpaid: UNPAID.contains(&first(STATUS).replace(' ', "").as_str()) || words::unpaid(&first(STATUS)),
        buyer: Person {
            ext_id: first(BUYER_ID),
            name: first(BUYER),
            tel: tel(BUYER_TEL),
            email: first(EMAIL),
        },
        to: Person {
            // A file that names one person sends the parcel to that person.
            name: Some(first(TO)).filter(|n| !n.is_empty()).unwrap_or_else(|| first(BUYER)),
            tel: tel(TO_TEL),
            ..Person::default()
        },
        zip,
        address,
        memo: first(MEMO),
        no,
        lines,
    }
}

/// Whether an address already says `more`. Saying a thing twice does no harm; leaving `302호` out loses a parcel.
fn has_part(address: &str, more: &str, place: bool, whole: bool) -> bool {
    let words = |s: &str| -> Vec<String> { s.split(|c: char| c.is_whitespace() || c == ',').map(key).filter(|w| !w.is_empty()).collect() };
    let part = words(more);
    if part.is_empty() {
        return true;
    }
    let within = |s: &str| words(s).windows(part.len()).any(|w| w == part);
    if !place {
        // `세종대로 302` and a detail of `302`: a bare number may be another one.
        return within(address) && (whole || !part.concat().bytes().all(|b| b.is_ascii_digit()));
    }
    if more.chars().any(|c| c >= '\u{3040}') {
        return key(address).contains(&key(more));
    }
    // The street may have the city's name: `12 York Road`, York.
    let (street, rest) = address.split_once(',').unwrap_or((address, ""));
    within(rest) || words(street).ends_with(&part) && words(street).len() > part.len() && !rest.is_empty()
}

/// What was paid for each line. A shop that only gives the order's total repeats it on every line.
fn amounts(c: &Columns, rows: &[(String, &[String])]) -> Vec<f64> {
    let read = |names: Names| -> Option<Vec<f64>> {
        let all: Vec<_> = rows.iter().map(|(_, r)| number(c.get(r, names))).collect();
        all.iter()
            .any(Option::is_some)
            .then(|| all.into_iter().map(|n| n.unwrap_or(0.0)).collect())
    };
    if let Some(v) = read(LINE_AMOUNT) {
        return v;
    }
    if let Some(v) = read(UNIT_PRICE) {
        let pay = |(price, (_, r)): (f64, &(String, &[String]))| price * qty(c.get(r, QTY)) as f64;
        return v.into_iter().zip(rows).map(pay).collect();
    }
    let mut v = read(ORDER_AMOUNT).unwrap_or_else(|| vec![0.0; rows.len()]);
    if v.iter().all(|n| *n == v[0]) {
        v[1..].fill(0.0);
    }
    v
}

fn qty(s: &str) -> i64 {
    number(s).map_or(1, |n| (n as i64).max(1))
}

fn is_canceled(status: &str) -> bool {
    let korean = ["취소", "반품", "환불"].iter().any(|w| status.contains(w))
        && !["철회", "거부", "불가"].iter().any(|w| status.contains(w));
    korean || words::canceled(status)
}

/// FNV-1a: the same text gives the same key on every computer and in every version.
fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The inquiries of a file, one conversation for each inquiry number. `Ask::subject` is the product name.
/// `currency`: the country's, for dates that could be read two ways. `Said::at` is empty when the file does not say when.
pub fn asks(currency: &str, t: &Table) -> Result<Vec<Ask>, String> {
    Ok(inquiries(currency, t)?.into_iter().map(|(a, _)| a).collect())
}

/// The order number and the product of the same inquiries, in the order of `asks`. Empty when `asks` fails.
pub fn ask_hints(currency: &str, t: &Table) -> Vec<AskHint> {
    inquiries(currency, t)
        .unwrap_or_default()
        .into_iter()
        .map(|(_, h)| h)
        .collect()
}

fn inquiries(currency: &str, t: &Table) -> Result<Vec<(Ask, AskHint)>, String> {
    let c = Columns::new(&t.head);
    if !(c.has(TITLE) || c.has(QUESTION)) || !(c.has(ASK_NO) || c.has(ASKED)) {
        return Err(NOT_ASKS.into());
    }
    let days = when::order(t.rows.iter().map(|r| c.get(r, ASKED)), currency);
    let mut out: Vec<(Ask, AskHint)> = vec![];
    let mut index: HashMap<String, usize> = HashMap::new();
    for row in &t.rows {
        let get = |names: Names| c.get(row, names).to_string();
        let (head, body) = (c.get(row, TITLE), c.get(row, QUESTION));
        let text = if head.is_empty() || body.starts_with(head) {
            body.to_string()
        } else {
            format!("{head}\n{body}").trim().to_string()
        };
        if text.is_empty() {
            continue;
        }
        let own = id(c.get(row, ASK_NO)).ok_or(ROUNDED)?;
        let who = Person {
            ext_id: get(BUYER_ID),
            name: get(ASKER),
            tel: get(ASKER_TEL),
            email: get(EMAIL),
        };
        let made = own.is_empty();
        let key = if made {
            format!(
                "{:016x}",
                hash(&[c.get(row, ASKED), &who.name, &text].join("|"))
            )
        } else {
            own
        };
        let at = when(c.get(row, ASKED), days).unwrap_or_default();
        let (mut reply, mut state) = (get(REPLY), get(ASK_STATE));
        if answered(&reply).is_some() {
            state = std::mem::take(&mut reply);
        }
        let closed = answered(&state).unwrap_or(!reply.is_empty());
        let i = match index.get(&key) {
            // Without a number, the same text at the same time is the same inquiry.
            Some(_) if made => continue,
            Some(i) => *i,
            None => {
                index.insert(key.clone(), out.len());
                let goods = get(ASK_GOODS);
                let hint = AskHint {
                    ext_id: key.clone(),
                    order_no: id(c.get(row, ASK_ORDER)).unwrap_or_default(),
                    goods: goods.clone(),
                };
                let ask = Ask {
                    ext_id: key.clone(),
                    who,
                    subject: goods,
                    ..Ask::default()
                };
                out.push((ask, hint));
                out.len() - 1
            }
        };
        let ask = &mut out[i].0;
        ask.closed = closed;
        // Named after what it says: a later file may have only the newest message of the inquiry.
        let named = |part: &str, day: &str, text: &str| format!("{key}-{part}{:08x}", hash(&format!("{day}|{text}")) as u32);
        let (asked, told) = (named("q", c.get(row, ASKED), &text), named("a", "", &reply));
        let said = |ext_id: String, at: String, me: bool, text: String| Said {
            ext_id,
            at,
            me,
            text,
            file: false,
        };
        ask.messages.push(said(asked, at.clone(), false, text));
        if !reply.is_empty() {
            // A day without a time would put the answer before the question.
            let replied = when(c.get(row, REPLIED), days).filter(|r| *r > at).unwrap_or(at);
            ask.messages.push(said(told, replied, true, reply));
        }
    }
    Ok(out)
}

/// `None` when the text is not a state but the answer itself.
fn answered(s: &str) -> Option<bool> {
    match s.replace(' ', "").to_lowercase().as_str() {
        "완료" | "답변완료" | "처리완료" | "종료" | "해결" | "y" | "o" => Some(true),
        "미답변" | "답변대기" | "답변전" | "미처리" | "처리중" | "대기" | "접수" | "n" | "x" => {
            Some(false)
        }
        _ => words::answered(s),
    }
}

/// Courier and number by order number, from a courier's or a supplier's file: `(order or purchase number, courier, number)`.
/// The courier is empty when the file does not say. Errors: `error.not_invoices`, `error.rounded_numbers`.
pub fn invoices(t: &Table) -> Result<Vec<(String, String, String)>, String> {
    let c = Columns::new(&t.head);
    let no = c.find(
        &[
            &["발주번호", "고객주문번호"],
            ORDER_NO,
            &["주문번호1"],
            LINE_NO,
        ]
        .concat(),
    );
    // A supplier's `배송번호` is the invoice number; a shop's is not, and a shop's file has `송장번호` too.
    let sent = [INVOICE, &["배송번호"]].concat();
    let Some(&sent) = c.find(&sent).first() else {
        return Err(NOT_INVOICES.into());
    };
    if no.is_empty() {
        return Err(NOT_INVOICES.into());
    }
    let post = t.head[sent].contains("등기번호");
    let mut out: Vec<(String, String, String)> = vec![];
    for row in &t.rows {
        let order = id(pick(row, &no)).ok_or(ROUNDED)?;
        if order.is_empty() {
            continue;
        }
        let mut name = courier(c.get(row, COURIER));
        if name.is_empty() && post {
            name = "우체국택배".into();
        }
        for part in pick(row, &[sent]).split([',', '/', ';', '\n']) {
            let number = invoice_number(&id(part).ok_or(ROUNDED)?);
            let found = (order.clone(), name.clone(), number);
            if !found.2.is_empty() && !out.contains(&found) {
                out.push(found);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::local;

    /// A table from a header line and rows, `|` between the cells.
    fn table(head: &str, rows: &[&str]) -> Table {
        let cells = |s: &str| -> Vec<String> { s.split('|').map(String::from).collect() };
        Table {
            head: cells(head),
            rows: rows.iter().map(|r| cells(r)).collect(),
        }
    }

    /// The same table with its columns turned around and its headers written another way.
    fn shuffled(t: &Table) -> Table {
        let turned = |r: &Vec<String>| r.iter().rev().cloned().collect::<Vec<_>>();
        let head = t
            .head
            .iter()
            .map(|h| h.replace('(', " \n(").replace("번호", " 번호"))
            .collect();
        Table {
            head: turned(&head),
            rows: t.rows.iter().map(turned).collect(),
        }
    }

    fn naver() -> Table {
        table(
            "상품주문번호|주문번호|택배사(주문 기준)|배송방법(구매자 요청)|배송방법|택배사|송장번호|구매자명|구매자ID|수취인명|\
             주문상태|주문세부상태|결제일|상품번호|상품명|옵션정보|옵션관리코드|수량|최종 상품별 총 주문금액|최초 상품별 총 주문금액|\
             판매자 상품코드|수취인연락처1|수취인연락처2|통합배송지|기본배송지|상세배송지|구매자연락처|우편번호|배송메세지|주문일시",
            &[
                "2026122600000011|2026122600000001|CJ대한통운|택배,등기,소포||||김영희|yh**|홍길동|결제완료|신규주문|\
                 2026-12-26 10:42:00|9000000001|머그컵|색상: 흰색|MUG-W|2|28,400|30000|MUG|010-0000-1234||\
                 서울특별시 중구 세종대로 1 2층|서울특별시 중구 세종대로 1|2층|010-0000-5678|4524|문 앞|2026-12-26 10:41:02",
                "2026122600000012|2026122600000001|CJ대한통운|택배,등기,소포||||김영희|yh**|홍길동|취소|취소완료|\
                 2026-12-26 10:42:00|9000000002|접시|||1|9000|9000|DISH|010-0000-1234||\
                 서울특별시 중구 세종대로 1 2층|서울특별시 중구 세종대로 1|2층|010-0000-5678|4524|문 앞|2026-12-26 10:41:02",
                "2026122600000021|2026122600000002|CJ대한통운|택배,등기,소포|택배,등기,소포|한진택배|4000-0000-0001|이철수||이철수|\
                 배송중|반품철회|2026-12-25 09:00:00|9000000001|머그컵||MUG-B|1|15000|15000|MUG|1000000012||\
                 부산광역시 중구 1|부산광역시 중구|1|010-0000-0012|48900||2026-12-25 08:59:00",
            ],
        )
    }

    #[test]
    fn reads_naver_orders() {
        let (list, raw) = orders("naver", "KRW", &naver()).unwrap();
        assert_eq!(orders("naver", "KRW", &shuffled(&naver())).unwrap().0, list);
        assert_eq!(list.len(), 2);
        let o = &list[0];
        assert_eq!(
            (o.ext_id.as_str(), o.currency.as_str()),
            ("2026122600000001", "KRW")
        );
        assert_eq!(local(&o.at), "2026-12-26 10:41");
        assert_eq!(
            (o.buyer.name.as_str(), o.buyer.ext_id.as_str()),
            ("김영희", "yh**")
        );
        assert_eq!(
            (o.to.name.as_str(), o.to.tel.as_str()),
            ("홍길동", "010-0000-1234")
        );
        assert_eq!((o.zip.as_str(), o.memo.as_str()), ("04524", "문 앞"));
        assert_eq!(o.address, "서울특별시 중구 세종대로 1 2층");
        assert!(!o.canceled);
        let l = &o.lines[0];
        assert_eq!(
            (l.ext_id.as_str(), l.sku.as_str()),
            ("2026122600000011", "MUG-W")
        );
        assert_eq!(
            (l.name.as_str(), l.option.as_str()),
            ("머그컵", "색상: 흰색")
        );
        assert_eq!(
            (l.qty, l.amount, l.canceled, &l.sent),
            (2, 28400.0, false, &None)
        );
        assert_eq!(
            (o.lines[1].sku.as_str(), o.lines[1].canceled),
            ("DISH", true)
        );
        let sent = &list[1];
        assert_eq!(sent.to.tel, "01000000012");
        assert_eq!(
            sent.lines[0].sent,
            Some(("한진택배".into(), "400000000001".into()))
        );
        assert!(!sent.canceled);
        let keys: Vec<&str> = raw.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            ["2026122600000011", "2026122600000012", "2026122600000021"]
        );
        assert_eq!(
            raw[0].1[0],
            ("상품주문번호".into(), "2026122600000011".into())
        );
        assert_eq!(raw[0].1.len(), naver().head.len());
    }

    fn coupang() -> Table {
        table(
            "번호|묶음배송번호|주문번호|택배사|운송장번호|출고일(발송일)|주문일|등록상품명|등록옵션명|노출상품명(옵션명)|노출상품ID|옵션ID|\
             업체상품코드|결제액|구매수(수량)|구매자|구매자전화번호|수취인이름|수취인전화번호|우편번호|수취인 주소|배송메세지",
            &[
                "1|700000001|13000000000001|CJ 대한통운|||2026-12-26 10:41:02|머그컵|흰색 1개|머그컵, 흰색|8000000001|90000000001|\
                 MUG-W|14200|1|김영희|010-0000-1234|홍길동|010-0000-5678|04524|서울특별시 중구 1|문 앞",
                "2|700000001|13000000000001|CJ 대한통운|||2026-12-26 10:41:02|접시|파랑|접시, 파랑|8000000002|90000000002|\
                 DISH|9000|3|김영희|010-0000-1234|홍길동|010-0000-5678|04524|서울특별시 중구 1|문 앞",
                "3|700000001|13000000000001|CJ 대한통운|||2026-12-26 10:41:02|접시|파랑|접시, 파랑|8000000002|90000000002|\
                 DISH|3000|1|김영희|010-0000-1234|홍길동|010-0000-5678|04524|서울특별시 중구 1|문 앞",
            ],
        )
    }

    #[test]
    fn reads_coupang_orders() {
        let (list, raw) = orders("coupang", "KRW", &coupang()).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].no, "13000000000001");
        assert_eq!(list[0].to.tel, "010-0000-5678");
        let keys: Vec<&str> = list[0].lines.iter().map(|l| l.ext_id.as_str()).collect();
        let want = ["", "", "-2"].iter().zip([1, 2, 2]);
        let want: Vec<_> = want
            .map(|(more, n)| format!("13000000000001-9000000000{n}{more}"))
            .collect();
        assert_eq!(keys, want);
        assert_eq!(
            raw.iter().map(|(k, _)| k).collect::<Vec<_>>(),
            want.iter().collect::<Vec<_>>()
        );
        let l = &list[0].lines[1];
        assert_eq!(
            (l.variant_ext.as_str(), l.product_ext.as_str()),
            ("90000000002", "8000000002")
        );
        assert_eq!(
            (l.name.as_str(), l.option.as_str(), l.sku.as_str()),
            ("접시", "파랑", "DISH")
        );
        assert_eq!((l.qty, l.amount), (3, 9000.0));
        let (mut again, _) = orders("coupang", "KRW", &shuffled(&coupang())).unwrap();
        assert_eq!(again.remove(0), list[0]);
    }

    #[test]
    fn guesses_the_headers_of_other_shops() {
        let cafe24 = table(
            "주문번호|품목별 주문번호|배송메시지|총주문금액|결제금액|상품품목코드|주문상품명|상품옵션|수량|판매가|주문자명|\
             주문자 휴대전화|수령인|수령인 휴대전화|수령인 우편번호|수령인 주소(전체)|결제일시(입금확인일)",
            &[
                "20261226-0000001|20261226-0000001-01|빨리요|25000|25000|P0001|키링|파랑|2|5000|김영희|010-0000-0001|홍길동|\
                 010-0000-0002|01234|서울 중구 1|2026-12-26 오후 1:05:00",
                "20261226-0000001|20261226-0000001-02||25000|25000|P0002|머그컵||1|15000|||||||",
            ],
        );
        let (list, _) = orders("sheet", "KRW", &cafe24).unwrap();
        let o = &list[0];
        assert_eq!((list.len(), local(&o.at).as_str()), (1, "2026-12-26 13:05"));
        assert_eq!((o.to.name.as_str(), o.memo.as_str()), ("홍길동", "빨리요"));
        assert_eq!(o.lines[1].ext_id, "20261226-0000001-02");
        assert_eq!(
            o.lines.iter().map(|l| l.amount).collect::<Vec<_>>(),
            [10000.0, 15000.0]
        );

        let gmarket = table(
            "주문번호|상품명|옵션|수량|판매금액|구매자명|수령인명|수령인 휴대폰|수령인 전화번호|우편번호|주소|배송시 요구사항|주문일(결제확인전)",
            &[
                "4100000001|컵|흰색|1|9000|김영희|홍길동||010-0000-0003|04524|서울 중구||2026-12-26 09:00:00.0",
                "4100000001|컵|검정|1|9000|김영희|홍길동||010-0000-0003|04524|서울 중구||2026-12-26 09:00:00.0",
                "합계|||2|18000||||||||",
                "||||||||||||",
            ],
        );
        let (list, _) = orders("sheet", "KRW", &gmarket).unwrap();
        let o = &list[0];
        assert_eq!(list.len(), 1);
        assert_eq!(
            (o.to.tel.as_str(), local(&o.at).as_str()),
            ("010-0000-0003", "2026-12-26 09:00")
        );
        assert_eq!(o.lines.len(), 2);
        assert_ne!(o.lines[0].ext_id, o.lines[1].ext_id);
        assert_eq!(orders("sheet", "KRW", &gmarket).unwrap().0[0].lines, o.lines);

        let total = table(
            "주문번호|상품명|결제금액",
            &["20261225001|컵|24000", "20261225001|접시|24000"],
        );
        let o = orders("sheet", "KRW", &total).unwrap().0.remove(0);
        assert_eq!(
            o.lines
                .iter()
                .map(|l| (l.qty, l.amount))
                .collect::<Vec<_>>(),
            [(1, 24000.0), (1, 0.0)]
        );
        assert_eq!(local(&o.at), "2026-12-25 00:00");
    }

    #[test]
    fn refuses_files_that_are_not_orders() {
        for (kind, cut) in [
            ("naver", "상품주문번호"),
            ("naver", "수량"),
            ("coupang", "옵션ID"),
            ("coupang", "주문번호"),
        ] {
            let mut t = if kind == "naver" { naver() } else { coupang() };
            let i = t.head.iter().position(|h| h == cut).unwrap();
            t.head[i] = "다른 것".into();
            assert_eq!(orders(kind, "KRW", &t).unwrap_err(), NOT_ORDERS, "{kind} {cut}");
        }
        let other = table("이름|전화번호", &["홍길동|010-0000-1234"]);
        assert_eq!(orders("sheet", "KRW", &other).unwrap_err(), NOT_ORDERS);
        assert_eq!(asks("KRW", &other).unwrap_err(), NOT_ASKS);
        assert_eq!(asks("KRW", &naver()).unwrap_err(), NOT_ASKS);
        assert_eq!(invoices(&other).unwrap_err(), NOT_INVOICES);
        assert!(ask_hints("KRW", &other).is_empty());
        let rounded = table("주문번호|상품명|송장번호", &["2.02612E+15|컵|688000000001"]);
        assert_eq!(orders("sheet", "KRW", &rounded).unwrap_err(), ROUNDED);
        assert_eq!(invoices(&rounded).unwrap_err(), ROUNDED);
    }

    #[test]
    fn reads_inquiries() {
        let t = table(
            "문의번호|문의일시|상품명|구매자명|문의제목|문의내용|답변여부|답변내용|답변일|주문번호",
            &[
                "501|2026-12-26 10:41:00|머그컵|김영희|배송|언제 오나요?|답변완료|내일 도착합니다.|2026-12-26|2026122600000001",
                "502|2026-12-26 11:00:00|접시|홍길동||깨졌어요|미답변||||",
                "501|2026-12-27 09:00:00|머그컵|김영희||아직 안 왔어요|미답변|||",
            ],
        );
        let list = asks("KRW", &t).unwrap();
        assert_eq!(list.len(), 2);
        let a = &list[0];
        assert_eq!(
            (a.ext_id.as_str(), a.subject.as_str(), a.closed),
            ("501", "머그컵", false)
        );
        let said: Vec<_> = a
            .messages
            .iter()
            .map(|m| (m.me, m.text.as_str()))
            .collect();
        let want = [
            (false, "배송\n언제 오나요?"),
            (true, "내일 도착합니다."),
            (false, "아직 안 왔어요"),
        ];
        assert_eq!(said, want);
        let mut later = t.clone();
        later.rows.drain(..2);
        assert_eq!(asks("KRW", &later).unwrap()[0].messages, a.messages[2..]);
        assert_eq!(a.messages[1].at, a.messages[0].at);
        assert!(!list[1].closed);
        let hint = AskHint {
            ext_id: "501".into(),
            order_no: "2026122600000001".into(),
            goods: "머그컵".into(),
        };
        assert_eq!(ask_hints("KRW", &t)[0], hint);

        let head = "작성일|상품|작성자|내용|답변";
        let bare = table(
            head,
            &[
                "2026-12-26|컵|김**|크기는요?|",
                "2026-12-26|컵|김**|크기는요?|",
                "|||  |",
            ],
        );
        let before = asks("KRW", &bare).unwrap();
        let answered = table(head, &["2026-12-26|컵|김**|크기는요?|9cm입니다"]);
        let after = asks("KRW", &answered).unwrap();
        assert_eq!(
            (before.len(), before[0].closed, before[0].messages.len()),
            (1, false, 1)
        );
        assert_eq!((after[0].closed, after[0].messages.len()), (true, 2));
        assert_eq!(before[0].ext_id, after[0].ext_id);
        assert_eq!(before[0].messages[0], after[0].messages[0]);
    }

    #[test]
    fn reads_invoice_files() {
        let supplier = table(
            "발주번호|주문번호|택배사|운송장번호",
            &[
                "P-1|A-1|cj 택배|6880-0000-0001 / 688000000002",
                "|A-2|한진|400000000001",
                "P-3|A-3|로젠택배|미발송",
            ],
        );
        let own = |v: &[(&str, &str, &str)]| -> Vec<(String, String, String)> {
            v.iter()
                .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
                .collect()
        };
        let want = own(&[
            ("P-1", "CJ대한통운", "688000000001"),
            ("P-1", "CJ대한통운", "688000000002"),
            ("A-2", "한진택배", "400000000001"),
        ]);
        assert_eq!(invoices(&supplier), Ok(want));
        let post = table(
            "등기번호|상품주문번호",
            &[
                "6000000000001|2026122600000011",
                "6000000000001|2026122600000011",
            ],
        );
        assert_eq!(
            invoices(&post),
            Ok(own(&[("2026122600000011", "우체국택배", "6000000000001")]))
        );
        let star = table("주문번호|택배사**|배송번호", &["A-1|롯데택배|250000000001"]);
        assert_eq!(
            invoices(&star),
            Ok(own(&[("A-1", "롯데택배", "250000000001")]))
        );
        let shop = table(
            "주문번호|배송번호|택배사|송장번호",
            &["A-1|1234567890|CJ대한통운|"],
        );
        assert_eq!(invoices(&shop), Ok(vec![]));
    }

    #[test]
    fn reads_keys() {
        assert_eq!(
            id("2026122600000011.0").as_deref(),
            Some("2026122600000011")
        );
        assert_eq!(id("AB12E34").as_deref(), Some("AB12E34"));
        assert_eq!(hash(""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(hash("a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn keeps_every_part_of_an_address() {
        let head = "주문번호|상품명|주소|상세주소|시도|국가";
        let of = |row: &str| orders("sheet", "KRW", &table(head, &[row])).unwrap().0.remove(0).address;
        assert_eq!(of("A-1|컵|서울 강남구 테헤란로 1302|302||"), "서울 강남구 테헤란로 1302 302");
        assert_eq!(of("A-1|컵|서울 강남구 테헤란로 302|302||"), "서울 강남구 테헤란로 302 302");
        assert_eq!(of("A-1|컵|서울 강남구 테헤란로 1 2층 201호|2층 201호|서울|"), "서울 강남구 테헤란로 1 2층 201호");
        assert_eq!(of("A-1|Cup|12 York Road||York|"), "12 York Road York");
        assert_eq!(of("A-1|Cup|12 York Road, York||York|GB"), "12 York Road, York GB");
    }

    #[test]
    fn reads_what_a_state_says() {
        for (s, want) in [("partially refunded", false), ("Refunded", true), ("Cancellation rejected", false), ("部分退款", false), ("취소완료", true)] {
            assert_eq!(is_canceled(s), want, "{s}");
        }
        for (s, want) in [("Payment completed", false), ("To be shipped", false), ("Shipped", true), ("Completed", true), ("Pendiente de envío", false), ("Enviado", true), ("non livré", false)] {
            assert_eq!(words::sent(s), want, "{s}");
        }
    }

    #[test]
    fn reads_lines_counted_in_each_order() {
        let head = "Order ID|Line no|Item name|Quantity|Order date|Phone|Address";
        let rows = ["A-1|1|Cup|1|12/04/26||", "A-1|2|Dish|0|12/04/26||", "A-2|1|Cup|1|soon|50712345678|서울 중구 1"];
        let (list, raw) = orders("sheet", "USD", &table(head, &rows)).unwrap();
        let keys: Vec<&str> = raw.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["A-1-1", "A-1-2", "A-2-1"]);
        assert_eq!(orders("sheet", "USD", &table(head, &rows[2..])).unwrap().1[0].0, "A-2-1");
        assert_eq!(list[0].lines.iter().map(|l| l.canceled).collect::<Vec<_>>(), [false, true]);
        assert_eq!((local(&list[0].at).as_str(), list[1].at.as_str(), list[1].to.tel.as_str()), ("2026-12-04 00:00", "", "050712345678"));
    }

    #[test]
    fn files_it_makes_read_back() {
        let file = std::env::temp_dir().join(format!("shop-{}.xlsx", uuid::Uuid::now_v7()));
        let through = |out: Out| {
            crate::sheet::write(&file, &out.sheet, &out.head, &out.rows).unwrap();
            crate::sheet::read(&file, None).unwrap()
        };
        let (before, raw) = orders("coupang", "KRW", &coupang()).unwrap();
        let row = |(line, raw): (String, Vec<(String, String)>)| SentRow {
            order_no: before[0].no.clone(),
            line_ext: line,
            courier: "대한통운".into(),
            number: "6880-0000-0001".into(),
            raw,
        };
        let sent = through(sent_file(
            "coupang",
            &raw.into_iter().map(row).collect::<Vec<_>>(),
        ));
        assert_eq!(sent.head, coupang().head);
        let mut want = before;
        for l in &mut want[0].lines {
            l.sent = Some(("CJ 대한통운".into(), "688000000001".into()));
        }
        assert_eq!(orders("coupang", "KRW", &sent).unwrap().0, want);

        let goods = GoodsRow {
            name: "머그컵".into(),
            price: 14200.0,
            stock: 3,
            ..GoodsRow::default()
        };
        let form = through(goods_file("naver", &[goods]));
        assert_eq!(
            (form.head[1].as_str(), form.head.len(), form.rows.len()),
            ("카테고리코드", 93, 1)
        );
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn one_name_in_a_file_buys_and_receives() {
        let t = table("주문번호|상품명|수량|구매자명|수취인연락처|주소", &["Z-1|우산|1|정하람|010-0000-7788|서울특별시 마포구 월드컵로 1"]);
        let (list, _) = orders("sheet", "KRW", &t).unwrap();
        assert_eq!((list[0].to.name.as_str(), list[0].to.tel.as_str()), ("정하람", "010-0000-7788"));
    }

    #[test]
    fn reads_files_in_other_languages() {
        let etsy = table(
            "Sale Date|Item Name|Buyer|Quantity|Price|SKU|Ship Name|Ship Address1|Ship Address2|Ship City|Ship State|Ship Zipcode|Ship Country|Order ID|Variations|Transaction ID|Date Shipped",
            &[
                "12/13/2026|Desk lamp|Ann|2|9.80|LAMP-W|Ann Lee|1 Main St|Apt 2|Springfield|IL|62701|United States|3000000001|Color: White|4000000001|",
                "12/04/2026|Mug|Bob|1|14.00|MUG|Bob Roe|2 Main St||Springfield|IL|62701|United States|3000000002||4000000002|12/05/2026",
            ],
        );
        let (list, _) = orders("sheet", "KRW", &etsy).unwrap();
        let o = &list[0];
        assert_eq!((o.no.as_str(), o.currency.as_str(), local(&o.at).as_str()), ("3000000001", "", "2026-12-13 00:00"));
        assert_eq!((o.buyer.name.as_str(), o.to.name.as_str(), o.zip.as_str()), ("Ann", "Ann Lee", "62701"));
        assert_eq!(o.address, "1 Main St Apt 2 Springfield IL United States");
        let l = &o.lines[0];
        assert_eq!((l.ext_id.as_str(), l.sku.as_str(), l.option.as_str(), l.qty, l.amount), ("4000000001", "LAMP-W", "Color: White", 2, 19.6));
        assert_eq!((local(&list[1].at).as_str(), l.sent.is_some(), list[1].lines[0].sent.is_some()), ("2026-12-04 00:00", false, true));

        let ja = table(
            "注文番号|注文日時|注文ステータス|注文者名|お届け先名|電話番号|郵便番号|住所|商品名|バリエーション|数量|小計",
            &[
                "R-1|2026/12/26 10:41|発送待ち|山田|山田 太郎|090-0000-0001|100-0001|東京都千代田区1-1|マグカップ|白|2|2,400",
                "R-2|2026/12/26 11:00|キャンセル|佐藤|佐藤 花子|090-0000-0002|100-0001|東京都千代田区1-2|皿||1|900",
                "R-3|2026/12/26 11:30|入金待ち|鈴木|鈴木 一郎|090-0000-0003|100-0001|東京都千代田区1-3|皿||1|900",
            ],
        );
        let (list, _) = orders("sheet", "KRW", &ja).unwrap();
        assert_eq!((list[0].lines[0].option.as_str(), list[0].lines[0].qty, list[0].lines[0].amount), ("白", 2, 2400.0));
        assert_eq!(list.iter().map(|o| (o.canceled, o.unpaid)).collect::<Vec<_>>(), [(false, false), (true, false), (false, true)]);

        let asked = table("Fecha|Cliente|Correo electrónico|Asunto|Mensaje|Estado|N.º de pedido", &["26/12/2026 10:41|Ana|ana@example.com|Envío|¿Cuándo llega?|Pendiente|P-1"]);
        let (ask, hint) = inquiries("KRW", &asked).unwrap().remove(0);
        assert_eq!((ask.who.name.as_str(), ask.who.email.as_str(), ask.closed, hint.order_no.as_str()), ("Ana", "ana@example.com", false, "P-1"));
        assert_eq!((local(&ask.messages[0].at).as_str(), ask.messages[0].text.as_str()), ("2026-12-26 10:41", "Envío\n¿Cuándo llega?"));

        let sent = table("Tracking number|Carrier|Order number", &["400000000001|UPS|R-1"]);
        assert_eq!(invoices(&sent).unwrap(), [("R-1".into(), "UPS".into(), "400000000001".into())]);
    }
}
