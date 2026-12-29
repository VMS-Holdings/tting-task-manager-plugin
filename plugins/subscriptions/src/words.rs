//! The words statements and mails use, in every language of the app. Statements mix languages, so all of them are tried at once.
//! Patterns are in lower case without accents. `#` is a number of one or two digits, a last `*` takes the rest of the word,
//! and a space may be missing next to `#`, `/` and in languages that write without spaces.
use crate::cycle::Unit::{self, Day, Month, Week, Year};
use std::ops::Range;

pub const TOTAL: &[&str] = &[
    "합계", "누적", "총액", "총 결제", "총 이용", "잔액", "소계", //
    "total", "totals", "subtotal", "balance", //
    "合計", "累計", "総額", "残高", "小計", //
    "合计", "累计", "总计", "总额", "余额", "小计", "共计", //
    "suma", "saldo", "acumulado", "somme", "solde", "cumul", "soma",
];

/// Money that came back, or a notice that it is over.
pub const GONE: &[&str] = &[
    "환불", "승인 취소", "결제 취소", "취소 완료", "취소됐", "취소되었", "해지 완료", "해지가 완료", "해지했", "해지됐", "해지되었", "해지 처리", //
    "refund", "refunded", "cancelled", "canceled", "cancellation", "reversal", //
    "返金", "取消", "キャンセル済", "解約済", "解約が完了", "解約しました", "解約されました", //
    "退款", "已取消", "已退订", "取消成功", "撤销", //
    "reembolso", "reembolsado", "devolucion", "cancelada", "cancelado", "remboursement", "rembourse", "resilie", "annule", "annulee", "estorno", "estornado",
];

/// Paid in parts: a number of months next to it is not how often it comes round.
pub const PARTS: &[&str] = &["할부", "installment*", "instalment*", "分割", "分期", "a plazos", "en # fois", "parcelado", "parcela*"];

/// The words of a payment that comes round by itself.
pub const REGULAR: &[&str] = &[
    "구독", "정기 결제", "정기 이용", "자동 결제", "자동 갱신", "자동 이체", "멤버십", "이용권", "렌탈", "정기권", //
    "subscription", "subscriptions", "membership", "recurring", "auto renew*", "autorenew*", "automatically renew*", "renews automatically", "autopay", "auto pay", "automatic payment", "rental", //
    "サブスク", "定期購読", "定期支払", "定期決済", "自動更新", "自動決済", "自動引き落とし", "自動引落", "継続課金", "会費", "会員", "利用券", "レンタル", //
    "订阅", "会员", "自动续费", "自动续订", "自动扣费", "自动扣款", "定期扣款", "租赁", //
    "suscripcion", "membresia", "renovacion automatica", "se renueva", "se renovara", "pago automatico", "cobro automatico", "domiciliacion", "domiciliado", "recurrente", "alquiler", //
    "abonnement", "adhesion", "renouvellement automatique", "renouvele automatiquement", "se renouvelle", "prelevement", "paiement automatique", "recurrent", "contrat de location", //
    "assinatura", "renovacao automatica", "sera renovad*", "pagamento automatico", "cobranca automatica", "debito automatico", "recorrente", "aluguel",
];

/// Said of a free trial and hardly of anything else.
pub const FREE: &[&str] = &[
    "무료 체험", "체험 기간", "체험판", "무료 이용 기간", "무료 이용", "free trial", "trial", "free for", "無料体験", "無料トライアル", "無料期間", "お試し", "免费试用", "试用期", "试用", //
    "prueba gratis", "prueba gratuita", "periodo de prueba", "essai gratuit", "periode d'essai", "teste gratis", "teste gratuito", "periodo de teste", "avaliacao gratuita",
];
pub const TRIAL: &[&str] = &["체험", "トライアル", "体験", "essai"];

