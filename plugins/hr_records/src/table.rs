//! A list of employees pasted from a sheet or read from a `.csv`: finds the columns, and turns each line into rows to check.
//! No model reads it. The file that `export.rs` writes has to come back here as "nothing changed".
use crate::book::{Attrs, Book, COMPANY, Person, Set, Status};
use crate::day::{self, Day};
use crate::rpc::{Out, too_big, user_n};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

pub const ROWS_MAX: usize = 1000;
pub const BYTES_MAX: usize = 2 * 1024 * 1024;

/// What a column can be read as, in the order to choose from.
pub const FIELDS: [&str; 15] =
    ["name", "number", "joined", "org", "parent", "lead", "post", "rank", "job", "work", "email", "phone", "probation", "contract", "exit"];

/// Headers as `key()` leaves them, in the seven languages. 직급 is in `GRADES`.
const HEADS: [(&str, &str); 15] = [
    ("name", "이름 성명 직원명 사원명 직원이름 직원 성함 name fullname employee employeename staffname 氏名 名前 社員名 従業員名 姓名 员工姓名 名字 员工 nombre nombrecompleto empleado nombreyapellidos nom nomcomplet nometprenom employe salarie nome nomecompleto funcionario colaborador"),
    ("number", "사번 사원번호 직원번호 사원id 직원id employeeid employeenumber employeeno empid empno staffid staffnumber id no 社員番号 従業員番号 社員id 工号 员工编号 员工号 编号 numerodeempleado ndeempleado noempleado idempleado codigodeempleado matricule numerodematricule numeroemploye matricula numerodofuncionario iddofuncionario"),
    ("joined", "입사일 입사일자 입사날짜 입사 입사년월일 hiredate datehired hired startdate joindate joiningdate dateofjoining joined joinedon dateofhire 入社日 入社年月日 入社 入职日期 入职时间 入职日 入职 fechadeingreso fechadealta fechadeincorporacion fechadecontratacion fechadeentrada ingreso dateembauche datedembauche datedentree dateentree embauche datedearrivee datedarrivee datadeadmissao admissao datadeentrada datadecontratacao"),
    ("org", "조직 부서 소속 팀 조직명 부서명 팀명 소속부서 소속조직 소속팀 현부서 department dept team org organization organisation orgunit unit 組織 部署 所属 部門 チーム 所属部署 所属組織 部署名 部门 组织 团队 所属部门 所在部门 部门名称 departamento equipo area organizacion unidad service departement equipe organisation direction unite setor equipe organizacao time unidade"),
    ("parent", "상위조직 상위부서 상위조직명 상위부서명 본부 parentorg parentorganization parentorganisation parentdepartment parentteam parentunit parent 上位組織 上位部署 親組織 親部署 上级部门 上级组织 上级 organizacionsuperior departamentosuperior unidadsuperior areasuperior equiposuperior organisationparente serviceparent departementparent equipeparente organisationsuperieure servicesuperieur organizacaosuperior setorsuperior equipesuperior"),
    ("lead", "조직장 조직장여부 부서장 부서장여부 팀장여부 리더 리더여부 lead leader islead isleader head ishead orglead teamlead teamleader departmenthead 組織長 部署長 責任者 リーダー 负责人 部门负责人 是否负责人 主管 responsable lider esresponsable esjefe jefe responsabledequipe estresponsable chef dirigeant responsavel gestor elider"),
    ("post", "직책 직책명 보직 position title seat positiontitle 役職 役職名 职务 职务名称 职位 cargo fonction poste"),
    ("rank", "직위 직위명 rank seniority 職位 职衔 rango categoria rang echelon posto senioridade"),
    ("job", "직무 직무명 담당업무 업무 담당직무 job role jobrole jobtitle jobfunction function duty duties 職務 職種 担当業務 仕事 岗位 岗位名称 工作内容 职能 puesto funcion rol puestodetrabajo trabajo metier role emploi funcao papel trabalho"),
    ("work", "근로유형 고용형태 고용유형 근무형태 근로형태 계약형태 계약유형 고용구분 employmenttype typeofemployment employment worktype contracttype employeetype workertype 雇用形態 雇用区分 契約形態 用工类型 用工形式 用工性质 雇佣类型 雇佣形式 员工类型 tipodecontrato tipodeempleo tipocontrato modalidad typedecontrat typecontrat typedemploi tipodevinculo vinculo tipodeemprego tipodecontratacao"),
    ("email", "이메일 메일 이메일주소 메일주소 회사이메일 email emailaddress mail workemail companyemail メール メールアドレス 邮箱 邮件 电子邮件 电子邮箱 邮箱地址 邮件地址 correo correoelectronico direcciondecorreo courriel adresseemail adressemail adressecourriel enderecodeemail"),
    ("phone", "전화 전화번호 휴대폰 휴대폰번호 휴대전화 휴대전화번호 핸드폰 핸드폰번호 연락처 모바일 phone phonenumber mobile mobilephone mobilenumber cell cellphone contact telephone tel 電話 電話番号 携帯 携帯電話 連絡先 电话 电话号码 手机 手机号 手机号码 联系电话 联系方式 telefono movil celular numerodetelefono telefonomovil portable mobileportable numerodetelephone telefone numerodetelefone"),
    ("probation", "수습종료일 수습종료 수습만료일 수습종료일자 수습기간종료일 probationend probationends probationenddate endofprobation probationuntil 試用期間終了日 試用期間終了 試用終了日 试用期结束日 试用期结束日期 试用期截止日期 试用期到期日 试用期结束 转正日期 findelperiododeprueba finperiododeprueba findeprueba finperiodedessai findeperiodedessai findelaperiodedessai fimdaexperiencia fimdoperiododeexperiencia fimdeexperiencia terminodaexperiencia"),
    ("contract", "계약종료일 계약종료 계약만료일 계약만료 계약종료일자 contractend contractends contractenddate endofcontract contractuntil contractexpiry 契約終了日 契約満了日 契約終了 合同结束日 合同结束日期 合同到期日 合同到期日期 合同截止日期 合同结束 findecontrato findelcontrato fincontrato vencimientodelcontrato findecontrat fincontrat finducontrat fimdocontrato fimdecontrato terminodocontrato"),
    ("exit", "퇴직일 퇴사일 퇴사일자 퇴직일자 퇴사날짜 퇴직날짜 퇴사 exitdate leavedate leavingdate lastday lastdayofwork lastworkingday terminationdate enddate resignationdate dateofleaving 退職日 退社日 退職年月日 离职日期 离职日 离职时间 最后工作日 fechadebaja fechadesalida ultimodia ultimodiadetrabajo salida datededepart datedesortie dernierjour dernierjourdetravail depart datadesaida datadedesligamento desligamento ultimodia ultimodiadetrabalho"),
];
/// Read as the rank where the rank itself is empty.
const GRADES: &str = "직급 직급명 등급 grade level joblevel jobgrade 等級 職級 职级 级别 职等 nivel grado grade niveau";
/// A first and a last name in two columns.
const GIVEN: &str = "firstname givenname prenom prenoms 名 이름 nombre nombres nome primeironome";
const FAMILY: &str = "lastname surname familyname apellido apellidos nomdefamille sobrenome 姓 성 氏";

