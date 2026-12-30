//! A list of employees pasted from a sheet or read from a `.csv`. The file that `export.rs` writes has to come back here as
//! "nothing changed". Nothing is kept between looking at it and saving it: both read the same text.
use crate::book::{self, Book, Staff, Terms, clip, squeeze};
use crate::item::Kind;
use crate::rpc::{Fault, Out, Rpc, s, user};
use crate::say::Say;
use crate::table::{self, Table, key};
use crate::{day, db, ledger};
use rusqlite::Connection;
use serde_json::{Map, Value, json};

const FIELDS: [&str; 9] = ["name", "number", "dept", "title", "joined", "left", "family", "infants", "kids"];
const YEARLY: &str = "yearly";
/// The locale key of what a column is called here, and what others call it, as `table::key` leaves it.
const HEADS: [(&str, &str, &str); 9] = [
    ("name", "common.name", table::NAME),
    ("number", "common.number", "사번 사원번호 직원번호 사원id 직원id employeeid employeenumber employeeno empid empno staffid staffnumber id no 社員番号 従業員番号 社員id 工号 员工编号 员工号 编号 numerodeempleado ndeempleado noempleado idempleado codigodeempleado matricule numerodematricule matricula numerodofuncionario"),
    ("dept", "common.dept", "부서 조직 소속 팀 부서명 조직명 팀명 소속부서 소속팀 소속조직 department dept team org organization organisation unit 部署 部門 所属 組織 チーム 所属部署 部署名 部门 组织 团队 所属部门 部门名称 departamento equipo area organizacion service departement equipe organisation setor organizacao"),
    ("title", "common.title", "직급 직위 직책 직급명 직위명 직책명 title jobtitle position rank grade 役職 役職名 職位 等級 职位 职级 职务 级别 cargo puesto rango categoria fonction poste grado nivel"),
    ("joined", "common.joined", "입사일 입사일자 입사날짜 입사년월일 입사 hiredate datehired startdate joindate joiningdate dateofjoining joined dateofhire 入社日 入社年月日 入社 入职日期 入职时间 入职日 入职 fechadeingreso fechadealta fechadeincorporacion fechadecontratacion ingreso dateembauche datedembauche datedentree dateentree datadeadmissao admissao datadeentrada"),
    ("left", "common.left", "퇴사일 퇴직일 퇴사일자 퇴직일자 퇴사날짜 퇴사 exitdate leavedate leavingdate lastday lastworkingday terminationdate enddate 退職日 退社日 離職日 离职日期 离职日 离职时间 最后工作日 fechadebaja fechadesalida ultimodia datededepart datedesortie dernierjour datadesaida datadedesligamento desligamento"),
    ("family", "staff.family", "부양가족수 부양가족 공제대상가족수 공제대상가족 가족수 dependents dependants numberofdependents familymembers taxdependents 扶養家族数 扶養人数 扶養親族数 扶養家族 抚养人数 赡养人数 家属人数 personasacargo dependientes personnesacharge dependentes numerodedependentes"),
    ("infants", "staff.infants", "6세이하자녀수 6세이하자녀 만6세이하자녀수 children6andunder childrenupto6 childrenunder7 6歳以下の子の数 6歳以下の子 6岁及以下子女数 6岁以下子女数 hijosdehasta6anos hijoshasta6anos enfantsde6ansoumoins enfantsjusqua6ans filhosdeate6anos filhosate6anos"),
    ("kids", "staff.kids", "820세자녀수 820세자녀 8세이상20세이하자녀수 8세이상20세이하자녀 자녀수 children820 children8to20 childrenaged8to20 820歳の子の数 820歳の子 8歳から20歳の子の数 820岁子女数 8至20岁子女数 hijosde8a20anos enfantsde8a20ans filhosde8a20anos"),
];
/// Pay by other names, by the code of the item.
const PAY: [(&str, &str); 7] = [
    ("base", "기본급 월급 급여 월급여 본봉 basepay basesalary salary monthlysalary monthlypay 基本給 月給 給与 基本工资 月薪 工资 salariobase salario salariomensual sueldo sueldobase salairedebase salaire salairemensuel salariomensal"),
    ("position", "직책수당 직급수당 positionallowance 役職手当 职务津贴 岗位津贴"),
    ("meal", "식대 식비 중식대 식대보조 mealallowance meals 食事手当 食費 餐补 餐费补贴"),
    ("car", "차량유지비 자가운전보조금 차량보조금 carallowance vehicleallowance 車両手当 车辆补贴 车补"),
    ("child", "보육수당 육아수당 자녀보육수당 childcareallowance 保育手当 育児手当 育儿补贴 托育补贴"),
    ("club", "사우회비 상조회비 clubdues 社友会費 互助会费"),
    (YEARLY, "연봉 연봉액 계약연봉 annualsalary annualpay yearlysalary yearlypay salaryperyear 年俸 年収 年薪 salarioanual sueldoanual salaireannuel salarioanualbruto"),
];
/// Headers that tell money in larger units.
const SCALES: [(&str, i64); 4] = [("(백만원)", 1_000_000), ("(만원)", 10_000), ("(천원)", 1_000), ("(万円)", 10_000)];

