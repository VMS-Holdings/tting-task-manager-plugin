//! What people call ranks, papers, countries and columns in the seven languages. The locale files add their own names to these.
use crate::rules::RANKS;
use crate::text::Texts;

/// For comparing names: no spaces, no capitals.
pub fn plain(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect()
}

/// For comparing words: letters and digits only.
pub fn bare(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

type Words = &'static [(&'static str, &'static str)];

const RANK: Words = &[
    ("master", "captain|capt|master|선장|船長|船长|capitán|capitaine|commandant|comandante|capitão"),
    (
        "officer1",
        "c/o|chief officer|chief mate|1/o|1st officer|first officer|1항사|일항사|1등항해사|일등항해사|一等航海士|一航士|大副|primer oficial|second capitaine|imediato",
    ),
    (
        "officer2",
        "2/o|2nd officer|second officer|second mate|2nd mate|2항사|이항사|2등항해사|이등항해사|二等航海士|二航士|二副|segundo oficial|deuxième officier",
    ),
    (
        "officer3",
        "3/o|3rd officer|third officer|third mate|3rd mate|3항사|삼항사|3등항해사|삼등항해사|三等航海士|三航士|三副|tercer oficial|troisième officier|terceiro oficial",
    ),
    ("engineer_chief", "c/e|chief engineer|기관장|機関長|轮机长|jefe de máquinas|chef mécanicien|chefe de máquinas"),
    (
        "engineer1",
        "1/e|1st engineer|first engineer|1기사|일기사|1등기관사|일등기관사|一等機関士|大管轮|primer maquinista|second mécanicien|primeiro maquinista",
    ),
    ("engineer2", "2/e|2nd engineer|second engineer|2기사|이기사|2등기관사|이등기관사|二等機関士|二管轮|segundo maquinista|troisième mécanicien"),
    (
        "engineer3",
        "3/e|3rd engineer|third engineer|3기사|삼기사|3등기관사|삼등기관사|三等機関士|三管轮|tercer maquinista|quatrième mécanicien|terceiro maquinista",
    ),
    ("bosun", "bsn|bosun|boatswain|갑판장|甲板長|ボースン|水手长|contramaestre|maître d'équipage|bosco|contramestre"),
    ("ab", "ab|a/b|able seaman|able bodied seaman|갑판수|甲板手|一水|值班水手|marinero preferente|matelot qualifié|marinheiro"),
    ("oiler1", "1/olr|no.1 oiler|no1 oiler|조기장|操機長|ナンバンオイラー|机工长"),
    ("oiler_a", "olr-a|oiler-a|oiler a|조기원|操機員"),
    ("oiler", "olr|oiler|조기수|操機手|机工|engrasador|graisseur|lubrificador"),
    ("cook", "c/ck|chief cook|cook|조리장|조리사|司厨長|厨师|大厨|cocinero|cuisinier|cozinheiro"),
    ("cadet", "d/cdt|deck cadet|cadet|실습항해사|실항사|실습생|実習生|实习生|alumno de cubierta|élève officier|praticante de náutica"),
];

const TYPE: Words = &[
    (
        "seaman_book",
        "선원수첩|seaman's book|seafarer's book|discharge book|seaman's record book|continuous discharge certificate|identification and record book|identity document|seafarer's id|seaman book|seamans book|seafarer's identity document|船員手帳|海员证|船员服务簿|libreta de embarque|livret maritime|livret professionnel maritime|caderneta de inscrição",
    ),
    ("passport", "여권|passport|旅券|パスポート|护照|pasaporte|passeport|passaporte"),
    (
        "medical",
        "신체검사|건강진단서|건강진단|medical certificate|medical examination|medical fitness certificate|medical fitness|medical check|medical check-up|medical exam|medical report|physical examination|health certificate|medical|健康診断|健康証明書|体检|健康证|reconocimiento médico|visite médicale|certificat médical|exame médico|atestado médico",
    ),
    (
        "contract",
        "선원근로계약|근로계약|고용계약|contract of employment|employment contract|employment agreement|agreement of employment|labour contract|labor contract|contract|雇用契約|雇入契約|劳动合同|雇佣合同|contrato de trabajo|contrato|contrat de travail|contrat",
    ),
    ("radio", "통신사면허|gmdss|gmdss goc|gmdss general operator's certificate|gmdss radio operator|general operator's certificate|restricted operator's certificate|radio operator's certificate|radio operator's license|radio operator|無線通信士|无线电|operador de radio|opérateur radio"),
    (
        "license",
        "해기사면허|해기면허|면허|certificate of competency|certificate of competence|competency certificate|officer's license|deck officer license|engineer officer license|marine license|national license|coc|licence|license|海技免状|海技免許|适任证书|título de competencia|brevet|certificado de competência",
    ),
    (
        "safety",
        "기초안전교육|basic safety training|basic safety course|basic safety|proficiency in basic safety training|bst|基本訓練|基礎安全教育|基本安全培训|formación básica en seguridad|formation de base à la sécurité|treinamento básico de segurança|stcw基本訓練",
    ),
    (
        "rights",
        "선원 노동·인권 교육|선원노동인권교육|인권교육|labour and human rights|labor and human rights|labour and human rights training|human rights and labour|human rights training|human rights|人権教育|人权培训|derechos humanos|droits de l'homme|direitos humanos|labor rights training|derechos laborales|droits du travail|direitos trabalhistas",
    ),
    (
        "alcohol",
        "약물·알코올 검사|약물알코올검사|알코올 검사|drug and alcohol test|drug & alcohol test|drug and alcohol|drug & alcohol|drug/alcohol|alcohol and drug test|drug test|alcohol test|drug screening|d&a test|薬物・アルコール検査|药物酒精检测|alcohol y drogas|alcool et drogues|álcool e drogas",
    ),
    ("chemical", "화학물질 검사|화학물질검사|chemical test|chemical testing|chemical substance test|chemical exposure test|chemical blood test|化学物質検査|化学品检测|prueba de sustancias químicas|test chimique|teste químico"),
    ("appointment", "임명장|letter of appointment|appointment letter|appointment order|certificate of appointment|辞令|任命书|nombramiento|lettre de nomination|nomeação"),
];

/// Short names that are also ordinary words, so they count only where the name of a paper stands alone.
const TYPE_ALONE: Words = &[
    ("seaman_book", "sid|sirb|cdc"),
    ("passport", "ppt|national passport|international passport"),
    ("medical", "peme|pre-employment medical examination|eng1"),
    ("contract", "sea"),
    ("radio", "goc|roc|radio"),
    ("license", "competency"),
    ("safety", "basic training"),
    ("alcohol", "d&a"),
    ("appointment", "appointment"),
];

const COUNTRY: Words = &[
    ("KR", "korea|south korea|republic of korea|korean|한국|대한민국|韓国|韩国|corea|corée|coreia"),
    ("PH", "philippines|filipino|filipina|필리핀|フィリピン|菲律宾|filipinas"),
    ("ID", "indonesia|indonesian|인도네시아|インドネシア|印度尼西亚|印尼|indonésie|indonésia"),
    ("MM", "myanmar|burma|burmese|미얀마|ミャンマー|缅甸|birmanie"),
    ("VN", "vietnam|viet nam|vietnamese|베트남|ベトナム|越南|vietnã"),
    ("IN", "india|indian|인도|インド|印度|inde|índia"),
    ("CN", "china|chinese|중국|中国|chine"),
    ("JP", "japan|japanese|일본|日本|japón|japon|japão"),
    ("TW", "taiwan|대만|台湾|taïwan"),
    ("BD", "bangladesh|bangladeshi|방글라데시|バングラデシュ|孟加拉国"),
    ("LK", "sri lanka|sri lankan|스리랑카|スリランカ|斯里兰卡"),
    ("PK", "pakistan|pakistani|파키스탄|パキスタン|巴基斯坦|pakistán|paquistão"),
    ("TH", "thailand|thai|태국|タイ|泰国|tailandia|thaïlande|tailândia"),
    ("MY", "malaysia|malaysian|말레이시아|マレーシア|马来西亚|malasia|malaisie|malásia"),
    ("SG", "singapore|싱가포르|シンガポール|新加坡|singapur|singapour|singapura"),
    ("KH", "cambodia|캄보디아|カンボジア|柬埔寨|camboya|cambodge|camboja"),
    ("RU", "russia|russian|러시아|ロシア|俄罗斯|rusia|russie|rússia"),
    ("UA", "ukraine|ukrainian|우크라이나|ウクライナ|乌克兰|ucrania|ucrânia"),
    ("TR", "turkey|türkiye|turkish|튀르키예|터키|トルコ|土耳其|turquía|turquie|turquia"),
    ("GR", "greece|greek|그리스|ギリシャ|希腊|grecia|grèce|grécia"),
    ("HR", "croatia|croatian|크로아티아|クロアチア|克罗地亚|croacia|croatie|croácia"),
    ("RO", "romania|romanian|루마니아|ルーマニア|罗马尼亚|rumania|roumanie|romênia"),
    ("BG", "bulgaria|bulgarian|불가리아|ブルガリア|保加利亚|bulgarie|bulgária"),
    ("PL", "poland|polish|폴란드|ポーランド|波兰|polonia|pologne|polônia"),
    ("GE", "georgia|georgian|조지아|ジョージア|格鲁吉亚|géorgie|geórgia"),
    ("ME", "montenegro|몬테네그로|モンテネグロ|黑山|monténégro"),
    ("GB", "united kingdom|uk|great britain|british|영국|イギリス|英国|reino unido|royaume-uni"),
    ("US", "united states|usa|american|미국|アメリカ|美国|estados unidos|états-unis"),
    ("ES", "spain|spanish|스페인|スペイン|西班牙|españa|espagne|espanha"),
    ("PT", "portugal|portuguese|포르투갈|ポルトガル|葡萄牙"),
    ("IT", "italy|italian|이탈리아|イタリア|意大利|italia|italie|itália"),
    ("FR", "france|french|프랑스|フランス|法国|francia|frança"),
    ("NO", "norway|norwegian|노르웨이|ノルウェー|挪威|noruega|norvège"),
    ("NL", "netherlands|dutch|네덜란드|オランダ|荷兰|países bajos|pays-bas|países baixos"),
    ("DE", "germany|german|독일|ドイツ|德国|alemania|allemagne|alemanha"),
    ("BR", "brazil|brazilian|브라질|ブラジル|巴西|brasil|brésil"),
    ("PE", "peru|peruvian|페루|ペルー|秘鲁|perú|pérou"),
    ("MX", "mexico|mexican|멕시코|メキシコ|墨西哥|méxico|mexique"),
    ("EG", "egypt|egyptian|이집트|エジプト|埃及|egipto|égypte|egito"),
];

/// Longer names stand before the ones they contain.
const COLUMN: Words = &[
    (
        "name_en",
        "영어이름|영문이름|영문명|영문성명|english name|name in english|name (eng)|英文姓名|英文名|英語名|英字氏名|nombre en inglés|nom anglais|nome em inglês",
    ),
    (
        "name",
        "이름|성명|선원명|선원이름|name|full name|crew name|name of crew|seafarer|seafarer name|氏名|名前|船員名|姓名|船员姓名|nombre|nombre completo|nombre y apellidos|nom|nom et prénom|nome|nome completo",
    ),
    ("code", "선원코드|코드|선원번호|crew code|crew id|code|船員コード|船員番号|船员编号|船员代码|código|code marin|código do tripulante"),
    ("rank", "직책|직급|직위|직무|rank|position|職名|職務|職責|职务|职位|cargo|puesto|rango|grade|fonction|posto|função"),
    ("nationality", "국적|nationality|citizenship|国籍|nacionalidad|nationalité|nacionalidade|país|cidadania"),
    (
        "agency",
        "관리사|선원관리사|송출회사|대리점|agency|manning agency|crew manager|manning|船員管理会社|管理会社|船员管理公司|中介公司|agencia|agence|agência",
    ),
    (
        "born",
        "생년월일|생일|date of birth|birth date|birthday|d.o.b|dob|born|生年月日|出生日期|fecha de nacimiento|date de naissance|data de nascimento",
    ),
    ("vessel", "승선선박|선박|선박명|선명|배|배이름|vessel|vessel name|ship|ship name|船名|船舶|船舶名|buque|barco|navire|navio|embarcação"),
    (
        "on",
        "승선일|승선일자|승선날짜|sign on|sign-on date|signed on|joining date|date joined|embarkation date|乗船日|上船日期|上船日|fecha de embarque|date d'embarquement|data de embarque|embarque|embarqué le",
    ),
    (
        "due",
        "하선예정일|하선예정|하선일|하선일자|교대예정일|sign off|sign-off date|sign off due|due off|expected sign off|disembarkation date|下船予定日|下船日|预计下船日期|下船日期|fecha de desembarque|date de débarquement|data de desembarque|desemb. prev.|débarq. prévu|预计下船",
    ),
    (
        "type",
        "자격이름|자격|자격명|자격증|증서|증서명|서류|certificate|certificate name|certificate type|type of certificate|document|document type|資格|資格名|証書|证书|证书名称|certificado|documento|certificat",
    ),
    (
        "number",
        "번호|면허번호|증서번호|자격번호|no|no.|number|certificate no|certificate number|document no|document number|番号|証書番号|编号|证书编号|证书号码|号码|número|n.º|numéro|n°",
    ),
    (
        "issued",
        "발급일|발급일자|발행일|취득일|계약시작|계약시작일|issued|issue date|date of issue|issued on|contract start|発行日|交付日|签发日期|发证日期|fecha de expedición|fecha de emisión|date de délivrance|data de emissão|expedición|emisión|délivrance|emissão",
    ),
    (
        "expires",
        "만료일|만료일자|만기일|만료|계약종료|계약종료일|expires|expiry|expiry date|date of expiry|expiration date|valid until|valid to|contract end|有効期限|満了日|有效期至|到期日|失效日期|fecha de vencimiento|vencimiento|date d'expiration|data de validade|data de vencimento|validade|vencimento|expiration",
    ),
    (
        "period",
        "기간|유효기간|계약기간|period|validity|valid period|contract period|duration|期間|有効期間|契約期間|有效期|合同期限|vigencia|período|période|validité|vigência",
    ),
];

fn exact(words: Words, texts: &Texts, under: &str, text: &str) -> Option<&'static str> {
    let b = bare(text);
    if b.is_empty() {
        return None;
    }
    let known = words.iter().find(|(_, all)| all.split('|').any(|w| bare(w) == b)).map(|w| w.0);
    known.or_else(|| words.iter().map(|w| w.0).find(|id| crate::LANGS.iter().any(|l| bare(&texts.t(l, &format!("{under}.{id}"), &[])) == b)))
}

