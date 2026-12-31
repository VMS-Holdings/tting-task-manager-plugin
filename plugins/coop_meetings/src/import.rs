//! Reads rosters, proxies, attendance lists and accounts the way offices keep them: what each column means, and what is wrong with
//! each line. Nothing is saved here. A person looks at the lines first.
use crate::dates::{self, How};
use crate::rows::{MEMBERS_TOP, ACCOUNTS_TOP, What, same_person};
use crate::store::{self, Meeting};
use crate::table::{self, Book, Cell, File, Table};
use crate::util::{Ctx, id, int, prose, scrub, squeeze};
use crate::ai;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, LANGS};
use std::collections::{HashMap, HashSet};

/// A title, the co-op and a date may stand above the heads of the columns.
const HEAD_WITHIN: usize = 20;
pub const TEXT_TOP: usize = 5 * 1024 * 1024;

/// A field, the text that names it in the template, and other words offices write over such a column.
type Field = (&'static str, &'static str, &'static [&'static str]);

const MEMBER: &[Field] = &[
    ("no", "member.member_no", &["번호", "조합원번호", "회원번호", "no", "number", "memberno", "membernumber", "memberid", "id", "会員番号", "組合員番号", "番号", "社员编号", "编号", "号码", "numero", "número", "nº", "nºdesocio", "numéro", "matrícula", "matricula"]),
    ("name", "member.name", &["이름", "성명", "성함", "조합원명", "조합원", "회원명", "성명단체명", "name", "fullname", "member", "membername", "氏名", "名前", "组合员", "姓名", "名称", "名字", "nombre", "nombreyapellidos", "nom", "nometprénom", "nome", "nomecompleto"]),
    ("kind", "member.kind", &["유형", "구분", "종류", "조합원유형", "type", "kind", "種別", "区分", "类型", "tipo", "type"]),
    ("rep", "member.rep", &["대표", "대표자", "대표자명", "representative", "代表", "代表者", "representante", "représentant"]),
    ("contact", "member.contact", &["담당", "담당자", "contact", "contactperson", "担当", "担当者", "联系人", "负责人", "contacto", "contato"]),
    ("joined", "member.joined", &["가입일", "가입일자", "가입", "가입연월일", "joined", "joindate", "joinedon", "membersince", "加入日", "加入日期", "入会日", "入社日期", "alta", "fechadealta", "fechadeingreso", "adhésion", "datedadhésion", "ingresso", "datadeingresso", "adesão"]),
    ("left", "member.left", &["탈퇴일", "탈퇴일자", "탈퇴", "left", "leavedate", "lefton", "脱退日", "退会日", "退出日期", "baja", "fechadebaja", "départ", "datededépart", "saída", "datadesaída"]),
    ("status", "member.status", &["상태", "납부상태", "status", "state", "状態", "状态", "estado", "situación", "statut", "état", "situação"]),
    ("role", "member.role", &["직책", "직위", "임원", "role", "position", "title", "役職", "职务", "cargo", "fonction", "função"]),
];
const PROXY: &[Field] = &[
    ("principal", "record.principal", &["맡긴사람", "위임인", "위임자", "위임한사람", "조합원", "조합원명", "이름", "성명", "principal", "member", "from", "委任者", "委任人", "委托人", "otorgante", "representado", "mandant", "outorgante"]),
    ("principal_no", "record.principal_no", &["맡긴사람번호", "위임인번호", "위임자번호", "조합원번호", "번호", "principalno", "principalnumber", "memberno", "membernumber", "委任者番号", "委任人编号", "委托人编号"]),
    ("holder", "record.holder", &["대리인", "수임인", "수임자", "대리인명", "대리인성명", "holder", "proxy", "proxyholder", "representative", "to", "代理人", "受任者", "受托人", "apoderado", "representante", "mandataire", "procurador"]),
    ("holder_no", "record.holder_no", &["대리인번호", "수임인번호", "대리인조합원번호", "holderno", "holdernumber", "proxyno", "代理人番号", "代理人编号"]),
    ("relation", "record.relation", &["대리인자격", "자격", "관계", "relation", "relationship", "関係", "续柄", "資格", "关系", "资格", "relación", "lien", "relação"]),
    ("paper", "record.paper", &["서면", "서면있음", "위임장", "위임장제출", "서면제출", "paper", "written", "inwriting", "書面", "书面", "escrito", "écrit", "porescrito"]),
    ("given_date", "record.given_date", &["낸날", "제출일", "제출일자", "접수일", "일자", "위임일", "date", "given", "givendate", "received", "submitted", "提出日", "受付日", "提交日期", "日期", "fecha", "data"]),
    ("given_time", "record.given_time", &["낸시각", "제출시각", "접수시각", "시각", "시간", "time", "giventime", "時刻", "提出時刻", "时间", "hora", "heure"]),
    ("revoked", "record.revoked", &["철회", "철회여부", "revoked", "withdrawn", "撤回", "revocado", "révoqué", "revogado"]),
    ("revoked_on", "record.revoked_on", &["철회한날", "철회일", "철회일자", "revokedon", "revokeddate", "撤回日", "撤回日期"]),
    ("memo", "record.memo", &["메모", "비고", "참고", "note", "notes", "memo", "remarks", "備考", "メモ", "备注", "nota", "notas", "remarque", "observações", "observaciones"]),
];
const ATTEND: &[Field] = &[
    ("name", "record.name", &["이름", "성명", "성함", "참석자", "참석자명", "name", "attendee", "氏名", "名前", "出席者", "姓名", "出席人", "nombre", "asistente", "nom", "participant", "nome", "participante"]),
    ("no", "record.no", &["번호", "조합원번호", "회원번호", "no", "number", "memberno", "membernumber", "番号", "組合員番号", "会員番号", "编号", "numero", "número", "numéro", "matrícula"]),
    ("how", "record.how", &["온방식", "참석방식", "참석방법", "방식", "참석구분", "직접대리", "how", "attendance", "出席方法", "出席方式", "forma", "modalidad", "mode"]),
    ("role", "record.role", &["구분", "자격", "role", "type", "区分", "類别", "tipo", "rôle", "função"]),
    ("memo", "record.memo", &["메모", "비고", "참고", "note", "notes", "memo", "remarks", "備考", "メモ", "备注", "nota", "notas", "remarque", "observações", "observaciones"]),
];
/// Lists that are printed with all names have a place to sign. It is read, and is no field of a record.
const SIGN: Field = ("sign", "record.sign", &["서명", "날인", "싸인", "사인", "확인", "참석확인", "참석여부", "출석여부", "출석확인", "출결", "sign", "signature", "signed", "present", "attended", "署名", "サイン", "押印", "出欠", "签名", "签字", "签到", "firma", "firmado", "assinatura", "assinado", "émargement"]);
const ACCOUNT: &[Field] = &[
    ("section", "account.section", &["구분", "관", "분류", "대분류", "section", "category", "区分", "分類", "类别", "分类", "sección", "categoría", "rubrique", "catégorie", "seção", "categoria"]),
    ("item", "account.item", &["항목", "과목", "계정과목", "계정", "내역", "적요", "item", "account", "description", "項目", "科目", "勘定科目", "项目", "concepto", "partida", "cuenta", "poste", "compte", "conta", "descrição"]),
    ("amount", "account.amount", &["금액", "결산액", "결산", "당기", "합계", "금액원", "amount", "total", "sum", "金額", "决算", "金额", "決算額", "importe", "monto", "montant", "valor"]),
];