struct Line {
    at: usize,
    name: String,
    staff: Option<i64>,
    state: &'static str,
    fix: Option<String>,
    changes: Vec<Value>,
    /// For `book::save_staff`, with the terms apart.
    save: Map<String, Value>,
    terms: Map<String, Value>,
}

struct Read {
    table: Table,
    uses: Vec<String>,
    since: String,
    yearly: bool,
    lines: Vec<Line>,
}

// ---------- columns ----------

/// Fixed amounts and the price of an hour or a day that is set for each person.
fn choices(book: &Book) -> Vec<String> {
    let items = book.items.iter().filter(|i| i.active && i.in_terms()).map(|i| i.id.to_string());
    std::iter::once(String::new()).chain(FIELDS.map(String::from)).chain([YEARLY.to_string()]).chain(items).collect()
}

/// `known`: what a file of this plugin calls them comes first, in any of its languages.
fn use_of(head: &str, book: &Book, say: &Say) -> Option<String> {
    let k = key(head);
    if k.is_empty() {
        return None;
    }
    let items = || book.items.iter().filter(|i| i.active && i.in_terms());
    let called = |path: &str| crate::LANGS.iter().any(|l| key(&say.texts.t(l, path, &[])) == k);
    let field = |f: &(&str, &str, &str)| f.0.to_string();
    HEADS
        .iter()
        .find(|(_, path, _)| key(&say.t(path, &[])) == k)
        .map(field)
        .or_else(|| items().find(|i| key(&i.shown(say)) == k).map(|i| i.id.to_string()))
        .or_else(|| HEADS.iter().find(|(_, path, names)| table::has(names, &k) || called(path)).map(field))
        .or_else(|| items().find(|i| !i.code.is_empty() && called(&format!("item.{}", i.code))).map(|i| i.id.to_string()))
        .or_else(|| {
            let code = PAY.iter().find(|(_, names)| table::has(names, &k))?.0;
            if code == YEARLY { Some(YEARLY.into()) } else { items().find(|i| i.code == code).map(|i| i.id.to_string()) }
        })
}

fn uses_of(heads: &[String], book: &Book, say: &Say) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for h in heads {
        let found = use_of(h, book, say).filter(|u| !out.contains(u));
        out.push(found.unwrap_or_default());
    }
    out
}

// ---------- lines ----------

struct Reader<'a> {
    book: &'a Book,
    say: &'a Say,
    table: &'a Table,
    uses: &'a [String],
    since: &'a str,
    yearly: bool,
}

