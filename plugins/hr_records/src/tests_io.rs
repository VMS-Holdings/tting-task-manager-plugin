//! Tests of the table, the reader, the notice, the export and the tools.
use crate::app::App;
use crate::book::{Book, WORKS};
use crate::day::{self, Day};
use crate::rpc::lock;
use crate::words::Say;
use crate::{LANGS, contract, export, notice, reader, table, tools};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

fn d(s: &str) -> Day {
    day::read(s).unwrap()
}

fn today() -> Day {
    d("2026-12-29")
}

const ORGS: [(&str, i64); 7] = [("제품본부", 1), ("개발팀", 2), ("디자인팀", 2), ("사업본부", 1), ("영업팀", 5), ("마케팅팀", 5), ("경영지원팀", 1)];
/// Name, org, lead, post, rank, job, first day. As the example of the plugin on 2026-12-29.
const PEOPLE: [(&str, i64, bool, &str, &str, &str, &str); 15] = [
    ("윤서하", 1, true, "대표", "", "경영", "2020-09-19"),
    ("정하린", 2, true, "본부장", "수석", "제품 관리", "2021-10-24"),
    ("강도현", 3, true, "팀장", "책임", "백엔드 개발", "2022-06-17"),
    ("신아라", 3, false, "", "선임", "백엔드 개발", "2024-08-21"),
    ("류지호", 3, false, "", "사원", "프론트엔드 개발", "2026-10-19"),
    ("오유진", 4, true, "팀장", "책임", "제품 디자인", "2022-11-09"),
    ("한다솜", 4, false, "", "선임", "제품 디자인", "2025-03-26"),
    ("문태오", 5, true, "본부장", "수석", "사업 개발", "2021-05-14"),
    ("배소민", 6, true, "팀장", "책임", "영업", "2024-01-10"),
    ("조은결", 6, false, "", "선임", "영업", "2024-04-23"),
    ("서이안", 7, false, "", "선임", "마케팅", "2023-07-20"),
    ("노하준", 7, false, "", "사원", "마케팅", "2025-10-15"),
    ("임채원", 8, true, "팀장", "책임", "인사", "2022-02-27"),
    ("권나윤", 8, false, "", "사원", "회계", "2025-06-11"),
    ("유시온", 7, true, "팀장", "책임", "마케팅", "2023-11-25"),
];
const MEMO: &str = "[경영회의 메모] 2026년 12월 29일 화요일
- 석 달째 비어 있는 마케팅팀장은 서이안 님이 1월 4일자로 맡기로 함
- 같은 날 한다솜 님은 디자인팀에서 마케팅팀으로 이동. 직무는 콘텐츠 디자인으로 변경
- 신입 백도담 님 1월 4일 입사. 개발팀, 사원, 백엔드 개발, 정규직
- 조은결 님은 1월 31일까지 근무하고 퇴사
- 류지호 님 선임 승진은 다음 분기에 다시 이야기하기로 함";

/// The example company. 유시온 left, 권나윤 is on leave.
fn company() -> Arc<App> {
    let app = App::test("ko");
    let c = app.db().unwrap();
    c.execute("UPDATE orgs SET name = '예시 회사' WHERE id = 1", []).unwrap();
    for (n, (name, parent)) in ORGS.iter().enumerate() {
        c.execute("INSERT INTO orgs (name, parent, pos) VALUES (?1, ?2, ?3)", (name, parent, n as i64)).unwrap();
    }
    c.execute("INSERT INTO batches (title, at) VALUES ('지난 발령', 0)", []).unwrap();
    for (n, (name, org, lead, post, rank, job, joined)) in PEOPLE.iter().enumerate() {
        let base = json!({ "org": org, "lead": lead, "post": post, "rank": rank, "job": job, "work": "regular" });
        let sql = "INSERT INTO people (name, number, joined, base, email, phone, memo) VALUES (?1, ?2, ?3, ?4, ?5, ?6, '비밀 메모')";
        c.execute(sql, (name, format!("2026{n:03}"), joined, base.to_string(), format!("p{n}@example.com"), if n == 0 { "+82 10-0000-0000" } else { "" })).unwrap();
    }
    put(&app, 15, "exit", "2026-09-29", json!({}), "개인 사정");
    put(&app, 14, "leave", "2026-10-29", json!({}), "");
    c.execute("UPDATE moves SET leave = 'child', until = '2027-04-29' WHERE kind = 'leave'", []).unwrap();
    app
}

fn put(app: &App, person: i64, kind: &str, date: &str, set: Value, reason: &str) -> String {
    let c = app.db().unwrap();
    c.execute("INSERT INTO moves (batch, person, kind, date, changed, reason) VALUES (1, ?1, ?2, ?3, ?4, ?5)", (person, kind, date, set.to_string(), reason)).unwrap();
    format!("m{}", c.last_insert_rowid())
}

fn sql(app: &App, text: &str) {
    app.db().unwrap().execute_batch(text).unwrap();
}

fn book(app: &App) -> Book {
    app.book(&app.db().unwrap()).unwrap()
}

/// Puts `answers` in place of the model, one after another. Gives back what the model was asked.
fn model(app: &App, answers: Vec<Result<Value, String>>) -> Arc<Mutex<Vec<Value>>> {
    let asked = Arc::new(Mutex::new(vec![]));
    let (keep, n) = (asked.clone(), AtomicUsize::new(0));
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        lock(&keep).push(p.clone());
        let at = n.fetch_add(1, Ordering::Relaxed).min(answers.len() - 1);
        answers[at].clone().map(|v| json!({ "value": v }))
    }));
    asked
}

#[test]
fn a_dropped_file_is_read_once_and_only_from_the_data_folder() {
    let app = App::test("ko");
    let dir = app.env().db.parent().unwrap().to_path_buf();
    std::fs::create_dir_all(&dir).unwrap();
    let inside = dir.join("list.csv");
    std::fs::write(&inside, "a,b").unwrap();
    let ask = |p: &std::path::Path| app.call("file.read", &json!({ "path": p }));
    assert_eq!(ask(&inside).unwrap()["data"], "YSxi");
    assert_eq!(ask(&inside).unwrap_err().1, "error.bad_file");
    assert_eq!(ask(std::path::Path::new("/etc/hosts")).unwrap_err().1, "error.bad_file");
}

// ---------- the table ----------

fn read_table(app: &App, text: &str) -> Vec<Value> {
    let t = table::split(text, false).unwrap().expect("a table");
    table::rows(&t, &book(app), "ko", today(), today())
}