/// Never read: who sees these anywhere in a header throws the column away.
const PRIVATE: &str = "주민 외국인등록 여권 생년 생일 출생 계좌 은행 주소 거주 급여 연봉 월급 기본급 시급 임금 보수 수당 가족 배우자 부양 자녀 \
    マイナンバー 個人番号 生年 誕生 口座 銀行 住所 給与 給料 年収 年俸 月給 賃金 家族 配偶者 扶養 \
    身份证 护照 出生 生日 账户 账号 银行 住址 地址 工资 薪资 薪酬 年薪 月薪 家庭 家属 配偶 \
    socialsecurity passport birth bankaccount iban homeaddress salary wage compensation payroll spouse dependent dependant children \
    nacimiento cumpleanos cuentabancaria domicilio direccion salario sueldo familia conyuge hijos dni seguridadsocial \
    naissance anniversaire comptebancaire domicile adresse salaire remuneration famille conjoint enfants securitesociale \
    nascimento aniversario contabancaria endereco remuneracao conjuge filhos cpf";
/// Too short to look for inside other words.
const PRIVATE_WHOLE: &str = "ssn rrn nin dob bank bankname address family pay basepay nationalid residentid idnumber idcard rg pis";

const YES: &str = "예 네 y yes o ㅇ 1 true t v ○ ◯ 〇 ✓ ✔ ✅ はい 是 有 si oui sim 조직장 부서장 팀장 lead leader head";
const NO: &str = "아니요 아니오 아뇨 n no 0 false f x × ✗ - いいえ 否 不是 无 non nao";

