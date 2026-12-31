//! Tables: files and pasted cells as rows of text, and what each column is by its title.
use crate::amounts;
use crate::rpc::{Out, user};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use calamine::{Data, Reader, SheetVisible, open_workbook_auto_from_rs};
use encoding_rs::{EUC_KR, Encoding, GB18030, SHIFT_JIS};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::io::Cursor;

const BYTES: usize = 5 * 1024 * 1024;
const ROWS: usize = 2000;
const WIDE: usize = 60;

pub type Grid = Vec<Vec<String>>;

pub enum File {
    Sheets(Vec<String>),
    Grid(Grid),
}

/// `name` gives the kind of file. A workbook with several sheets answers with their names until one is picked.
pub fn open(name: &str, b64: &str, sheet: Option<&str>) -> Out<File> {
    let kind = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    if !matches!(kind.as_str(), "xlsx" | "xls" | "csv" | "tsv") {
        return Err(user("error.file_kind"));
    }
    if b64.len() / 4 * 3 > BYTES + 3 {
        return Err(user("error.file_big"));
    }
    let bytes = STANDARD.decode(b64.trim()).map_err(|_| user("error.file_bad"))?;
    if bytes.len() > BYTES {
        return Err(user("error.file_big"));
    }
    if bytes.is_empty() {
        return Err(user("error.file_empty"));
    }
    let grid = if matches!(kind.as_str(), "csv" | "tsv") {
        let text = decode(&bytes);
        split(&text, if kind == "tsv" { '\t' } else { separator(&text) })
    } else {
        let bad = |e: calamine::Error| {
            eprintln!("workbook: {e}");
            user("error.file_bad")
        };
        let mut book = open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(bad)?;
        let names: Vec<String> = book.sheets_metadata().iter().filter(|s| s.visible == SheetVisible::Visible).map(|s| s.name.clone()).collect();
        let mut full: Vec<(String, Grid)> = vec![];
        for n in names.into_iter().filter(|n| sheet.is_none_or(|s| s == n)) {
            let grid = tidy(book.worksheet_range(&n).map_err(bad)?.rows().map(|r| r.iter().map(cell).collect()));
            if !grid.is_empty() {
                full.push((n, grid));
            }
        }
        if full.len() > 1 {
            return Ok(File::Sheets(full.into_iter().map(|(n, _)| n).collect()));
        }
        full.pop().map(|(_, g)| g).unwrap_or_default()
    };
    match grid.len() {
        0 => Err(user("error.file_empty")),
        // The titles do not count.
        n if n > ROWS + 1 => Err(user("error.file_rows")),
        _ => Ok(File::Grid(grid)),
    }
}

fn cell(d: &Data) -> String {
    match d {
        Data::Int(n) => n.to_string(),
        // Three decimals would read as thousands.
        Data::Float(f) if f.fract() == 0.0 => format!("{f:.0}"),
        Data::Float(f) => format!("{f:.2}"),
        Data::DateTime(t) if t.is_datetime() && t.as_f64() >= 1.0 => t.as_datetime().map(|x| x.date().to_string()).unwrap_or_default(),
        Data::DateTimeIso(s) => s.clone(),
        Data::String(s) => s.split_whitespace().collect::<Vec<_>>().join(" "),
        Data::Bool(true) => "true".into(),
        _ => String::new(),
    }
}

fn tidy(rows: impl Iterator<Item = Vec<String>>) -> Grid {
    let mut grid: Grid = rows.map(|r| r.into_iter().take(WIDE).map(|c| c.trim().to_string()).collect::<Vec<_>>()).filter(|r| r.iter().any(|c| !c.is_empty())).collect();
    let width = grid.iter().map(|r| r.iter().rposition(|c| !c.is_empty()).map_or(0, |n| n + 1)).max().unwrap_or(0);
    grid.iter_mut().for_each(|r| r.resize(width, String::new()));
    grid
}

/// UTF-8, EUC-KR, Shift_JIS, GB18030, in this order. Many bytes are allowed in all of the last three, so each has to look like its own language too.
pub fn decode(bytes: &[u8]) -> String {
    if let Some((enc, skip)) = Encoding::for_bom(bytes) {
        return enc.decode_without_bom_handling(&bytes[skip..]).0.into_owned();
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    let korean = |_: &str| {
        let (mut usual, mut odd, mut i) = (0, 0, 0);
        while i + 1 < bytes.len() {
            if bytes[i] < 0x80 {
                i += 1;
                continue;
            }
            match (bytes[i], bytes[i + 1]) {
                (0xb0..=0xc8, 0xa1..) => usual += 1,
                (0xa1..=0xac, 0xa1..) => {}
                _ => odd += 1,
            }
            i += 2;
        }
        usual > 0 && odd * 10 <= usual
    };
    // Chinese read as Shift_JIS turns into narrow katakana.
    let japanese = |s: &str| {
        let narrow = s.chars().filter(|c| ('\u{ff61}'..='\u{ff9f}').contains(c)).count();
        narrow * 3 < s.chars().filter(|c| *c as u32 > 0x7f).count()
    };
    type Try<'a> = (&'static Encoding, &'a dyn Fn(&str) -> bool);
    let tries: [Try; 3] = [(EUC_KR, &korean), (SHIFT_JIS, &japanese), (GB18030, &|_| true)];
    let whole: Vec<(String, bool)> = tries.iter().filter_map(|(e, like)| e.decode_without_bom_handling_and_without_replacement(bytes).map(|s| (s.to_string(), like(&s)))).collect();
    let best = whole.iter().find(|(_, like)| *like).or(whole.first());
    best.map_or_else(|| String::from_utf8_lossy(bytes).into_owned(), |(s, _)| s.clone())
}

fn separator(text: &str) -> char {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).take(20).collect();
    let on = |c: char| lines.iter().filter(|l| l.contains(c)).count() * 100 + lines.iter().map(|l| l.matches(c).count()).sum::<usize>().min(99);
    // Where a comma marks the decimals, files are split by semicolons.
    if on('\t') > on(',') && on('\t') >= on(';') { '\t' } else if on(';') >= 100 * lines.len() { ';' } else { ',' }
}

