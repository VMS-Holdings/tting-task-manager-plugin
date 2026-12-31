//! Reads a text by rules alone: labelled lines such as `청구일 2026-12-30`, and tables by the names of their columns.
use super::find::{self, Day, MILLION, Side, bare};
use crate::dates;
use chrono::NaiveDate;
use plugin_kit::rpc::{Out, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

pub const MOST_ROWS: usize = 300;

/// What was found in a text, before it is held against what the plugin knows.
#[derive(Default, Debug)]
pub struct Found {
    pub vendor_id: Option<i64>,
    /// vendor, vendor_ref, day, due, arrival: the text and its line. Days are `YYYY-MM-DD`.
    pub head: HashMap<&'static str, (String, Option<usize>)>,
    /// In the smallest unit of the currency.
    pub total: Option<(i64, Option<usize>)>,
    pub tax: Option<(i64, Option<usize>)>,
    pub ack: bool,
    pub unclear: bool,
    /// Something was said to be in the text and is not.
    pub lost: bool,
    pub rows: Vec<Row>,
}

#[derive(Default, Debug, Clone)]
pub struct Row {
    pub src: Option<usize>,
    pub name: String,
    pub code: String,
    pub unit: String,
    pub qty: Option<i64>,
    pub price: Option<i64>,
    pub amount: Option<i64>,
    pub tax: Option<i64>,
    /// The tax as an amount.
    pub taxes: Option<i64>,
    pub min_qty: Option<i64>,
    pub lead_days: Option<i64>,
    pub day: String,
    pub unclear: bool,
    pub item_id: Option<i64>,
    pub line_id: Option<i64>,
    pub field: String,
    pub lost: bool,
    /// Cells that stay texts, of lists of items and vendors.
    pub texts: HashMap<&'static str, String>,
}

pub struct Table {
    pub head: Vec<String>,
    pub columns: Vec<Option<&'static str>>,
    /// The line of each row and its cells.
    pub rows: Vec<(usize, Vec<String>)>,
}

impl Table {
    pub fn json(&self) -> Value {
        json!({ "head": self.head, "columns": self.columns, "rows": self.rows.iter().map(|r| &r.1).collect::<Vec<_>>() })
    }
}

/// What the columns of each kind of text can be.
pub fn columns_of(kind: &str) -> &'static [&'static str] {
    match kind {
        "bill" => &["name", "code", "qty", "unit", "price", "amount", "tax"],
        "delivery" => &["name", "code", "qty", "unit"],
        "reply" => &["name", "code", "qty", "price", "arrival"],
        "prices" => &["name", "code", "min_qty", "price", "lead_days"],
        "request" => &["name", "code", "qty", "unit", "arrival"],
        "uses" => &["day", "name", "code", "qty"],
        "items" => &["name", "code", "category", "unit", "cost", "tax", "stock"],
        "vendors" => &["name", "contact", "email", "phone", "address", "tax_id"],
        _ => &[],
    }
}