const WORKS: [(&str, &str); 8] = [
    ("regular", "정규직 정규 정직원 regular fulltime permanent regularemployee fulltimeemployee 正社員 正規 正規雇用 正式员工 正式 正式工 全职 fijo indefinido plantilla tiempocompleto cdi permanente titulaire tempsplein clt efetivo tempointegral"),
    ("contract", "계약직 계약 기간제 contract contractor fixedterm temporary temp contractemployee 契約社員 契約 有期雇用 合同工 合同制 合同制员工 contratado temporal plazofijo contratotemporal cdd contractuel temporario contratotemporario prazodeterminado"),
    ("dispatched", "파견직 파견 dispatched agency agencyworker dispatchedworker 派遣社員 派遣 派遣员工 派遣工 劳务派遣 cedido agencia deagencia interim interimaire detache terceirizado cedido"),
    ("daily", "일용직 일용 daily daylabor daylabour dailyworker dayworker dailywage 日雇い 日雇 日雇い労働者 临时工 日结工 日工 jornalero pordia journalier diarista"),
    ("freelance", "프리랜서 freelance freelancer フリーランス 業務委託 自由职业 自由职业者 自由职业者 autonomo independiente independant freelancer autonomo"),
    ("commissioned", "위촉직 위촉 commissioned appointed commissionedworker 嘱託社員 嘱託 特聘 聘任 委任 comisionado pornombramiento designado vacataire mandate commissionne comissionado nomeado"),
    ("executive", "등기임원 임원 executive director registeredexecutive boardmember registereddirector 登記役員 取締役 役員 登记高管 注册高管 董事 高管 consejero directivo directivoregistrado administrador dirigeant mandatairesocial administrateur dirigeantinscrit diretorestatutario diretor diretorregistrado executivo"),
    ("executive_unregistered", "비등기임원 미등기임원 unregisteredexecutive nonregisteredexecutive nonboardexecutive executiveunregistered unregistereddirector executivenonboard 非登記役員 執行役員 未登记高管 非登记高管 非注册高管 directivonoregistrado directivosinregistro cadredirigeant dirigeantnoninscrit diretornaoestatutario diretornaoregistrado executivonaoregistrado"),
];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Column {
    pub head: String,
    pub field: Option<&'static str>,
    /// Its values are thrown away before anyone sees them.
    pub private: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<String>>,
}

/// The name of a field a person chose for a column.
pub fn field(name: &str) -> Option<&'static str> {
    FIELDS.into_iter().find(|f| *f == name)
}

// ---------- reading the file ----------

/// UTF-8, UTF-16 when it is marked, else what older programs of the language write.
pub fn decode(bytes: &[u8], lang: &str) -> String {
    if let Some((e, skip)) = encoding_rs::Encoding::for_bom(bytes) {
        return e.decode_without_bom_handling(&bytes[skip..]).0.into_owned();
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    let old = match lang {
        "ko" => encoding_rs::EUC_KR,
        "ja" => encoding_rs::SHIFT_JIS,
        "zh-Hans" => encoding_rs::GB18030,
        _ => encoding_rs::WINDOWS_1252,
    };
    old.decode_without_bom_handling(bytes).0.into_owned()
}

/// A cell in quotes keeps its commas and line breaks. A quote that never ends is just a letter.
fn cells(text: &str, by: char, most: usize) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = vec![];
    let mut row: Vec<String> = vec![];
    let mut rest = text;
    while !rest.is_empty() && out.len() < most {
        let lead = rest.len() - rest.trim_start_matches(' ').len();
        let quoted = rest[lead..].strip_prefix('"').and_then(|inside| {
            let (mut cell, mut at) = (String::new(), 0);
            loop {
                let end = at + inside[at..].find('"')?;
                cell.push_str(&inside[at..end]);
                if !inside[end + 1..].starts_with('"') {
                    return Some((cell, &inside[end + 1..]));
                }
                cell.push('"');
                at = end + 2;
            }
        });
        let (mut cell, after) = quoted.unwrap_or((String::new(), rest));
        let end = after.find([by, '\n', '\r']).unwrap_or(after.len());
        cell.push_str(&after[..end]);
        row.push(cell.trim().to_string());
        rest = &after[end..];
        if let Some(next) = rest.strip_prefix(by) {
            rest = next;
            if rest.is_empty() {
                row.push(String::new());
            }
            continue;
        }
        rest = rest.strip_prefix("\r\n").or_else(|| rest.strip_prefix(['\n', '\r'])).unwrap_or(rest);
        let done = std::mem::take(&mut row);
        if done.iter().any(|c| !c.is_empty()) {
            out.push(done);
        }
    }
    if row.iter().any(|c| !c.is_empty()) && out.len() < most {
        out.push(row);
    }
    out
}

