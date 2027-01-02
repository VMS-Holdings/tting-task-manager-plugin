//! Tables out of xlsx, xls, csv, tsv and pasted text, and what the words in them mean.
use crate::app::Env;
use crate::dates::{self, Kind, narrow};
use crate::rpc::{Fault, Out, user};
use calamine::{Data, Dimensions, ExcelDateTime, Reader, SheetType, SheetVisible, Xls, XlsError, Xlsx, XlsxError};
use chrono::NaiveDate;
use std::borrow::Cow;
use std::collections::HashMap;
use std::io::Cursor;

pub const ROWS: usize = 2000;
pub const COLS: usize = 200;
const SHEETS: usize = 20;
const BYTES: usize = 10 << 20;
/// What a workbook may grow to when it is unpacked.
const UNPACKED: u64 = 300 << 20;
const CHARS: usize = 200_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub text: String,
    /// Set when the workbook itself says that this is a day.
    pub day: Option<NaiveDate>,
}

#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<Cell>>,
    pub cols: usize,
}

static NONE: Cell = Cell { text: String::new(), day: None };

impl Sheet {
    pub fn at(&self, r: usize, c: usize) -> &Cell {
        self.rows.get(r).and_then(|row| row.get(c)).unwrap_or(&NONE)
    }

    pub fn text(&self, r: usize, c: usize) -> &str {
        &self.at(r, c).text
    }

    /// Lines for columns.
    pub fn turned(&self) -> Sheet {
        Sheet { name: self.name.clone(), rows: (0..self.cols).map(|c| (0..self.rows.len()).map(|r| self.at(r, c).clone()).collect()).collect(), cols: self.rows.len() }
    }

    pub fn blank(&self, r: usize) -> bool {
        self.rows[r].iter().all(|c| c.text.is_empty())
    }
}

fn broken<E: std::fmt::Debug>(e: E) -> Fault {
    eprintln!("sheet: {e:?}");
    user("error.file_broken")
}

/// Cells as they come, in any order. Empty ones do not count toward the size.
#[derive(Default)]
struct Grid {
    cells: Vec<(usize, usize, Cell)>,
    rows: usize,
    cols: usize,
}

impl Grid {
    fn put(&mut self, r: usize, c: usize, cell: Cell) -> Out<()> {
        if cell.text.is_empty() {
            return Ok(());
        }
        if r >= ROWS || c >= COLS {
            return Err(user("error.file_rows"));
        }
        self.rows = self.rows.max(r + 1);
        self.cols = self.cols.max(c + 1);
        self.cells.push((r, c, cell));
        Ok(())
    }

    fn sheet(self, name: &str, merged: &[Dimensions]) -> Option<Sheet> {
        let mut rows = vec![vec![Cell::default(); self.cols]; self.rows];
        for (r, c, cell) in self.cells {
            rows[r][c] = cell;
        }
        for d in merged {
            let (top, left) = (d.start.0 as usize, d.start.1 as usize);
            let Some(first) = rows.get(top).and_then(|row| row.get(left)).filter(|c| !c.text.is_empty()).cloned() else { continue };
            for row in rows.iter_mut().take(d.end.0 as usize + 1).skip(top) {
                for cell in row.iter_mut().take(d.end.1 as usize + 1).skip(left) {
                    *cell = first.clone();
                }
            }
        }
        (self.rows > 1 && self.cols > 1).then(|| Sheet { name: name.trim().to_string(), rows, cols: self.cols })
    }
}

fn number(n: f64) -> String {
    let n = (n * 1e9).round() / 1e9;
    if n == n.trunc() && n.abs() < 1e15 { format!("{}", n as i64) } else { format!("{n}") }
}

fn dated(d: ExcelDateTime) -> Cell {
    let v = d.as_f64();
    let (y, m, day, hour, minute, ..) = d.to_ymd_hms_milli();
    // Less than one day is a time. A small whole number is a day of the month in the format of a date.
    if d.is_duration() || v < 1.0 {
        return plain(&format!("{hour:02}:{minute:02}"));
    }
    if v < 60.0 {
        return plain(&number(v));
    }
    let day = NaiveDate::from_ymd_opt(y.into(), m.into(), day.into());
    Cell { text: day.map(|d| d.to_string()).unwrap_or_default(), day }
}

fn plain(text: &str) -> Cell {
    Cell { text: compose(text.trim()).into_owned(), day: None }
}

fn iso(text: &str) -> Cell {
    let day = text.get(..10).and_then(|t| t.parse().ok());
    Cell { text: day.map_or_else(|| text.to_string(), |d: NaiveDate| d.to_string()), day }
}