impl Reader<'_> {
    fn cell<'a>(&self, row: &'a [String], what: &str) -> &'a str {
        let n = self.uses.iter().position(|u| u == what);
        n.and_then(|n| row.get(n)).map(|c| c.trim()).filter(|c| !["-", "–", "—"].contains(c)).unwrap_or_default()
    }

    fn won(&self, row: &[String], what: &str) -> Option<Out<i64>> {
        let cell = self.cell(row, what);
        let head = self.uses.iter().position(|u| u == what).map(|n| squeeze(&self.table.heads[n])).unwrap_or_default();
        let scale = SCALES.iter().find(|(w, _)| head.ends_with(w)).map_or(1, |(_, n)| *n);
        let read = || table::read_value(cell, Kind::Month)?.checked_mul(scale).filter(|n| n % 100 == 0 && (0..=book::MOST * 1200).contains(n)).map(|n| n / 100);
        (!cell.is_empty()).then(|| read().ok_or_else(|| user("bad.amount")))
    }

    /// The same number, else the same name and first day, else the only one with the name.
    fn who(&self, row: &[String], joined: Option<&String>) -> Result<Option<&Staff>, Fault> {
        let (number, name) = (self.cell(row, "number"), squeeze(self.cell(row, "name")));
        if let Some(p) = self.book.staff.iter().find(|p| !number.is_empty() && p.number == number) {
            return Ok(Some(p));
        }
        let named: Vec<&Staff> = self.book.staff.iter().filter(|p| !name.is_empty() && squeeze(&p.name) == name).collect();
        let same: Vec<&Staff> = named.iter().copied().filter(|p| Some(&p.joined) == joined).collect();
        // Another number and another first day: someone new with the same name.
        let other = |p: &Staff| !number.is_empty() && !p.number.is_empty() && joined.is_some();
        match (&same[..], &named[..]) {
            ([p], _) => Ok(Some(p)),
            ([], [p]) if !other(p) => Ok(Some(p)),
            ([], all) if all.iter().all(|p| other(p)) => Ok(None),
            _ => Err(user("roster_fix.many")),
        }
    }

    /// Fills in what the line would save. An error is what has to be corrected first.
    fn fill(&self, row: &[String], out: &mut Line) -> Out<()> {
        let say = self.say;
        let day_of = |what: &str, bad: &str| {
            let cell = self.cell(row, what);
            if cell.is_empty() { Ok(None) } else { table::read_day(cell, &say.lang).map(Some).ok_or_else(|| user(bad)) }
        };
        let joined = day_of("joined", "roster_fix.joined");
        let known = self.who(row, joined.as_ref().ok().and_then(Option::as_ref))?;
        out.staff = known.map(|p| p.id);
        if known.is_none() && out.name.is_empty() {
            return Err(user("roster_fix.name"));
        }
        let new = Staff::default();
        let was = known.unwrap_or(&new);
        let mut put = |k: &str, from: &str, to: String| {
            if !to.is_empty() && to != from {
                out.changes.push(json!({ "name": say.t(&format!("common.{k}"), &[]), "from": from, "to": to }));
                out.save.insert(k.into(), json!(to));
            }
        };
        for (k, from, max) in [("name", &was.name, 40), ("number", &was.number, 20), ("dept", &was.dept, 40), ("title", &was.title, 40)] {
            let cell = self.cell(row, k);
            if cell.chars().count() > max {
                return Err(user(format!("bad.{k}")));
            }
            put(k, from, clip(cell, max));
        }
        let joined = joined?;
        if known.is_none() && joined.is_none() {
            return Err(user("roster_fix.joined"));
        }
        let left = day_of("left", "roster_fix.left")?;
        let first = joined.clone().unwrap_or_else(|| was.joined.clone());
        if left.as_ref().or(was.left.as_ref()).is_some_and(|l| *l < first) {
            return Err(user("bad.left_early"));
        }
        put("joined", &was.joined, joined.unwrap_or_default());
        put("left", was.left.as_deref().unwrap_or_default(), left.unwrap_or_default());
        self.terms(row, known, out)
    }

    fn terms(&self, row: &[String], known: Option<&Staff>, out: &mut Line) -> Out<()> {
        let base = self.book.code("base").map_or(0, |i| i.id);
        let had = known.and_then(|p| self.book.terms_at(p.id, self.since));
        let was = had.cloned().unwrap_or_default();
        let (mut amounts, mut given) = (Map::new(), false);
        for i in self.book.items.iter().filter(|i| i.active && i.in_terms()) {
            let mut won = self.won(row, &i.id.to_string()).transpose()?;
            if i.id == base && self.yearly && let Some(year) = self.won(row, YEARLY).transpose()? {
                // Up to a whole won, as all pay is.
                won = Some((year + 11) / 12);
            }
            let Some(won) = won else { continue };
            if won > book::MOST {
                return Err(user("bad.amount"));
            }
            given |= won != 0;
            let from = had.map(|t| t.amount(i.id));
            if from.unwrap_or(0) != won {
                out.changes.push(json!({ "name": i.shown(self.say), "from": from.map_or(String::new(), |n| self.say.won(n)), "to": self.say.won(won) }));
                amounts.insert(i.id.to_string(), json!(won));
            }
        }
        // A family without any pay makes no terms: the person would seem to be paid nothing.
        let mut change = Map::new();
        for (k, from) in [("family", was.family), ("kids", was.kids), ("infants", was.infants)] {
            let cell = self.cell(row, k);
            if cell.is_empty() || (had.is_none() && !given) {
                continue;
            }
            let digits = cell.trim_end_matches(['명', '名', '人']).trim();
            let n: i64 = digits.parse().ok().filter(|n| (0..=30).contains(n)).ok_or_else(|| user("bad.family"))?;
            if n != from {
                let head = HEADS.iter().find(|h| h.0 == k).map_or("", |h| h.1);
                out.changes.push(json!({ "name": self.say.t(head, &[]), "from": if had.is_some() { from.to_string() } else { String::new() }, "to": n.to_string() }));
                change.insert(k.into(), json!(n));
            }
        }
        if !amounts.is_empty() {
            change.insert("amounts".into(), Value::Object(amounts));
        }
        if change.is_empty() {
            return Ok(());
        }
        let mut now: Terms = was;
        now.change(&Value::Object(change.clone()), &self.book.items)?;
        change.insert("since".into(), json!(self.since));
        out.terms = change;
        Ok(())
    }

    fn line(&self, at: usize, row: &[String]) -> Line {
        let mut out = Line { at, name: clip(self.cell(row, "name"), 40), staff: None, state: "same", fix: None, changes: vec![], save: Map::new(), terms: Map::new() };
        match self.fill(row, &mut out) {
            Err(Fault(_, key)) => {
                out.state = "fix";
                out.fix = Some(self.say.t(&key, &[]));
            }
            Ok(()) if out.staff.is_none() => out.state = "new",
            Ok(()) if !out.save.is_empty() || !out.terms.is_empty() => out.state = "change",
            Ok(()) => {}
        }
        if out.name.is_empty() && let Some(p) = out.staff.and_then(|id| self.book.person(id)) {
            out.name = p.name.clone();
        }
        out
    }

    fn lines(&self) -> Vec<Line> {
        let mut out: Vec<Line> = vec![];
        let used = |row: &[String]| self.uses.iter().zip(row).any(|(u, c)| !u.is_empty() && !c.is_empty());
        for (n, row) in self.table.rows.iter().enumerate().filter(|(_, r)| used(r) && !table::is_sum(self.cell(r, "name"))) {
            let mut l = self.line(n + 1, row);
            let text = |l: &Line, k: &str| l.save.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
            // The same person twice. Without a number two new people of one name and first day are one.
            let twice = |x: &&Line| {
                let number = !text(&l, "number").is_empty() && text(x, "number") == text(&l, "number");
                let new = l.staff.is_none() && x.staff.is_none() && squeeze(&x.name) == squeeze(&l.name) && text(x, "joined") == text(&l, "joined") && (text(x, "number").is_empty() || text(&l, "number").is_empty());
                number || new || (l.staff.is_some() && x.staff == l.staff)
            };
            if l.state != "fix" && let Some(first) = out.iter().filter(|x| x.state != "fix").find(twice) {
                l.fix = Some(self.say.t("roster_fix.twice", &[("n", first.at.to_string())]));
                l.state = "fix";
            }
            out.push(l);
        }
        out
    }
}