#[test]
fn an_exported_list_comes_back_as_nothing_changed() {
    let app = company();
    // What a sheet would run as a formula, commas, quotes, line breaks and an org with `>` in its name.
    sql(&app, "UPDATE people SET email = '=1+1@x', base = json_set(base, '$.job', '-영업, \"총괄\"', '$.rank', '''=x') WHERE id = 9;
        UPDATE people SET name = '+홍 길동', number = NULL WHERE id = 10;
        UPDATE orgs SET name = '=영업 > 1팀' WHERE id = 6;
        INSERT INTO orgs (name, parent) VALUES ('개발팀', 5), ('마케팅팀', 1);
        UPDATE people SET base = json_set(base, '$.org', 9) WHERE id = 11;
        UPDATE people SET base = json_set(base, '$.org', 10) WHERE id = 12;
        UPDATE people SET base = json_set(base, '$.org', NULL) WHERE id = 13;
        UPDATE people SET joined = '2027-02-01' WHERE id = 5;
        INSERT INTO people (name, joined, base) VALUES ('신아라', '2025-01-01', '{\"org\":3}'), ('신아라', '2025-01-02', '{\"org\":4}')");
    put(&app, 7, "change", "2026-12-01", json!({ "work": "executive_unregistered" }), "");
    put(&app, 7, "exit", "2027-01-31", json!({}), "");
    let b = book(&app);
    for lang in LANGS {
        let say = Say { lang: lang.into(), ..app.say() };
        let text = export::csv(&export::people(&say, &b, today(), None));
        assert!(text.starts_with('\u{feff}') && text.contains("'=1+1@x") && text.contains("'+홍 길동") && !text.contains("비밀 메모"));
        let t = table::split(&table::decode(text.as_bytes(), lang), true).unwrap().unwrap();
        let unread: Vec<usize> = t.columns.iter().enumerate().filter(|(_, c)| c.field.is_none()).map(|(n, _)| n).collect();
        assert_eq!(unread, [1, 8], "{lang}: only the state and the service are not read back");
        for r in table::rows(&t, &b, lang, today(), today()) {
            assert_eq!((&r["kind"], &r["same"]), (&json!("info"), &json!(true)), "{lang}: {r}");
        }
    }
}

#[test]
fn a_table_becomes_joining_changes_details_and_leaving() {
    let app = company();
    let rows = read_table(
        &app,
        "성명\t사번\t입사일자\t상위부서\t부서\t부서장\t직책\t직위\t고용형태\t휴대폰\t퇴사일\n\
         서이안\t\t2023.07.20\t\t마케팅팀\tY\t팀장\t\t\t010-1\t\n\
         한다솜\t2026006\t\t사업본부\t영업팀\t\t\t선임\t\t\t2027년 1월 31일\n\
         백도담\t\t2027-01-04\t제품본부\t데이터팀\t\t\t사원\t계약직\t\t\n\
         나새별\t\t27-1-4\t\t콘텐츠팀\t\t\t\t\t\t",
    );
    assert_eq!(rows.len(), 6);
    assert_eq!((&rows[0]["kind"], &rows[0]["person"], &rows[0]["set"], &rows[0]["date"]), (&json!("change"), &json!(11), &json!({ "lead": true, "post": "팀장" }), &json!("2026-12-29")));
    assert_eq!((&rows[1]["kind"], &rows[1]["info"]), (&json!("info"), &json!({ "phone": "010-1" })));
    assert_eq!(rows[2]["set"], json!({ "org": 6 }));
    assert_eq!((&rows[3]["kind"], &rows[3]["date"]), (&json!("exit"), &json!("2027-01-31")));
    assert_eq!((&rows[4]["kind"], &rows[4]["org_path"], &rows[4]["set"], &rows[4]["flags"]), (&json!("hire"), &json!(["제품본부", "데이터팀"]), &json!({ "rank": "사원", "work": "contract" }), &json!([])));
    assert_eq!((&rows[5]["date"], &rows[5]["date_said"], &rows[5]["org_path"], &rows[5]["flags"]), (&Value::Null, &json!("27-1-4"), &json!(["콘텐츠팀"]), &json!(["default_work"])));
}

#[test]
fn a_person_is_found_by_number_then_first_day_then_name() {
    let app = company();
    sql(&app, "INSERT INTO people (name, number, joined, base) VALUES ('신아라', 'X1', '2025-01-01', '{\"org\":4}')");
    let who = |line: &str| read_table(&app, &format!("이름\t사번\t입사일\t직위\n{line}"))[0].clone();
    assert_eq!(who("신아라\tX1\t\t사원")["person"], 16);
    assert_eq!(who("신아라\t\t2024-08-21\t사원")["person"], 4);
    let many = who("신아라\t\t\t사원");
    assert_eq!((&many["flags"], &many["candidates"], &many["person"]), (&json!(["who_many"]), &json!([4, 16]), &Value::Null));
    assert_eq!(who("노 하준\t\t\t선임")["person"], 12);
    // Left already, or another number and another first day: a new person.
    assert_eq!(who("유시온\t\t2027-01-04\t")["kind"], "hire");
    assert_eq!(who("노하준\tN9\t2027-01-04\t")["kind"], "hire");
    let renamed = who("노하늘\t2026011\t\t");
    assert_eq!((&renamed["person"], &renamed["info"]), (&json!(12), &json!({ "name": "노하늘" })));
}

#[test]
fn private_columns_are_emptied_and_unknown_ones_named() {
    let t = table::split("이름,주민등록번호,생년월일,급여계좌,집주소,연봉,가족관계,이메일 주소,직급,직위,비고,메모2\n가나다,900101-1234567,1990-01-01,1-2,서울,1억,2명,a@b.c,대리,,x,900101-1234567\n라마바,,,,,,,,과장,선임,,", true).unwrap().unwrap();
    let hidden: Vec<usize> = t.columns.iter().enumerate().filter(|(_, c)| c.private).map(|(n, _)| n).collect();
    assert_eq!(hidden, [1, 2, 3, 4, 5, 6, 11]);
    assert!(t.rows.iter().all(|r| hidden.iter().all(|n| r[*n].is_empty())));
    assert_eq!((t.columns[7].field, t.columns[10].field, t.rows[0][10].as_str()), (Some("email"), None, "x"));
    let rows = table::rows(&t, &Book::default(), "ko", today(), today());
    assert_eq!((&rows[0]["set"]["rank"], &rows[1]["set"]["rank"]), (&json!("대리"), &json!("선임")));
    for head in ["Date of birth", "Salary", "Home address", "Bank account", "SSN", "給与", "生年月日", "身份证号", "工资", "Dirección", "Salaire", "Endereço", "CPF", "Famille"] {
        assert!(table::split(&format!("Name,{head},Email\nA,1,b"), true).unwrap().unwrap().columns[1].private, "{head}");
    }
}

#[test]
fn heads_are_known_in_every_language() {
    let lists = [
        "Full Name,Employee ID,Hire Date,Department,Parent department,Team lead,Position,Job level,Role,Employment type,E-mail,Phone number,Probation end date,Contract end date,Last working day",
        "氏名,社員番号,入社日,部署,上位部署,責任者,役職,等級,職種,雇用形態,メールアドレス,電話番号,試用期間終了日,契約終了日,退職日",
        "姓名,工号,入职日期,部门,上级部门,负责人,职务,职级,岗位,用工类型,邮箱,手机号,试用期结束日期,合同到期日,离职日期",
        "이름,사번,입사일,조직,상위 조직,조직장,직책,직위,직무,근로 유형,이메일,전화,수습 종료일,계약 종료일,퇴직일",
        "Nombre,Número de empleado,Fecha de ingreso,Departamento,Departamento superior,Responsable,Cargo,Nivel,Función,Tipo de contrato,Correo electrónico,Teléfono,Fin del periodo de prueba,Fin de contrato,Fecha de baja",
        "Nom,Matricule,Date d’embauche,Service,Service parent,Responsable,Fonction,Niveau,Métier,Type de contrat,Courriel,Téléphone,Fin de période d'essai,Fin de contrat,Date de départ",
        "Nome,Matrícula,Data de admissão,Setor,Setor superior,Gestor,Cargo,Nível,Função,Tipo de contrato,E-mail,Telefone,Fim da experiência,Fim do contrato,Data de desligamento",
    ];
    for heads in lists {
        let t = table::split(&heads.replace(',', "\t"), false).unwrap().unwrap_or_else(|| panic!("{heads}"));
        assert_eq!(t.columns.iter().map(|c| c.field.unwrap_or(&c.head)).collect::<Vec<_>>(), table::FIELDS, "{heads}");
    }
    for (heads, line, name) in [("First Name;Last Name;Email", "Ana;Lee;a@b", "Ana Lee"), ("姓\t名\tメール", "山田\t太郎\ta@b", "山田太郎"), ("Nom;Prénom;Email", "Roy;Zoé;a@b", "Zoé Roy")] {
        let t = table::split(&format!("{heads}\n{line}"), false).unwrap().unwrap();
        let row = &table::rows(&t, &Book::default(), "en", today(), today())[0];
        assert_eq!((row["name"].as_str(), row["info"]["email"].as_str()), (Some(name), Some("a@b")));
    }
}

/// Fails when a translation uses a word that a file of that language could not come back with.
#[test]
fn work_types_of_every_language_are_read_back() {
    let app = App::test("ko");
    for lang in LANGS {
        let say = Say { lang: lang.into(), ..app.say() };
        for w in WORKS {
            let t = table::split(&format!("이름\t근로 유형\n가\t{}", say.work(w)), false).unwrap().unwrap();
            assert_eq!(table::rows(&t, &Book::default(), lang, today(), today())[0]["set"]["work"], w, "{lang}: {}", say.work(w));
        }
    }
}

#[test]
fn dates_are_read_only_when_they_are_sure() {
    let read = |s: &str, lang: &str| table::read_day(s, lang).map(day::write).unwrap_or_default();
    for s in ["2026-12-24", "2026.12.24", "2026. 12. 24.", "2026/12/24", "20261224", "2026년 12월 24일", "2026年12月24日", "2026-12-24 00:00:00", "24/12/2026", "12/24/2026"] {
        assert_eq!(read(s, "ko"), "2026-12-24", "{s}");
    }
    for s in ["26.12.24", "12월 24일", "12/24", "03/04/2026", "2026-13-01", "202612", "12월 말", ""] {
        assert_eq!(read(s, "ko"), "", "{s}");
    }
    assert_eq!((read("03/04/2026", "en"), read("03/04/2026", "fr")), ("2026-03-04".into(), "2026-04-03".into()));
}

#[test]
fn files_are_split_with_care_and_have_a_limit() {
    assert!(table::split("서이안 님이 이름, 직책을 바꿔요\n이름, 직위", false).unwrap().is_none());
    assert!(table::split("이름\n가", false).unwrap().is_none());
    let t = table::split("a;b\n\"x;\r\ny \"\"z\"\"\";2\n\n\"open;3", true).unwrap().unwrap();
    assert_eq!(t.rows, [["x;\r\ny \"z\"", "2"], ["\"open", "3"]]);
    let list = |n: usize| format!("이름\t사번\n{}", "가\t1\n".repeat(n));
    assert_eq!(table::split(&list(1000), false).unwrap().unwrap().rows.len(), 1000);
    assert_eq!(table::split(&list(1001), false).unwrap_err().1, "error.too_many_rows:1001");
    assert_eq!(table::split(&"가".repeat(700_000), false).unwrap_err().1, "error.too_big:2.1");
    let old = |e: &'static encoding_rs::Encoding, s: &'static str| e.encode(s).0.into_owned();
    assert_eq!(table::decode(&old(encoding_rs::EUC_KR, "이름"), "ko"), "이름");
    assert_eq!(table::decode(&old(encoding_rs::SHIFT_JIS, "氏名"), "ja"), "氏名");
    assert_eq!(table::decode(&old(encoding_rs::GB18030, "姓名"), "zh-Hans"), "姓名");
    assert_eq!(table::decode(&[0x50, 0x72, 0xe9], "fr"), "Pré");
    assert_eq!(table::decode(&[0xff, 0xfe, 0x74, 0xc7], "ko"), "이");
}

// ---------- the reader ----------

fn said(kind: &str, name: &str, person: Value, date: &str, quote: &str, more: Value) -> Value {
    let mut m = json!({ "kind": kind, "name": name, "person": person, "date": date, "until": null, "org": null, "lead": null, "post": null, "rank": null, "job": null, "work": null, "leave": null, "title": null, "labels": [], "quote": quote });
    more.as_object().unwrap().iter().for_each(|(k, v)| m[k] = v.clone());
    m
}

#[test]
fn the_model_gets_the_note_and_nothing_private() {
    let app = company();
    let asked = model(&app, vec![Ok(json!({ "moves": [] }))]);
    let read = reader::read(&app, &book(&app), MEMO, today()).unwrap();
    assert_eq!((read.rows.len(), read.dropped), (0, 0));
    let p = lock(&asked)[0].clone();
    let text = p["input"].as_str().unwrap();
    let input: Value = serde_json::from_str(text).unwrap();
    for hidden in ["example.com", "+82", "비밀 메모", "개인 사정", "2026010", "2023-07-20", "child", "유시온"] {
        assert!(!text.contains(hidden), "{hidden}");
    }
    let ids: Vec<i64> = input["people"].as_array().unwrap().iter().map(|p| p["id"].as_i64().unwrap()).collect();
    assert_eq!(ids, [5, 7, 10, 11, 1, 2, 3, 6, 8, 9, 13]);
    assert_eq!(input["people"][3], json!({ "id": 11, "name": "서이안", "org": "사업본부 > 마케팅팀", "post": "", "rank": "선임" }));
    assert_eq!((&input["base_date"], &input["weekday"], &p["timeout_s"]), (&json!("2026-12-29"), &json!("Tuesday"), &json!(90)));
}

#[test]
fn what_the_model_says_is_checked_against_the_note() {
    let app = company();
    let moves = json!([
        said("change", "서이안 님", json!(11), "2027-01-04", "석 달째 비어 있는 마케팅팀장은 서이안 님이 1월 4일자로 맡기로 함", json!({ "org": "마케팅 팀", "lead": true, "post": "팀장", "labels": ["승진", "보직"] })),
        said("hire", "백도담 사원님", Value::Null, "2027-01-04", "신입 백도담 님\n1월 4일 입사", json!({ "org": "연구팀", "rank": "사원", "work": "인턴" })),
        said("exit", "조은결", json!(99), "1월 말", "조은결 님은 1월 31일까지", json!({})),
        said("leave", "마케팅팀장님", json!(11), "2027-01-04", "마케팅팀장", json!({ "leave": "수술", "until": "x" })),
        said("change", "류지호", json!(5), "2027-01-04", "류지호 님 선임 승진 확정", json!({ "rank": "선임" })),
        said("change", "한다솜", json!(7), "2027-01-04", "한다솜", json!({ "lead": false })),
    ]);
    model(&app, vec![Ok(json!({ "moves": moves }))]);
    let read = reader::read(&app, &book(&app), MEMO, today()).unwrap();
    assert_eq!((read.rows.len(), read.dropped), (5, 1));
    let r = &read.rows;
    assert_eq!((&r[0]["person"], &r[0]["set"], &r[0]["labels"], &r[0]["flags"]), (&json!(11), &json!({ "org": 7, "lead": true, "post": "팀장" }), &json!(["승진"]), &json!([])));
    assert_eq!((&r[1]["name"], &r[1]["org_said"], &r[1]["set"], &r[1]["flags"]), (&json!("백도담"), &json!("연구팀"), &json!({ "rank": "사원", "work": "regular" }), &json!(["default_work"])));
    assert_eq!((&r[2]["person"], &r[2]["date"], &r[2]["date_said"]), (&json!(10), &Value::Null, &json!("1월 말")));
    assert_eq!((&r[3]["person"], &r[3]["said"], &r[3]["flags"], &r[3]["leave"], &r[3]["until"]), (&json!(11), &json!("마케팅팀장"), &json!(["who_check"]), &json!("other"), &Value::Null));
    assert_eq!(r[4]["set"], json!({}));
}

#[test]
fn names_are_matched_without_titles_and_never_chosen_among_many() {
    let app = company();
    sql(&app, "INSERT INTO people (name, joined, base) VALUES ('서이안', '2025-01-01', '{\"org\":3}'), ('Ana Lee', '2025-01-01', '{\"org\":3}')");
    let note = "이안님, 하준 사원, Ana, 강도현 책임님, 모르는이";
    let one = |name: &str, person: Value| said("exit", name, person, "2027-01-31", note, json!({}));
    let moves = json!([one("서이안 선임", json!(16)), one("하준 사원", Value::Null), one("Ana", Value::Null), one("강도현 책임님", json!(3)), one("모르는이", Value::Null)]);
    model(&app, vec![Ok(json!({ "moves": moves }))]);
    let r = reader::read(&app, &book(&app), note, today()).unwrap().rows;
    assert_eq!((&r[0]["flags"], &r[0]["candidates"], &r[0]["person"]), (&json!(["who_many"]), &json!([16, 11]), &Value::Null));
    assert_eq!([&r[1]["person"], &r[2]["person"], &r[3]["person"], &r[4]["person"]], [&json!(12), &json!(17), &json!(3), &Value::Null]);
    assert_eq!((&r[3]["flags"], &r[4]["said"]), (&json!([]), &json!("모르는이")));
}

#[test]
fn the_same_day_is_the_day_of_the_move_before() {
    let app = App::test("ko");
    let note = "가온유 님은 1월 4일 입사. 같은 날 나래솔 님도 입사. 다온빛 님은 오늘 입사";
    let hire = |name: &str, date: &str, quote: &str| json!({ "kind": "hire", "name": name, "date": date, "quote": quote });
    let moves = [hire("가온유", "2027-01-04", "가온유 님은 1월 4일 입사"), hire("나래솔", "2026-12-29", "같은 날 나래솔 님도 입사"), hire("다온빛", "2026-12-29", "다온빛 님은 오늘 입사")];
    model(&app, vec![Ok(json!({ "moves": moves }))]);
    let rows = reader::read(&app, &book(&app), note, today()).unwrap().rows;
    assert_eq!(rows.iter().map(|r| r["date"].as_str().unwrap()).collect::<Vec<_>>(), ["2027-01-04", "2027-01-04", "2026-12-29"]);
}

#[test]
fn the_reader_tries_once_more_then_gives_up() {
    let app = company();
    let asked = model(&app, vec![Err("no".into()), Ok(json!({ "moves": [] }))]);
    assert!(reader::read(&app, &book(&app), "글", today()).is_ok());
    assert_eq!(lock(&asked).len(), 2);
    let asked = model(&app, vec![Ok(json!({ "other": 1 }))]);
    assert_eq!(reader::read(&app, &book(&app), "글", today()).err().unwrap().1, "error.ai_failed");
    assert_eq!(lock(&asked).len(), 2);
    assert_eq!(reader::read(&app, &book(&app), &"가".repeat(4001), today()).err().unwrap().1, "error.too_long");
}

// ---------- the notice ----------

/// The four moves of the memo, by hand.
fn with_moves() -> (Arc<App>, Vec<String>) {
    let app = company();
    sql(&app, "INSERT INTO batches (title, at) VALUES ('1월', 0); INSERT INTO people (name, joined, base, batch) VALUES ('백도담', '2027-01-04', '{\"org\":3,\"rank\":\"사원\",\"job\":\"백엔드 개발\"}', 2)");
    let mut ids = vec![
        put(&app, 11, "change", "2027-01-04", json!({ "lead": true, "post": "팀장" }), ""),
        put(&app, 7, "change", "2027-01-04", json!({ "org": 7, "job": "콘텐츠 디자인" }), ""),
        put(&app, 10, "exit", "2027-01-31", json!({}), "이직"),
    ];
    sql(&app, "UPDATE moves SET batch = 2 WHERE id > 2");
    ids.push("h16".into());
    (app, ids)
}

#[test]
fn a_notice_opens_with_the_table_and_plain_words() {
    let (app, _) = with_moves();
    let n = notice::open(&app, &json!({ "batch": 2 })).unwrap();
    assert_eq!((&n["title"], &n["open"], &n["saved"], &n["by"]), (&json!("2027년 1월 인사 발령 안내"), &json!("아래와 같이 인사 발령을 안내드립니다."), &json!(false), &Value::Null));
    let lines: Vec<(String, bool, Value)> = n["rows"].as_array().unwrap().iter().map(|r| (r["name"].as_str().unwrap().into(), r["on"] == true, r["lines"].clone())).collect();
    assert_eq!(lines[0], ("백도담".into(), true, json!([{ "f": "status", "from": "", "to": "개발팀 사원" }])));
    assert_eq!(lines[2], ("한다솜".into(), true, json!([{ "f": "org", "from": "디자인팀", "to": "마케팅팀" }, { "f": "job", "from": "제품 디자인", "to": "콘텐츠 디자인" }])));
    assert_eq!(lines[3], ("조은결".into(), true, json!([{ "f": "status", "from": "영업팀", "to": "퇴직" }])));
    assert_eq!(notice::plain(&app, &json!({ "ids": ["h16"] })).unwrap()["title"], "2027년 1월 4일 인사 발령 안내");
    assert_eq!(notice::plain(&app, &json!({ "ids": ["h16", "m1"] })).unwrap()["title"], "인사 발령 안내");
}

#[test]
fn private_moves_start_out_of_the_notice() {
    let (app, _) = with_moves();
    let mut ids = vec![json!("m2"), json!(put(&app, 4, "change", "2027-01-04", json!({ "work": "contract", "rank": "책임" }), ""))];
    sql(&app, "INSERT INTO moves (batch, person, kind, date, title) VALUES (1, 4, 'note', '2027-01-05', '감봉'); INSERT INTO moves (batch, person, kind, date, canceled) VALUES (1, 4, 'exit', '2027-01-05', 1)");
    ids.extend([json!("m7"), json!("m8")]);
    let n = notice::open(&app, &json!({ "ids": ids })).unwrap();
    let rows = n["rows"].as_array().unwrap();
    assert!(rows.len() == 3 && rows.iter().all(|r| r["on"] == false && r["private"] == true));
    assert_eq!(rows[0]["lines"], json!([{ "f": "status", "from": "재직", "to": "휴직" }]));
}

#[test]
fn the_words_of_the_model_must_hold() {
    let (app, ids) = with_moves();
    let write = |title: &str, open: &str, close: &str| {
        let asked = model(&app, vec![Ok(json!({ "title": title, "open": open, "close": close }))]);
        let out = notice::write(&app, &json!({ "ids": ids, "tone": "light" })).unwrap();
        (out["by"].as_str().unwrap().to_string(), out["title"].as_str().unwrap().to_string(), lock(&asked)[0]["input"].as_str().unwrap().to_string())
    };
    let (by, title, input) = write("1월 인사 소식", "01월 4일부터 예시 회사의 자리가 바뀌어요.", "고맙습니다.");
    assert_eq!((by.as_str(), title.as_str()), ("model", "1월 인사 소식"));
    assert!(input.contains("2027년 1월 4일") && !input.contains("이직") && !input.contains("비밀 메모"));
    for (title, open) in [("소식", "모두 5명이 바뀌어요."), ("소식", "신아라 님도 응원해요."), ("소식 12건", "바뀌어요."), ("", "바뀌어요."), (&"가".repeat(61), "바뀌어요.")] {
        let (by, plain, _) = write(title, open, "");
        assert_eq!((by.as_str(), plain.as_str()), ("rules", "2027년 1월 인사 발령 안내"), "{open}");
    }
    assert_eq!(write("소식", "서이안 님이 팀을 맡아요.", "").0, "model");
    model(&app, vec![Err("no".into())]);
    assert_eq!(notice::write(&app, &json!({ "ids": ids })).unwrap()["by"], "rules");
}

#[test]
fn a_kept_notice_grows_stale_when_its_moves_change() {
    let (app, ids) = with_moves();
    let keep = json!({ "batch": 2, "ids": ids[..2], "tone": "light", "title": "제목", "open": "글", "close": "", "by": "model" });
    notice::save(&app, &keep).unwrap();
    let open = || notice::open(&app, &json!({ "batch": 2 })).unwrap();
    let n = open();
    assert_eq!((&n["saved"], &n["stale"], &n["title"], &n["tone"]), (&json!(true), &json!(false), &json!("제목"), &json!("light")));
    assert_eq!(n["rows"].as_array().unwrap().iter().filter(|r| r["on"] == true).count(), 2);
    sql(&app, "UPDATE moves SET labels = '[\"a\"]' WHERE id = 3");
    assert_eq!(open()["stale"], false);
    sql(&app, "UPDATE moves SET date = '2027-01-05' WHERE id = 3");
    assert_eq!(open()["stale"], true);
    notice::save(&app, &keep).unwrap();
    sql(&app, "UPDATE moves SET canceled = 1 WHERE id = 4");
    assert_eq!(open()["stale"], true);
    // Of two batches: kept nowhere.
    notice::save(&app, &json!({ "batch": 1, "ids": ["m1", "m3"], "title": "x" })).unwrap();
    assert!(book(&app).batches[0].notice.is_null());
    let many: Vec<String> = (0..101).map(|n| format!("m{n}")).collect();
    assert_eq!(notice::open(&app, &json!({ "ids": many })).unwrap_err().1, "error.too_many");
}

// ---------- the files ----------

#[test]
fn files_go_into_the_data_folder() {
    let app = company();
    let read = |args: Value| {
        let file = export::export(&app, &args).unwrap()["file"].as_str().unwrap().to_string();
        let text = std::fs::read_to_string(app.env().db.parent().unwrap().join(&file)).unwrap();
        (file, text.trim_start_matches('\u{feff}').lines().map(String::from).collect::<Vec<_>>())
    };
    let (file, rows) = read(json!({ "what": "people", "date": "2026-12-29", "ids": [14, 1] }));
    assert_eq!(file, "exports/명부-2026-12-29.csv");
    assert_eq!(rows, [
        "이름,상태,조직,직책,직위,직무,근로 유형,입사일,근속,사번,이메일,전화,퇴직일",
        "권나윤,휴직(육아),경영지원팀,,사원,회계,정규직,2025-06-11,1년 6개월,2026013,p13@example.com,,",
        "윤서하,재직,예시 회사,대표,,경영,정규직,2020-09-19,6년 3개월,2026000,p0@example.com,'+82 10-0000-0000,",
    ]);
    let (_, rows) = read(json!({ "what": "orgs", "date": "2026-12-29" }));
    assert_eq!(rows[..4], ["상위 조직,조직,조직장,조직장 직책,직속 인원,전체 인원", ",예시 회사,윤서하,대표,1,14", "예시 회사,제품본부,정하린,본부장,1,6", "제품본부,개발팀,강도현,팀장,3,3"]);
    assert_eq!(rows[7], "사업본부,마케팅팀,,,2,2");
}

#[test]
fn plural_texts_are_written_out() {
    let app = App::test("ko");
    assert_eq!(export::tenure(&app.say(), Some(20)), "1년 8개월");
    assert_eq!((export::tenure(&app.say(), Some(12)), export::tenure(&app.say(), None)), ("1년".into(), String::new()));
    assert_eq!(export::plural(&app.say(), "person.delete_body", 0), "이 직원의 기록이 사라지고 되돌릴 수 없어요. 잘못 넣은 사람에게만 써 주세요.");
}

// ---------- the tools ----------

fn tool(app: &App, name: &str, args: Value) -> Result<Value, String> {
    tools::call(app, &format!("hr_records_{name}"), &args, None, false).map(|v| v["result"].clone()).map_err(|e| e.1)
}

/// The rows of a card as `label = value`, and its stamp.
fn card(app: &App, name: &str, args: &Value) -> Result<(Vec<String>, Value), String> {
    let c = tools::card(app, &format!("hr_records_{name}"), args, "ko").map_err(|e| e.1)?;
    let rows = c["rows"].as_array().unwrap().iter().map(|r| format!("{} = {}", r["label"].as_str().unwrap(), r["value"].as_str().unwrap()));
    Ok(([c["title"].as_str().unwrap().to_string()].into_iter().chain(rows).collect(), c["stamp"].clone()))
}

fn approved(app: &App, name: &str, args: &Value, stamp: &Value) -> Result<Value, String> {
    tools::call(app, &format!("hr_records_{name}"), args, Some(stamp), false).map(|v| v["result"].clone()).map_err(|e| e.1)
}

fn january() -> Value {
    json!({ "title": "1월 인사", "labels": ["정기"], "moves": [
        { "kind": "change", "person": "서이안", "date": "2027-01-04", "lead": true, "post": "팀장" },
        { "kind": "change", "person": 7, "date": "2027-01-04", "org": "사업본부 > 마케팅팀", "job": "콘텐츠 디자인" },
        { "kind": "hire", "name": "백도담", "date": "2027-01-04", "org": "개발팀", "rank": "사원", "job": "백엔드 개발", "email": "dodam@example.com" },
        { "kind": "note", "person": "백도담", "date": "2027-01-05", "title": "입사 교육" },
        { "kind": "exit", "person": "조은결", "date": "2027-01-31", "reason": "이직" },
    ] })
}

/// The same call twice: once for the card, once with what it was stamped with.
fn allow(app: &App, name: &str, args: Value) -> Result<Value, String> {
    let (_, stamp) = card(app, name, &args)?;
    approved(app, name, &args, &stamp)
}

#[test]
fn a_registration_shows_every_line_and_then_happens() {
    let app = company();
    let (rows, stamp) = card(&app, "register", &january()).unwrap();
    assert_eq!(rows, [
        "발령 등록",
        "제목 = 1월 인사",
        "라벨 = 정기",
        "서이안 · 변경 = 2027년 1월 4일\n조직장: 아니요 → 예\n직책: (없음) → 팀장",
        "한다솜 · 변경 = 2027년 1월 4일\n조직: 디자인팀 → 마케팅팀\n직무: 제품 디자인 → 콘텐츠 디자인",
        "백도담 · 입사 = 2027년 1월 4일\n상태: (없음) → 재직 (개발팀, 사원, 백엔드 개발, 정규직)\n이메일: dodam@example.com",
        "백도담 · 기록 = 2027년 1월 5일\n기록 이름: 입사 교육",
        "조은결 · 퇴직 = 2027년 1월 31일\n상태: 재직 → 퇴직\n퇴직 사유: 이직",
    ]);
    assert_eq!((book(&app).people.len(), book(&app).moves.len()), (15, 2));
    let out = approved(&app, "register", &january(), &stamp).unwrap();
    assert_eq!((&out["planned"], &out["first_planned"]), (&json!(5), &json!("2027-01-04")));
    assert_eq!((book(&app).people.len(), book(&app).moves.len()), (16, 6));
}

#[test]
fn nothing_happens_without_the_card_or_when_it_no_longer_holds() {
    let app = company();
    assert!(tool(&app, "register", january()).unwrap_err().contains("approval"));
    let (_, stamp) = card(&app, "register", &january()).unwrap();
    let mut other = january();
    other["moves"][4]["date"] = json!("2027-02-28");
    assert!(approved(&app, "register", &other, &stamp).unwrap_err().contains("no longer"));
    sql(&app, "UPDATE people SET base = json_set(base, '$.org', 6) WHERE id = 7");
    assert!(approved(&app, "register", &january(), &stamp).unwrap_err().contains("no longer"));

    let cancel = json!({ "action": "cancel", "ids": ["m2"] });
    let (_, stamp) = card(&app, "edit_moves", &cancel).unwrap();
    sql(&app, "UPDATE moves SET until = '2027-06-30' WHERE id = 2");
    assert!(approved(&app, "edit_moves", &cancel, &stamp).unwrap_err().contains("no longer"));
    let delete = json!({ "action": "delete_person", "person": 7 });
    let (_, stamp) = card(&app, "edit_people", &delete).unwrap();
    put(&app, 7, "change", "2027-03-01", json!({ "rank": "책임" }), "");
    assert!(approved(&app, "edit_people", &delete, &stamp).unwrap_err().contains("no longer"));
    assert_eq!((book(&app).people.len(), book(&app).moves.iter().filter(|m| m.canceled).count()), (15, 0));
}

#[test]
fn a_registration_elsewhere_does_not_spoil_a_card() {
    let app = company();
    let (_, stamp) = card(&app, "register", &january()).unwrap();
    allow(&app, "register", json!({ "title": "승진", "moves": [{ "kind": "change", "person": "강도현", "date": "2027-01-02", "rank": "수석" }] })).unwrap();
    approved(&app, "register", &january(), &stamp).unwrap();
}

#[test]
fn what_a_rule_stops_is_told_and_nothing_is_saved() {
    let app = company();
    let one = |m: Value| card(&app, "register", &json!({ "title": "t", "moves": [m] })).unwrap_err();
    let second_lead = one(json!({ "kind": "change", "person": "서이안", "date": "2027-01-04", "org": "개발팀", "lead": true }));
    assert!(second_lead.contains("moves[0]: 개발팀에는 2027년 1월 4일에 이미 강도현 님이") && second_lead.contains("employee 3 on 2027-01-04"), "{second_lead}");
    assert!(one(json!({ "kind": "exit", "person": "홍길동", "date": "2027-01-04" })).contains("moves[0]: No employee \"홍길동\""));
    assert!(one(json!({ "kind": "change", "person": 7, "date": "2027-01-04", "org": "없는팀" })).contains("No org"));
    assert!(one(json!({ "kind": "change", "person": 7, "date": "1월 4일", "rank": "책임" })).contains("YYYY-MM-DD"));
    assert!(one(json!({ "kind": "exit", "person": 7, "date": "2027-01-04", "rank": "책임" })).contains("`rank` does not go with `exit`"));
    assert!(card(&app, "register", &json!({ "moves": january()["moves"] })).unwrap_err().contains("title"));
    assert!(card(&app, "edit_orgs", &json!({ "action": "delete_org", "org": "마케팅팀" })).unwrap_err().contains("`ends`"));
}

#[test]
fn a_name_that_fits_several_is_asked_back() {
    let app = company();
    sql(&app, "INSERT INTO people (name, number, joined, base) VALUES ('한다솜', 'X9', '2026-01-01', '{\"org\":6}'); INSERT INTO orgs (name, parent) VALUES ('개발팀', 5)");
    let e = tool(&app, "person", json!({ "person": "한다솜" })).unwrap_err();
    assert!(e.contains("7 (한다솜, 제품본부 > 디자인팀, 2026006, 재직)") && e.contains("16 (한다솜, 사업본부 > 영업팀, X9, 재직)"), "{e}");
    assert_eq!(tool(&app, "person", json!({ "person": "X9" })).unwrap()["id"], 16);
    let e = tool(&app, "org", json!({ "org": "개발팀" })).unwrap_err();
    assert!(e.contains("3 (제품본부 > 개발팀)") && e.contains("9 (사업본부 > 개발팀)"), "{e}");
    assert_eq!(tool(&app, "org", json!({ "org": "사업본부 > 개발팀" })).unwrap()["id"], 9);
}

#[test]
fn private_values_are_read_only_when_asked_for() {
    let app = company();
    let list = tool(&app, "people", json!({ "org": "영업팀" })).unwrap();
    assert_eq!((&list["found"], &list["people"][0]["name"], &list["people"][0]["email"]), (&json!(2), &json!("배소민"), &Value::Null));
    assert_eq!(tool(&app, "people", json!({ "find": "배소민", "contacts": true })).unwrap()["people"][0]["email"], "p8@example.com");
    let left = |memo: bool| tool(&app, "person", json!({ "person": "유시온", "memo": memo })).unwrap().to_string();
    assert!(!left(false).contains("개인 사정") && !left(false).contains("비밀 메모"));
    assert!(left(true).contains("개인 사정") && left(true).contains("비밀 메모"));
    let all = tool(&app, "people", json!({ "status": ["left", "leave"] })).unwrap();
    assert_eq!(all["by_status"], json!({ "left": 1, "leave": 1 }));
}

#[test]
fn long_lists_come_in_pages() {
    let app = company();
    for n in 0..200 {
        sql(&app, &format!("INSERT INTO people (name, joined, base) VALUES ('p{n}', '2026-01-01', '{{}}'); INSERT INTO moves (batch, person, kind, date, title) VALUES (1, 1, 'note', '2026-05-01', 'n{n}')"));
    }
    for (name, all) in [("people", 214), ("moves", 203)] {
        let list = |offset: Value| tool(&app, name, json!({ "offset": offset })).unwrap();
        let (a, b) = (list(json!(0)), list(json!(200)));
        assert_eq!((&a["found"], a[name].as_array().unwrap().len(), &a["next_offset"]), (&json!(all), 200, &json!(200)));
        assert_eq!((b[name].as_array().unwrap().len(), &b["next_offset"]), (all - 200, &Value::Null));
    }
}

#[test]
fn a_blank_is_filled_freely_but_a_value_needs_a_card() {
    let app = company();
    tool(&app, "edit_people", json!({ "action": "fill_person", "person": "한다솜", "phone": "010-0000-1111" })).unwrap();
    assert!(tool(&app, "edit_people", json!({ "action": "fill_person", "person": "한다솜", "phone": "010-2222-3333", "probation": "2027-01-01" })).unwrap_err().contains("change_person"));
    let p = book(&app).person(7).unwrap().clone();
    assert_eq!((p.phone.as_str(), p.probation), ("010-0000-1111", None));
    let (rows, _) = card(&app, "edit_people", &json!({ "action": "change_person", "person": "한다솜", "phone": "", "number": "A1" })).unwrap();
    assert_eq!(rows, ["직원 정보 고치기", "대상 = 한다솜 (제품본부 > 디자인팀, 2026006)", "사번 = 2026006 → A1", "전화 = 010-0000-1111 → (없음)"]);
    assert!(tool(&app, "edit_people", json!({ "action": "fill_person", "person": 7, "org": "개발팀" })).unwrap_err().contains("hr_records_register"));
}

#[test]
fn orgs_are_made_moved_and_ended_without_a_card() {
    let app = company();
    let id = tool(&app, "edit_orgs", json!({ "action": "save_org", "name": "플랫폼팀", "parent": "제품본부", "starts": "2027-01-01" })).unwrap()["id"].as_i64().unwrap();
    tool(&app, "edit_orgs", json!({ "action": "save_org", "org": id, "shift": -1, "about": "공통 기반" })).unwrap();
    let b = book(&app);
    assert_eq!(b.children(2).map(|o| o.name.as_str()).collect::<Vec<_>>(), ["개발팀", "플랫폼팀", "디자인팀"]);
    assert_eq!(b.org(id).unwrap().about, "공통 기반");
    let e = tool(&app, "edit_orgs", json!({ "action": "save_org", "org": "마케팅팀", "ends": "2026-12-31" })).unwrap_err();
    assert!(e.contains("서이안 (11), 노하준 (12)"), "{e}");
    allow(&app, "edit_orgs", json!({ "action": "delete_org", "org": id })).unwrap();
    assert!(book(&app).org(id).is_none());
}

#[test]
fn every_card_action_does_what_its_card_says() {
    let app = company();
    allow(&app, "register", january()).unwrap();
    let edit = |args: Value| {
        let name = match args["action"].as_str().unwrap() {
            "delete_person" => "edit_people",
            "set_settings" => "edit_settings",
            _ => "edit_moves",
        };
        let (rows, stamp) = card(&app, name, &args).unwrap();
        approved(&app, name, &args, &stamp).unwrap();
        rows
    };
    let rows = edit(json!({ "action": "edit_move", "move": "m4", "date": "2027-01-11", "org": "영업팀", "unset": ["job"], "labels": ["이동"] }));
    assert_eq!(rows[2..6], ["적용일 = 2027년 1월 4일 → 2027년 1월 11일", "라벨 = 정기 → 이동", "조직 = 사업본부 > 마케팅팀 → 사업본부 > 영업팀", "직무 = 콘텐츠 디자인 → 그대로"]);
    assert_eq!(edit(json!({ "action": "edit_batch", "batch": 2, "note": "대표 승인" })), ["묶음 고치기", "대상 = 1월 인사", "메모 = (없음) → 대표 승인"]);
    assert_eq!(edit(json!({ "action": "set_settings", "auto": false, "prefix": "HR" })), ["설정 바꾸기", "사번 자동 부여 = 예 → 아니요", "사번 앞 글자 = (없음) → HR"]);
    let rows = edit(json!({ "action": "cancel", "batch": 2 }));
    assert!(rows.contains(&"직원 = 이 묶음으로 들어온 직원 1명도 지워져요.".to_string()) && rows.contains(&"주의 = 되돌릴 수 없어요.".to_string()), "{rows:?}");
    let b = book(&app);
    assert_eq!((b.people.len(), b.moves.iter().filter(|m| !m.canceled).count()), (15, 2));
    let rows = edit(json!({ "action": "delete_person", "person": "권나윤" }));
    assert_eq!(rows[2], "함께 사라지는 발령 (1) = 권나윤 · 휴직 · 2026년 10월 29일\n상태: 재직 → 휴직(육아)");
    assert!(book(&app).person(14).is_none());
}

#[test]
fn the_made_up_company_comes_and_goes() {
    let app = App::test("ko");
    assert!(card(&app, "sample", &json!({ "action": "clear_sample" })).is_err());
    assert!(tool(&app, "sample", json!({ "action": "load_sample" })).unwrap()["memo"].as_str().unwrap().contains("백도담"));
    allow(&app, "sample", json!({ "action": "clear_sample" })).unwrap();
    assert_eq!((book(&app).people.len(), book(&app).orgs.len()), (0, 1));
}

#[test]
fn a_notice_leaves_private_moves_out_and_says_so() {
    let app = company();
    allow(&app, "register", january()).unwrap();
    model(&app, vec![Err("no model".into())]);
    let n = tool(&app, "notice", json!({ "batch": 2 })).unwrap();
    assert_eq!(n["left_out"], json!([{ "id": "m5", "name": "백도담", "kind": "note" }]));
    let text = n["text"].as_str().unwrap();
    for line in ["2027년 1월 4일", "백도담 (입사): 개발팀 사원", "서이안 (변경): 조직장 아니요 → 예, 직책 - → 팀장", "조은결 (퇴직): 영업팀 → 퇴직"] {
        assert!(text.lines().any(|l| l == line), "{line} is not in {text}");
    }
    assert!(tool(&app, "notice", json!({})).is_err());
}

#[test]
fn outside_the_app_nothing_that_needs_a_card_is_there() {
    let app = company();
    let names = |outside: bool| contract::list(outside).iter().map(|t| t["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names(false).len(), 17);
    let edits: Vec<Value> = contract::list(true).into_iter().filter(|t| t["annotations"]["readOnlyHint"] == false).collect();
    let acts: Vec<Value> = edits.iter().map(|t| json!([t["name"], t["inputSchema"]["properties"]["action"]["enum"]])).collect();
    assert_eq!(json!(acts), json!([["hr_records_edit_people", ["fill_person"]], ["hr_records_edit_orgs", ["save_org"]], ["hr_records_sample", ["load_sample"]]]));
    assert_eq!(names(true).len(), 10 + acts.len());
    let told = json!(edits).to_string();
    assert!(!told.contains("card") && !told.contains("hr_records_register"), "{told}");
    let asking: usize = contract::list(false).iter().filter_map(|t| t["ask"].as_array()).map(Vec::len).sum();
    assert_eq!(asking, 9);

    // Not even with a stamp that is right.
    let cancel = json!({ "action": "cancel", "ids": ["m2"] });
    let (_, stamp) = card(&app, "edit_moves", &cancel).unwrap();
    let (_, registers) = card(&app, "register", &january()).unwrap();
    assert!(tools::call(&app, "hr_records_edit_moves", &cancel, Some(&stamp), true).unwrap_err().1.contains("inside the app"));
    assert!(tools::call(&app, "hr_records_register", &january(), Some(&registers), true).unwrap_err().1.contains("inside the app"));
    assert!(tools::call(&app, "hr_records_todo", &json!({}), None, true).is_ok());
}

// ---------- together with the check table ----------

#[test]
fn a_registered_list_goes_out_and_comes_back_the_same() {
    let app = company();
    allow(&app, "register", january()).unwrap();
    let read = |what: &str| {
        let file = app.call("export", &json!({ "what": what, "date": "2026-12-29", "from": "2026-01-01" })).unwrap()["file"].as_str().unwrap().to_string();
        std::fs::read_to_string(app.env().db.parent().unwrap().join(file)).unwrap()
    };
    let moves = read("moves");
    assert!(moves.contains("서이안") && moves.contains("입사 교육") && moves.lines().count() > 7, "{moves}");
    app.call("read", &json!({ "text": read("people") })).unwrap();
    let draft = app.call("draft.get", &json!({})).unwrap();
    let rows = draft["rows"].as_array().unwrap();
    assert!(rows.len() >= 14 && rows.iter().all(|r| r["status"] == "same"), "{rows:#?}");
}

#[test]
fn what_is_read_can_be_registered_as_it_is() {
    let app = company();
    let quote = |n: usize| MEMO.lines().nth(n).unwrap().trim_start_matches("- ").to_string();
    model(&app, vec![Ok(json!({ "moves": [
        said("change", "서이안", json!(11), "2027-01-04", &quote(1), json!({ "lead": true, "post": "팀장" })),
        said("change", "한다솜", json!(7), "2027-01-04", &quote(2), json!({ "org": "마케팅팀", "job": "콘텐츠 디자인" })),
        said("hire", "백도담", Value::Null, "2027-01-04", &quote(3), json!({ "org": "개발팀", "rank": "사원", "job": "백엔드 개발", "work": "regular" })),
        said("exit", "조은결", json!(10), "2027-01-31", &quote(4), json!({})),
    ] }))]);
    app.call("read", &json!({ "text": MEMO, "date": "2026-12-29" })).unwrap();
    let draft = app.call("draft.get", &json!({})).unwrap();
    let rows: Vec<(&str, &str)> = draft["rows"].as_array().unwrap().iter().map(|r| (r["name"].as_str().unwrap(), r["status"].as_str().unwrap())).collect();
    assert_eq!(rows, [("서이안", "new"), ("한다솜", "new"), ("백도담", "new"), ("조은결", "new")], "{draft:#}");
    assert_eq!(app.call("draft.commit", &json!({})).unwrap()["planned"], 4);
}

// ---------- what a person did to the check list stays ----------

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn rows_named<'a>(draft: &'a Value, name: &str) -> Vec<&'a Value> {
    draft["rows"].as_array().unwrap().iter().filter(|r| r["name"] == name).collect()
}

fn csv(text: &str, mode: &str) -> Value {
    use base64::Engine;
    json!({ "file": { "name": "list.csv", "data": base64::engine::general_purpose::STANDARD.encode(text) }, "mode": mode })
}

#[test]
fn another_apply_day_moves_the_days_and_nothing_else() {
    let app = company();
    put(&app, 9, "change", "2027-01-10", json!({ "rank": "수석" }), "");
    let text = "이름\t입사일\t조직\t직위\n서이안\t\t\t책임\n한다솜\t\t\t책임\n노하준\t\t\t선임\n배소민\t\t\t책임\n나래솔\t\t개발팀\t사원\n가온유\t2027-01-04\t연구팀\t사원";
    let d = call(&app, "read", json!({ "text": text }));
    let id = |d: &Value, name: &str| rows_named(d, name)[0]["id"].clone();
    call(&app, "draft.row", json!({ "id": id(&d, "서이안"), "patch": { "set": { "job": "콘텐츠" } } }));
    call(&app, "draft.row", json!({ "id": id(&d, "한다솜"), "patch": { "on": false } }));
    call(&app, "draft.remove", json!({ "ids": [id(&d, "노하준")] }));
    call(&app, "draft.row", json!({ "id": id(&d, "나래솔"), "patch": { "date": "2027-02-01" } }));
    call(&app, "draft.new_org", json!({ "key": "n:연구팀", "name": "기술연구팀" }));
    let d = call(&app, "table.map", json!({ "map": {}, "apply": "2027-02-01" }));
    let one = |name: &str| rows_named(&d, name)[0];
    assert_eq!((&one("서이안")["date"], &one("서이안")["set"]), (&json!("2027-02-01"), &json!({ "rank": "책임", "job": "콘텐츠" })));
    assert_eq!((&one("한다솜")["date"], &one("한다솜")["on"]), (&json!("2027-02-01"), &json!(false)));
    assert_eq!((&one("나래솔")["date"], &one("나래솔")["status"]), (&json!("2027-02-01"), &json!("new")));
    assert!(rows_named(&d, "노하준").is_empty(), "taken out by the person");
    assert_eq!((d["new_orgs"].as_array().unwrap().len(), &d["new_orgs"][0]["name"]), (1, &json!("기술연구팀")));
    // On that day the list says something else than the book does.
    assert_eq!((&one("배소민")["kind"], &one("배소민")["set"]), (&json!("change"), &json!({ "rank": "책임" })));
    // Another column: what was corrected still stands.
    let d = call(&app, "table.map", json!({ "map": { "3": "job" } }));
    assert_eq!((&rows_named(&d, "서이안")[0]["set"], &rows_named(&d, "나래솔")[0]["date"]), (&json!({ "job": "콘텐츠" }), &json!("2027-02-01")));
}

#[test]
fn a_line_that_stands_twice_is_never_chosen_by_itself() {
    let app = company();
    let line = "서하늘\t2027-01-04\t개발팀\t프론트엔드";
    let text = format!("이름\t입사일\t조직\t직무\n{line}\n{line}\n나래솔\t2027-01-04\t개발팀\t기획");
    let d = call(&app, "read", json!({ "text": text }));
    assert_eq!((&d["on"], &rows_named(&d, "서하늘")[1]["status"]), (&json!(2), &json!("same")));
    let first = rows_named(&d, "서하늘")[0]["id"].clone();
    let d = call(&app, "draft.row", json!({ "id": first, "patch": { "set": { "job": "프런트엔드" } } }));
    assert_eq!((&d["on"], &rows_named(&d, "서하늘")[1]["on"]), (&json!(2), &json!(false)));
    // The same list put in once more, and the first line left out.
    call(&app, "draft.clear", json!({}));
    call(&app, "read", json!({ "text": text }));
    let d = call(&app, "read", json!({ "text": text, "mode": "append" }));
    let first = rows_named(&d, "서하늘")[0]["id"].clone();
    assert_eq!(d["on"], 2);
    assert_eq!(call(&app, "draft.row", json!({ "id": first, "patch": { "on": false } }))["on"], 1);
}

#[test]
fn pay_accounts_addresses_and_id_numbers_are_left_out_and_said_so() {
    let app = company();
    let read = |note: &str, moves: Value| {
        model(&app, vec![Ok(json!({ "moves": moves }))]);
        call(&app, "read", json!({ "text": note, "date": "2026-12-29", "mode": "replace" }))
    };
    let note = "강도현 급여는 다음 달부터 월 500만원";
    let out = read(note, json!([said("note", "강도현", json!(3), "2027-01-01", note, json!({ "title": "급여 월 500만원으로 변경" }))]));
    assert_eq!((&out["none"], &out["private"], &out["dropped"]), (&json!(true), &json!(true), &json!(0)));
    // The model leaves it out by itself: the person still hears about it.
    assert_eq!(read(note, json!([]))["private"], true);
    let note = "류지호 님 1월 4일 선임 승진, 연봉 6,000만원\n서이안 님은 급여팀으로 이동";
    let d = read(note, json!([
        said("change", "류지호", json!(5), "2027-01-04", "류지호 님 1월 4일 선임 승진, 연봉 6,000만원", json!({ "rank": "선임", "labels": ["승진", "연봉"] })),
        said("change", "서이안", json!(11), "2027-01-04", "서이안 님은 급여팀으로 이동", json!({ "org": "급여팀" })),
    ]));
    let r = rows_named(&d, "류지호")[0];
    assert_eq!((&d["private"], &r["quote"], &r["labels"], &r["set"]), (&json!(true), &json!("류지호 님 1월 4일 선임 승진"), &json!(["승진"]), &json!({ "rank": "선임" })));
    assert_eq!(rows_named(&d, "서이안")[0]["quote"], "서이안 님은 급여팀으로 이동");
    let saved = crate::db::setting(&app.db().unwrap(), "draft").unwrap().to_string();
    assert!(!saved.contains("연봉") && !saved.contains("6,000"), "{saved}");
    // A job or a team that does the pay is no pay.
    let note = "권나윤 님 직무는 급여로 변경";
    let d = read(note, json!([said("change", "권나윤", json!(14), "2027-01-04", "권나윤 님 직무는", json!({ "job": "급여" }))]));
    assert_eq!(d["rows"][0]["set"], json!({ "job": "급여" }));
    let note = "서이안 님은 급여팀으로 이동";
    assert_eq!(read(note, json!([said("change", "서이안", json!(11), "2027-01-04", note, json!({ "org": "급여팀" }))]))["private"], false);
}

#[test]
fn a_list_with_unknown_heads_asks_for_its_columns_and_takes_nothing_away() {
    let app = company();
    call(&app, "draft.add", json!({ "rows": [{ "kind": "exit", "person": 5, "date": "2027-01-31" }], "title": "1월" }));
    let list = "구성원,들어온 날,어디\n서하늘,2027-01-04,개발팀\n나래솔,2027-01-04,영업팀";
    let d = call(&app, "read", csv(list, "replace"));
    assert_eq!((&d["table"]["need_map"], &d["n"], &d["title"]), (&json!(true), &json!(1), &json!("1월")));
    let d = call(&app, "table.map", json!({ "map": { "0": "name" } }));
    assert_eq!((&d["table"]["need_map"], &d["n"]), (&json!(true), &json!(1)));
    let d = call(&app, "table.map", json!({ "map": { "1": "joined", "2": "org" } }));
    assert_eq!((&d["table"]["need_map"], &d["n"], &d["on"], rows_named(&d, "류지호").len()), (&json!(false), &json!(2), &json!(2), 0));
    assert_ne!(d["title"], "1월");
    // Given up, or not chosen before a restart: the list is as it was.
    call(&app, "draft.head", json!({ "title": "2월" }));
    for gone in [true, false] {
        assert_eq!(call(&app, "read", csv("A,B,C\n1,2,3", "replace"))["table"]["need_map"], true);
        let d = if gone { call(&app, "table.drop", json!({})) } else { *lock(&app.table) = None; call(&app, "draft.get", json!({})) };
        assert_eq!((&d["n"], &d["title"], &d["table"]["need_map"], &d["table"]["can_map"]), (&json!(2), &json!("2월"), &json!(false), &json!(gone)));
    }
    // What is registered meanwhile does not take the waiting list along.
    call(&app, "read", csv("A,B,C\n도하늘,2027-01-04,개발팀", "replace"));
    assert_eq!(call(&app, "draft.commit", json!({}))["planned"], 2);
    let d = call(&app, "table.map", json!({ "map": { "0": "name", "1": "joined", "2": "org" } }));
    assert_eq!((&d["on"], &d["rows"][0]["name"]), (&json!(1), &json!("도하늘")));
    // A list with nothing under its heads does not take the place of what is there either.
    assert_eq!(call(&app, "read", csv("이름,입사일,조직\n", "replace"))["none"], true);
    assert_eq!(call(&app, "draft.get", json!({}))["n"], 1);
}

#[test]
fn a_day_without_a_year_is_not_put_a_year_back() {
    let app = company();
    let base = day::read("2026-12-29").unwrap();
    let hire = |note: &str, date: &str, quote: &str| {
        let answer = json!({ "moves": [said("hire", "서하늘", Value::Null, date, quote, json!({}))] });
        reader::checked(&book(&app), note, base, &answer).unwrap().rows[0]["date"].clone()
    };
    let note = "[회의록] 2026년 12월 29일\n- 서하늘 님 1월 4일 입사";
    assert_eq!(hire(note, "2026-01-04", "서하늘 님 1월 4일 입사"), "2027-01-04");
    assert_eq!(hire(note, "2027-01-04", "서하늘 님 1월 4일 입사"), "2027-01-04");
    let away = said("leave", "강도현", json!(4), "2026-01-04", "강도현 님 1월 4일부터 2월 5일까지 휴직", json!({ "until": "2026-02-05" }));
    let r = &reader::checked(&book(&app), "강도현 님 1월 4일부터 2월 5일까지 휴직", base, &json!({ "moves": [away] })).unwrap().rows[0];
    assert_eq!((&r["date"], &r["until"]), (&json!("2027-01-04"), &json!("2027-02-05")));
    // Said to be in the past, or in a note of another year.
    for (note, date, quote) in [
        ("서하늘 님은 올해 1월 4일에 입사", "2026-01-04", "서하늘 님은 올해 1월 4일에 입사"),
        ("서하늘 2026-01-04 입사", "2026-01-04", "서하늘 2026-01-04 입사"),
        ("서하늘 26.1.4 입사", "2026-01-04", "서하늘 26.1.4 입사"),
        ("서하늘 님은 8개월 전에 입사", "2026-04-29", "서하늘 님은 8개월 전에 입사"),
        ("[회의록] 2025년 12월 29일\n- 서하늘 님 1월 4일 입사", "2026-01-04", "서하늘 님 1월 4일 입사"),
        ("서하늘 님 11월 4일 입사", "2026-11-04", "서하늘 님 11월 4일 입사"),
    ] {
        assert_eq!(hire(note, date, quote), date, "{note}");
    }
}

#[test]
fn other_plugins_get_who_is_employed_and_nothing_private() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    let given = |app: &App| call(app, "hr_records_own_staff", json!({}))["result"]["people"].as_array().unwrap().clone();
    assert!(given(&app).is_empty(), "the sample stays here");
    let team = call(&app, "org.add", json!({ "name": "영업팀", "parent": 1 }))["id"].clone();
    call(&app, "register", json!({ "rows": [
        { "kind": "hire", "said": "한서윤", "name": "한서윤", "date": "2026-01-05", "set": { "org": 1 }, "email": "a@example.com", "phone": "010-0000-0000", "memo": "비밀" },
    ] }));
    let id = given(&app)[0]["id"].as_str().unwrap().parse::<i64>().unwrap();
    assert_eq!(given(&app)[0]["dept"], Value::Null, "the company is no department");
    for row in [json!({ "kind": "change", "date": "2026-06-01", "set": { "org": team } }), json!({ "kind": "leave", "date": "2026-07-01", "leave": "sick", "until": "2026-07-31", "reason": "수술" }), json!({ "kind": "exit", "date": "2027-01-31", "reason": "이직" })] {
        let mut row = row;
        (row["person"], row["said"]) = (json!(id), json!("한서윤"));
        call(&app, "register", json!({ "rows": [row] }));
    }
    assert_eq!(given(&app), [json!({ "id": id.to_string(), "name": "한서윤", "dept": "영업팀", "joined": "2026-01-05", "left": "2027-01-31" })]);
}