pub fn rank(texts: &Texts, text: &str) -> Option<&'static str> {
    RANKS.iter().find(|r| r.0 == text.trim() || bare(r.1) == bare(text)).map(|r| r.0).or_else(|| exact(RANK, texts, "rank", text))
}

pub fn type_key(texts: &Texts, text: &str) -> Option<&'static str> {
    let named = |name: &str| {
        let name = core(name, &[]);
        let all = || TYPE.iter().chain(TYPE_ALONE);
        all().find(|(_, all)| !name.is_empty() && all.split('|').any(|w| core(w, &[]) == name)).map(|t| t.0)
    };
    let known = |t: &str| exact(TYPE, texts, "type", t).or_else(|| named(t)).or_else(|| named(&core(t, &OWNER)));
    known(text).or_else(|| {
        // `Certificate of Competency (COC)`. A longer addition can make it another paper.
        let (out, rest) = text.split_once(['(', '（'])?;
        let within = rest.split([')', '）']).next()?.trim();
        known(within).or_else(|| known(out).filter(|_| within.chars().count() <= 6))
    })
}

/// Whose paper it is or under which rules says nothing about its kind.
const OWNER: [&str; 5] = ["seafarer", "seaman", "seamen", "crew", "stcw"];

/// The name of a paper without the words that every paper can have, and in one spelling.
fn core(text: &str, more: &[&str]) -> String {
    let low = text.to_lowercase().replace(['\'', '’'], "").replace("licence", "license").replace("labour", "labor");
    let drop = |w: &&str| !["certificate", "cert", "and", "of", "the", "in"].contains(w) && !more.contains(w);
    low.split(|c: char| !c.is_alphanumeric()).map(|w| if w.len() > 3 { w.trim_end_matches('s') } else { w }).filter(drop).collect()
}