/// It stops by itself on the day that is written.
pub const ENDS: &[&str] = &[
    "만료", "종료", "자동 갱신 안", "자동 갱신 해제", "자동 갱신 꺼", "자동 갱신되지", "갱신되지 않", "해지 예약", "이용 가능", //
    "expire*", "ends", "will end", "not renew", "won't renew", "auto renew off", "one time", //
    "満了", "終了", "期限切れ", "更新されません", "自動更新オフ", "到期", "不会自动续", "不再续", "已关闭自动续", //
    "vence", "caduca", "finaliza", "no se renovara", "no se renueva", "expira", "prend fin", "se termine", "ne sera pas renouvel*", "termina", "nao sera renovad*", "nao renova",
];

/// A day beside one of these has yet to come.
pub const AHEAD: &[&str] = &[
    "예정", "부터", "까지", "다음 결제", "다음 갱신", "첫 결제", //
    "will be", "will renew", "will start", "will end", "will charge", "will automatically", "you'll be", "next payment", "next billing", "next charge", "next renewal", "upcoming", "scheduled", "due", "starting", "until", "till", "first payment", "first charge", //
    "予定", "次回", "以降", "将于", "将在", "将从", "将自动", "即将", "下次", "下一次", "预计", //
    "proximo pago", "proximo cobro", "proxima renovacion", "se renovara", "se cobrar*", "hasta el", "a partir del", "a partir de", "primer cobro", //
    "prochain paiement", "prochaine echeance", "prochain prelevement", "sera", "seront", "jusqu'au", "a partir du", "des le", "se renouvellera", //
    "proximo pagamento", "proxima cobranca", "proxima renovacao", "serao", "ate o dia", "a partir do", "primeira cobranca",
];
/// The same, when the day comes right after.
pub const AHEAD_BEFORE: &[&str] = &["from", "by", "after", "on or after", "从", "自", "截至", "desde el", "desde", "hasta", "jusqu'a", "ate", "desde o dia"];
/// The same, right after the day.
pub const AHEAD_AFTER: &[&str] = &["から", "まで", "より", "に更新", "起", "开始", "之前", "前"];
/// The same, but statements also use these of a payment made.
pub const AHEAD_WEAK: &[&str] = &["갱신", "체험", "renew*", "trial", "更新", "体験", "お試し", "トライアル", "续费", "续订", "试用", "renov*", "renueva", "prueba", "renouvel*", "essai", "teste"];

pub const TODAY: &[&str] = &["오늘", "today", "本日", "今日", "今天", "hoy", "aujourd'hui", "hoje"];
pub const TOMORROW: &[&str] = &["내일", "tomorrow", "明日", "明天", "manana", "demain", "amanha"];
pub const YESTERDAY: &[&str] = &["어제", "yesterday", "昨日", "昨天", "ayer", "hier", "ontem"];

/// Something is said about a day that the code does not read.
pub const HINT: &[&str] = &[
    "모레", "그저께", "엊그제", "다음 주", "다음 달", "지난주", "지난달", "요일", "말일", "# 일", "# 월", //
    "next week", "next month", "last week", "last month", "ago", "days", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "on the #", //
    "明後日", "来週", "来月", "先週", "先月", "曜日", "月末", "# 日", "# 月", "后天", "下周", "下个月", "上周", "上个月", "星期", "月底", "# 号", "# 天", //
    "pasado manana", "proxima semana", "proximo mes", "semana pasada", "mes pasado", "dias", "lunes", "martes", "miercoles", "jueves", "viernes", "sabado", "domingo", "el dia #", //
    "apres-demain", "semaine prochaine", "mois prochain", "semaine derniere", "mois dernier", "jours", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche", "le #", //
    "depois de amanha", "proximo mes", "semana que vem", "mes que vem", "segunda", "terca", "quarta", "quinta", "sexta", "dia #",
];