/// How the columns are called, without spaces and signs.
const NAMES: &[(&str, &[&str])] = &[
    ("vendor_code", &["공급처코드"]),
    ("code", &["코드", "품목코드", "품번", "상품코드", "제품코드", "code", "itemcode", "sku", "itemno", "partno", "partnumber", "品番", "コード", "商品コード", "编码", "编号", "货号", "código", "referencia", "référence", "réf", "ref", "referência"]),
    ("category", &["분류", "카테고리", "구분", "category", "group", "分類", "カテゴリ", "分类", "类别", "categoría", "catégorie", "categoria"]),
    ("min_qty", &["최소수량", "최소주문수량", "최소", "moq", "minqty", "minimum", "minimumquantity", "minimumorder", "from", "最小数量", "最低数量", "最小起订量", "起订量", "cantidadmínima", "mínimo", "quantitéminimale", "qtémin", "quantidademínima"]),
    ("lead_days", &["납기", "납기일", "납기일수", "소요일", "leadtime", "leaddays", "delivery", "days", "納期", "交期", "交货期", "plazo", "plazodeentrega", "délai", "délaidelivraison", "prazo", "prazodeentrega"]),
    ("amount", &["금액", "공급가액", "공급가", "합계금액", "합계", "amount", "linetotal", "total", "subtotal", "金額", "小計", "金额", "importe", "montant", "valor", "valortotal", "totalht"]),
    ("price", &["단가", "가격", "매입가", "price", "unitprice", "rate", "cost", "単価", "价格", "单价", "precio", "preciounitario", "prix", "prixunitaire", "preço", "preçounitário", "puht", "pu"]),
    ("stock", &["재고", "현재고", "재고수량", "stock", "onhand", "在庫", "在庫数", "库存", "existencias", "estoque", "enstock"]),
    ("qty", &["수량", "받은수량", "출고수량", "납품수량", "쓴수량", "판매수량", "사용량", "qty", "quantity", "used", "sold", "units", "数量", "個数", "cantidad", "cant", "quantité", "qté", "quantidade", "qtd", "qtde"]),
    ("unit", &["단위", "unit", "uom", "単位", "单位", "unidad", "unité", "unidade"]),
    ("tax", &["세율", "세액", "부가세", "vat", "tax", "taxrate", "消費税", "税率", "税额", "iva", "impuesto", "tva", "imposto"]),
    ("arrival", &["입고예정일", "입고일", "도착일", "배송일", "납품일", "arrival", "deliverydate", "eta", "入荷日", "納品日", "到货日期", "fechadeentrega", "datedelivraison", "datadeentrega"]),
    ("day", &["날짜", "일자", "사용일", "출고일", "판매일", "date", "day", "日付", "日期", "fecha", "data"]),
    ("contact", &["담당자", "담당", "contact", "person", "contactname", "担当者", "担当", "联系人", "contacto", "interlocuteur", "contato"]),
    ("email", &["메일", "이메일", "전자우편", "email", "mail", "メール", "邮箱", "correo", "courriel", "correoelectrónico"]),
    ("phone", &["전화", "전화번호", "연락처", "휴대폰", "phone", "tel", "telephone", "mobile", "電話", "電話番号", "电话", "teléfono", "téléphone", "telefone"]),
    ("address", &["주소", "address", "住所", "地址", "dirección", "adresse", "endereço"]),
    ("tax_id", &["사업자번호", "사업자등록번호", "taxid", "vatnumber", "vatno", "taxnumber", "登録番号", "法人番号", "税号", "nif", "cif", "siret", "ntva", "cnpj"]),
    ("name", &["품목", "품명", "품목명", "상품", "상품명", "제품", "제품명", "이름", "내역", "공급처", "거래처", "상호", "회사", "item", "itemname", "product", "productname", "description", "name", "vendor", "supplier", "company", "品名", "商品名", "商品", "名称", "会社名", "仕入先", "品项", "产品", "供应商", "artículo", "producto", "descripción", "nombre", "proveedor", "article", "produit", "désignation", "nom", "fournisseur", "produto", "descrição", "nome", "fornecedor"]),
];

fn column(kind: &str, head: &str) -> Option<&'static str> {
    let head = bare(head);
    let list = columns_of(kind);
    // A word such as 공급처 names the row only in a list of vendors, and 원가 is the price of an item.
    let named = |field: &'static str| match field {
        "price" if kind == "items" => "cost",
        "vendor_code" => "code",
        other => other,
    };
    let fits = |test: &dyn Fn(&str) -> bool| NAMES.iter().map(|(f, names)| (named(f), names)).filter(|(f, _)| list.contains(f)).find(|(_, names)| names.iter().any(|n| test(n))).map(|(f, _)| f);
    if head.is_empty() || head.chars().next().is_some_and(char::is_numeric) {
        return None;
    }
    if kind == "items" && head == "원가" {
        return Some("cost");
    }
    fits(&|n| bare(n) == head).or_else(|| fits(&|n| bare(n).chars().count() > 1 && head.chars().count() <= 12 && head.contains(&bare(n))))
}