/// Heads of columns that are never read.
const PRIVATE: [&str; 42] = [
    "전화", "휴대", "핸드폰", "연락처", "생년", "생일", "주민", "이메일", "메일주소", "주소", "계좌", "phone", "mobile", "telephone", "birth", "email", "address", "residentno", "residentnumber", "nationalid",
    "電話", "携帯", "生年", "住所", "手机", "电话", "出生", "身份证", "地址", "邮箱", "teléfono", "telefono", "móvil", "nacimiento", "domicilio", "téléphone", "portable", "naissance", "adresse", "telefone", "celular", "nascimento",
];

pub fn fields(what: What) -> &'static [Field] {
    match what {
        What::Member => MEMBER,
        What::Proxy => PROXY,
        What::Attend => ATTEND,
        _ => ACCOUNT,
    }
}

/// What a column can be read as.
fn readable(what: What) -> Vec<&'static Field> {
    fields(what).iter().chain((what == What::Attend).then_some(&SIGN)).collect()
}

/// A head for comparing: no brackets with a remark, no marks, no spaces.
fn bare(s: &str) -> String {
    let mut out = String::new();
    let mut deep = 0;
    for c in squeeze(s).chars() {
        match c {
            '(' | '[' | '（' => deep += 1,
            ')' | ']' | '）' => deep -= 1,
            c if deep <= 0 && (c.is_alphanumeric() || c == 'º') => out.push(c),
            _ => {}
        }
    }
    out
}

/// A mark such as `○` has no letters to compare.
fn word_key(s: &str) -> String {
    Some(bare(s)).filter(|b| !b.is_empty()).unwrap_or_else(|| squeeze(s))
}

const YES: [&str; 17] = ["o", "v", "y", "yes", "○", "◯", "〇", "●", "◎", "⭕", "✓", "✔", "√", "☑", "✅", "1", "true"];
const NO: [&str; 17] = ["x", "×", "✕", "✖", "✗", "✘", "❌", "n", "no", "0", "false", "-", "–", "—", "ー", "☐", "□"];
/// Parts of a line that say someone did not just come in person.
const NOT_DIRECT: [&str; 31] = [
    "대신", "대리", "위임", "불참", "결석", "서면", "안옴", "못옴", "proxy", "behalf", "instead", "absent", "代理", "代わり", "代わって", "委任", "欠席", "代替", "缺席", "委托", "enlugarde", "ennombrede", "representación", "ausente", "procuration",
    "àlaplacede", "aunomde", "nolugarde", "emnomede", "procuração", "delegación",
];

fn not_direct(s: &str) -> bool {
    let flat = squeeze(s);
    NOT_DIRECT.iter().any(|w| flat.contains(w))
}

fn with_memo(memo: String, more: &str) -> String {
    if memo.contains(more) { memo } else { [memo.as_str(), more].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" / ") }
}