/// Lower case without accents, spaces, marks and what is in brackets.
fn key(s: &str) -> String {
    let mut depth = 0;
    let mut out = String::new();
    for c in s.chars().flat_map(char::to_lowercase) {
        match c {
            '(' | '（' | '[' => depth += 1,
            ')' | '）' | ']' => depth = (depth - 1).max(0),
            _ if depth > 0 => {}
            'à' | 'á' | 'â' | 'ã' | 'ä' => out.push('a'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => out.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => out.push('u'),
            'ç' => out.push('c'),
            'ñ' => out.push('n'),
            c if c.is_alphanumeric() => out.push(c),
            _ => {}
        }
    }
    out
}

fn has(list: &str, k: &str) -> bool {
    !k.is_empty() && list.split_whitespace().any(|w| w == k)
}

/// The field of a header, and whether it is a grade.
fn head_field(head: &str) -> (Option<&'static str>, bool) {
    let k = key(head);
    if has(GRADES, &k) {
        return (Some("rank"), true);
    }
    (HEADS.iter().find(|(_, names)| has(names, &k)).map(|(f, _)| *f), false)
}

/// `900101-1234567`
fn resident_number(s: &str) -> bool {
    let b: Vec<u8> = s.bytes().filter(|b| *b != b' ').collect();
    b.len() == 14 && b[6] == b'-' && b.iter().enumerate().all(|(n, c)| n == 6 || c.is_ascii_digit())
}

fn private(head: &str) -> bool {
    let k = key(head);
    head_field(head).0.is_none() && !has(GIVEN, &k) && !has(FAMILY, &k) && (has(PRIVATE_WHOLE, &k) || PRIVATE.split_whitespace().any(|w| k.contains(w)))
}

fn columns(heads: &[String]) -> Vec<Column> {
    let mut taken: Vec<(&str, bool)> = vec![];
    heads
        .iter()
        .map(|h| {
            let (f, grade) = head_field(h);
            let f = f.filter(|f| !taken.contains(&(*f, grade)));
            taken.extend(f.map(|f| (f, grade)));
            Column { head: h.clone(), field: f, private: private(h) }
        })
        .collect()
}

/// Puts a first name and a last name together where they are apart.
fn join_names(t: &mut Table) {
    let find = |list: &str| t.columns.iter().position(|c| has(list, &key(&c.head)));
    let Some(given) = find(GIVEN) else { return };
    let french = key(&t.columns[given].head).starts_with("prenom");
    let Some(family) = find(FAMILY).or_else(|| find("nom").filter(|_| french)) else { return };
    let cjk = t.columns[family].head.chars().any(|c| c > '\u{2e80}');
    for r in &mut t.rows {
        let (g, f) = (r[given].clone(), std::mem::take(&mut r[family]));
        r[given] = (if cjk { format!("{f}{g}") } else { format!("{g} {f}") }).trim().to_string();
    }
    let head = format!("{} + {}", t.columns[given].head, t.columns[family].head);
    for c in t.columns.iter_mut().filter(|c| c.field == Some("name")) {
        c.field = None;
    }
    t.columns[given] = Column { head, field: Some("name"), private: false };
    t.columns.remove(family);
    t.rows.iter_mut().for_each(|r| drop(r.remove(family)));
}

/// None: it is not a table, so the model may read it. A `.csv` is always one, even when no header is known.
pub fn split(text: &str, csv: bool) -> Out<Option<Table>> {
    if text.len() > BYTES_MAX {
        return Err(too_big(text.len()));
    }
    let text = text.trim_start_matches('\u{feff}');
    let first = |by: char| cells(text, by, 1).pop().unwrap_or_default();
    let heads = ['\t', ',', ';'].map(|by| (by, first(by)));
    let known = |heads: &[String]| {
        let has_name = |c: &Column| c.field == Some("name") || has(GIVEN, &key(&c.head));
        let cols = columns(heads);
        let found = cols.iter().filter(|c| c.field.is_some()).count();
        (cols.iter().any(has_name) && (found > 1 || (found == 1 && !cols.iter().any(|c| c.field == Some("name"))))).then_some(found)
    };
    let best = heads.iter().filter_map(|(by, h)| Some((known(h)?, *by))).rev().max_by_key(|(n, _)| *n).map(|(_, by)| by);
    let by = match best {
        Some(by) => by,
        None if csv => heads.iter().rev().max_by_key(|(_, h)| h.len()).map_or(',', |(by, _)| *by),
        None => return Ok(None),
    };
    let mut rows = cells(text, by, ROWS_MAX + 2);
    if rows.is_empty() {
        return Ok(None);
    }
    if rows.len() > ROWS_MAX + 1 {
        return Err(user_n("error.too_many_rows", cells(text, by, usize::MAX).len() - 1));
    }
    let heads = rows.remove(0);
    let mut t = Table { columns: columns(&heads), rows };
    for r in &mut t.rows {
        r.resize(heads.len(), String::new());
    }
    for (n, c) in t.columns.iter_mut().enumerate() {
        if resident_number(&c.head) || t.rows.iter().any(|r| resident_number(&r[n])) {
            (c.field, c.private) = (None, true);
            if resident_number(&c.head) {
                c.head.clear();
            }
        }
        if c.private {
            t.rows.iter_mut().for_each(|r| r[n].clear());
        }
    }
    join_names(&mut t);
    Ok(Some(t))
}

// ---------- reading a cell ----------

/// `'` before what a sheet would run as a formula. `open_cell` takes it off again.
pub fn safe_cell(s: &str) -> String {
    if s.trim_start_matches('\'').starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.to_string() }
}