/// `#` is the day of the month, 31 where there is no `#`.
pub const MONTH_DAY: &[&str] = &[
    "매월 # 일", "매달 # 일", "매월 말일", "매달 말일", //
    "# of each month", "# of every month", "# of the month", "every month on the #", "each month on the #", "monthly on the #", "on day # of each month", "on day # of every month", //
    "毎月 # 日", "毎月末", "每月 # 日", "每月 # 号", "每个月 # 日", "每个月 # 号", "每月底", "每月末", //
    "# de cada mes", "cada mes el dia #", "cada mes el #", "todos los meses el dia #", "todos los meses el #", //
    "# de chaque mois", "# du mois", "chaque mois le #", "tous les mois le #", //
    "todo dia #", "todo mes dia #", "todo mes no dia #", "todos os meses no dia #",
];

/// How often, said outright. `#` is the number of units.
pub const CYCLES: &[(&str, i64, Unit)] = &[
    ("매 # 개월", 0, Month), ("# 개월마다", 0, Month), ("# 달마다", 0, Month), ("# 주마다", 0, Week), ("# 년마다", 0, Year), ("# 일마다", 0, Day),
    ("매월", 1, Month), ("매달", 1, Month), ("월간", 1, Month), ("월 정액", 1, Month), ("월 구독", 1, Month), ("월 이용", 1, Month), ("월 회비", 1, Month), ("월 요금", 1, Month), ("/ 월", 1, Month), ("한 달에", 1, Month),
    ("매주", 1, Week), ("주간 구독", 1, Week), ("주간 이용", 1, Week), ("/ 주", 1, Week), ("격주", 2, Week), ("격월", 2, Month), ("분기마다", 3, Month), ("매 분기", 3, Month), ("분기별", 3, Month), ("반기마다", 6, Month), ("반기별", 6, Month),
    ("매년", 1, Year), ("해마다", 1, Year), ("연간", 1, Year), ("년간", 1, Year), ("연 구독", 1, Year), ("연 이용", 1, Year), ("연 회비", 1, Year), ("연 정액", 1, Year), ("/ 년", 1, Year), ("/ 연", 1, Year), ("일 년에", 1, Year), ("매일 결제", 1, Day),
    ("every # months", 0, Month), ("every # weeks", 0, Week), ("every # years", 0, Year), ("every # days", 0, Day),
    ("monthly", 1, Month), ("per month", 1, Month), ("a month", 1, Month), ("each month", 1, Month), ("every month", 1, Month), ("/ month", 1, Month), ("/ mo", 1, Month), ("/ mth", 1, Month), ("every other month", 2, Month), ("every two months", 2, Month),
    ("weekly", 1, Week), ("per week", 1, Week), ("a week", 1, Week), ("each week", 1, Week), ("every week", 1, Week), ("/ week", 1, Week), ("/ wk", 1, Week), ("biweekly", 2, Week), ("bi weekly", 2, Week), ("fortnightly", 2, Week), ("every two weeks", 2, Week), ("every other week", 2, Week),
    ("quarterly", 3, Month), ("every quarter", 3, Month), ("per quarter", 3, Month), ("every three months", 3, Month), ("semi annual*", 6, Month), ("semiannual*", 6, Month), ("every six months", 6, Month),
    ("yearly", 1, Year), ("annual", 1, Year), ("annually", 1, Year), ("per year", 1, Year), ("a year", 1, Year), ("each year", 1, Year), ("every year", 1, Year), ("/ year", 1, Year), ("/ yr", 1, Year), ("per day", 1, Day), ("every day", 1, Day), ("/ day", 1, Day),
    ("# か月ごと", 0, Month), ("# ヶ月ごと", 0, Month), ("# カ月ごと", 0, Month), ("# ケ月ごと", 0, Month), ("# 週間ごと", 0, Week), ("# 週ごと", 0, Week), ("# 年ごと", 0, Year), ("# 日ごと", 0, Day),
    ("毎月", 1, Month), ("月額", 1, Month), ("月々", 1, Month), ("月払い", 1, Month), ("月会費", 1, Month), ("/ 月", 1, Month), ("隔月", 2, Month), ("四半期", 3, Month), ("半年ごと", 6, Month), ("毎週", 1, Week), ("週額", 1, Week), ("/ 週", 1, Week), ("隔週", 2, Week),
    ("毎年", 1, Year), ("年額", 1, Year), ("年間", 1, Year), ("年会費", 1, Year), ("年払い", 1, Year), ("/ 年", 1, Year), ("毎日", 1, Day),
    ("每 # 个月", 0, Month), ("每 # 周", 0, Week), ("每 # 年", 0, Year), ("每 # 天", 0, Day), ("每月", 1, Month), ("每个月", 1, Month), ("月费", 1, Month), ("月付", 1, Month), ("包月", 1, Month), ("月度", 1, Month), ("每两个月", 2, Month), ("每季度", 3, Month), ("季费", 3, Month), ("季付", 3, Month), ("包季", 3, Month), ("每半年", 6, Month),
    ("每周", 1, Week), ("每星期", 1, Week), ("/ 周", 1, Week), ("每两周", 2, Week), ("每年", 1, Year), ("年费", 1, Year), ("年付", 1, Year), ("包年", 1, Year), ("年度", 1, Year), ("每天", 1, Day), ("每日", 1, Day),
    ("cada # meses", 0, Month), ("cada # semanas", 0, Week), ("cada # anos", 0, Year), ("cada # dias", 0, Day), ("mensual", 1, Month), ("mensuales", 1, Month), ("mensualmente", 1, Month), ("al mes", 1, Month), ("por mes", 1, Month), ("cada mes", 1, Month), ("todos los meses", 1, Month), ("/ mes", 1, Month),
    ("semanal", 1, Week), ("por semana", 1, Week), ("a la semana", 1, Week), ("cada semana", 1, Week), ("/ semana", 1, Week), ("quincenal", 2, Week), ("bimestral", 2, Month), ("trimestral", 3, Month), ("semestral", 6, Month),
    ("anual", 1, Year), ("anuales", 1, Year), ("anualmente", 1, Year), ("al ano", 1, Year), ("por ano", 1, Year), ("cada ano", 1, Year), ("todos los anos", 1, Year), ("/ ano", 1, Year), ("al dia", 1, Day), ("cada dia", 1, Day),
    ("tous les # mois", 0, Month), ("toutes les # semaines", 0, Week), ("tous les # ans", 0, Year), ("tous les # jours", 0, Day), ("mensuel", 1, Month), ("mensuelle", 1, Month), ("mensuels", 1, Month), ("mensuellement", 1, Month), ("par mois", 1, Month), ("chaque mois", 1, Month), ("tous les mois", 1, Month), ("/ mois", 1, Month),
    ("hebdomadaire", 1, Week), ("par semaine", 1, Week), ("chaque semaine", 1, Week), ("/ semaine", 1, Week), ("trimestriel", 3, Month), ("trimestrielle", 3, Month), ("semestriel", 6, Month), ("semestrielle", 6, Month),
    ("annuel", 1, Year), ("annuelle", 1, Year), ("annuellement", 1, Year), ("par an", 1, Year), ("chaque annee", 1, Year), ("tous les ans", 1, Year), ("/ an", 1, Year), ("par jour", 1, Day),
    ("a cada # meses", 0, Month), ("a cada # semanas", 0, Week), ("a cada # anos", 0, Year), ("a cada # dias", 0, Day), ("mensal", 1, Month), ("mensais", 1, Month), ("mensalmente", 1, Month), ("mensalidade", 1, Month), ("ao mes", 1, Month), ("todo mes", 1, Month), ("todos os meses", 1, Month), ("quinzenal", 2, Week),
    ("anuidade", 1, Year), ("anuais", 1, Year), ("ao ano", 1, Year), ("todo ano", 1, Year), ("todos os anos", 1, Year), ("por dia", 1, Day),
];