fn cell(data: &Data) -> Cell {
    match data {
        Data::Int(n) => plain(&n.to_string()),
        Data::Float(n) => plain(&number(*n)),
        Data::String(s) => plain(s),
        Data::Bool(b) => plain(if *b { "TRUE" } else { "FALSE" }),
        Data::DateTime(d) => dated(*d),
        Data::DateTimeIso(s) => iso(s),
        Data::DurationIso(s) => plain(s),
        Data::Error(e) => plain(&e.to_string()),
        Data::Empty => Cell::default(),
    }
}

fn wanted(all: &[calamine::Sheet]) -> Out<Vec<String>> {
    let names: Vec<String> = all.iter().filter(|s| s.typ == SheetType::WorkSheet && s.visible == SheetVisible::Visible).map(|s| s.name.clone()).collect();
    if names.len() > SHEETS { Err(user("error.file_sheets")) } else { Ok(names) }
}

fn xlsx(bytes: &[u8]) -> Out<Vec<Sheet>> {
    if bytes.starts_with(b"PK") {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(broken)?;
        let size: u64 = (0..zip.len()).filter_map(|i| zip.by_index_raw(i).ok().map(|f| f.size())).sum();
        if size > UNPACKED {
            return Err(user("error.file_big"));
        }
    }
    let mut book: Xlsx<_> = Xlsx::new(Cursor::new(bytes)).map_err(|e| match e {
        XlsxError::Password => user("error.file_locked"),
        e => broken(e),
    })?;
    let mut out = vec![];
    for name in wanted(book.sheets_metadata())? {
        let merged = book.merge_cells_by_sheet_name(&name).map_err(broken)?;
        let mut grid = Grid::default();
        let mut reader = book.worksheet_cells_reader(&name).map_err(broken)?;
        while let Some(found) = reader.next_cell().map_err(broken)? {
            let (r, c) = found.get_position();
            grid.put(r as usize, c as usize, cell(&found.get_value().clone().into()))?;
        }
        out.extend(grid.sheet(&name, &merged));
    }
    Ok(out)
}

fn xls(bytes: &[u8]) -> Out<Vec<Sheet>> {
    let mut book: Xls<_> = match Xls::new(Cursor::new(bytes)) {
        Ok(book) => book,
        Err(XlsError::Password) => return Err(user("error.file_locked")),
        // An encrypted .xlsx is packed in the same container as an .xls.
        Err(e) => return Err(xlsx(bytes).err().filter(|f| f.1 == "error.file_locked").unwrap_or_else(|| broken(e))),
    };
    let mut out = vec![];
    for name in wanted(book.sheets_metadata())? {
        let merged = book.merge_cells_by_sheet_name(&name).map_err(broken)?;
        let range = book.worksheet_range(&name).map_err(broken)?;
        let (top, left) = range.start().unwrap_or_default();
        let mut grid = Grid::default();
        for (r, c, data) in range.used_cells() {
            grid.put(r + top as usize, c + left as usize, cell(data))?;
        }
        out.extend(grid.sheet(&name, &merged));
    }
    Ok(out)
}

/// A text file in UTF-8, UTF-16 or the old encoding of the person's country. Korean is tried everywhere.
fn decode(bytes: &[u8], lang: &str) -> String {
    use encoding_rs::{EUC_KR, Encoding, GB18030, SHIFT_JIS, WINDOWS_1252};
    if let Some((encoding, _)) = Encoding::for_bom(bytes) {
        return encoding.decode(bytes).0.into_owned();
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_string();
    }
    let korean = |s: &str| s.contains(|c| ('가'..='힣').contains(&c));
    let own = match lang {
        "ja" => SHIFT_JIS,
        "zh-Hans" => GB18030,
        "ko" => EUC_KR,
        _ => WINDOWS_1252,
    };
    let tries = if ["ja", "zh-Hans"].contains(&lang) { [own, EUC_KR] } else { [EUC_KR, own] };
    for encoding in tries {
        let (text, _, bad) = encoding.decode(bytes);
        if !bad && (encoding != EUC_KR || korean(&text)) {
            return text.into_owned();
        }
    }
    own.decode(bytes).0.into_owned()
}

/// Between which characters the first lines are cut into the most cells.
fn delimiter(text: &str) -> u8 {
    let count = |d: u8| {
        let mut quoted = false;
        let mut lines = 0;
        let mut n = 0;
        for b in text.bytes() {
            match b {
                b'"' => quoted = !quoted,
                b'\n' if !quoted => lines += 1,
                b if b == d && !quoted => n += 1,
                _ => {}
            }
            if lines == 20 {
                break;
            }
        }
        n
    };
    // On a tie the tab wins: what is copied out of a spreadsheet has tabs.
    b";,\t".iter().copied().max_by_key(|d| count(*d)).unwrap_or(b'\t')
}