fn open_cell(s: &str) -> &str {
    match s.strip_prefix('\'') {
        Some(rest) if s.trim_start_matches('\'').starts_with(['=', '+', '-', '@', '\t', '\r']) => rest,
        _ => s,
    }
}

/// A full date only. `03/04/2026` can be told apart by the language of the app, or not at all.
pub fn read_day(s: &str, lang: &str) -> Option<Day> {
    let s = s.trim();
    // A sheet may add the time of day.
    let s = s.split_once(['T', ' ']).filter(|(d, t)| t.contains(':') && d.len() >= 8).map_or(s, |(d, _)| d);
    if s.chars().any(|c| !(c.is_ascii_digit() || " -./년월일年月日".contains(c))) {
        return None;
    }
    let n: Vec<&str> = s.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).collect();
    let of = |y: &str, m: &str, d: &str| day::read(&format!("{y}-{m:0>2}-{d:0>2}"));
    match n[..] {
        [x] if x.len() == 8 && x == s => of(&x[..4], &x[4..6], &x[6..]),
        [y, m, d] if y.len() == 4 => of(y, m, d),
        [a, b, y] if y.len() == 4 => {
            let (x, z) = (a.parse::<u32>().ok()?, b.parse::<u32>().ok()?);
            match lang {
                _ if x > 12 => of(y, b, a),
                _ if z > 12 || x == z => of(y, a, b),
                "en" => of(y, a, b),
                "es" | "fr" | "pt-BR" => of(y, b, a),
                _ => None,
            }
        }
        _ => None,
    }
}

fn read_work(s: &str) -> Option<&'static str> {
    let k = key(s);
    WORKS.iter().find(|(id, names)| *id == s || has(names, &k)).map(|(id, _)| *id)
}

fn read_yes(s: &str) -> Option<bool> {
    let k = if key(s).is_empty() { s.trim().to_string() } else { key(s) };
    if has(YES, &k) { Some(true) } else { has(NO, &k).then_some(false) }
}

/// Names are the same with other spaces and capitals.
pub fn squeeze(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect()
}

// ---------- orgs ----------