/// How often only when an amount follows: `월 14,900원`.
pub const CYCLE_BEFORE: &[(&str, i64, Unit)] = &[("월", 1, Month), ("연", 1, Year), ("년", 1, Year), ("주", 1, Week), ("月", 1, Month), ("年", 1, Year), ("週", 1, Week), ("周", 1, Week)];

/// A length of time. It says how often unless something else is meant by it (`LENGTH_NOT`).
pub const LENGTHS: &[(&str, i64, Unit)] = &[
    ("# 개월", 0, Month), ("# 달", 0, Month), ("# 주", 0, Week), ("# 년", 0, Year), ("한 달", 1, Month), ("두 달", 2, Month), ("세 달", 3, Month), ("석 달", 3, Month), ("반년", 6, Month), ("일 년", 1, Year),
    ("# month", 0, Month), ("# months", 0, Month), ("# mo", 0, Month), ("# week", 0, Week), ("# weeks", 0, Week), ("# year", 0, Year), ("# years", 0, Year), ("one month", 1, Month), ("one year", 1, Year),
    ("# か月", 0, Month), ("# ヶ月", 0, Month), ("# カ月", 0, Month), ("# ケ月", 0, Month), ("# 週間", 0, Week), ("# 年", 0, Year), ("半年", 6, Month), ("# 个月", 0, Month), ("# 周", 0, Week), ("一年", 1, Year), ("一个月", 1, Month),
    ("# mes", 0, Month), ("# meses", 0, Month), ("# semana", 0, Week), ("# semanas", 0, Week), ("# ano", 0, Year), ("# anos", 0, Year), ("un mes", 1, Month), ("un ano", 1, Year), //
    ("# mois", 0, Month), ("# semaine", 0, Week), ("# semaines", 0, Week), ("# an", 0, Year), ("# ans", 0, Year), ("un mois", 1, Month), ("un an", 1, Year), ("um mes", 1, Month), ("um ano", 1, Year),
];
/// Right after a length of time: it is not how often.
pub const LENGTH_NOT: &[&str] = &[
    "년", "차", "째", "전", "뒤", "후", "동안", "이내", "안에", "무료", "할부", "약정", "연속", "free", "trial", "ago", "later", "left", "installment*", "instalment*", "contract", "old", "目", "前", "後", "后", "無料", "免费", "分割", "分期", "gratis", "gratuit*", "despues", "apres", "depois",
];