/// Labels of single values, the longer ones first where one holds another.
const LABELS: &[(&str, &[&str])] = &[
    ("vendor_ref", &["세금계산서 번호", "계산서 번호", "청구서 번호", "청구 번호", "승인번호", "invoice number", "invoice no.", "invoice no", "invoice #", "請求書番号", "請求番号", "发票号码", "发票号", "número de factura", "nº de factura", "factura nº", "numéro de facture", "facture n°", "número da fatura", "fatura nº"]),
    ("due", &["지급 기한", "지급기한", "납부 기한", "납부기한", "결제 기한", "결제일", "due date", "payment due", "pay by", "お支払期限", "支払期限", "付款期限", "到期日", "fecha de vencimiento", "vencimiento", "date d'échéance", "échéance", "data de vencimento", "vencimento"]),
    ("day", &["청구일", "발행일", "작성일자", "작성일", "거래일", "invoice date", "issue date", "date of issue", "請求日", "発行日", "开票日期", "fecha de factura", "fecha de emisión", "date de facture", "date d'émission", "data de emissão", "일자", "날짜", "date", "日付", "日期", "fecha", "data"]),
    ("arrival", &["입고 예정일", "납품 예정일", "도착 예정", "배송일", "납기", "delivery date", "arrival", "expected delivery", "納品日", "入荷予定", "到货日期", "交货日期", "fecha de entrega", "date de livraison", "data de entrega"]),
    ("tax", &["부가가치세", "부가세", "세액", "sales tax", "vat", "tax", "消費税", "税额", "impuesto", "iva", "tva", "imposto"]),
    ("total", &["총 청구 금액", "청구 금액", "총 합계", "합계 금액", "총 금액", "총액", "합계", "grand total", "amount due", "total due", "total a pagar", "total ttc", "net à payer", "ご請求金額", "合計金額", "価税合計", "合計", "价税合计", "总计", "合计", "total"]),
    ("vendor", &["공급자", "공급처", "상호", "supplier", "vendor", "seller", "発行者", "請求元", "销售方", "供应商", "proveedor", "fournisseur", "fornecedor"]),
];

/// The rest of the line behind a label it begins with.
fn labelled<'a>(line: &'a str, names: &[&str]) -> Option<&'a str> {
    let low = line.to_lowercase();
    if low.len() != line.len() {
        return None;
    }
    let lead = low.len() - low.trim_start_matches(|c: char| !c.is_alphanumeric()).len();
    let rest = names.iter().find_map(|n| low[lead..].strip_prefix(n))?;
    let rest = &line[line.len() - rest.len()..];
    // `date` does not name what `dated` begins.
    let glued = rest.chars().next().is_some_and(char::is_alphabetic) && rest.is_ascii();
    (!glued).then(|| rest.trim_start_matches(|c: char| c.is_whitespace() || ":：.-)(".contains(c)))
}

/// Amounts and quantities as the plugin keeps them.
#[derive(Clone, Copy)]
pub struct Scale {
    pub digits: u32,
    pub comma: bool,
}

pub fn scaled(n: i128, one: i128) -> Option<i64> {
    let v = n * one;
    let half = if v < 0 { -MILLION / 2 } else { MILLION / 2 };
    i64::try_from((v + half) / MILLION).ok().filter(|n| n.abs() <= crate::calc::MOST)
}

impl Scale {
    pub fn amount(&self, n: i128) -> Option<i64> {
        scaled(n, 10_i128.pow(self.digits))
    }
    pub fn price(&self, n: i128) -> Option<i64> {
        scaled(n, 10_000)
    }
    pub fn qty(&self, n: i128) -> Option<i64> {
        scaled(n, 1_000)
    }
    fn first(&self, text: &str) -> Option<i128> {
        find::first_number(text, self.comma)
    }
}

/// Whether a cell holds a number and hardly anything else: `3,500원` does, `우유 1L` does not.
fn numeric(cell: &str, comma: bool) -> bool {
    let found = find::numbers(cell, comma);
    let Some((_, from, to)) = found.first() else { return false };
    let before = cell[..*from].trim();
    found.len() == 1 && before.chars().all(|c| !c.is_alphanumeric()) && before.chars().count() <= 2 && cell[*to..].trim().chars().count() <= 4
}