enum Place {
    /// An org there is.
    Here(i64),
    /// Names from the top. The last one is not there yet.
    New(Vec<String>),
    /// Several have this name.
    Many(String),
}

struct Orgs<'a> {
    book: &'a Book,
    /// The parent that the table itself gives to an org.
    parents: HashMap<String, String>,
}

impl Orgs<'_> {
    fn line(&self, id: i64) -> Vec<&str> {
        self.book.line(id).into_iter().filter(|o| o.id != COMPANY).map(|o| o.name.as_str()).collect()
    }

    fn is_company(&self, name: &str) -> bool {
        self.book.org(COMPANY).is_some_and(|o| squeeze(&o.name) == squeeze(name))
    }

    /// `제품본부 > 개발팀`, or a name with its parent in another column.
    fn find(&self, said: &str, parent: &str, now: Option<i64>) -> Place {
        let whole = |id: i64| self.line(id).join(" > ") == said;
        if parent.is_empty() && let Some(o) = self.book.orgs.iter().find(|o| o.id != COMPANY && whole(o.id)) {
            return Place::Here(o.id);
        }
        let split = |s: &str| s.split(['>', '＞']).map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect::<Vec<_>>();
        let mut path = split(said);
        if !parent.is_empty() && path.len() == 1 {
            let mut up = split(parent);
            up.append(&mut path);
            path = up;
        }
        if path.is_empty() {
            return Place::New(vec![said.to_string()]);
        }
        while let Some(up) = self.parents.get(&squeeze(&path[0])).filter(|up| path.len() < crate::book::DEPTH_MAX && !path.iter().any(|p| squeeze(p) == squeeze(up))) {
            path.insert(0, up.clone());
        }
        if path.len() == 1 && self.is_company(&path[0]) {
            return Place::Here(COMPANY);
        }
        let rooted = path.len() > 1 && self.is_company(&path[0]);
        if rooted {
            path.remove(0);
        }
        let mut found = self.ending(&path, rooted);
        if let Some(id) = now.filter(|n| found.contains(n)) {
            return Place::Here(id);
        }
        // Of two with one name, the one that can still be used.
        if found.len() > 1 {
            let open: Vec<i64> = found.iter().copied().filter(|id| self.book.org(*id).is_some_and(|o| o.ends.is_none())).collect();
            found = if open.len() == 1 { open } else { found };
        }
        match found[..] {
            [id] => Place::Here(id),
            [] => {
                // Hang the new ones under the org they start from.
                for n in (1..path.len()).rev() {
                    if let [up] = self.ending(&path[..n], rooted)[..] {
                        let mut full: Vec<String> = self.line(up).into_iter().map(String::from).collect();
                        full.extend_from_slice(&path[n..]);
                        return Place::New(full);
                    }
                }
                Place::New(path)
            }
            _ => Place::Many(path.pop().unwrap_or_default()),
        }
    }

    /// Orgs whose line of names is the path, else ends with it.
    fn ending(&self, path: &[String], rooted: bool) -> Vec<i64> {
        let want: Vec<String> = path.iter().map(|p| squeeze(p)).collect();
        let lines = self.book.orgs.iter().filter(|o| o.id != COMPANY).map(|o| (o.id, self.line(o.id).into_iter().map(squeeze).collect::<Vec<_>>()));
        let ends: Vec<(i64, Vec<String>)> = lines.filter(|(_, l)| l.ends_with(&want)).collect();
        match ends.iter().find(|(_, l)| l.len() == want.len()) {
            Some((id, _)) => vec![*id],
            None if rooted => vec![],
            None => ends.into_iter().map(|(id, _)| id).collect(),
        }
    }
}

// ---------- rows to check ----------

struct Line<'a> {
    table: &'a Table,
    cells: &'a [String],
}

impl<'a> Line<'a> {
    fn get(&self, f: &str) -> &'a str {
        let all = || self.table.columns.iter().zip(self.cells).filter(|(c, v)| c.field == Some(f) && !c.private && !v.is_empty());
        let own = all().find(|(c, _)| f != "rank" || !head_field(&c.head).1);
        own.or_else(|| all().next()).map_or("", |(_, v)| open_cell(v).trim())
    }

    /// What the line says about the fields that only a move changes, without the org.
    fn set(&self) -> Set {
        let text = |f: &str| Some(self.get(f).to_string()).filter(|s| !s.is_empty());
        Set { org: None, lead: read_yes(self.get("lead")), post: text("post"), rank: text("rank"), job: text("job"), work: read_work(self.get("work")).map(String::from) }
    }
}