/// Ends a name when it is read off a line by the simple rules, together with days, amounts and the words above.
pub const NOT_NAME: &[&str] = &[
    "web발신", "결제", "승인", "출금", "입금", "일시불", "할부", "해외", "국내", "무료", "체험", "이용료", "이용", "영수증", "안내", "이번 달", "갱신", "환불", "취소", "해지", "그 뒤", "그 후", "이후", "예정", "부터", "까지", "다음", "시작", "요금은", "종료", "만료", //
    "payment", "payments", "purchase", "receipt", "invoice", "billing", "billed", "charge", "charged", "plan", "free", "trial", "renews", "renewal", "renewed", "renew", "will", "then", "until", "direct debit", "thank you", "this month", "has started", "started", "starts", "ends", "approved", "pending", //
    "支払い", "支払", "お支払い", "決済", "請求", "無料", "体験", "トライアル", "更新", "領収書", "その後", "以降", "開始", "が始まり", "プラン", "予定", "一括", "引き落とし", //
    "支付", "付款", "扣款", "扣费", "免费", "试用", "续费", "续订", "收据", "账单", "套餐", "之后", "已开始", "已开通", "将于", "消费", //
    "pago", "pagos", "cobro", "compra", "recibo", "factura", "gratis", "gratuita", "gratuito", "prueba", "ha empezado", "ha comenzado", "empezo", "se cobrar*", "se renov*", "despues", "renovacion", "tarjeta", //
    "paiement", "paiements", "achat", "recu", "facture", "gratuit", "gratuite", "essai", "a commence", "commence", "sera", "seront", "ensuite", "puis", "renouvellement", "carte", //
    "pagamento", "pagamentos", "cobranca", "fatura", "teste", "comecou", "sera", "serao", "depois", "renovacao", "cartao", "compra", "plano",
];
/// Taken off both ends of a name.
pub const FILL: &[&str] = &[
    "그", "뒤", "후", "내", "나의", "고객님", "님", "주식회사", //
    "your", "you", "have", "has", "had", "a", "an", "of", "for", "to", "from", "with", "on", "at", "in", "is", "was", "are", "and", "by", "after", "that", "it", "our", "hi", "dear", "now", "its", //
    "の", "を", "が", "は", "に", "で", "と", "から", "まで", "ご", "お", "您的", "您", "的", "从", "起", "已", "将", "于", "在", "自", "为", //
    "tu", "su", "la", "el", "los", "las", "de", "del", "en", "y", "por", "con", "se", "has", "ha", "empezado", "empezaste", "iniciado", "un", "una", "al", "desde", "hasta", //
    "votre", "ton", "ta", "le", "les", "du", "des", "et", "pour", "au", "aux", "avec", "vous", "avez", "commence", "une", "a partir du", "jusqu'au", "chez", //
    "sua", "seu", "o", "os", "as", "da", "do", "das", "dos", "em", "e", "com", "voce", "iniciou", "um", "uma", "ate", "no", "na", "a partir de",
];