/// The code of a country the plugin knows, else the text as it is.
pub fn country(texts: &Texts, text: &str) -> String {
    let text = text.trim();
    let code = text.to_uppercase();
    COUNTRY.iter().map(|c| c.0).find(|c| *c == code).or_else(|| exact(COUNTRY, texts, "country", text)).map_or_else(|| text.to_string(), String::from)
}

/// The meaning of a column's heading.
pub fn column(text: &str) -> Option<&'static str> {
    let b = bare(text);
    // `No.` alone is the number of the row far more often than of a paper.
    if matches!(b.as_str(), "no" | "번호" | "番号" | "") {
        return matches!(b.as_str(), "번호" | "番号").then_some("number");
    }
    COLUMN.iter().find(|(_, all)| all.split('|').any(|w| bare(w) == b)).map(|c| c.0)
}

/// `Passport expiry`: the paper and what about it. The paper alone gives `None` for the field.
pub fn paper_column(text: &str) -> Option<(&'static str, Option<&'static str>)> {
    let b = bare(text);
    let (key, word) = TYPE
        .iter()
        .flat_map(|(k, all)| all.split('|').map(move |w| (*k, bare(w))))
        .filter(|(_, w)| b.contains(w.as_str()))
        .max_by_key(|(_, w)| w.chars().count())?;
    let rest = b.replacen(&word, "", 1);
    if rest.is_empty() {
        return Some((key, None));
    }
    // `만료`, `no` and the like stand alone here, next to the paper's name.
    let field = if rest == "no" { Some("number") } else { column(&rest) };
    field.filter(|f| ["number", "issued", "expires", "period"].contains(f)).map(|f| (key, Some(f)))
}

