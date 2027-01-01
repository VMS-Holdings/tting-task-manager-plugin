//! What the columns of a statement are called, for when the model does not answer.

pub const FIELDS: [&str; 18] = [
    "day",
    "time",
    "datetime",
    "shop",
    "issuer",
    "number",
    "approval",
    "amount",
    "currency",
    "supply",
    "vat",
    "status",
    "kind",
    "abroad",
    "biz_number",
    "tax_type",
    "trade",
    "refund",
];

/// The more special word comes first: `approval amount` is an amount and `approval number` is not.
const WORDS: &[(&str, &[&str])] = &[
    (
        "datetime",
        &[
            "승인일시",
            "이용일시",
            "사용일시",
            "거래일시",
            "결제일시",
            "transactiondatetime",
            "datetime",
            "date/time",
            "利用日時",
            "取引日時",
            "交易日期时间",
            "fechayhora",
            "dateetheure",
            "dataehora",
        ],
    ),
    (
        "biz_number",
        &[
            "사업자번호",
            "사업자등록번호",
            "businessnumber",
            "taxid",
            "登録番号",
            "统一社会信用代码",
            "税号",
            "cnpj",
            "siret",
            "nif",
        ],
    ),
    (
        "tax_type",
        &["과세유형", "과세구분", "taxtype", "課税区分", "纳税人类型"],
    ),
    (
        "refund",
        &[
            "취소금액",
            "환불금액",
            "refundamount",
            "canceledamount",
            "cancelledamount",
            "取消金額",
            "返金額",
            "退款金额",
            "importedevuelto",
            "montantremboursé",
            "valorestornado",
        ],
    ),
    (
        "supply",
        &[
            "공급금액",
            "공급가액",
            "공급가",
            "netamount",
            "subtotal",
            "税抜金額",
            "不含税金额",
            "baseimponible",
            "montantht",
            "valorlíquido",
            "valorliquido",
        ],
    ),
    (
        "vat",
        &[
            "부가세",
            "부가가치세",
            "세액",
            "vat",
            "salestax",
            "消費税",
            "税额",
            "iva",
            "tva",
            "imposto",
        ],
    ),
    (
        "approval",
        &[
            "승인번호",
            "approvalnumber",
            "approvalcode",
            "authorizationcode",
            "authcode",
            "承認番号",
            "授权码",
            "授权号",
            "autorización",
            "autorizacion",
            "autorisation",
            "autorização",
            "autorizacao",
        ],
    ),
    (
        "number",
        &[
            "카드번호",
            "이용카드",
            "cardnumber",
            "cardno",
            "カード番号",
            "卡号",
            "numerodetarjeta",
            "númerodetarjeta",
            "numérodecarte",
            "númerodocartão",
            "numerodocartao",
        ],
    ),
    (
        "time",
        &[
            "승인시각",
            "승인시간",
            "이용시간",
            "거래시간",
            "사용시간",
            "시각",
            "시간",
            "time",
            "時刻",
            "时间",
            "hora",
            "heure",
        ],
    ),
    (
        "day",
        &[
            "승인일자",
            "승인일",
            "이용일자",
            "이용일",
            "사용일자",
            "사용일",
            "거래일자",
            "거래일",
            "매출일자",
            "일자",
            "날짜",
            "date",
            "利用日",
            "取引日",
            "日付",
            "交易日期",
            "日期",
            "fecha",
            "data",
        ],
    ),
    (
        "shop",
        &[
            "가맹점명",
            "가맹점",
            "이용처",
            "사용처",
            "이용가맹점",
            "상호",
            "merchant",
            "store",
            "payee",
            "description",
            "利用店名",
            "加盟店",
            "ご利用先",
            "商户",
            "comercio",
            "comerciante",
            "commerçant",
            "marchand",
            "estabelecimento",
        ],
    ),
    (
        "issuer",
        &[
            "카드사",
            "카드명",
            "카드회사",
            "issuer",
            "cardcompany",
            "カード会社",
            "发卡行",
            "emisor",
            "émetteur",
            "emissor",
        ],
    ),
    (
        "status",
        &[
            "승인상태",
            "거래상태",
            "승인구분",
            "취소여부",
            "상태",
            "status",
            "状態",
            "状态",
            "estado",
            "statut",
            "situação",
        ],
    ),
    (
        "kind",
        &[
            "카드종류",
            "카드구분",
            "cardtype",
            "カード種別",
            "卡类型",
            "tipodetarjeta",
            "typedecarte",
            "tipodecartão",
        ],
    ),
    (
        "abroad",
        &[
            "국내외",
            "국내해외",
            "국내/해외",
            "국내·해외",
            "해외여부",
            "domestic",
            "国内海外",
            "境内境外",
        ],
    ),
    (
        "trade",
        &[
            "업종",
            "category",
            "業種",
            "行业",
            "categoría",
            "catégorie",
            "categoria",
        ],
    ),
    (
        "currency",
        &[
            "통화", "currency", "通貨", "币种", "moneda", "devise", "moeda",
        ],
    ),
    (
        "amount",
        &[
            "승인금액",
            "이용금액",
            "사용금액",
            "거래금액",
            "결제금액",
            "매출금액",
            "합계금액",
            "금액",
            "amount",
            "total",
            "利用金額",
            "金額",
            "金额",
            "importe",
            "monto",
            "montant",
            "valor",
        ],
    ),
];