pub const NAME_COLUMN: &[&str] = &[
    "가맹점", "이용처", "사용처", "상호", "거래처", "적요", "이용 내역", "내역", "내용", "merchant", "payee", "description", "details", "name", "store", "利用店", "加盟店", "店名", "摘要", "内容", "商户", "商家", "交易对方", "商品", //
    "comercio", "concepto", "descripcion", "commerce", "marchand", "libelle", "estabelecimento", "descricao", "historico", "lancamento",
];
pub const AMOUNT_COLUMN: &[&str] = &[
    "이용 금액", "결제 금액", "승인 금액", "출금", "금액", "debit", "withdrawal", "amount", "price", "charge", "利用金額", "支払金額", "出金", "金額", "支出", "金额", "importe", "cargo", "monto", "montant", "valor",
];
pub const DATE_COLUMN: &[&str] = &["날짜", "일자", "일시", "이용일", "결제일", "date", "日付", "利用日", "日期", "时间", "fecha", "data"];

pub fn months(lang: &str) -> &'static [&'static [&'static str]; 12] {
    match lang {
        "es" => &[&["enero", "ene"], &["febrero", "feb"], &["marzo", "mar"], &["abril", "abr"], &["mayo", "may"], &["junio", "jun"], &["julio", "jul"], &["agosto", "ago"], &["septiembre", "setiembre", "sept", "sep"], &["octubre", "oct"], &["noviembre", "nov"], &["diciembre", "dic"]],
        "fr" => &[&["janvier", "janv", "jan"], &["fevrier", "fevr", "fev"], &["mars"], &["avril", "avr"], &["mai"], &["juin"], &["juillet", "juil"], &["aout"], &["septembre", "sept"], &["octobre", "oct"], &["novembre", "nov"], &["decembre", "dec"]],
        "pt-BR" => &[&["janeiro", "jan"], &["fevereiro", "fev"], &["marco", "mar"], &["abril", "abr"], &["maio", "mai"], &["junho", "jun"], &["julho", "jul"], &["agosto", "ago"], &["setembro", "set"], &["outubro", "out"], &["novembro", "nov"], &["dezembro", "dez"]],
        _ => &[&["january", "jan"], &["february", "feb"], &["march", "mar"], &["april", "apr"], &["may"], &["june", "jun"], &["july", "jul"], &["august", "aug"], &["september", "sept", "sep"], &["october", "oct"], &["november", "nov"], &["december", "dec"]],
    }
}

fn plain(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        '’' => '\'',
        c => c,
    }
}

/// The text the patterns are held against, letter for letter.
pub fn low(c: &[char]) -> Vec<char> {
    c.iter().map(|x| plain(x.to_lowercase().next().unwrap_or(*x))).collect()
}

/// A letter of a language that writes with spaces between words.
pub fn latin(c: char) -> bool {
    c.is_alphabetic() && (c as u32) < 0x250
}