/// Where a word stands in a text. A word of Latin letters has to stand by itself.
fn at(low: &str, word: &str) -> Option<usize> {
    let word = word.to_lowercase();
    let latin = word.is_ascii();
    let mut from = 0;
    while let Some(i) = low[from..].find(&word).map(|i| i + from) {
        let edge = |c: Option<char>| c.is_none_or(|c| !c.is_ascii_alphanumeric());
        if !latin || (edge(low[..i].chars().next_back()) && edge(low[i + word.len()..].chars().next())) {
            return Some(i);
        }
        from = i + low[i..].chars().next().map_or(1, char::len_utf8);
    }
    None
}

fn within(words: Words, text: &str) -> Vec<(usize, usize, &'static str)> {
    let low = text.to_lowercase();
    let mut out: Vec<(usize, usize, &'static str)> = vec![];
    for (id, all) in words {
        if let Some((i, len)) = all.split('|').filter_map(|w| Some((at(&low, w)?, w.len()))).max_by_key(|f| f.1) {
            out.push((i, len, id));
        }
    }
    // The longest name wins where two overlap: `통신사면허` is not also a `면허`.
    out.sort_by_key(|f| std::cmp::Reverse(f.1));
    let mut kept: Vec<(usize, usize, &'static str)> = vec![];
    for f in out {
        if kept.iter().all(|k| f.0 >= k.0 + k.1 || k.0 >= f.0 + f.1) {
            kept.push(f);
        }
    }
    kept.sort_unstable();
    kept
}

/// The first rank named in a text, with where it stands and how long it is.
pub fn rank_in(text: &str) -> Option<(usize, usize, &'static str)> {
    within(RANK, text).into_iter().next()
}

/// The papers named in a text, in their order.
pub fn types_in(text: &str) -> Vec<(usize, usize, &'static str)> {
    within(TYPE, text)
}

pub fn country_in(text: &str) -> Option<&'static str> {
    within(COUNTRY, text).into_iter().map(|c| c.2).next()
}