fn reading(c: &Connection, book: &Book, v: &Value, say: &Say) -> Out<Read> {
    let (text, forced) = table::given(v, &say.lang)?;
    let known = |heads: &[String]| {
        let uses = uses_of(heads, book, say);
        if uses.iter().any(|u| u == "name") { uses.iter().filter(|u| !u.is_empty()).count() } else { 0 }
    };
    // Several columns under unknown headers: a person can say what they are.
    let columns = text.lines().find(|l| !l.trim().is_empty()).is_some_and(|l| l.contains('\t'));
    let t = table::split(&text, forced || columns, known)?.ok_or_else(|| user("bad.not_table"))?;
    let mut uses = uses_of(&t.heads, book, say);
    uses.iter_mut().zip(&t.private).filter(|(_, p)| **p).for_each(|(u, _)| u.clear());
    t.choose(&mut uses, &v["as"], &choices(book), |_| false);
    let since = if s(v, "since").is_empty() { ledger::work_month(c)? } else { s(v, "since") };
    if day::first(&since).is_none() {
        return Err(user("bad.since"));
    }
    let yearly = v["yearly"] == true && uses.iter().any(|u| u == YEARLY);
    let lines = if uses.iter().any(|u| u == "name") { Reader { book, say, table: &t, uses: &uses, since: &since, yearly }.lines() } else { vec![] };
    Ok(Read { table: t, uses, since, yearly, lines })
}