pub fn hangul(c: char) -> bool {
    ('가'..='힣').contains(&c)
}

/// The pattern at `i`: where it ends, and the number in it.
pub fn at(low: &[char], i: usize, pattern: &str) -> Option<(usize, Option<u32>)> {
    let digit = |j: usize| low.get(j).is_some_and(char::is_ascii_digit);
    let first = pattern.chars().next()?;
    if first != '#' && low.get(i) != Some(&first) {
        return None;
    }
    let before = i.checked_sub(1).map(|b| low[b]);
    if first == '#' && (before.is_some_and(|b| b.is_ascii_digit()) || (i > 1 && digit(i - 2) && before.is_some_and(|b| ".,/-:".contains(b)))) {
        return None;
    }
    if latin(first) && before.is_some_and(latin) {
        return None;
    }
    if "월연년주月年週周".contains(first) && before.is_some_and(|b| b.is_ascii_digit() || hangul(b)) {
        return None;
    }
    if "월연년주月年週周".contains(pattern) && before.is_some_and(char::is_alphabetic) {
        return None;
    }
    let (mut j, mut number, mut last, mut open) = (i, None, ' ', false);
    let mut pattern = pattern.chars().peekable();
    while let Some(p) = pattern.next() {
        match p {
            '#' => {
                let len = low[j.min(low.len())..].iter().take_while(|x| x.is_ascii_digit()).count();
                if !(1..=2).contains(&len) {
                    return None;
                }
                number = Some(low[j..j + len].iter().collect::<String>().parse().ok()?);
                j += len;
                if [".", ","].iter().any(|s| low.get(j).is_some_and(|x| s.contains(*x))) && digit(j + 1) {
                    return None;
                }
                let tail: String = low[j..].iter().take_while(|x| latin(**x) || "ºª°".contains(**x)).collect();
                if ["st", "nd", "rd", "th", "er", "º", "ª", "°"].contains(&tail.as_str()) {
                    j += tail.chars().count();
                }
            }
            ' ' => {
                let from = j;
                while low.get(j).is_some_and(|x| x.is_whitespace() || *x == '-') {
                    j += 1;
                }
                let next = pattern.peek().copied().unwrap_or(' ');
                if j == from && latin(last) && (latin(next) || next == '#') {
                    return None;
                }
            }
            '*' => open = true,
            _ => {
                if low.get(j) != Some(&p) {
                    return None;
                }
                j += 1;
            }
        }
        last = p;
    }
    if open {
        while low.get(j).is_some_and(|x| latin(*x)) {
            j += 1;
        }
    } else if latin(last) && low.get(j).is_some_and(|x| latin(*x)) {
        return None;
    }
    Some((j, number))
}

pub fn all(low: &[char], patterns: &[&str]) -> Vec<(Range<usize>, Option<u32>)> {
    let mut out: Vec<(Range<usize>, Option<u32>)> = vec![];
    for i in 0..low.len() {
        out.extend(patterns.iter().filter_map(|p| at(low, i, p)).max_by_key(|f| f.0).map(|(end, n)| (i..end, n)));
    }
    out
}

pub fn has(low: &[char], patterns: &[&str]) -> bool {
    (0..low.len()).any(|i| patterns.iter().any(|p| at(low, i, p).is_some()))
}

/// Where it says how often, and how often.
pub type Often = (Range<usize>, i64, Unit);

/// Every place that says how often, the longest at each.
pub fn cycles(low: &[char], table: &[(&str, i64, Unit)]) -> Vec<Often> {
    let mut out: Vec<Often> = vec![];
    for i in 0..low.len() {
        let best = table.iter().filter_map(|(p, every, unit)| at(low, i, p).map(|(end, n)| (end, n.map_or(*every, i64::from), *unit))).max_by_key(|f| f.0);
        if let Some((end, every, unit)) = best.filter(|b| (1..=99).contains(&b.1) && out.last().is_none_or(|o| o.0.end < b.0)) {
            out.push((i..end, every, unit));
        }
    }
    out
}