/// `우유 1L 60 개 3,500 210,000` in cells: the numbers at the end of the line are cells of their own.
fn loose(line: &str, comma: bool) -> Vec<String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let mut cells: Vec<String> = vec![];
    let mut at = words.len();
    while at > 1 {
        let word = words[at - 1];
        let unit = word.chars().count() <= 3 && word.chars().all(char::is_alphabetic) && at > 2 && numeric(words[at - 2], comma) && words[at - 2].ends_with(|c: char| c.is_ascii_digit());
        if unit {
            cells.push(format!("{} {word}", words[at - 2]));
            at -= 2;
        } else if numeric(word, comma) && word.chars().last().is_none_or(|c| !matches!(c, 'l' | 'L' | 'g')) {
            cells.push(word.to_string());
            at -= 1;
        } else {
            break;
        }
    }
    cells.push(words[..at].join(" "));
    cells.reverse();
    cells
}

/// The cells of every line. None when the text has no columns.
fn cells(kind: &str, lines: &[&str], comma: bool) -> Option<Vec<Vec<String>>> {
    let split = |by: char| -> Vec<Vec<String>> {
        lines.iter().map(|l| l.trim_matches(|c| c == by && by == '|').split(by).map(|c| c.trim().to_string()).collect()).collect()
    };
    let known = |rows: &[Vec<String>]| rows.iter().any(|r| r.iter().filter(|c| column(kind, c).is_some()).count() >= 2);
    let many = |rows: &[Vec<String>]| rows.iter().filter(|r| r.len() > 1).count();
    let tabs = split('\t');
    if many(&tabs) > 0 && (known(&tabs) || many(&tabs) * 2 >= lines.len()) {
        return Some(tabs);
    }
    for by in ['|', ';', ','] {
        let rows: Vec<Vec<String>> = if by == ',' {
            // A comma may stand inside quotes, and inside an amount where nothing quotes it.
            let one = |l: &&str| csv::ReaderBuilder::new().has_headers(false).flexible(true).trim(csv::Trim::All).from_reader(l.as_bytes()).records().next().and_then(Result::ok).map(|r| r.iter().map(String::from).collect()).unwrap_or_default();
            lines.iter().map(one).collect()
        } else {
            split(by)
        };
        if known(&rows) || (by != ',' && many(&rows) * 2 > lines.len()) {
            return Some(rows);
        }
    }
    let gaps: Vec<Vec<String>> = lines.iter().map(|l| l.split("  ").map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect()).collect();
    if known(&gaps) {
        return Some(gaps);
    }
    let rows: Vec<Vec<String>> = lines.iter().map(|l| if head_of_words(kind, l) { l.split_whitespace().map(String::from).collect() } else { loose(l, comma) }).collect();
    rows.iter().any(|r| r.len() > 1).then_some(rows)
}

/// `품목 수량 단가 금액`
fn head_of_words(kind: &str, line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    words.len() > 1 && words.iter().filter(|w| column(kind, w).is_some()).count() * 3 >= words.len() * 2 && !line.contains(|c: char| c.is_ascii_digit())
}

/// Which column is which when nothing names them: the first with words is the name, and the numbers come in their usual order.
fn guess(kind: &str, rows: &[(usize, Vec<String>)], comma: bool, today: NaiveDate) -> Vec<Option<&'static str>> {
    let wide = rows.iter().map(|r| r.1.len()).max().unwrap_or(0);
    let share = |n: usize, test: &dyn Fn(&str) -> bool| {
        let all: Vec<&String> = rows.iter().filter_map(|r| r.1.get(n)).filter(|c| !c.is_empty()).collect();
        !all.is_empty() && all.iter().filter(|c| test(c)).count() * 2 > all.len()
    };
    let mut out: Vec<Option<&'static str>> = vec![None; wide];
    let list = columns_of(kind);
    for (n, slot) in out.iter_mut().enumerate() {
        if let Some(day) = ["day", "arrival"].into_iter().find(|d| list.contains(d)).filter(|_| share(n, &|c| !find::days(c, today, Side::Nearest, true).is_empty())) {
            *slot = Some(day);
        } else if list.contains(&"email") && share(n, &|c| c.contains('@')) {
            *slot = Some("email");
        }
    }
    let numbers: Vec<usize> = (0..wide).filter(|n| out[*n].is_none() && share(*n, &|c| numeric(c, comma))).collect();
    if let Some(n) = (0..wide).find(|n| out[*n].is_none() && !numbers.contains(n)) {
        out[n] = Some("name");
    }
    let order: &[&'static str] = match (kind, numbers.len()) {
        ("prices", 1) => &["price"],
        ("prices", _) => &["min_qty", "price", "lead_days"],
        ("bill" | "reply", _) => &["qty", "price", "amount", "tax"],
        ("items", 1) => &["cost"],
        ("items", _) => &["cost", "stock"],
        ("vendors", _) => &[],
        _ => &["qty"],
    };
    for (n, field) in numbers.into_iter().zip(order) {
        out[n] = Some(*field).filter(|f| list.contains(f));
    }
    out
}