pub fn from_text(text: &str, name: &str) -> Out<Vec<Sheet>> {
    let text = text.trim_start_matches('\u{feff}').trim_matches(['\r', '\n']);
    let mut reader = csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(delimiter(text)).from_reader(text.as_bytes());
    let mut grid = Grid::default();
    for (r, record) in reader.records().enumerate() {
        for (c, text) in record.map_err(broken)?.iter().enumerate() {
            grid.put(r, c, plain(text))?;
        }
    }
    let sheet = grid.sheet(name, &[]).ok_or_else(|| user("error.file_empty"))?;
    Ok(vec![sheet])
}

pub fn pasted(text: &str, name: &str) -> Out<Vec<Sheet>> {
    if text.chars().count() > CHARS { Err(user("error.text_big")) } else { from_text(text, name) }
}

/// `file.name.xlsx` without its ending.
pub fn stem(name: &str) -> String {
    let name = compose(name);
    name.rsplit_once('.').map_or(&*name, |(s, _)| s).trim().to_string()
}

pub fn from_file(name: &str, bytes: &[u8], lang: &str) -> Out<Vec<Sheet>> {
    let ending = name.rsplit('.').next().unwrap_or_default().to_lowercase();
    if !["xlsx", "xlsm", "xls", "csv", "tsv", "txt"].contains(&ending.as_str()) || bytes.starts_with(b"%PDF") {
        return Err(user("error.file_kind"));
    }
    if bytes.len() > BYTES {
        return Err(user("error.file_big"));
    }
    let excel = ending.starts_with("xls");
    let read = || match bytes {
        [b'P', b'K', ..] => xlsx(bytes),
        [0xd0, 0xcf, 0x11, 0xe0, ..] => xls(bytes),
        // Some systems save text with the ending of a workbook, others a web page.
        _ if excel && (bytes.contains(&0) || bytes.trim_ascii_start().starts_with(b"<") || bytes.is_empty()) => Err(user("error.file_broken")),
        _ => from_text(&decode(bytes, lang), &stem(name)),
    };
    // The reader of old workbooks stops with a panic on some damaged files.
    let sheets = std::panic::catch_unwind(std::panic::AssertUnwindSafe(read)).unwrap_or_else(|_| Err(user("error.file_broken")))?;
    if sheets.is_empty() { Err(user("error.file_empty")) } else { Ok(sheets) }
}

/// Letters that came apart: file names on a Mac spell `가` as `ᄀ` and `ᅡ`.
pub fn compose(text: &str) -> Cow<'_, str> {
    if !text.contains(|c| matches!(c, '\u{1100}'..='\u{11ff}' | '\u{3099}' | '\u{309a}')) {
        return Cow::Borrowed(text);
    }
    let mut out = String::new();
    for c in text.chars() {
        let last = out.chars().last().map_or(0, |c| c as u32);
        let c = c as u32;
        let joined = match c {
            0x1161..=0x1175 if (0x1100..=0x1112).contains(&last) => Some(0xac00 + ((last - 0x1100) * 21 + c - 0x1161) * 28),
            0x11a8..=0x11c2 if (0xac00..=0xd7a3).contains(&last) && (last - 0xac00).is_multiple_of(28) => Some(last + c - 0x11a7),
            0x3099 if last > 0x3040 => Some(last + 1),
            0x309a if last > 0x3040 => Some(last + 2),
            _ => None,
        };
        if joined.is_some() {
            out.pop();
        }
        out.extend(char::from_u32(joined.unwrap_or(c)));
    }
    Cow::Owned(out)
}

// What a cell of an attendance sheet says.
pub const NOTHING: u8 = 0;
pub const PRESENT: u8 = 1;
pub const LATE: u8 = 2;
pub const MAKEUP: u8 = 3;
pub const EARLY: u8 = 4;
pub const ABSENT: u8 = 5;
pub const STATES: [&str; 6] = ["none", "present", "late", "makeup", "early", "absent"];

pub fn state(name: &str) -> Option<u8> {
    STATES.iter().position(|s| *s == name).map(|i| i as u8)
}

/// All cells with only a time in them are one sign.
pub const TIME: &str = "00:00";