#[test]
fn gives_the_same_staff_through_the_tool() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    let given = app.handle("activate", &json!({ "host": { "data_dir": app.env().db.parent(), "db_path": app.env().db, "lang": "ko", "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    for name in contract::GIVES {
        assert!(given["methods"].as_array().unwrap().contains(&json!(name)), "{name}");
        let tool = given["tools"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
    }
    assert_eq!(call(&app, "hr_records_own_staff", json!({}))["result"], json!({ "people": [] }));
    let team = call(&app, "org.add", json!({ "name": "영업팀", "parent": 1 }))["id"].clone();
    call(&app, "register", json!({ "rows": [
        { "kind": "hire", "said": "한서윤", "name": "한서윤", "date": "2026-01-05", "set": { "org": team }, "email": "a@example.com", "memo": "비밀" },
        { "kind": "hire", "said": "김하늘", "name": "김하늘", "date": "2026-03-02", "set": { "org": 1 } },
    ] }));
    let found = call(&app, "hr_records_own_staff", json!({}));
    assert!(app.call("share.staff", &json!({})).is_err(), "the old name is gone");
    assert_eq!((&found["result"]["people"][0]["dept"], &found["summary"]), (&json!("영업팀"), &json!("2 employees.")));
    let wrong = app.call("hr_records_own_staff", &json!({ "date": "2026-01-01" })).unwrap_err().1;
    assert_eq!(wrong, "hr_records_own_staff takes nothing, not `date`");
}

// ---------- the tools and the screen ----------

#[test]
fn every_method_of_the_screen_is_covered_by_a_tool_or_says_why_not() {
    let told = contract::all();
    let tools = told["tools"].as_array().unwrap();
    let covered: Vec<&str> = tools.iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    let left = told["left_out"].as_object().unwrap();
    for m in crate::app::METHODS {
        assert_ne!(covered.contains(m), left.contains_key(*m), "{m}");
    }
    for m in covered.iter().copied().chain(left.keys().map(String::as_str)).chain(told["asks"].as_array().unwrap().iter().filter_map(Value::as_str)) {
        assert!(crate::app::METHODS.contains(&m), "{m} is no method");
    }
    let mut tables: Vec<String> = crate::db::all(&App::test("en").db().unwrap(), "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%'", [], |r| r.get(0)).unwrap();
    tables.sort();
    assert_eq!(told["data"].as_object().unwrap().keys().cloned().collect::<Vec<_>>(), tables);
    for (table, x) in told["data"].as_object().unwrap() {
        for (k, reads) in [("reads", true), ("changes", false)] {
            for name in x[k].as_array().unwrap() {
                assert_eq!(tools.iter().find(|t| t["name"] == *name).map(|t| t["annotations"]["readOnlyHint"] == reads), Some(true), "{table}: {name}");
            }
        }
    }
}

#[test]
fn null_is_left_out_unless_it_means_something() {
    let app = company();
    // Some assistants send every argument there is.
    let all = json!({ "date": null, "status": null, "org": null, "find": null, "post": null, "contacts": null, "offset": null });
    assert_eq!(tool(&app, "people", all).unwrap()["found"], 14);
    tool(&app, "edit_people", json!({ "action": "fill_person", "person": 7, "phone": "010-0000-1111", "probation": "2027-01-01" })).unwrap();
    let (rows, _) = card(&app, "edit_people", &json!({ "action": "change_person", "person": 7, "phone": null, "email": null, "name": null, "number": "A1", "action2": null })).unwrap();
    assert_eq!(rows[2..], ["사번 = 2026006 → A1"]);
    let (rows, _) = card(&app, "edit_people", &json!({ "action": "change_person", "person": 7, "probation": null })).unwrap();
    assert_eq!(rows[2..], ["수습 종료일 = 2027년 1월 1일 → (없음)"]);
    allow(&app, "register", json!({ "title": "이동", "note": null, "labels": null, "moves": [{ "kind": "change", "person": 7, "date": "2027-01-04", "org": null, "rank": null, "name": null, "until": null, "leave": null }] })).unwrap();
    assert_eq!(book(&app).attrs(book(&app).person(7).unwrap(), d("2027-01-04")).org, None);
    // Of what this action does not take, null says nothing.
    tool(&app, "edit_orgs", json!({ "action": "save_org", "name": "연구팀", "org": null, "ends": null, "shift": null, "about": null })).unwrap();
}

#[test]
fn what_a_tool_does_not_take_is_refused() {
    let app = company();
    for (name, args, says) in [
        ("people", json!({ "team": "개발팀" }), "does not take `team`"),
        ("people", json!({ "status": ["gone"] }), "must be one of"),
        ("people", json!({ "status": "left" }), "must be of type array"),
        ("people", json!({ "offset": -1 }), "0 or more"),
        ("moves", json!({ "person": 7, "limit": 5 }), "does not take `limit`"),
        ("moves", json!({ "kind": "promotion" }), "must be one of"),
        ("chart", json!({ "day": "2026-01-01" }), "does not take `day`"),
        ("person", json!({}), "needs `person`"),
        ("todo", json!({ "org": 2 }), "does not take `org`"),
        ("saved_notice", json!({ "batch": "1" }), "must be of type integer"),
        ("edit_orgs", json!({ "action": "delete_person", "person": 7 }), "must be one of"),
        ("edit_orgs", json!({ "action": "save_org", "name": "가", "note": "x" }), "does not take `note`"),
        ("edit_people", json!({ "action": "fill_person", "phone": "1" }), "needs `person`"),
        ("edit_people", json!({ "action": "fill_person", "person": 7, "phone": 10 }), "must be of type string"),
        ("edit_settings", json!({ "action": "set_settings", "auto": "yes" }), "must be of type boolean"),
        ("edit", json!({ "action": "cancel" }), "unknown tool"),
    ] {
        let e = tool(&app, name, args.clone()).unwrap_err();
        assert!(e.contains(says), "{name} {args}: {e}");
    }
    // An empty day would take the day away without a word.
    let e = card(&app, "edit_people", &json!({ "action": "change_person", "person": 7, "contract": "" })).unwrap_err();
    assert!(e.contains("`contract` must be a day"), "{e}");
    let e = card(&app, "register", &json!({ "title": "t", "moves": [{ "kind": "note", "person": 7, "date": "2027-01-04", "title": "상", "memo": "x" }] })).unwrap_err();
    assert!(e.contains("does not take `memo`"), "{e}");
}

#[test]
fn a_name_given_to_several_says_how_many_there_are() {
    let app = company();
    for _ in 0..25 {
        sql(&app, "INSERT INTO people (name, joined, base) VALUES ('동명이인', '2026-01-01', '{}')");
    }
    let e = tool(&app, "person", json!({ "person": "동명이인" })).unwrap_err();
    assert!(e.starts_with("25 are called") && e.contains("and 5 more"), "{e}");
}

#[test]
fn a_notice_is_kept_and_read_again() {
    let app = company();
    allow(&app, "register", january()).unwrap();
    assert_eq!(tool(&app, "saved_notice", json!({ "batch": 2 })).unwrap(), json!({ "batch": 2, "saved": false }));
    let first = json!({ "action": "save_notice", "batch": 2, "title": "1월 인사 안내", "open": "안내드립니다." });
    let (rows, stamp) = card(&app, "edit_notices", &first).unwrap();
    assert_eq!(rows[..4], ["공지 저장", "대상 = 1월 인사", "제목 = (없음) → 1월 인사 안내", "여는 글 = (없음) → 안내드립니다."]);
    assert!(rows[4].starts_with("공지에 넣는 발령 = ") && !rows[4].contains("기록"), "{rows:?}");
    approved(&app, "edit_notices", &first, &stamp).unwrap();
    allow(&app, "edit_notices", json!({ "action": "save_notice", "batch": 2, "close": "고맙습니다.", "title": null, "ids": null })).unwrap();
    let kept = tool(&app, "saved_notice", json!({ "batch": 2 })).unwrap();
    assert_eq!((&kept["title"], &kept["open"], &kept["close"], &kept["out_of_date"]), (&json!("1월 인사 안내"), &json!("안내드립니다."), &json!("고맙습니다."), &json!(false)));
    assert_eq!((kept["ids"].as_array().unwrap().len(), kept["left_out"].as_array().unwrap().len()), (4, 1));
    assert!(card(&app, "edit_notices", &json!({ "action": "save_notice", "batch": 2, "close": "고맙습니다." })).unwrap_err().contains("Nothing would change"));
    assert!(card(&app, "edit_notices", &json!({ "action": "save_notice", "batch": 2, "ids": ["m1"] })).unwrap_err().contains("no move of this batch"));
    // Written on the screen since: the card was about other words.
    let other = json!({ "action": "save_notice", "batch": 2, "title": "새 제목" });
    let (_, stamp) = card(&app, "edit_notices", &other).unwrap();
    call(&app, "notice.save", json!({ "batch": 2, "ids": kept["ids"], "title": "사람이 쓴 제목", "open": "", "close": "", "tone": "polite" }));
    assert!(approved(&app, "edit_notices", &other, &stamp).unwrap_err().contains("no longer"));
}

#[test]
fn the_title_and_the_note_of_a_batch_do_not_undo_each_other() {
    let app = company();
    call(&app, "batch.edit", json!({ "id": 1, "note": "사람이 쓴 메모" }));
    call(&app, "batch.edit", json!({ "id": 1, "title": "새 제목" }));
    let c = app.db().unwrap();
    let now: (String, String) = c.query_row("SELECT title, note FROM batches WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(now, ("새 제목".into(), "사람이 쓴 메모".into()));
    assert!(app.call("batch.edit", &json!({ "id": 1, "title": " " })).is_err());
}

#[test]
fn the_card_on_the_desktop_gets_numbers_and_no_names() {
    let app = company();
    let n = call(&app, "counts", json!({}));
    let state = call(&app, "state", json!({}));
    assert_eq!((&n["total"], n["todo"].as_u64(), n["coming"].as_u64()), (&state["total"], Some(state["todo"].as_array().unwrap().len() as u64), Some(state["coming"].as_array().unwrap().len() as u64)));
    let keys: Vec<&String> = n.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["coming", "empty", "rev", "sample", "today", "todo", "total", "waiting"]);
    assert!(n.as_object().unwrap().iter().all(|(k, v)| k == "today" || v.is_number() || v.is_boolean()), "{n}");
}

#[test]
fn a_line_of_the_list_never_gets_the_number_of_one_that_is_gone() {
    let app = company();
    let add = || call(&app, "draft.add", json!({ "rows": [{ "kind": "exit", "person": 5, "date": "2027-01-31" }] }))["rows"][0]["id"].clone();
    let first = add();
    call(&app, "draft.clear", json!({}));
    let second = add();
    assert_ne!(first, second);
    call(&app, "draft.commit", json!({}));
    assert!(![first, second].contains(&call(&app, "draft.add", json!({ "rows": [{ "kind": "exit", "person": 6, "date": "2027-01-31" }] }))["rows"][0]["id"]));
}

#[test]
fn the_company_is_not_made_again_by_its_name_in_another_language() {
    let app = App::test("ko");
    let orgs = || app.call("state", &json!({})).unwrap()["orgs"].as_array().unwrap().iter().map(|o| o["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert!(tool(&app, "edit_orgs", json!({ "action": "save_org", "name": "Our company" })).unwrap_err().contains("already"));
    tool(&app, "edit_orgs", json!({ "action": "save_org", "name": "새팀", "parent": "Our company" })).unwrap();
    assert!(tool(&app, "edit_orgs", json!({ "action": "save_org", "org": 1, "name": "Our company" })).is_err());
    assert!(card(&app, "edit_settings", &json!({ "action": "set_settings", "company": "Our company" })).unwrap_err().contains("Nothing would change"));
    assert_eq!(orgs(), ["우리 회사", "새팀"]);
    // Once the user has named it, the words are only words.
    allow(&app, "edit_settings", json!({ "action": "set_settings", "company": "꾸민 상사" })).unwrap();
    assert!(tool(&app, "org", json!({ "org": "Our company" })).is_err());
    tool(&app, "edit_orgs", json!({ "action": "save_org", "name": "Our company" })).unwrap();
}