enum Who<'a> {
    One(&'a Person),
    Many(Vec<i64>),
    New,
}

fn who<'a>(l: &Line, book: &'a Book, joined: Option<Day>, today: Day) -> Who<'a> {
    let (number, name) = (l.get("number"), squeeze(l.get("name")));
    if let Some(p) = book.people.iter().find(|p| !number.is_empty() && p.number.as_deref() == Some(number)) {
        return Who::One(p);
    }
    if name.is_empty() {
        return Who::New;
    }
    let named: Vec<&Person> = book.people.iter().filter(|p| squeeze(&p.name) == name).collect();
    let pick = |mut of: Vec<&'a Person>| {
        for (f, value) in [("email", (|p| &p.email) as fn(&Person) -> &String), ("phone", |p| &p.phone)] {
            if of.len() > 1 && of.iter().filter(|p| value(p) == l.get(f)).count() == 1 && !l.get(f).is_empty() {
                of.retain(|p| value(p) == l.get(f));
            }
        }
        if let [p] = of[..] { Who::One(p) } else { Who::Many(of.iter().map(|p| p.id).collect()) }
    };
    let same_day: Vec<&Person> = named.iter().copied().filter(|p| Some(p.joined) == joined).collect();
    if !same_day.is_empty() {
        return pick(same_day);
    }
    // Another number and another first day: a new person with the same name.
    let other = |p: &Person| joined.is_some() && !number.is_empty() && p.number.is_some();
    let here: Vec<&Person> = named.into_iter().filter(|p| book.status(p, today) != Status::Left && !other(p)).collect();
    if here.is_empty() { Who::New } else { pick(here) }
}

/// A day of the line, or what stands there when it cannot be read.
fn day_of(l: &Line, f: &str, lang: &str) -> (Option<Day>, Option<String>) {
    let said = l.get(f);
    let d = read_day(said, lang);
    (d, (d.is_none() && !said.is_empty()).then(|| said.to_string()))
}

fn put_place(row: &mut Value, place: Option<Place>) {
    match place {
        Some(Place::Here(id)) => row["set"]["org"] = json!(id),
        Some(Place::New(path)) => row["org_path"] = json!(path),
        Some(Place::Many(name)) => row["org_said"] = json!(name),
        None => {}
    }
}