const SIGNS: [(u8, &str); 6] = [
    (NOTHING, "- – — ― ー ㅡ 휴강 휴원 休講 停课 noclass nolesson cancelled canceled sinclase pasdecours semaula"),
    (PRESENT, "출석 출 ○ o ◯ 〇 ⭕ ● ✓ ✔ √ ☑ ✅ v 수업종료 등원 정상출석 present p attended 出席 出 出勤 已到 到 正常 presente asistió asistio asistencia présent présente presença"),
    (LATE, "지각 지 late l tardy 遅刻 遅 迟到 迟 tarde retraso tardanza retard enretard atraso atrasado atrasada"),
    (MAKEUP, "보강 보 makeup make-up 補講 補 振替 补课 补 recuperación recuperacion rattrapage reposição reposicao"),
    (EARLY, "조퇴 조 earlyleave leftearly early 早退 早 salidaanticipada salióantes départanticipé partitôt saídaantecipada saiumaiscedo"),
    (ABSENT, "결석 결 × x ✕ ✖ ✗ ✘ ❌ absent a 미출석 불출석 병결 欠席 欠 病欠 缺席 缺勤 缺 旷课 ausente ausencia ausência falta faltó absente absence"),
];

/// Letters that mean something only in one language.
const SHORT: [(&str, u8, &str); 14] = [
    ("en", LATE, "L"),
    ("en", MAKEUP, "M"),
    ("en", EARLY, "EL"),
    ("es", LATE, "R"),
    ("es", MAKEUP, "RC"),
    ("es", EARLY, "SA"),
    ("es", ABSENT, "F"),
    ("fr", LATE, "R"),
    ("fr", MAKEUP, "RT"),
    ("fr", EARLY, "DA"),
    ("pt-BR", LATE, "AT"),
    ("pt-BR", MAKEUP, "RP"),
    ("pt-BR", EARLY, "SA"),
    ("pt-BR", ABSENT, "F"),
];