pub fn read(c: &Connection, book: &Book, v: &Value, say: &Say) -> Rpc {
    let r = reading(c, book, v, say)?;
    let count = |state: &str| r.lines.iter().filter(|l| l.state == state).count();
    let of_terms = |u: &String| u.parse::<i64>().is_ok() || ["family", "infants", "kids"].contains(&u.as_str());
    Ok(json!({
        "columns": r.table.columns(&r.uses), "choices": choices(book), "unread": r.table.unread(&r.uses), "since": r.since, "money": r.yearly || r.uses.iter().any(of_terms),
        "yearly": r.yearly, "has_yearly": r.uses.iter().any(|u| u == YEARLY),
        "rows": r.lines.iter().map(|l| json!({ "line": l.at, "state": l.state, "name": l.name, "staff": l.staff, "fix": l.fix, "changes": l.changes })).collect::<Vec<_>>(),
        "counts": { "new": count("new"), "change": count("change"), "same": count("same"), "fix": count("fix") },
    }))
}

/// Saves every line that is new or changes something. Lines to correct are left out.
pub fn apply(c: &Connection, v: &Value, say: &Say) -> Rpc {
    let r = reading(c, &Book::load(c)?, v, say)?;
    let (mut added, mut changed) = (0, 0);
    for l in r.lines.into_iter().filter(|l| ["new", "change"].contains(&l.state)) {
        let mut save = l.save;
        if let Some(id) = l.staff {
            save.insert("id".into(), json!(id));
            changed += 1;
        } else {
            added += 1;
        }
        if !l.terms.is_empty() {
            save.insert("terms".into(), Value::Object(l.terms));
        }
        book::save_staff(c, &Value::Object(save), false)?;
    }
    if added + changed == 0 {
        return Err(user("error.roster_nothing"));
    }
    db::bump(c)?;
    Ok(json!({ "added": added, "changed": changed }))
}