/// Words that say something in a cell, in every language of the app: those of the texts, and others in use.
struct Words(HashMap<String, &'static str>);

impl Words {
    fn new(ctx: &Ctx, all: &[(&'static str, &[&str], &[&str])]) -> Self {
        let mut out = HashMap::new();
        for (code, keys, more) in all {
            for lang in LANGS {
                for key in *keys {
                    out.entry(word_key(&ctx.env.texts.t(lang, key, &[]))).or_insert(*code);
                }
            }
            for w in *more {
                out.entry(word_key(w)).or_insert(*code);
            }
        }
        Words(out)
    }

    fn get(&self, s: &str) -> Option<&'static str> {
        self.0.get(&word_key(s)).copied()
    }
}

struct Lexicon {
    kind: Words,
    status: Words,
    role: Words,
    relation: Words,
    mark: Words,
    yes: Words,
    how: Words,
    seat: Words,
}

impl Lexicon {
    fn new(ctx: &Ctx) -> Self {
        Lexicon {
            kind: Words::new(ctx, &[("group", &["member.group"], &["법인", "단체조합원", "기관", "organization", "org", "company", "法人", "団体", "entidad", "organisation"]), ("person", &["member.person"], &["개인조합원", "individual", "個人", "个人"])]),
            status: Words::new(
                ctx,
                &[
                    ("pending", &["member.pending"], &["대기", "미납", "가입대기", "출자금미납", "unpaid", "waiting", "未納", "未缴"]),
                    ("left", &[], &["탈퇴", "탈퇴함", "제명", "left", "withdrawn", "脱退", "退会", "已退出", "baja", "parti", "desligado"]),
                    ("ok", &["member.ok"], &["완료", "납부", "활동", "active", "正常", "有効", "activo", "actif", "ativo"]),
                ],
            ),
            role: Words::new(
                ctx,
                &[
                    ("chair", &["member.chair"], &["이사장", "대표이사", "회장", "chair", "chairperson", "president", "理事長", "理事长", "presidente", "présidente", "président"]),
                    ("director", &["member.director"], &["이사", "상임이사", "사외이사", "전무이사", "부이사장", "director", "理事", "consejero", "administrateur", "diretor"]),
                    ("auditor", &["member.auditor"], &["감사", "auditor", "監事", "监事", "commissaire", "fiscal"]),
                    ("none", &["member.role_none"], &["조합원", "일반", "-"]),
                ],
            ),
            relation: Words::new(ctx, &[("member", &["record.member"], &["조합원", "다른조합원", "member", "組合員", "社员"]), ("family", &["record.family"], &["동거가족", "동거인가족", "동거하는가족", "同居家族", "同住家属"]), ("unknown", &["record.unknown"], &["-", "불명"])]),
            mark: Words::new(ctx, &[("yes", &[], &YES), ("no", &[], &NO)]),
            yes: Words::new(
                ctx,
                &[
                    ("yes", &["sheet.yes", "record.paper", "record.revoked"], &["있음", "예", "네", "유", "제출", "접수", "확인", "철회함", "はい", "有", "是", "sí", "si", "oui", "sim"]),
                    ("no", &["sheet.no", "record.no_paper"], &["없음", "아니오", "아니요", "무", "미제출", "いいえ", "無", "无", "否", "non", "não"]),
                ],
            ),
            how: Words::new(ctx, &[("proxy", &["record.proxy"], &["대리", "대리로", "대리참석", "대리출석", "대신", "대신옴", "대신왔음", "대신참석", "대신출석", "위임", "대리인", "proxy", "byproxy", "代理", "委任", "代理出席"]),
                    ("absent", &[], &["불참", "불참석", "결석", "미참석", "미출석", "안옴", "absent", "notpresent", "noshow", "欠席", "不参加", "缺席", "未出席", "ausente", "ausência", "noasistió"]),
                    ("direct", &["record.direct"], &["본인", "본인참석", "본인출석", "직접참석", "직접출석", "직접", "참석", "참석함", "출석", "출석함", "inperson", "direct", "present", "attended", "本人", "出席", "参加", "presente", "présent"])]),
            seat: Words::new(ctx, &[("guest", &["record.guest"], &["배석", "참관", "내빈", "배석자", "참관인", "방청", "방청객", "비조합원", "외부", "guest", "observer", "来賓", "列席", "invitado", "invité", "convidado"]), ("member", &["record.member"], &["조합원", "member"])]),
        }
    }

    /// Whether a cell says yes or no, and whether it says neither.
    fn flag(&self, s: &str) -> (bool, bool) {
        let said = self.mark.get(s).or_else(|| self.yes.get(s));
        (said == Some("yes"), said.is_none() && !s.is_empty())
    }

    /// The field a cell of a column without a head could be in.
    fn guess(&self, what: What, s: &str) -> Option<&'static str> {
        let words: &[(&'static str, &Words)] = match what {
            What::Member => &[("kind", &self.kind), ("role", &self.role), ("status", &self.status)],
            What::Proxy => &[("relation", &self.relation), ("paper", &self.yes), ("paper", &self.mark)],
            What::Attend => &[("how", &self.how), ("role", &self.seat), ("sign", &self.mark)],
            _ => &[],
        };
        words.iter().find(|w| w.1.get(s).is_some()).map(|w| w.0)
    }
}

// ---------- which column is what ----------
struct Heads {
    /// The head words of each field in all languages.
    words: Vec<(&'static str, Vec<String>)>,
    /// The heads of the template in each language, in its order.
    own: Vec<Vec<String>>,
}

impl Heads {
    fn new(ctx: &Ctx, what: What) -> Self {
        let of = |f: &Field| {
            let mut all: Vec<String> = LANGS.iter().map(|l| bare(&ctx.env.texts.t(l, f.1, &[]))).chain(f.2.iter().map(|w| bare(w))).filter(|w| !w.is_empty()).collect();
            all.dedup();
            (f.0, all)
        };
        let own = LANGS.iter().map(|l| fields(what).iter().map(|f| bare(&ctx.env.texts.t(l, f.1, &[]))).collect()).collect();
        Heads { words: readable(what).into_iter().map(of).collect(), own }
    }

    /// What each cell of a row would be the head of.
    fn read(&self, row: &[Cell]) -> Vec<Head> {
        let mut taken: HashSet<&str> = HashSet::new();
        let mut out = vec![Head::Other; row.len()];
        let heads: Vec<String> = row.iter().map(|c| if c.num.is_some() { String::new() } else { bare(&c.text) }).collect();
        if let Some(own) = self.own.iter().find(|o| heads.starts_with(o)) {
            // Columns that were added to the template are read like those of any other list.
            for (x, w) in out.iter_mut().zip(&self.words).take(own.len()) {
                *x = Head::Is(w.0);
                taken.insert(w.0);
            }
        }
        for (i, h) in heads.iter().enumerate() {
            if out[i] != Head::Other {
                continue;
            }
            if PRIVATE.iter().any(|p| h.contains(&bare(p))) || matches!(h.as_str(), "tel" | "hp" | "ssn" | "dni" | "cpf" | "rg") {
                out[i] = Head::Private;
            }
        }
        // Whole words before parts of words, so that `holder number` is not taken for the holder.
        for whole in [true, false] {
            for (i, h) in heads.iter().enumerate().filter(|x| !x.1.is_empty()) {
                if out[i] != Head::Other {
                    continue;
                }
                let fits = |w: &String| if whole { w == h } else { w.chars().count() > 1 && h.chars().count() <= 20 && (w.len() > 5 || !w.is_ascii()) && h.contains(w.as_str()) };
                let best = self.words.iter().filter(|f| !taken.contains(f.0)).filter_map(|f| f.1.iter().filter(|w| fits(w)).map(String::len).max().map(|n| (f.0, n)));
                let best = if whole { best.into_iter().next() } else { best.max_by_key(|x| x.1) };
                if let Some((field, _)) = best {
                    taken.insert(field);
                    out[i] = Head::Is(field);
                }
            }
        }
        out
    }

    /// The row that holds the heads. A row of names alone is none.
    fn find(&self, t: &Table) -> Option<(usize, Vec<Head>)> {
        let mut best: Option<(usize, usize, Vec<Head>)> = None;
        for (at, (_, row)) in t.rows.iter().take(HEAD_WITHIN).enumerate() {
            let heads = self.read(row);
            let known = heads.iter().filter(|h| **h != Head::Other).count();
            let filled = row.iter().filter(|c| !c.is_empty()).count();
            let exact = row.iter().any(|c| self.words.iter().any(|f| f.1.contains(&bare(&c.text))));
            if (known >= 2 || (known == 1 && filled == 1 && exact)) && best.as_ref().is_none_or(|b| known > b.1) {
                best = Some((at, known, heads));
            }
        }
        best.map(|b| (b.0, b.2))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Head {
    Is(&'static str),
    Private,
    Other,
}

fn number_like(s: &str) -> bool {
    let s = squeeze(s);
    !s.is_empty() && s.len() <= 12 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') && s.bytes().filter(u8::is_ascii_digit).count() * 2 >= s.len()
}

/// Columns without heads, by what stands in them.
fn guess(what: What, t: &Table, lex: &Lexicon, how: How) -> Vec<Head> {
    let mut out = vec![Head::Other; t.width()];
    let mut taken: HashSet<&str> = HashSet::new();
    let mut texts = 0;
    let rows: Vec<&Vec<Cell>> = t.rows.iter().take(200).map(|r| &r.1).collect();
    for (i, head) in out.iter_mut().enumerate() {
        let cells: Vec<&Cell> = rows.iter().filter_map(|r| r.get(i)).filter(|c| !c.is_empty()).collect();
        let most = |f: &dyn Fn(&Cell) -> bool| !cells.is_empty() && cells.iter().filter(|c| f(c)).count() * 3 >= cells.len() * 2;
        if most(&|c| scrub(&c.text).trim().is_empty()) {
            *head = Head::Private;
            continue;
        }
        let word = cells.first().and_then(|c| lex.guess(what, &c.text)).filter(|f| most(&|c| lex.guess(what, &c.text) == Some(f)));
        let day = most(&|c| c.num.is_none() && !c.text.bytes().all(|b| b.is_ascii_digit()) && dates::read(&c.text, how).is_some());
        let time = most(&|c| c.text.contains(':') && dates::read_time(&c.text).is_some());
        let order: Vec<&'static str> = if what == What::Account {
            if most(&|c| table::amount(c, 1).is_some()) {
                vec!["amount"]
            } else {
                vec!["item", "section"]
            }
        } else if let Some(w) = word {
            vec![w]
        } else if day {
            if what == What::Member { vec!["joined", "left"] } else { vec!["given_date"] }
        } else if time {
            vec!["given_time"]
        } else if most(&|c| number_like(&c.text)) {
            match what {
                What::Proxy if texts > 1 => vec!["holder_no"],
                What::Proxy if texts == 1 && !taken.contains("principal_no") => vec!["principal_no"],
                What::Proxy => vec!["principal_no", "holder_no"],
                _ => vec!["no"],
            }
        } else {
            texts += usize::from(!cells.is_empty());
            match what {
                What::Member => vec!["name", "rep"],
                What::Proxy => vec!["principal", "holder", "memo"],
                _ => vec!["name", "memo"],
            }
        };
        let known: Vec<&str> = readable(what).iter().map(|f| f.0).collect();
        if !cells.is_empty()
            && let Some(f) = order.into_iter().find(|f| known.contains(f) && taken.insert(f))
        {
            *head = Head::Is(f);
        }
    }
    // Two texts before an amount: the first says what the second belongs to.
    if let (Some(a), Some(b)) = (out.iter().position(|h| *h == Head::Is("item")), out.iter().position(|h| *h == Head::Is("section"))) {
        (out[a], out[b]) = (Head::Is("section"), Head::Is("item"));
    }
    out
}

// ---------- pasted text ----------
/// Lines of accounts that end in an amount, whatever stands between.
fn ends_in_amount(text: &str) -> Option<Table> {
    let split = |l: &str| -> Option<Vec<Cell>> {
        let l = l.trim();
        let at = l.char_indices().rev().take_while(|(_, c)| c.is_ascii_digit() || ",.()△▲-−–원₩ ".contains(*c)).last()?.0;
        let (head, tail) = l.split_at(at);
        // `(2 persons) 1,000` ends in one amount, not in all that looks like one.
        let tail = tail.trim().trim_start_matches([',', ' ']);
        let cut = tail.rfind(char::is_whitespace).filter(|_| table::amount(&Cell::text(tail), 1).is_none()).map_or(0, |i| i + 1);
        let head = format!("{head}{}", &tail[..cut]);
        let amount = Cell::text(&tail[cut..]);
        let head = head.trim().trim_end_matches([':', '：', ',', ' ']);
        (table::amount(&amount, 1).is_some() && !head.is_empty()).then(|| head.split(',').map(Cell::text).chain([amount.clone()]).collect())
    };
    let mut rows = vec![];
    let (mut fit, mut all) = (0, 0);
    for (i, l) in text.lines().enumerate().filter(|x| !x.1.trim().is_empty()) {
        all += 1;
        let cells = split(l);
        fit += usize::from(cells.is_some());
        rows.push((i + 1, cells.unwrap_or_else(|| l.split(',').map(Cell::text).collect())));
    }
    (fit > 0 && fit * 2 >= all).then_some(Table { rows })
}

fn pasted(what: What, text: &str) -> Table {
    let by = table::delimiter(text);
    // `Dues,4,800,000`: the commas are those of the amount.
    let grouped = text.lines().filter(|l| !l.contains('"')).any(|l| {
        let ends = |p: &str, back: bool| if back { p.chars().rev().take_while(char::is_ascii_digit).count() } else { p.chars().take_while(char::is_ascii_digit).count() };
        l.match_indices(',').any(|(i, _)| (1..=3).contains(&ends(&l[..i], true)) && ends(&l[i + 1..], false) == 3)
    });
    if what == What::Account && by.is_none_or(|b| b == ',' && grouped)
        && let Some(t) = ends_in_amount(text)
    {
        return t;
    }
    if let Some(by) = by {
        return table::cut(text, by);
    }
    // Columns lined up with spaces, an arrow from one name to the other, or one name for each line.
    let words = |l: &str| l.split_whitespace().map(Cell::text).collect::<Vec<_>>();
    let all: Vec<Vec<Cell>> = text.lines().filter(|l| !l.trim().is_empty()).map(words).collect();
    // `014 Name 2025-01-05` on every line: single spaces are enough to tell the columns.
    let even = all.first().is_some_and(|f| f.len() > 1 && all.iter().all(|r| r.len() == f.len()));
    if even && (0..all[0].len()).any(|i| all.iter().all(|r| number_like(&r[i].text))) {
        return Table { rows: text.lines().enumerate().filter(|x| !x.1.trim().is_empty()).map(|(i, l)| (i + 1, words(l))).collect() };
    }
    let line = |l: &str| -> Vec<Cell> {
        let l = l.replace("→", "  ").replace("->", "  ").replace("=>", "  ");
        l.trim().split("  ").filter(|c| !c.trim().is_empty()).map(Cell::text).collect()
    };
    Table { rows: text.lines().enumerate().filter(|x| !x.1.trim().is_empty()).map(|(i, l)| (i + 1, line(l))).collect() }
}

// ---------- what a line says ----------
struct Reading<'a> {
    what: What,
    lex: Lexicon,
    how: How<'a>,
    /// The year of the meeting, for a proxy that names none.
    year: Option<i64>,
    unit: i64,
    board: bool,
    /// The list has a place to sign.
    signs: bool,
    section: String,
}

impl Reading<'_> {
    fn day(&self, c: &Cell, year: Option<i64>, issues: &mut Vec<&'static str>) -> (Option<String>, String) {
        if c.is_empty() || matches!(c.text.as_str(), "-" | "–") {
            return (None, String::new());
        }
        match c.num.and_then(dates::serial).map(|d| (d, String::new())).or_else(|| dates::read(&c.text, How { year, ..self.how })) {
            Some((d, rest)) => (Some(d), rest),
            None => {
                issues.push("bad_date");
                (None, String::new())
            }
        }
    }

    fn row(&mut self, get: &dyn Fn(&str) -> Cell) -> (Value, Vec<&'static str>) {
        let mut bad = vec![];
        let word = |key: &str| scrub(&get(key).text).trim().chars().take(500).collect::<String>();
        let row = match self.what {
            What::Member => {
                let (joined, _) = self.day(&get("joined"), None, &mut bad);
                let (left, _) = self.day(&get("left"), None, &mut bad);
                let status = self.lex.status.get(&word("status"));
                if status == Some("left") && left.is_none() && get("left").is_empty() {
                    // Without the day they left they would count as a member.
                    bad.push("bad_date");
                }
                if status.is_none() && !word("status").is_empty() {
                    bad.push("unsure_status");
                }
                if joined.as_ref().zip(left.as_ref()).is_some_and(|(j, l)| l < j) {
                    bad.push("bad_date");
                }
                let role = self.lex.role.get(&word("role")).filter(|r| *r != "none").unwrap_or_default();
                if self.board && role.is_empty() {
                    bad.push("no_role");
                }
                json!({ "no": word("no"), "name": word("name"), "kind": self.lex.kind.get(&word("kind")).unwrap_or("person"), "rep": word("rep"), "contact": word("contact"),
                    "joined": joined, "left": left, "status": if status == Some("pending") { "pending" } else { "ok" }, "role": role })
            }
            What::Proxy => {
                let (day, rest) = self.day(&get("given_date"), self.year, &mut bad);
                let given = get("given_time");
                let said = if given.is_empty() { rest } else { given.num.filter(|n| *n < 1.0).map_or(given.text.clone(), dates::clock) };
                let time = dates::read_time(&said);
                if time.is_none() && !said.is_empty() {
                    bad.push("bad_time");
                }
                let ((paper, no_paper), (off_said, no_off)) = (self.lex.flag(&word("paper")), self.lex.flag(&word("revoked")));
                bad.extend([(no_paper, "unsure_paper"), (no_off, "unsure_revoked")].into_iter().filter(|x| x.0).map(|x| x.1));
                let off = get("revoked_on");
                let (gone, _) = self.day(&off, self.year, &mut bad);
                let revoked = off_said || gone.is_some();
                let relation = word("relation");
                let known = self.lex.relation.get(&relation);
                let mut memo = word("memo");
                // "His wife" may live elsewhere: it stays as a remark, and a person looks.
                if known.is_none() && !relation.is_empty() {
                    memo = with_memo(memo, &relation);
                }
                json!({ "principal": word("principal"), "principal_no": word("principal_no"), "holder": word("holder"), "holder_no": word("holder_no"), "relation": known.unwrap_or("unknown"),
                    "paper": paper, "given_date": day, "given_time": time, "revoked": revoked, "revoked_on": gone, "memo": memo })
            }
            What::Attend => {
                let (mut said, seat, sign, mut memo) = (word("how"), word("role"), word("sign"), word("memo"));
                if said.is_empty() && self.lex.how.get(&seat).is_some() {
                    said = seat.clone();
                }
                let read = |s: &str| self.lex.how.get(s).or_else(|| self.lex.mark.get(s).map(|m| if m == "yes" { "direct" } else { "absent" }));
                let mut how = read(&said);
                let mut unsure = if how.is_none() { said } else { String::new() };
                if self.signs {
                    let signed = self.lex.how.get(&sign);
                    match signed.or_else(|| self.lex.mark.get(&sign)) {
                        Some("absent") => how = Some("absent"),
                        Some("proxy") => how = how.filter(|h| *h == "absent").or(signed),
                        Some("no") => bad.push("no_sign"),
                        Some(_) => {}
                        None if sign.is_empty() => bad.push("no_sign"),
                        // Any other text is taken for a name written by hand.
                        None if not_direct(&sign) || !sign.chars().any(char::is_alphanumeric) => unsure = with_memo(unsure, &sign),
                        None => {}
                    }
                }
                if how == Some("absent") {
                    bad.retain(|b| *b != "no_sign");
                    bad.push("absent");
                }
                if !unsure.is_empty() {
                    memo = with_memo(memo, &unsure);
                    bad.push("unsure_how");
                }
                let mut row = json!({ "name": word("name"), "no": word("no"), "how": how.filter(|h| *h == "proxy").unwrap_or("direct"), "role": self.lex.seat.get(&seat).unwrap_or("member"), "memo": memo });
                if self.signs {
                    row["sign"] = json!(sign);
                }
                row
            }
            _ => {
                let cell = get("amount");
                let amount = if cell.is_empty() { None } else { table::amount(&cell, self.unit) };
                if amount.is_none() {
                    bad.push("bad_amount");
                }
                let section = word("section");
                if !section.is_empty() {
                    self.section = section;
                }
                json!({ "section": self.section, "item": word("item"), "amount": amount })
            }
        };
        let named: &[&str] = match self.what {
            What::Proxy => &["principal", "holder"],
            What::Account => &["item"],
            _ => &["name"],
        };
        // With a number or a day in it, it is a line that was not split.
        let split = |s: &str| self.what == What::Account || s.chars().filter(|c| c.is_numeric()).count() < 4;
        if named.iter().map(|k| row[*k].as_str().unwrap_or_default()).any(|s| !(1..=100).contains(&s.chars().count()) || !split(s)) {
            bad.push("no_name");
        }
        bad.dedup();
        (row, bad)
    }
}

/// `Unit: thousand won` and the like.
fn unit_in(t: &Table) -> i64 {
    for c in t.rows.iter().take(HEAD_WITHIN).flat_map(|r| &r.1) {
        let s = squeeze(&c.text);
        let Some(rest) = ["단위", "unit", "単位", "单位", "unidad", "unité", "unidade"].iter().find_map(|w| s.split_once(w)).map(|x| x.1) else { continue };
        if ["백만", "百万", "million", "millón", "millones", "milhões", "milhão"].iter().any(|w| rest.contains(w)) {
            return 1_000_000;
        }
        if ["천", "千", "thousand", "mil", "1,000", "1000"].iter().any(|w| rest.contains(w)) {
            return 1000;
        }
        return 1;
    }
    1
}

/// What was there before: each row as one text, or for people the number or the name and day.
fn already(c: &Connection, m: &Meeting, what: What, side: &str) -> Out<HashSet<String>> {
    Ok(match what {
        What::Member => store::members(c, m.id)?.iter().map(|o| same_person(&o.no, &o.name, o.joined.as_deref().unwrap_or_default())).collect(),
        What::Proxy => store::proxies(c, m.id)?.iter().map(|p| sign_of(what, &p.json())).collect(),
        What::Attend => store::attends(c, m.id)?.iter().map(|a| sign_of(what, &a.json())).collect(),
        _ => store::accounts(c, m.id)?.iter().filter(|a| a.before == (side == "before")).map(|a| sign_of(what, &a.json())).collect(),
    })
}

fn sign_of(what: What, row: &Value) -> String {
    if what == What::Member {
        let s = |k: &str| row[k].as_str().unwrap_or_default();
        return same_person(s("no"), s("name"), s("joined"));
    }
    fields(what).iter().map(|f| row[f.0].to_string()).collect::<Vec<_>>().join("|")
}

pub struct Job<'a> {
    pub ctx: &'a Ctx,
    pub what: What,
    pub board: bool,
    pub year: Option<i64>,
    pub known: HashSet<String>,
    pub unit: Option<i64>,
}

impl<'a> Job<'a> {
    fn new(ctx: &'a Ctx, c: &Connection, args: &Value) -> Out<Self> {
        let what = What::of(&args["what"])?;
        if what == What::Item {
            return Err(user("error.kind"));
        }
        let m = store::draft(c, id(args, "meeting")?)?;
        let unit = int(args, "unit").ok().flatten().filter(|u| [1, 1000, 1_000_000].contains(u));
        let year = m.date.as_deref().or(Some(ctx.today.as_str())).and_then(dates::year);
        Ok(Job { ctx, what, board: m.board(), year, known: already(c, &m, what, args["side"].as_str().unwrap_or("after"))?, unit })
    }

    /// The lines of a table. `fixed`: its columns are the fields in their order.
    pub fn lines(&self, book: Book, given: Option<&Vec<Value>>, fixed: bool) -> Rpc {
        let (what, mut t) = (self.what, book.table);
        t.rows.retain(|r| r.1.iter().any(|c| !c.is_empty()));
        let how = How { lang: &self.ctx.env.lang, today: &self.ctx.today, year: self.year };
        let lex = Lexicon::new(self.ctx);
        let unit = if what == What::Account { self.unit.unwrap_or_else(|| unit_in(&t)) } else { 1 };
        let (mut head_at, mut heads) = (None, vec![]);
        if fixed {
            heads = fields(what).iter().map(|f| Head::Is(f.0)).collect();
        } else if let Some((at, found)) = Heads::new(self.ctx, what).find(&t) {
            (head_at, heads) = (Some(at), found);
        }
        // Names one after the other are people, not columns.
        let cells = || t.rows.iter().flat_map(|r| &r.1).filter(|c| !c.is_empty());
        let run = t.rows.len() == 1 || t.width() > 2 || t.rows.iter().any(|r| r.1.len() != t.width());
        if what == What::Attend && heads.is_empty() && given.is_none() && book.sheet.is_none() && run && cells().all(|c| c.text.chars().count() <= 20 && !c.text.chars().any(char::is_numeric) && lex.guess(what, &c.text).is_none()) {
            t.rows = t.rows.iter().flat_map(|(at, row)| row.iter().filter(|c| !c.is_empty()).map(|c| (*at, vec![c.clone()]))).collect();
        }
        let begin = head_at.map_or(0, |at| at + 1);
        let names: Vec<String> = head_at.map_or(vec![], |at| t.rows[at].1.iter().map(|c| c.text.clone()).collect());
        if heads.is_empty() {
            heads = guess(what, &t, &lex, how);
        }
        heads.resize(t.width().max(heads.len()), Head::Other);
        let label = |i: usize| names.get(i).filter(|n| !n.is_empty()).cloned();
        let open: Vec<usize> = (0..heads.len()).filter(|i| heads[*i] != Head::Private).filter(|i| label(*i).is_some() || t.rows[begin..].iter().any(|r| r.1.get(*i).is_some_and(|c| !c.is_empty()))).collect();
        let skipped: Vec<String> = (0..heads.len()).filter(|i| heads[*i] == Head::Private).map(|i| label(i).unwrap_or_else(|| (i + 1).to_string())).collect();
        if let Some(given) = given {
            let known: Vec<&'static str> = readable(what).iter().map(|f| f.0).collect();
            for (i, g) in open.iter().zip(given) {
                heads[*i] = known.iter().find(|k| g == **k).map_or(Head::Other, |k| Head::Is(k));
            }
        }
        let columns: Vec<Value> = open.iter().map(|i| json!({ "head": label(*i).unwrap_or_default(), "as": if let Head::Is(f) = heads[*i] { f } else { "" } })).collect();
        let signs = heads.contains(&Head::Is("sign"));
        let mut reading = Reading { what, lex, how, year: self.year, unit, board: self.board, signs, section: String::new() };
        let mut rows: Vec<Value> = vec![];
        let mut numbers: HashSet<String> = HashSet::new();
        let top = if what == What::Account { ACCOUNTS_TOP } else { MEMBERS_TOP };
        for (at, cells) in t.rows.drain(..).skip(begin) {
            let filled: Vec<usize> = open.iter().copied().filter(|i| cells.get(*i).is_some_and(|c| !c.is_empty())).collect();
            if filled.is_empty() {
                continue;
            }
            // A line of accounts without an amount is the heading of those below it.
            if what == What::Account && filled.len() == 1 && table::amount(&cells[filled[0]], 1).is_none() {
                let only = scrub(&cells[filled[0]].text);
                if !squeeze(&only).contains("단위") {
                    reading.section = only.trim_matches(['<', '>', '[', ']', ' ']).to_string();
                }
                continue;
            }
            let get = |key: &str| heads.iter().position(|h| *h == Head::Is(readable(what).iter().find(|f| f.0 == key).map_or("", |f| f.0))).and_then(|i| cells.get(i)).cloned().unwrap_or_default();
            let (row, mut issues) = reading.row(&get);
            if what == What::Member && !row["no"].as_str().unwrap_or_default().is_empty() && !numbers.insert(row["no"].as_str().unwrap_or_default().into()) {
                issues.push("no_double");
            }
            let source = scrub(&filled.iter().map(|i| cells[*i].text.as_str()).collect::<Vec<_>>().join(" "));
            let known = self.known.contains(&sign_of(what, &row));
            rows.push(json!({ "line": at, "source": source.trim(), "row": row, "issues": issues, "known": known }));
            if rows.len() > top {
                return Err(user("error.too_many"));
            }
        }
        let unread = rows.iter().filter(|r| r["issues"].as_array().is_some_and(|i| !i.is_empty())).count();
        Ok(json!({ "by": "rules", "columns": columns, "fields": readable(what).iter().map(|f| f.0).collect::<Vec<_>>(), "rows": rows, "skipped": skipped,
            "sheets": book.sheets, "sheet": book.sheet, "unit": unit, "unread": unread }))
    }
}

fn plain_book(table: Table) -> Book {
    Book { table, sheets: vec![], sheet: None }
}

/// The bytes of a file the screen sends along.
pub fn bytes(args: &Value) -> Out<Option<Vec<u8>>> {
    let Some(data) = args["data"].as_str().filter(|d| !d.is_empty()) else { return Ok(None) };
    if data.len() / 4 * 3 > table::FILE_TOP + 3 {
        return Err(user("error.file_big"));
    }
    STANDARD.decode(data.trim()).map(Some).map_err(|_| user("error.file_broken"))
}

fn given_text(args: &Value) -> Out<String> {
    let text = args["text"].as_str().unwrap_or_default();
    if text.trim().is_empty() {
        return Err(user("error.nothing"));
    }
    if text.len() > TEXT_TOP { Err(user("error.too_long")) } else { Ok(text.replace("\r\n", "\n").replace('\r', "\n")) }
}

pub fn read(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let ctx = Ctx::new(app, &c)?;
    let job = Job::new(&ctx, &c, args)?;
    let book = match bytes(args)? {
        Some(data) => match table::file(&data, args["name"].as_str().unwrap_or_default(), args["sheet"].as_str().filter(|s| !s.is_empty()), &ctx.env.lang)? {
            File::Book(b) => b,
            File::Text(t) => plain_book(pasted(job.what, &t)),
        },
        None => plain_book(pasted(job.what, &given_text(args)?)),
    };
    job.lines(book, args["columns"].as_array(), false)
}

/// Text too uneven for the rules. What the model gives back has to stand in the line it says it is from, and is then read by the same
/// rules as everything else.
pub fn ai(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let ctx = Ctx::new(app, &c)?;
    let mut job = Job::new(&ctx, &c, args)?;
    drop(c);
    let text = given_text(args)?;
    let clean = prose(&text);
    let lines: Vec<&str> = clean.lines().collect();
    let keys: Vec<&'static str> = fields(job.what).iter().map(|f| f.0).collect();
    let Some(found) = ai::split_rows(app, job.what, &keys, &lines)? else {
        let mut out = job.lines(plain_book(pasted(job.what, &text)), None, false)?;
        out["failed"] = json!(true);
        return Ok(out);
    };
    let whole = squeeze(&clean);
    let mut rows = vec![];
    let mut covered: HashSet<usize> = HashSet::new();
    for f in &found {
        let Some(at) = f["line"].as_u64().map(|n| n as usize).filter(|n| (1..=lines.len()).contains(n)) else { continue };
        let source = squeeze(lines[at - 1]);
        let cells: Vec<Cell> = keys
            .iter()
            .map(|k| {
                let said = f[*k].as_str().unwrap_or_default();
                let wanted = squeeze(said);
                // A heading above may say what the lines below belong to.
                let there = source.contains(&wanted) || (*k == "section" && whole.contains(&wanted));
                if there { Cell::text(said) } else { Cell::default() }
            })
            .collect();
        if cells.iter().any(|c| !c.is_empty()) {
            covered.insert(at);
            rows.push((at, cells));
        }
    }
    rows.sort_by_key(|r| r.0);
    if job.what == What::Account && job.unit.is_none() {
        job.unit = Some(unit_in(&pasted(What::Attend, &clean)));
    }
    let mut out = job.lines(plain_book(Table { rows }), None, true)?;
    let mut added = 0;
    for r in out["rows"].as_array_mut().into_iter().flatten() {
        if let Some(l) = r["line"].as_u64().and_then(|n| lines.get(n as usize - 1)) {
            r["source"] = json!(l.trim());
            // The model may leave out that someone came for another.
            if job.what == What::Attend && r["row"]["how"] == "direct" && r["issues"].as_array().is_some_and(|i| !i.iter().any(|x| x == "absent" || x == "unsure_how")) && not_direct(l) {
                r["row"]["memo"] = json!(with_memo(r["row"]["memo"].as_str().unwrap_or_default().into(), l.trim()).chars().take(500).collect::<String>());
                if let Some(issues) = r["issues"].as_array_mut() {
                    if issues.is_empty() {
                        added += 1;
                    }
                    issues.push(json!("unsure_how"));
                }
            }
        }
    }
    out["by"] = json!("model");
    let left = lines.iter().enumerate().filter(|(i, l)| !l.trim().is_empty() && !covered.contains(&(i + 1))).count();
    out["unread"] = json!(out["unread"].as_u64().unwrap_or(0) + left as u64 + added);
    Ok(out)
}