/// The sign a template and the sample write for a state.
pub fn short(lang: &str, code: u8) -> &'static str {
    match (code, lang) {
        (PRESENT, _) => "○",
        (ABSENT, _) => "×",
        (_, "ko") => ["지", "보", "조"][code as usize - 2],
        (_, "ja") => ["遅", "補", "早"][code as usize - 2],
        (_, "zh-Hans") => ["迟", "补", "早"][code as usize - 2],
        _ => SHORT.iter().find(|(l, c, _)| *l == lang && *c == code).map_or("", |s| s.2),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Head {
    Name,
    /// One half of a name in two columns.
    Part,
    Class,
    Day,
    State,
    Exam,
    /// Names the exam only when nothing else does.
    Subject,
    Full,
    Kind,
    Score,
    Comment,
    Skip,
}

const HEADS: [(Head, &str); 12] = [
    (Head::Name, "이름 성명 성함 학생 학생명 학생이름 학생성명 원생 원생명 원생이름 name student studentname nameofstudent fullname pupil learner 名前 氏名 お名前 生徒 生徒名 生徒氏名 学生名 児童名 姓名 名字 学生 学生姓名 学员 学员姓名 nombre nombres alumno alumna alumnos estudiante nombredelalumno nombrecompleto nombreyapellidos nom élève élèves nomdel'élève nometprénom étudiant nome aluno aluna alunos nomedoaluno nomecompleto estudante"),
    (Head::Part, "firstname lastname surname familyname givenname apellido apellidos prénom sobrenome"),
    (Head::Class, "반 반명 반이름 클래스 클래스명 수업 수업명 강좌 강좌명 class classname group groupname course section クラス クラス名 組 班级 班 班级名称 班名 clase grupo curso classe groupe cours turma"),
    (Head::Day, "날짜 일자 시험일 시험일자 시험날짜 응시일 응시일자 수업일 출석일 date day examdate testdate dateofexam 日付 日にち 試験日 受験日 実施日 授業日 日期 考试日期 上课日期 fecha día fechadelexamen fechadeexamen jour datedel'examen data dia datadaprova"),
    (Head::State, "상태 출결 출석 출석상태 출결상태 출석여부 출결여부 status attendance state 状態 出欠 出席 出席状況 状态 出勤 考勤 estado asistencia statut présence état situação presença frequência"),
    (Head::Exam, "시험 시험명 시험이름 평가 평가명 exam examname test testname assessment 試験 試験名 テスト テスト名 考试 考试名称 测验 examen prueba nombredelexamen contrôle épreuve évaluation nomdel'examen prova exame avaliação teste nomedaprova"),
    (Head::Subject, "과목 과목명 subject 科目 教科 asignatura materia matière disciplina matéria"),
    (Head::Full, "만점 배점 총배점 full fullmark fullmarks fullscore maxscore maxmarks maximumscore max maximum outof totalpoints pointspossible 満点 配点 满分 总分值 puntuaciónmáxima notamáxima máximo notemaximale barème maximum pontuaçãomáxima valormáximo"),
    (Head::Kind, "구분 시험구분 유형 시험유형 종류 시험종류 분류 type kind category examtype testtype 種別 種類 区分 类型 类别 种类 考试类型 tipo tipodeexamen categoría catégorie typedecontrôle categoria tipodeprova"),
    (Head::Score, "점수 성적 득점 score scores mark marks points result 点数 得点 成績 スコア 分数 成绩 得分 puntuación puntos nota calificación note résultat pontuação pontos"),
    (Head::Comment, "코멘트 의견 피드백 총평 평가의견 메모 comment comments feedback remarks remark コメント 所見 講評 评语 评论 comentario comentarios observaciones commentaire commentaires observations appréciation comentário comentários observações"),
    (Head::Skip, "번호 순번 연번 회차 차시 차수 요일 교시 시간 weekday period time 曜日 時限 時間 星期 节次 时间 no no. # 학번 비고 학년 학교 등급 전화 휴대폰 핸드폰 생년월일 성별 나이 계 총계 number id studentid notes grade rank ranking phone mobile email school age gender birthday total sum average mean avg percent 番号 出席番号 備考 学年 学校 電話 性別 序号 编号 学号 备注 年级 等级 电话 性别 número n.º nº puesto teléfono telefono correo grado edad promedio media suma numéro rang téléphone niveau moyenne âge somme posição telefone série idade média soma"),
];

/// Anywhere in a head, these make a column one to leave out.
const SKIP_IN: &str = "총점 합계 평균 석차 등수 순위 연락처 전화번호 학부모 보호자 출석률 合計 平均 順位 連絡先 出席率 总分 合计 排名 联系 出勤率";

/// Lines under the students.
const ROWS_OUT: &str = "합계 소계 총계 계 총점 최고 최고점 최고점수 최저 최저점 최저점수 인원 인원수 총인원 응시인원 출석인원 결석인원 학생수 average classaverage mean avg median total highest lowest highestscore lowestscore headcount 合計 総計 最高 最高点 最低 最低点 人数 合计 总计 总分 最高分 最低分 promedio media total máximo mínimo suma moyenne effectif somme média soma mínimo";

const KINDS: [(&str, &str); 4] = [
    ("quiz", "퀴즈 쪽지 단어 받아쓰기 小テスト クイズ 単語 小测 听写 单词 quiz vocab pop spelling cuestionario vocabulario interro vocabulaire questionário vocabulário"),
    ("achievement", "성취도 모의 단원 模試 模擬 単元 模拟 单元 mock achievement unit simulacro unidad blanc unité simulado unidade"),
    ("monthly", "월간 월말 月例 月末 マンスリー 月考 monthly month mensual mensuel mensal"),
    ("weekly", "주간 주차 週間 週末テスト 周测 每周 weekly week semanal hebdo semaine semana"),
];

/// Subjects over the columns are not students.
const SUBJECTS: &str = "국어 영어 수학 과학 사회 역사 한국사 도덕 물리 화학 생물 지구과학 국사 한문 음악 미술 체육 korean english math maths mathematics science history geography physics chemistry biology art music 国語 英語 数学 算数 理科 社会 語文 语文 英语 物理 化学 生物 历史 地理 matemáticas lengua inglés ciencias historia física química maths français anglais histoire sciences physique matemática português inglês ciências história geografia";

const EXAMINED: &str = "시험 평가 고사 발표 말하기 듣기 쓰기 읽기 test exam speaking listening writing reading presentation 試験 テスト 発表 考试 测验 examen prueba expresión contrôle évaluation oral prova avaliação redação";

/// Not taken.
const MISSED: &str = "결시 미응시 불참 결석 미참여 absent n/a na notaken didnottake 未受験 欠席 欠 缺考 未考 ausente nopresentado np abs absente nonprésenté faltou nãofez";

const POINTS: &str = "점 点 pts pt points point puntos pontos ptos";
const COUNTS: &str = "개 문항 문제 個 問 题 個正解 correct items questions preguntas aciertos questões acertos bonnesréponses";

/// The same letters for the same word: no spaces, no capitals, no accents, nothing between brackets.
pub fn norm(text: &str) -> String {
    let mut depth = 0;
    let mut out = String::new();
    for c in text.chars().map(narrow) {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            _ if depth > 0 || c.is_whitespace() || ":*_·\"'’".contains(c) => {}
            _ => out.extend(c.to_lowercase().map(|c| match c {
                'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'í' | 'ì' | 'î' | 'ï' => 'i',
                'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
                'ú' | 'ù' | 'û' | 'ü' => 'u',
                'ç' => 'c',
                'ñ' => 'n',
                c => c,
            })),
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Score {
    /// Did not take the exam.
    Missed,
    /// Ten times the score, and what it is out of when the cell says it.
    Of(i64, Option<i64>),
    Text,
    /// Below zero or beyond reading.
    Bad,
}

/// What the plugin knows about words: the lists above, and the words its own templates use in every language.
pub struct Words {
    lang: String,
    signs: HashMap<String, u8>,
    heads: HashMap<String, Head>,
    rows_out: Vec<String>,
    missed: Vec<String>,
    /// The words of the screen for the kinds of exams.
    kinds: HashMap<String, &'static str>,
}

fn split(words: &str) -> impl Iterator<Item = String> + '_ {
    words.split(' ').map(norm)
}

impl Words {
    pub fn new(env: &Env) -> Self {
        let mut signs = HashMap::new();
        let mut heads = HashMap::new();
        let own = |key: &str| crate::LANGS.map(|l| norm(&env.texts.t(l, key, &[])));
        for (code, words) in SIGNS {
            signs.extend(words.split(' ').map(|w| (Self::key(w), code)));
        }
        signs.extend(SHORT.iter().filter(|s| s.0 == env.lang).map(|s| (Self::key(s.2), s.1)));
        for (head, words) in HEADS {
            for w in split(words) {
                heads.entry(w).or_insert(head);
            }
        }
        for code in PRESENT..=ABSENT {
            for w in own(&format!("mark.{}", STATES[code as usize])) {
                signs.entry(w).or_insert(code);
            }
        }
        for (key, head) in [
            ("import.template.student", Head::Name),
            ("import.template.class", Head::Class),
            ("import.template.full", Head::Full),
            ("import.template.comment", Head::Comment),
            ("import.role.day", Head::Day),
        ] {
            for w in own(key) {
                heads.entry(w).or_insert(head);
            }
        }
        let kinds = ["achievement", "monthly", "weekly", "quiz", "other"].into_iter().flat_map(|k| own(&format!("kind.{k}")).map(|w| (w, k))).collect();
        Words { lang: env.lang.clone(), signs, heads, rows_out: split(ROWS_OUT).collect(), missed: split(MISSED).collect(), kinds }
    }

    fn key(text: &str) -> String {
        text.chars().map(narrow).filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect()
    }

    pub fn head(&self, text: &str) -> Option<Head> {
        if text.is_empty() || text.len() > 90 {
            return None;
        }
        let n = norm(text);
        self.heads.get(&n).copied().or_else(|| SKIP_IN.split(' ').any(|w| n.contains(&norm(w))).then_some(Head::Skip))
    }

    /// A line with this in the place of the name is not a student.
    pub fn row_out(&self, name: &str) -> bool {
        let n = norm(name);
        !n.contains(char::is_alphabetic) || n.contains("평균") || n.contains("平均") || self.rows_out.contains(&n) || matches!(self.row_head(name), Some(Head::Name | Head::Full | Head::Day | Head::Kind))
    }

    /// Can be the name of a student standing over a column.
    pub fn person(&self, text: &str) -> bool {
        let n = norm(text);
        text.contains(char::is_alphabetic) && text.chars().count() <= 40 && self.head(text).is_none() && !self.row_out(text) && !self.examined(text) && self.state(&sign(text)).is_none()
            && !SUBJECTS.split(' ').any(|w| norm(w) == n) && self.full(text).is_none()
    }

    /// What a cell under `구분` says.
    pub fn kind_said(&self, text: &str) -> Option<&'static str> {
        self.kinds.get(&norm(text)).copied().or_else(|| Some(self.kind(text)).filter(|k| *k != "other"))
    }

    /// What a line is about when its first cell is a head. Max is also a name.
    pub fn row_head(&self, name: &str) -> Option<Head> {
        let n = norm(name);
        self.heads.get(&n).copied().filter(|_| n != "max")
    }

    /// `None`: every school uses this sign in its own way, so a person has to say.
    pub fn state(&self, sign: &str) -> Option<u8> {
        if sign == TIME {
            return Some(PRESENT);
        }
        let key = Self::key(sign);
        if let Some(code) = self.signs.get(&key) {
            return Some(*code);
        }
        if key.chars().count() > 20 {
            return None;
        }
        // `출석(지각)`: the longest word first, so that `미출석` is not `출석`.
        let mut left = sign.chars().map(narrow).flat_map(char::to_lowercase).collect::<String>();
        let mut words: Vec<(&String, &u8)> = self.signs.iter().filter(|(w, _)| w.chars().count() > if w.is_ascii() { 3 } else { 1 }).collect();
        words.sort_by_key(|(w, _)| std::cmp::Reverse(w.chars().count()));
        let mut found = vec![];
        for (w, code) in words {
            while let Some(i) = left.find(w.as_str()) {
                let end = i + w.len();
                let letter = |c: Option<char>| c.is_some_and(|c| c.is_alphabetic() && c < '\u{250}');
                let inside = w.chars().all(|c| c < '\u{250}') && (letter(left[..i].chars().last()) || letter(left[end..].chars().next()));
                left.replace_range(i..end, "\u{1}");
                if !inside {
                    found.push(*code);
                }
            }
        }
        [LATE, MAKEUP, ABSENT, EARLY, PRESENT, NOTHING].into_iter().find(|c| found.contains(c))
    }

    pub fn kind(&self, exam: &str) -> &'static str {
        let low = exam.to_lowercase();
        let latin: Vec<&str> = low.split(|c: char| !c.is_alphabetic()).collect();
        let has = |w: &str| if w.chars().all(|c| c < '\u{250}') { latin.contains(&w) } else { low.contains(w) };
        KINDS.iter().find(|(_, words)| words.split(' ').any(has)).map_or("other", |k| k.0)
    }

    /// Says that something was tested or judged.
    pub fn examined(&self, text: &str) -> bool {
        self.kind(text) != "other" || EXAMINED.split(' ').any(|w| text.to_lowercase().contains(w))
    }

    pub fn score(&self, text: &str) -> Score {
        let text = text.trim();
        if text.is_empty() || ["-", "–", "—", "―"].contains(&text) {
            return Score::Missed;
        }
        if let Some(score) = value(text) {
            return score;
        }
        let n = norm(text);
        if self.missed.contains(&n) {
            Score::Missed
        } else if text.contains(char::is_alphabetic) && !text.starts_with('-') {
            Score::Text
        } else {
            Score::Bad
        }
    }

    /// What an exam is out of, taken from its head: `(20점)`, `/20`, `만점 20`. Also whether it counts answers, and where that is written.
    pub fn full(&self, text: &str) -> Option<(i64, bool, std::ops::Range<usize>)> {
        let t = dates::tokens(text);
        for (i, tok) in t.iter().enumerate() {
            let Kind::Num(n @ 1..=9999, 1..=4) = tok.kind else { continue };
            let (mut start, mut end) = (tok.at.start, tok.at.end);
            let before = text[..start].trim_end_matches([' ', ':', '：']);
            let after: String = text[end..].trim_start().to_lowercase();
            let unit = |words: &str| {
                words.split(' ').filter(|w| after.starts_with(*w) && !after[w.len()..].starts_with(char::is_alphabetic)).map(str::len).max()
            };
            let label = self.heads.iter().filter(|(_, h)| **h == Head::Full).filter_map(|(w, _)| ends_with_word(before, w)).min().or_else(|| {
                ["out of", "sobre", "sur"].iter().filter(|w| before.to_lowercase().ends_with(**w)).map(|w| before.len() - w.len()).min()
            });
            let slash = i > 0 && t[i - 1].kind == Kind::Sym('/') && (i < 2 || !matches!(t[i - 2].kind, Kind::Num(..)));
            let decimal = i > 1 && matches!(t[i - 1].kind, Kind::Sym('.' | ',')) && matches!(t[i - 2].kind, Kind::Num(..));
            let points = unit(POINTS).or_else(|| (self.lang != "ja" && after.starts_with('分')).then_some('分'.len_utf8()));
            // `3개 단원` is not three questions.
            let counted = unit(COUNTS).filter(|len| after[*len..].trim_start().chars().next().is_none_or(|c| ")）]".contains(c)));
            let suffix = ["점만점", "점 만점", "点満点", "点滿点"].iter().find(|w| after.starts_with(**w)).map(|w| w.len());
            if decimal || (label.is_none() && !slash && points.is_none() && counted.is_none() && suffix.is_none()) {
                continue;
            }
            if let Some(at) = label {
                start = at;
            } else if slash {
                start = t[i - 1].at.start;
            }
            if let Some(len) = suffix.or(points).or(counted) {
                end = text.len() - text[end..].trim_start().len() + len;
            }
            return Some((n.into(), counted.is_some(), start..end));
        }
        None
    }
}