/// The table in a text. `given`: which column is which, as the person chose it.
pub fn table(kind: &str, text: &str, given: Option<&Value>, today: NaiveDate) -> Out<Option<Table>> {
    let lines: Vec<&str> = text.lines().collect();
    let comma = find::comma_decimals(text);
    let Some(cells) = cells(kind, &lines, comma) else { return Ok(None) };
    let known = |r: &Vec<String>| r.iter().filter(|c| column(kind, c).is_some()).count();
    let at = (0..cells.len()).find(|n| known(&cells[*n]) >= 2 && !cells[*n].iter().any(|c| numeric(c, comma)));
    let head = at.map(|n| cells[n].clone()).unwrap_or_default();
    // A labelled line and the sum at the end have cells too, and are no rows.
    let single = |n: usize| LABELS.iter().any(|(_, names)| labelled(lines[n], names).is_some());
    let from = at.map_or(0, |n| n + 1);
    let rows: Vec<(usize, Vec<String>)> = cells.into_iter().enumerate().skip(from).filter(|(n, r)| r.iter().filter(|c| !c.is_empty()).count() > 1 && !(columns_of(kind).contains(&"qty") && single(*n))).collect();
    if rows.is_empty() {
        return Ok(None);
    }
    if rows.len() > MOST_ROWS {
        return Err(user("error.read_many"));
    }
    let wide = rows.iter().map(|r| r.1.len()).max().unwrap_or(0).max(head.len());
    let mut columns = if head.is_empty() { guess(kind, &rows, comma, today) } else { head.iter().map(|c| column(kind, c)).collect() };
    let mut seen = vec![];
    for c in &mut columns {
        // Each means one thing: the first column with a name keeps it.
        if c.is_some_and(|f| seen.contains(&f)) {
            *c = None;
        }
        seen.extend(*c);
    }
    if let Some(Value::Array(given)) = given {
        columns = given.iter().map(|g| columns_of(kind).iter().find(|c| g.as_str() == Some(**c)).copied()).collect();
    }
    columns.resize(wide, None);
    let head = if head.is_empty() { vec![String::new(); wide] } else { head };
    Ok(Some(Table { head, columns, rows }))
}