fn split(text: &str, by: char) -> Grid {
    let mut r = csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(by as u8).from_reader(text.as_bytes());
    tidy(r.records().filter_map(Result::ok).map(|r| r.iter().map(|c| c.split_whitespace().collect::<Vec<_>>().join(" ")).collect()))
}

/// Pasted cells: tabs in nearly every line, or commas under titles that are known.
pub fn pasted(text: &str) -> Option<Grid> {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.len() < 2 {
        return None;
    }
    if lines.iter().filter(|l| l.contains('\t')).count() * 5 >= lines.len() * 4 {
        return Some(split(text, '\t')).filter(|g| g[0].len() > 1);
    }
    let by = separator(text);
    Some(split(text, by)).filter(|g| g.first().is_some_and(|r| r.len() > 2) && titles(g, &[]).is_some_and(|(_, c)| c.at.len() > 1))
}

/// Letters only, small, without what stands in brackets: `금액 (원)` is `금액`.
pub fn bare(s: &str) -> String {
    let (mut out, mut deep) = (String::new(), 0);
    for c in s.chars() {
        match c {
            '(' | '（' | '[' => deep += 1,
            ')' | '）' | ']' => deep = (deep - 1).max(0),
            _ if deep == 0 && c.is_alphanumeric() => out.extend(c.to_lowercase()),
            _ => {}
        }
    }
    out
}

/// What each column is. `levels` are the columns of a tree of items, `funds` the columns that each hold one fund.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cols {
    pub at: BTreeMap<&'static str, usize>,
    pub levels: Vec<usize>,
    pub funds: Vec<usize>,
}

impl Cols {
    pub fn cell<'a>(&self, row: &'a [String], field: &str) -> &'a str {
        self.at.get(field).and_then(|&i| row.get(i)).map_or("", String::as_str)
    }

    /// Enough to read amounts.
    pub fn enough(&self) -> bool {
        self.at.contains_key("amount") || !self.funds.is_empty() || (self.at.contains_key("before") && self.at.contains_key("after"))
    }

    pub fn from_person(v: &Value) -> Self {
        let at = FIELDS.iter().filter_map(|(f, _)| Some((*f, v[*f].as_u64()? as usize))).collect();
        Cols { at, ..Cols::default() }
    }

    /// The columns the person can pick.
    pub fn guess(&self) -> Value {
        let open = self.at.iter().filter(|(f, _)| !matches!(**f, "before" | "after"));
        Value::Object(open.map(|(f, i)| (f.to_string(), json!(i))).collect::<Map<_, _>>())
    }
}