fn plain(head: &str) -> String {
    head.to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace() && !"_()[]*:.".contains(*c))
        .collect()
}

/// Each field goes to one column: one named exactly so before one that only holds the word.
pub fn fields(heads: &[String]) -> Vec<Option<String>> {
    let heads: Vec<String> = heads.iter().map(|h| plain(h)).collect();
    let mut out: Vec<Option<String>> = vec![None; heads.len()];
    for exact in [true, false] {
        for (field, words) in WORDS {
            if out.iter().flatten().any(|f| f == field) {
                continue;
            }
            // In the languages with short words a part of a heading says too little.
            let is = |head: &str, word: &str| {
                head == word || (!exact && word.chars().count() > 2 && head.contains(word))
            };
            let found = words.iter().find_map(|w| {
                heads
                    .iter()
                    .enumerate()
                    .position(|(n, h)| out[n].is_none() && !h.is_empty() && is(h, w))
            });
            if let Some(n) = found {
                out[n] = Some((*field).to_string());
            }
        }
    }
    out
}

/// The row that names the columns: the one among the first with the most known names.
pub fn row(rows: &[Vec<String>]) -> Option<usize> {
    let score = |r: &Vec<String>| fields(r).iter().flatten().count();
    let (best, n) = rows
        .iter()
        .take(20)
        .enumerate()
        .map(|(n, r)| (n, score(r)))
        .max_by_key(|(n, s)| (*s, std::cmp::Reverse(*n)))?;
    if n >= 2 {
        return Some(best);
    }
    // No name is known: the first row with several texts and no number.
    rows.iter().take(20).position(|r| {
        r.iter().filter(|c| !c.is_empty()).count() >= 3
            && r.iter().all(|c| !c.chars().any(|c| c.is_ascii_digit()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(heads: &[&str]) -> Vec<String> {
        fields(&heads.iter().map(ToString::to_string).collect::<Vec<_>>())
            .into_iter()
            .map(Option::unwrap_or_default)
            .collect()
    }

    #[test]
    fn knows_the_usual_headings() {
        assert_eq!(
            of(&[
                "승인일자",
                "승인시각",
                "카드번호",
                "승인번호",
                "가맹점명",
                "승인금액",
                "공급가액",
                "부가세",
                "승인상태",
                "비고"
            ]),
            [
                "day", "time", "number", "approval", "shop", "amount", "supply", "vat", "status",
                ""
            ]
        );
        assert_eq!(
            of(&[
                "거래일시",
                "이용처",
                "이용금액(원)",
                "취소금액",
                "사업자번호"
            ]),
            ["datetime", "shop", "amount", "refund", "biz_number"]
        );
        assert_eq!(
            of(&[
                "Transaction Date",
                "Merchant Name",
                "Amount",
                "Currency",
                "Approval Code"
            ]),
            ["day", "shop", "amount", "currency", "approval"]
        );
        assert_eq!(
            of(&["Fecha", "Comercio", "Importe", "IVA"]),
            ["day", "shop", "amount", "vat"]
        );
        assert_eq!(
            of(&["利用日", "利用店名", "利用金額"]),
            ["day", "shop", "amount"]
        );
        assert_eq!(of(&["", "메모"]), ["", ""]);
    }

    #[test]
    fn finds_the_row_of_headings() {
        let rows: Vec<Vec<String>> = [
            vec!["카드 승인 내역"],
            vec!["조회 기간", "2026-12"],
            vec!["승인일", "가맹점", "금액"],
            vec!["2026-12-30", "한결문구", "1,000"],
        ]
        .iter()
        .map(|r| r.iter().map(ToString::to_string).collect())
        .collect();
        assert_eq!(row(&rows), Some(2));
        assert_eq!(row(&rows[..1]), None);
    }
}