/// One to three rows for a line: joining or a change, corrected details, and leaving. `apply` is the day from which changes of
/// people who are here already count. `at` says which line a row is of, and which of its rows.
pub fn rows(t: &Table, book: &Book, lang: &str, today: Day, apply: Day) -> Vec<Value> {
    let lines = || t.rows.iter().map(|cells| Line { table: t, cells });
    let parents = lines().map(|l| (squeeze(l.get("org")), l.get("parent").to_string())).filter(|(o, p)| !o.is_empty() && !p.is_empty() && *o != squeeze(p));
    let orgs = Orgs { book, parents: parents.collect() };
    let mut out = vec![];
    for (n, l) in lines().enumerate().filter(|(_, l)| FIELDS.iter().any(|f| !l.get(f).is_empty())) {
        let first = out.len();
        let name = l.get("name");
        let (joined, joined_said) = day_of(&l, "joined", lang);
        let (exit, exit_said) = day_of(&l, "exit", lang);
        let mut info = Map::new();
        for f in ["number", "email", "phone"] {
            if !l.get(f).is_empty() {
                info.insert(f.into(), json!(l.get(f)));
            }
        }
        // A date that cannot be read stays as it is written, for the check to point at.
        for f in ["probation", "contract"] {
            if !l.get(f).is_empty() {
                info.insert(f.into(), json!(read_day(l.get(f), lang).map_or_else(|| l.get(f).to_string(), day::write)));
            }
        }
        // Someone right under a division has the division only.
        let (org, parent) = if l.get("org").is_empty() { (l.get("parent"), "") } else { (l.get("org"), l.get("parent")) };
        let place = |now: Option<i64>| Some(org).filter(|o| !o.is_empty()).map(|o| orgs.find(o, parent, now));
        let mut left = json!({ "kind": "exit", "said": name, "name": name, "date": exit.map(day::write), "date_said": exit_said });
        let leaves = !l.get("exit").is_empty();
        match who(&l, book, joined, today) {
            Who::New => {
                let set = l.set();
                let flags: Vec<&str> = set.work.is_none().then_some("default_work").into_iter().collect();
                let mut row = json!({ "kind": "hire", "said": name, "name": name, "date": joined.map(day::write), "date_said": joined_said, "set": set.json(), "info": info, "flags": flags });
                if set.work.is_none() {
                    row["set"]["work"] = json!("regular");
                }
                put_place(&mut row, place(None));
                out.push(row);
                if leaves {
                    out.push(left);
                }
            }
            Who::Many(ids) => {
                let set = l.set().json();
                let moved = set.as_object().is_some_and(|s| !s.is_empty()) || !org.is_empty();
                let ask = |row: &mut Value| {
                    row["flags"] = json!(["who_many"]);
                    row["candidates"] = json!(ids);
                };
                if moved {
                    let mut row = json!({ "kind": "change", "said": name, "name": name, "date": day::write(apply), "set": set });
                    put_place(&mut row, place(None));
                    ask(&mut row);
                    out.push(row);
                }
                if !info.is_empty() || !(moved || leaves) {
                    let mut row = json!({ "kind": "info", "said": name, "name": name, "info": info });
                    ask(&mut row);
                    out.push(row);
                }
                if leaves {
                    ask(&mut left);
                    out.push(left);
                }
            }
            Who::One(p) => {
                let before = out.len();
                let base = json!({ "said": name, "name": p.name, "person": p.id });
                let row = |more: Value| {
                    let mut r = base.clone();
                    more.as_object().into_iter().flatten().for_each(|(k, v)| r[k] = v.clone());
                    r
                };
                let day = apply.max(p.joined);
                let now = book.attrs(p, day);
                if let Some(r) = change(&l, &now, place(now.org), day, &row) {
                    out.push(r);
                }
                let was = |f: &str| match f {
                    "number" => p.number.clone().unwrap_or_default(),
                    "email" => p.email.clone(),
                    "phone" => p.phone.clone(),
                    "probation" => p.probation.map(day::write).unwrap_or_default(),
                    _ => p.contract.map(day::write).unwrap_or_default(),
                };
                info.retain(|f, v| v.as_str() != Some(&was(f)));
                if !name.is_empty() && squeeze(name) != squeeze(&p.name) {
                    info.insert("name".into(), json!(name));
                }
                if let Some(said) = joined.filter(|d| *d != p.joined).map(day::write).or(joined_said) {
                    info.insert("joined".into(), json!(said));
                }
                if !info.is_empty() {
                    out.push(row(json!({ "kind": "info", "info": info })));
                }
                if leaves && (exit.is_none() || exit != book.exit(p.id).map(|e| e.0)) {
                    out.push(row(left));
                    let last = out.len() - 1;
                    out[last]["name"] = json!(p.name);
                }
                if out.len() == before {
                    out.push(row(json!({ "kind": "info", "same": true })));
                }
            }
        }
        for r in &mut out[first..] {
            let part = match r["kind"].as_str() { Some("exit") => 2, Some("info") => 1, _ => 0 };
            r["at"] = json!([n, part]);
        }
    }
    out
}

/// Only what differs. With another org, the lead and the post of the line are said again: else they would end with the old org.
fn change(l: &Line, now: &Attrs, place: Option<Place>, day: Day, row: &impl Fn(Value) -> Value) -> Option<Value> {
    let place = place.filter(|p| !matches!(p, Place::Here(id) if now.org == Some(*id)));
    let mut set = l.set();
    let moved = place.is_some();
    set.lead = set.lead.filter(|x| moved || *x != now.lead);
    set.post = set.post.filter(|x| moved || *x != now.post);
    set.rank = set.rank.filter(|x| *x != now.rank);
    set.job = set.job.filter(|x| *x != now.job);
    set.work = set.work.filter(|x| *x != now.work);
    if !moved && set == Set::default() {
        return None;
    }
    let mut r = row(json!({ "kind": "change", "date": day::write(day), "set": set.json() }));
    put_place(&mut r, place);
    Some(r)
}