/// The titles of each column in the seven languages, the surest first. Written the way `bare` leaves them.
pub const FIELDS: [(&str, &str); 11] = [
    ("day", "날짜 일자 거래일자 거래일시 거래일 이용일자 이용일 승인일자 승인일시 승인일 사용일자 사용일 지출일자 지출일 결제일 발주일자 발주일 주문일 전표일자 date transactiondate orderdate postingdate 日付 取引日 利用日 年月日 支払日 発注日 注文日 日期 交易日期 付款日期 支出日期 采购日期 下单日期 fecha fechadeoperación fechaoperación dateopération datedopération data datadacompra datadopedido"),
    ("amount", "지출금액 지출액 이용금액 사용금액 승인금액 결제금액 출금금액 출금액 출금 발주금액 예산금액 예산액 본예산 증감액 증감 변경액 조정액 변경금액 합계금액 금액 예산 amount debit withdrawal spent budget change 支出金額 支出額 出金額 出金 利用金額 支払金額 発注金額 予算額 増減額 増減 金額 予算 支出金额 付款金额 预算金额 采购金额 调整金额 增减额 增减 金额 支出 预算 importe monto cargo presupuesto variación montant débit budgété variation valor débito orçamento variação 공급가액 총액 합계 total 合計 合计"),
    ("vendor", "거래처명 거래처 가맹점명 가맹점 상호명 상호 업체명 업체 공급업체 공급처 이용처 사용처 받는분 받는사람 수취인 vendor supplier payee merchant store 取引先 支払先 仕入先 発注先 利用店名 利用店 利用先 店名 業者 供应商 商户名称 商户 收款人 收款方 对方户名 往来单位 proveedor comercio beneficiario fournisseur commerçant bénéficiaire fornecedor estabelecimento favorecido beneficiário"),
    ("what", "적요 내용 사용내역 지출내역 내역 품목 품명 상품명 용도 description details memo item purpose 摘要 内容 品目 品名 用途 说明 concepto descripción detalle libellé objet désignation descrição histórico 메모 비고 note 備考 备注"),
    ("account", "비목 예산과목 계정과목 예산항목 지출항목 계정 과목 세목 목 항목 budgetitem lineitem account category 費目 予算科目 勘定科目 科目 項目 预算科目 会计科目 支出科目 费用项目 partida cuenta categoría rubro postebudgétaire poste compte catégorie rubrica conta categoria"),
    ("fund", "재원 재원명 재원구분 자금원 fundingsource fundsource fund source 財源 資金源 资金来源 经费来源 fondo fuentedefinanciación fuente fonds sourcedefinancement financement fontederecursos fonte recurso"),
    ("project", "사업명 사업 세부사업 프로젝트 projectname project program programme 事業名 事業 プロジェクト 项目名称 项目 proyecto programa projet projeto"),
    ("no", "발주번호 주문번호 문서번호 전표번호 승인번호 증빙번호 번호 orderno ordernumber ponumber reference number no 発注番号 注文番号 番号 采购单号 订单号 单号 编号 númerodepedido númerodeorden numéro numérodecommande número referencia référence"),
    ("refund", "환급 환불 취소여부 취소구분 취소 승인구분 refund canceled cancelled 返金 取消 キャンセル 退款 reembolso devolución anulación remboursement annulation estorno"),
    ("before", "변경전 기정예산액 기정예산 기정액 당초예산 당초 before originalbudget currentbudget 変更前 補正前 当初予算 变更前 调整前 原预算 antes avant"),
    ("after", "변경후 변경예산 경정예산액 경정예산 경정액 after revisedbudget newbudget 変更後 補正後 变更后 调整后 después après depois"),
];
const LEVELS: [&str; 11] = ["관", "항", "목", "세목", "대분류", "중분류", "소분류", "款", "項", "目", "節"];
/// Columns that look like an amount to pay and are not.
const NOT: [&str; 17] = ["잔액", "입금", "누계", "집행률", "부가세", "세액", "단가", "balance", "deposit", "credit", "残高", "入金", "余额", "收入", "saldo", "solde", "crédit"];

/// The row of titles among the first rows and what they say. `funds` are the names of the funds there are.
pub fn titles(grid: &Grid, funds: &[String]) -> Option<(usize, Cols)> {
    let funds: Vec<String> = funds.iter().map(|f| bare(f)).collect();
    let read = |row: &Vec<String>| {
        let heads: Vec<String> = row.iter().map(|c| if amounts::read(c).is_some() { String::new() } else { bare(c) }).collect();
        let mut cols = Cols::default();
        let mut taken = vec![false; heads.len()];
        let level: Vec<usize> = (0..heads.len()).filter(|&i| LEVELS.contains(&heads[i].as_str())).collect();
        if level.len() > 1 {
            level.iter().for_each(|&i| taken[i] = true);
            cols.levels = level;
        }
        for (i, h) in heads.iter().enumerate().filter(|(_, h)| !h.is_empty()) {
            if funds.iter().any(|f| f == h || (h.chars().count() > 2 && f.starts_with(h.as_str()))) {
                cols.funds.push(i);
                taken[i] = true;
            }
        }
        // Whole titles first, then titles that hold a known one.
        for whole in [true, false] {
            for (field, words) in FIELDS {
                if cols.at.contains_key(field) || (field == "account" && !cols.levels.is_empty()) {
                    continue;
                }
                let fits = |w: &str, h: &str| if whole { h == w } else { w.chars().count() > if w.is_ascii() { 4 } else { 1 } && h.contains(w) && h.chars().count() <= w.chars().count() * 3 };
                let hit = words.split(' ').find_map(|w| (0..heads.len()).find(|&i| !taken[i] && fits(w, &heads[i]) && !NOT.iter().any(|n| heads[i].contains(n))));
                if let Some(i) = hit {
                    cols.at.insert(field, i);
                    taken[i] = true;
                }
            }
        }
        cols
    };
    let score = |c: &Cols| c.at.len() + c.levels.len() + c.funds.len();
    let all = grid.iter().take(20).enumerate().map(|(i, r)| (i, read(r))).filter(|(_, c)| c.enough() && score(c) > 1);
    all.max_by_key(|(i, c)| (score(c), usize::MAX - i))
}

/// A row that adds up others.
pub fn is_sum(text: &str) -> bool {
    const SUMS: &str = "합계 총계 소계 총합계 누계 계 total subtotal grandtotal sum 合計 小計 総計 計 合计 小计 总计 suma totalgeneral soustotal totalgénéral totalgeral";
    let b = bare(text);
    !b.is_empty() && SUMS.split(' ').any(|w| w == b)
}