pub fn row_of(kind: &str, columns: &[Option<&'static str>], (src, cells): &(usize, Vec<String>), scale: Scale, today: NaiveDate, east: bool) -> Row {
    let mut row = Row { src: Some(*src), ..Row::default() };
    for (field, cell) in columns.iter().zip(cells).filter_map(|(f, c)| Some(((*f)?, c.as_str()))).filter(|(_, c)| !c.is_empty()) {
        let first = scale.first(cell);
        match field {
            "name" => row.name = cell.to_string(),
            "code" => row.code = cell.to_string(),
            "unit" => row.unit = cell.to_string(),
            "qty" | "stock" => {
                row.qty = first.and_then(|n| scale.qty(n));
                if let Some((_, _, end)) = find::numbers(cell, scale.comma).first().filter(|_| row.unit.is_empty()) {
                    row.unit = cell[*end..].trim().chars().filter(|c| c.is_alphabetic()).collect();
                }
            }
            "min_qty" => row.min_qty = first.and_then(|n| scale.qty(n)),
            "price" | "cost" => row.price = first.and_then(|n| scale.price(n)),
            "amount" => row.amount = first.and_then(|n| scale.amount(n)),
            "tax" if cell.contains('%') || kind == "items" => row.tax = first.and_then(|n| scaled(n, 100)),
            "tax" => row.taxes = first.and_then(|n| scale.amount(n)),
            "lead_days" => row.lead_days = first.map(|n| (n / MILLION) as i64),
            "day" | "arrival" => match find::days(cell, today, if field == "day" { Side::Nearest } else { Side::Coming }, east).first() {
                Some(Day::On(d)) => row.day = dates::text(*d),
                Some(Day::Unclear) => row.unclear = true,
                None => {}
            },
            _ => {}
        }
        if matches!(kind, "items" | "vendors") {
            row.texts.insert(field, cell.to_string());
        }
    }
    row
}

const ACK: &[&str] = &["확인했", "확인하였", "확인 완료", "접수했", "접수되", "진행하겠", "confirm", "received your order", "will ship", "承知", "確認いたしました", "確認しました", "承りました", "已确认", "确认收到", "已收到", "confirmamos", "confirmado", "nous confirmons", "bien reçu", "confirmée", "recebemos"];

fn acknowledges(text: &str) -> bool {
    let low = text.to_lowercase();
    ACK.iter().any(|w| low.contains(w))
}

/// Single values: the first line that begins with the label. The total is the last such line, below what it adds up.
fn head(text: &str, scale: Scale, today: NaiveDate, east: bool, found: &mut Found) {
    for (at, line) in text.lines().enumerate() {
        for (field, names) in LABELS {
            let Some(rest) = labelled(line, names) else { continue };
            match *field {
                "total" | "tax" => {
                    let last = find::numbers(rest, scale.comma).last().and_then(|n| scale.amount(n.0[0]));
                    if let Some(n) = last.filter(|_| !rest.contains('%')) {
                        *(if *field == "total" { &mut found.total } else { &mut found.tax }) = Some((n, Some(at)));
                    }
                }
                "day" | "due" | "arrival" => {
                    if found.head.contains_key(field) {
                        continue;
                    }
                    match find::days(rest, today, if *field == "day" { Side::Past } else { Side::Coming }, east).first() {
                        Some(Day::On(d)) => {
                            found.head.insert(field, (dates::text(*d), Some(at)));
                        }
                        Some(Day::Unclear) => found.unclear = true,
                        None => {}
                    }
                }
                _ => {
                    let value: String = rest.split('\t').next().unwrap_or_default().trim().chars().take(120).collect();
                    if !value.is_empty() && !found.head.contains_key(field) {
                        found.head.insert(field, (value, Some(at)));
                    }
                }
            }
            break;
        }
    }
}

/// `원두 20봉이랑 컵 두 상자`: a name and a quantity in each part of a sentence.
fn wishes(text: &str, scale: Scale) -> Vec<Row> {
    let mut out = vec![];
    for (at, line) in text.lines().enumerate() {
        let mut line = line.to_string();
        for glue in ["이랑 ", "랑 ", "하고 ", "그리고 ", " 및 ", " and ", " y ", " et ", " e ", "、", "，", ", ", " + "] {
            line = line.replace(glue, "\n");
        }
        for part in line.lines() {
            let number = find::numbers(part, scale.comma).last().map(|n| (n.0[0], n.1, n.2)).or_else(|| find::counted(part).last().copied());
            let Some((n, from, to)) = number.filter(|_| find::days(part, dates::today(), Side::Coming, true).is_empty()) else { continue };
            let before = part[..from].trim().trim_start_matches(['-', '•', '*']).trim();
            let behind: String = part[to..].trim_start().chars().take_while(|c| c.is_alphabetic()).collect();
            // `two boxes of cups` has its name behind.
            let (name, unit) = if before.is_empty() { (part[to..].trim(), String::new()) } else { (before, behind) };
            if !name.is_empty() {
                out.push(Row { src: Some(at), name: name.to_string(), unit: unit.chars().take(12).collect(), qty: scale.qty(n), ..Row::default() });
            }
        }
    }
    out
}

/// Everything the rules find.
pub fn read(kind: &str, text: &str, table: Option<&Table>, scale: Scale, today: NaiveDate) -> Found {
    let east = find::is_east(text);
    let mut found = Found { ack: kind == "reply" && acknowledges(text), ..Found::default() };
    if !matches!(kind, "items" | "vendors") {
        head(text, scale, today, east, &mut found);
    }
    if let Some(t) = table {
        found.rows = t.rows.iter().map(|r| row_of(kind, &t.columns, r, scale, today, east)).filter(|r| !r.name.is_empty() || !r.code.is_empty()).collect();
    } else if kind == "request" {
        found.rows = wishes(text, scale);
    }
    if kind == "request" && !found.head.contains_key("arrival") {
        let named = text.lines().enumerate().find_map(|(at, l)| find::days(l, today, Side::Coming, east).first().map(|d| (at, *d)));
        match named {
            Some((at, Day::On(d))) => {
                found.head.insert("arrival", (dates::text(d), Some(at)));
            }
            Some((_, Day::Unclear)) => found.unclear = true,
            None => {}
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const WON: Scale = Scale { digits: 0, comma: false };

    fn read(kind: &str, text: &str) -> Found {
        let today = dates::parse("2026-12-31").unwrap();
        let t = super::table(kind, text, None, today).unwrap();
        super::read(kind, text, t.as_ref(), Scale { comma: find::comma_decimals(text), ..WON }, today)
    }

    #[test]
    fn a_bill_without_columns_is_read_from_the_end_of_its_lines() {
        let f = read("bill", "청구서 번호 A-1207\n청구일 2026-12-30\n초록 유업\n바리스타 우유 1L 60 3,600 216,000\n부가세 21,600\n합계 237,600");
        assert_eq!((f.head["vendor_ref"].clone(), f.head["day"].clone()), (("A-1207".into(), Some(0)), ("2026-12-30".into(), Some(1))));
        assert_eq!((f.total, f.tax), (Some((237_600, Some(5))), Some((21_600, Some(4)))));
        let r = &f.rows[0];
        assert_eq!((f.rows.len(), r.name.as_str(), r.qty, r.price, r.amount, r.src), (1, "바리스타 우유 1L", Some(60_000), Some(36_000_000), Some(216_000), Some(3)));
    }

    #[test]
    fn columns_are_known_by_their_names() {
        for (text, qty) in [("품목\t단위\t수량\t단가\n원두\tkg\t2.5\t24,000", 2_500), ("Item | Qty | Unit price\nBeans | 4 | 12.50", 4_000), ("품목  수량  단가\n원두  3  100", 3_000), ("Artículo;Cantidad;Precio\nCafé;1,5;12,50", 1_500)] {
            let f = read("bill", text);
            assert_eq!((f.rows.len(), f.rows[0].qty), (1, Some(qty)), "{text}");
        }
        let f = read("prices", "품목코드\t품명\t최소수량\t단가\t납기\nB-1\t원두\t20\t22,000\t4일");
        assert_eq!((f.rows[0].code.as_str(), f.rows[0].min_qty, f.rows[0].price, f.rows[0].lead_days), ("B-1", Some(20_000), Some(220_000_000), Some(4)));
    }

    #[test]
    fn the_person_can_say_which_column_is_which() {
        let today = dates::parse("2026-12-31").unwrap();
        let text = "가\t10\t500\n나\t5\t700";
        let t = super::table("prices", text, Some(&json!(["name", "price", null])), today).unwrap().unwrap();
        let f = super::read("prices", text, Some(&t), WON, today);
        assert_eq!((f.rows[1].price, f.rows[1].min_qty), (Some(50_000), None));
        assert_eq!(super::table("prices", &"가\t1\n".repeat(301), None, today).err().unwrap().1, "error.read_many");
    }

    #[test]
    fn a_wish_in_a_sentence_is_taken_apart() {
        let f = read("request", "원두 20봉이랑 컵 두 상자, 다음 주 금요일까지");
        assert_eq!(f.rows.iter().map(|r| (r.name.as_str(), r.qty.unwrap(), r.unit.as_str())).collect::<Vec<_>>(), [("원두", 20_000, "봉"), ("컵", 2_000, "상자")]);
        assert_eq!(f.head["arrival"].0, "2027-01-08");
    }

    #[test]
    fn an_unclear_day_stays_open() {
        let f = read("bill", "Invoice date: 03/04/2026\nTotal 12");
        assert!(f.unclear && !f.head.contains_key("day"));
    }
}