fn ends_with_word(text: &str, word: &str) -> Option<usize> {
    let low = text.to_lowercase();
    (low.len() == text.len() && !word.is_empty() && low.ends_with(word)).then(|| text.len() - word.len()).filter(|at| {
        // `max` in `climax` is not a word of its own.
        !word.is_ascii() || !low[..*at].ends_with(char::is_alphabetic)
    })
}

/// Takes `at` out of `text`, with the brackets around it.
pub fn cut(text: &str, at: std::ops::Range<usize>) -> String {
    let (before, after) = (text[..at.start].trim_end(), text[at.end..].trim_start());
    let inside = before.ends_with(['(', '（', '[']) && after.starts_with([')', '）', ']']);
    let (before, after) = if inside {
        let mut b = before.chars();
        let mut a = after.chars();
        b.next_back();
        a.next();
        (b.as_str(), a.as_str())
    } else {
        (before, after)
    };
    format!("{} {}", before.trim(), after.trim()).trim().trim_matches(['-', '_', ',', '·', ':', '/', '|', ' ', '\n']).to_string()
}

/// Brackets that lost what was in them go, and so do the commas that stand alone in the others.
pub fn tidy(text: &str) -> String {
    let mut out = text.to_string();
    let mut from = 0;
    while let Some((at, open)) = out[from..].char_indices().find(|(_, c)| "([（【".contains(*c)).map(|(i, c)| (from + i, c)) {
        let start = at + open.len_utf8();
        let Some((len, close)) = out[start..].char_indices().find(|(_, c)| ")]）】".contains(*c)) else { break };
        let parts: Vec<&str> = out[start..start + len].split([',', '，', '、', '/', '|', ';', '·']).map(str::trim).filter(|p| p.contains(char::is_alphanumeric)).collect();
        let inner = if parts.is_empty() { String::new() } else { format!("{open}{}{close}", parts.join(", ")) };
        out.replace_range(at..start + len + close.len_utf8(), &inner);
        from = at + inner.len();
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Ten times a number, without its second decimal: `87.56` is 875.
fn tenths(text: &str) -> Option<i64> {
    let text = text.trim();
    let (whole, part) = match text.split_once(['.', ',']) {
        // `1,000`
        Some((w, p)) if text.contains(',') && p.len() == 3 && w.len() < 3 => (format!("{w}{p}"), ""),
        Some((w, p)) => (w.to_string(), p),
        None => (text.to_string(), ""),
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || whole.len() > 6 || !digits(&whole) || !digits(part) {
        return None;
    }
    let first = part.bytes().next().map_or(0, |b| i64::from(b - b'0'));
    Some(whole.parse::<i64>().ok()? * 10 + first)
}

fn value(text: &str) -> Option<Score> {
    if text.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return tenths(text).map(|n| Score::Of(n, None));
    }
    let low: String = text.chars().map(narrow).flat_map(char::to_lowercase).collect();
    let bare = |s: &str| {
        let s = s.trim();
        let unit = POINTS.split(' ').chain(COUNTS.split(' ')).chain(["分", "个", "p"]).filter(|u| s.ends_with(u)).map(str::len).max().unwrap_or(0);
        s[..s.len() - unit].trim_end().to_string()
    };
    if let Some((a, b)) = low.split_once('/') {
        let (a, b) = (tenths(&bare(a))?, tenths(&bare(b))?);
        return (b > 0 && b % 10 == 0).then_some(Score::Of(a, Some(b / 10)));
    }
    tenths(&bare(&low)).map(|n| Score::Of(n, None))
}

/// Whether the cell counts answers: `18개`.
pub fn counted(text: &str) -> bool {
    let low = text.to_lowercase();
    text.starts_with(|c: char| c.is_ascii_digit()) && COUNTS.split(' ').chain(["个"]).any(|u| low.ends_with(u))
}

/// What one cell of an attendance sheet is known by: its first line, without the time.
pub fn sign(text: &str) -> Cow<'_, str> {
    let line = text.lines().next().unwrap_or_default().trim();
    if !line.contains([':', '：']) {
        return if line.contains("  ") { Cow::Owned(line.split_whitespace().collect::<Vec<_>>().join(" ")) } else { Cow::Borrowed(line) };
    }
    let (left, timed) = dates::without_times(line);
    if timed && (left.is_empty() || ["오전", "오후", "午前", "午後", "上午", "下午"].contains(&left.as_str())) { Cow::Borrowed(TIME) } else { Cow::Owned(left) }
}
