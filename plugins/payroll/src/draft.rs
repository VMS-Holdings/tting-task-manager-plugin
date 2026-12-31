//! What was read and waits to be checked. It is kept as it was read and judged again each time it is looked at, so it always
//! fits what the ledger holds by then.
use crate::book::{Book, Staff, clip, squeeze};
use crate::calc::{self, Entries, Rec, Sheet};
use crate::item::{Item, Kind};
use crate::ledger::{self, Ledger, check_value};
use crate::rpc::{Fault, Out, Rpc, s, user};
use crate::say::{Say, hundredths, wire};
use crate::table::{self, Table, key};
use crate::{day, db, hours};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const QUOTE: usize = 500;
/// Quotes kept with one cell.
const QUOTES: usize = 31;
/// A longer text is not given back to the screen each time.
pub const LETTERS: usize = 4000;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Row {
    pub id: String,
    /// The name as it was written.
    pub said: String,
    pub staff: Option<i64>,
    pub item: Option<i64>,
    /// Hundredths, of won too.
    pub value: Option<i64>,
    pub add: bool,
    /// What the person chose. None: what its state says.
    pub on: Option<bool>,
    pub quotes: Vec<String>,
    /// The number of the person and the name do not go together.
    pub ask_who: bool,
    /// The value is not in the quote.
    pub ask_value: bool,
    /// The id of the person in the attendance plugin. A name alone does not say who that is.
    pub theirs: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Draft {
    /// Of one reading.
    pub key: String,
    /// `model`, `table` or `attendance`.
    pub by: String,
    pub text: String,
    /// Left out because their quotes are not in the text.
    pub dropped: usize,
    pub table: Option<Table>,
    /// What each column of the table is read as.
    pub uses: Vec<String>,
    /// What the attendance plugin tells besides the rows.
    pub notes: Value,
    pub rows: Vec<Row>,
}

impl Draft {
    fn of(v: &Value) -> Option<Self> {
        serde_json::from_value(v.clone()).ok().filter(|_| v.is_object())
    }

    /// Puts rows about one person and item together and numbers them.
    pub fn new(by: &str, text: &str, rows: Vec<Row>) -> Self {
        let mut d = Draft { key: day::batch(), by: by.into(), text: text.into(), ..Draft::default() };
        let mut at: BTreeMap<_, usize> = BTreeMap::new();
        for r in rows {
            let sure = r.item.is_some() && !r.ask_who && !r.ask_value;
            let cell = (r.staff, if r.staff.is_none() { squeeze(&r.said) } else { String::new() }, r.item, r.value.is_some());
            if let Some(n) = at.get(&cell).filter(|_| sure) {
                let x = &mut d.rows[*n];
                x.value = x.value.zip(r.value).map(|(a, b)| a + b);
                x.quotes.extend(r.quotes);
                let mut seen = BTreeSet::new();
                x.quotes.retain(|q| seen.insert(q.clone()));
                continue;
            }
            if sure {
                at.insert(cell, d.rows.len());
            }
            d.rows.push(Row { id: format!("r{}", d.rows.len() + 1), ..r });
        }
        d
    }
}

pub fn quote(text: &str) -> String {
    text.trim().chars().take(QUOTE).collect()
}

// ---------- names ----------

/// After a name.
const TITLES: &str = "님 씨 군 양 대표 대표이사 사장 부사장 전무 상무 이사 본부장 실장 센터장 부장 차장 과장 대리 주임 계장 사원 인턴 팀장 파트장 그룹장 선임 책임 수석 연구원 매니저 점장 반장 기사 선생 \
    さん 様 さま 氏 君 くん ちゃん 社長 部長 次長 課長 係長 主任 店長 先生 女士 小姐 经理 主管 总监 组长 老师 师傅 同学";
/// Before a name.
const BEFORE: &str = "mr mrs ms miss mx dr prof sr sra srta don dona m mme mlle monsieur madame mademoiselle senhor senhora senor senora";

/// People to find by what they are called in a text.
pub struct Names<'a> {
    people: Vec<(String, &'a Staff)>,
    /// The longest first.
    titles: Vec<String>,
    /// Departments and titles of the company: said before a name too.
    around: BTreeSet<String>,
}

impl<'a> Names<'a> {
    pub fn new(among: impl Iterator<Item = &'a Staff>, book: &Book) -> Self {
        let around: BTreeSet<String> = book.staff.iter().flat_map(|p| [squeeze(&p.dept), squeeze(&p.title)]).filter(|w| !w.is_empty()).collect();
        let own = book.staff.iter().map(|p| squeeze(&p.title)).filter(|t| !t.is_empty());
        let mut titles: Vec<String> = TITLES.split_whitespace().map(String::from).chain(own.collect::<BTreeSet<_>>()).collect();
        titles.sort_by_key(|t| std::cmp::Reverse(t.chars().count()));
        Names { people: among.map(|p| (squeeze(&p.name), p)).collect(), titles, around }
    }

    pub fn here(book: &'a Book, l: &'a Ledger) -> Self {
        Self::new(calc::members(book, &l.month, &l.left_out), book)
    }

    pub fn person(&self, id: i64) -> Option<&'a Staff> {
        self.people.iter().find(|(_, p)| p.id == id).map(|(_, p)| *p)
    }

    /// The name as it was written, then without what is around it: brackets, a department, titles.
    fn called(&self, said: &str) -> Vec<String> {
        let said = said.trim().trim_start_matches('@');
        let bare = said.split(['(', '（', '[', '/', ':', '：']).next().unwrap_or_default();
        let mut words: Vec<&str> = bare.split_whitespace().collect();
        while words.len() > 1 && (table::has(BEFORE, &key(words[0])) || self.around.contains(&squeeze(words[0]))) {
            words.remove(0);
        }
        let mut name = squeeze(&words.concat());
        let mut out = vec![squeeze(said), squeeze(bare), name.clone()];
        while let Some(rest) = self.titles.iter().find_map(|t| name.strip_suffix(t.as_str())).filter(|r| !r.is_empty()) {
            name = rest.to_string();
            out.push(name.clone());
        }
        out.retain(|n| !n.is_empty());
        out.dedup();
        out
    }

    /// Everyone with the name.
    pub fn named(&self, said: &str) -> Vec<&'a Staff> {
        let find = |name: &String| -> Vec<&'a Staff> { self.people.iter().filter(|(n, _)| n == name).map(|(_, p)| *p).collect() };
        self.called(said).iter().map(find).find(|found| !found.is_empty()).unwrap_or_default()
    }

    /// Everyone whose name has it as a part: a given name or a family name.
    pub fn partly(&self, said: &str) -> Vec<&'a Staff> {
        let Some(short) = self.called(said).pop() else { return vec![] };
        // Scripts without spaces between the parts of a name.
        let joined = short.chars().count() > 1 && short.chars().all(|c| c > '\u{2e80}');
        let fits = |(name, p): &&(String, &Staff)| (joined && (name.starts_with(&short) || name.ends_with(&short))) || p.name.split_whitespace().any(|w| squeeze(w) == short);
        self.people.iter().filter(fits).map(|(_, p)| *p).collect()
    }
}

// ---------- judging ----------

/// A locale key with its values.
type Fix = (String, Vec<(&'static str, String)>);

struct Judged<'a> {
    row: &'a Row,
    staff: Option<i64>,
    item: Option<&'a Item>,
    candidates: Vec<i64>,
    /// As the ledger keeps it: hundredths, or won.
    was: i64,
    value: i64,
    state: &'static str,
    fix: Option<Fix>,
    on: bool,
}

/// Who the row is about, and what is wrong with that.
fn who(r: &Row, here: &Names, all: &Names) -> (Option<i64>, Vec<i64>, Option<Fix>) {
    let fix = |k: &str| Some((format!("fix.{k}"), vec![]));
    let ids = |of: Vec<&Staff>| of.iter().map(|p| p.id).collect::<Vec<_>>();
    if let Some(p) = r.staff.and_then(|id| all.person(id)) {
        if here.person(p.id).is_none() {
            return (Some(p.id), vec![], fix("not_here"));
        }
        if !r.ask_who {
            return (Some(p.id), vec![], None);
        }
        let mut some = ids(here.named(&r.said));
        some.retain(|id| *id != p.id);
        some.insert(0, p.id);
        return (Some(p.id), some, fix("sure_who"));
    }
    let found = here.named(&r.said);
    match found[..] {
        [p] if !r.theirs.is_empty() => (Some(p.id), vec![p.id], fix("sure_who")),
        [p] => (Some(p.id), vec![], None),
        [] => match all.named(&r.said)[..] {
            [p] => (Some(p.id), vec![], fix("not_here")),
            _ => (None, ids(here.partly(&r.said)), fix("who")),
        },
        _ => (None, ids(found.clone()), Some(("fix.many".into(), vec![("n", found.len().to_string())]))),
    }
}

/// Who a row is about, who it may be, and what there is to ask.
type Found = (Option<i64>, Vec<i64>, Option<Fix>);

fn judge<'a>(d: &'a Draft, book: &'a Book, l: &Ledger, e: &Entries) -> Vec<Judged<'a>> {
    let (here, all) = (Names::here(book, l), Names::new(book.staff.iter(), book));
    // A table has several rows for each name.
    let mut known: BTreeMap<_, Found> = BTreeMap::new();
    let one = |row: &'a Row| {
        let (staff, candidates, mut fix) = known.entry((&row.said, &row.theirs, row.staff, row.ask_who)).or_insert_with(|| who(row, &here, &all)).clone();
        let item = row.item.and_then(|id| book.item(id)).filter(|i| i.active && i.kind.entered());
        let was = staff.zip(item).and_then(|(p, i)| e.records.get(&(p, i.id))).map_or(0, |r| r.value);
        let mut value = 0;
        let mut also = |f: Fix| fix = fix.take().or(Some(f));
        match (item, row.value) {
            (None, _) => also(("fix.item".into(), vec![])),
            (Some(i), None) => also((format!("fix.{}", i.kind.name()), vec![])),
            (Some(i), Some(n)) => match check_value(i.kind, i.pay, &wire(n)) {
                Err(Fault(_, bad)) => also((bad, vec![])),
                Ok(n) => {
                    value = n.unwrap_or(0);
                    let after = value + if row.add { was } else { 0 };
                    if let Err(Fault(_, bad)) = check_value(i.kind, i.pay, &shown(i, after)) {
                        also((bad, vec![]));
                    } else if row.ask_value {
                        also(("fix.sure_value".into(), vec![]));
                    }
                }
            },
        }
        let same = if row.add { value == 0 } else { value == was };
        let state = if fix.is_some() { "fix" } else if same { "same" } else if was == 0 { "new" } else { "change" };
        let on = match state {
            "new" => row.on.unwrap_or(true),
            "change" => row.on == Some(true),
            _ => false,
        };
        Judged { row, staff, item, candidates, was, value, state, fix, on }
    };
    d.rows.iter().map(one).collect()
}

/// A value of the ledger as it goes to the screen.
fn shown(i: &Item, n: i64) -> Value {
    if i.kind == Kind::Once { json!(n) } else { wire(n) }
}

/// The cells as they would be with the rows that are on. Rows about one cell are added up; without one that replaces the
/// value, they are added to it.
fn after(rows: &[Judged], e: &Entries) -> Out<BTreeMap<(i64, i64), Option<Rec>>> {
    let mut by: BTreeMap<(i64, i64), Vec<&Judged>> = BTreeMap::new();
    for j in rows.iter().filter(|j| j.on) {
        if let (Some(p), Some(i)) = (j.staff, j.item) {
            by.entry((p, i.id)).or_default().push(j);
        }
    }
    let cell = |(at, js): ((i64, i64), Vec<&Judged>)| {
        let old = e.records.get(&at).filter(|_| js.iter().all(|j| j.row.add));
        let sum = old.map_or(0, |r| r.value) + js.iter().map(|j| j.value).sum::<i64>();
        let i = js.iter().find_map(|j| j.item).ok_or_else(|| user("error.no_item"))?;
        let mut quotes: Vec<String> = old.map(|r| r.quotes.clone()).unwrap_or_default();
        quotes.extend(js.iter().flat_map(|j| j.row.quotes.clone()));
        quotes.truncate(QUOTES);
        Ok((at, check_value(i.kind, i.pay, &shown(i, sum))?.map(|value| Rec { value, quotes })))
    };
    by.into_iter().map(cell).collect()
}

fn with(e: &Entries, cells: &BTreeMap<(i64, i64), Option<Rec>>) -> Entries {
    let mut e = e.clone();
    for (at, rec) in cells {
        match rec {
            Some(r) => drop(e.records.insert(*at, r.clone())),
            None => drop(e.records.remove(at)),
        }
    }
    e
}

/// How much the amount of the item changes with this row alone.
fn gain(j: &Judged, book: &Book, l: &Ledger, e: &Entries, sheet: &Sheet) -> Option<i64> {
    let (p, i) = (j.staff?, j.item?);
    let value = j.value + if j.row.add { j.was } else { 0 };
    let line = sheet.line(p)?;
    // Only this person's entries: a ledger of hundreds is judged each time the screen is drawn.
    let mut own = Entries::default();
    own.records.extend(e.records.range((p, i64::MIN)..=(p, i64::MAX)).map(|(k, r)| (*k, r.clone())));
    own.amounts.extend(e.amounts.range((p, i64::MIN)..=(p, i64::MAX)).map(|(k, r)| (*k, r.clone())));
    own.records.insert((p, i.id), Rec { value, quotes: vec![] });
    let now = calc::line(book, &l.month, &l.pay_day, &line.staff, line.terms.as_ref(), &own);
    let of = |x: &calc::Line| x.cell(i.id).map_or(0, |c| c.amount);
    Some(of(&now) - of(line))
}

fn choices(book: &Book) -> Vec<String> {
    ["".into(), "name".into()].into_iter().chain(book.items.iter().filter(|i| i.active && i.kind.entered()).map(|i| i.id.to_string())).collect()
}

pub fn view(book: &Book, l: &Ledger, e: &Entries, sheet: &Sheet, say: &Say) -> Value {
    let Some(d) = Draft::of(&l.draft).filter(|_| !l.closed()) else { return Value::Null };
    let rows = judge(&d, book, l, e);
    let count = |state: &str| rows.iter().filter(|j| j.state == state).count();
    let to = after(&rows, e).map_or(sheet.totals().net, |cells| if cells.is_empty() { sheet.totals().net } else { ledger::sheet_with(book, l, &with(e, &cells)).totals().net });
    let columns = d.table.as_ref().map(|t| t.columns(&d.uses));
    let row = |j: &Judged| {
        let r = j.row;
        json!({
            "id": r.id, "said": r.said, "staff": j.staff, "item": j.item.map(|i| i.id), "value": r.value.map(wire), "was": j.item.filter(|_| j.was != 0).map(|i| shown(i, j.was)),
            "how": if r.add { "add" } else { "set" }, "on": j.on, "state": j.state, "fix": j.fix.as_ref().map(|(k, vars)| say.t(k, vars)),
            "gain": if j.fix.is_none() { gain(j, book, l, e, sheet) } else { None }, "candidates": j.candidates, "quotes": r.quotes,
        })
    };
    json!({
        "key": d.key, "by": d.by, "text": d.text, "notes": d.notes, "dropped": d.dropped, "unread": d.table.as_ref().map(|t| t.unread(&d.uses)).unwrap_or_default(), "nothing": d.rows.is_empty() && ready(&d.uses, d.table.is_some()),
        "choices": columns.is_some().then(|| choices(book)), "columns": columns, "to": to,
        "counts": { "on": rows.iter().filter(|j| j.on).count(), "new": count("new"), "change": count("change"), "same": count("same"), "fix": count("fix") },
        "rows": rows.iter().map(row).collect::<Vec<_>>(),
    })
}

/// Nobody has to say what the columns are.
fn ready(uses: &[String], table: bool) -> bool {
    !table || (uses.iter().any(|u| u == "name") && uses.iter().any(|u| !u.is_empty() && u != "name"))
}

pub fn applied(l: &Ledger) -> Value {
    if l.undo.is_null() { Value::Null } else { json!({ "n": l.undo["n"], "from": l.undo["from"], "to": l.undo["to"] }) }
}

// ---------- from a table ----------

/// Words in a header, by the item they mean. The first that fits is taken.
const ITEMS: [(&str, &str); 7] = [
    ("holiday_over", "휴일초과 휴일연장 휴일8시간초과 休日残業 holidayover"),
    ("night", "야간 심야 深夜 夜勤 夜班 night nocturn nuit noturn"),
    ("overtime", "연장 야근 초과근무 잔업 残業 時間外 加班 overtime horasextra heuressup"),
    ("holiday", "휴일 특근 주말근무 休日 节假日 周末 holiday weekend festivo ferie feriado"),
    ("leave", "연차수당 年休手当 unusedleave"),
    ("bonus", "상여 포상 보너스 성과급 賞与 ボーナス 奖金 bonus bono prime"),
    ("other", "그밖의공제 기타공제 その他の控除 其他扣款 otherdeduction"),
];

/// The item of a header: its name, or a word in it. A column of money is no column of hours.
pub fn item_of<'a>(head: &str, book: &'a Book, say: &Say) -> Option<&'a Item> {
    let k = key(head);
    let money = ["(원)", "(₩)", "금액", "金額", "金额", "amount"].iter().any(|w| squeeze(head).contains(w));
    let active = || book.items.iter().filter(|i| i.active && i.kind.entered() && !(money && i.kind != Kind::Once));
    let word = |(code, words): &(&'static str, &str)| words.split_whitespace().any(|w| k.contains(w)).then_some(*code);
    // `휴일근로 8시간 초과`
    let over = k.contains("휴일") && k.contains("초과");
    let code = if over { Some("holiday_over") } else { ITEMS.iter().find_map(word) };
    active().find(|i| !k.is_empty() && key(&i.shown(say)) == k).or_else(|| active().find(|i| Some(i.code.as_str()) == code))
}

/// What the columns are read as. Each is taken once; a person can say more.
fn uses_of(heads: &[String], book: &Book, say: &Say) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for h in heads {
        let k = key(h);
        let name = table::has(table::NAME, &k) || (!k.is_empty() && k == key(&say.t("common.name", &[])));
        let found = if name { Some("name".to_string()) } else { item_of(h, book, say).map(|i| i.id.to_string()) };
        out.push(found.filter(|u| !out.contains(u)).unwrap_or_default());
    }
    out
}

fn rows_of(t: &Table, uses: &[String], book: &Book, l: &Ledger, e: &Entries, say: &Say) -> Vec<Row> {
    let Some(at) = uses.iter().position(|u| u == "name") else { return vec![] };
    let here = Names::here(book, l);
    let items: Vec<(usize, &Item)> = uses.iter().enumerate().filter_map(|(n, u)| Some((n, book.item(u.parse().ok()?)?))).collect();
    // A file without headers: its first line is about a person too.
    let first = Some(&t.heads).filter(|h| !here.named(&h[at]).is_empty());
    let mut out = vec![];
    for line in first.into_iter().chain(&t.rows) {
        let said = clip(&line[at], 40);
        if said.is_empty() || table::is_sum(&said) {
            continue;
        }
        let staff = if let [p] = here.named(&said)[..] { Some(p.id) } else { None };
        for (n, i) in &items {
            let cell = line[*n].trim();
            if ["", "-", "–", "—"].contains(&cell) {
                continue;
            }
            let value = table::read_value(cell, i.kind);
            // Sheets write 0 where there is nothing.
            if value == Some(0) && !staff.is_some_and(|p| e.records.contains_key(&(p, i.id))) {
                continue;
            }
            let head = if first.is_some() { i.shown(say) } else { t.heads[*n].clone() };
            out.push(Row { said: said.clone(), staff, item: Some(i.id), value, quotes: vec![quote(&format!("{said} {head} {cell}"))], ..Row::default() });
        }
    }
    out
}

/// None: the text is not a table. `forced`: it is one, and a person can say what its columns are.
pub fn from_table(text: &str, forced: bool, book: &Book, l: &Ledger, e: &Entries, say: &Say) -> Out<Option<Draft>> {
    let known = |heads: &[String]| {
        let uses = uses_of(heads, book, say);
        if ready(&uses, true) { uses.iter().filter(|u| !u.is_empty()).count() } else { 0 }
    };
    let Some(t) = table::split(text, forced, known)? else { return Ok(None) };
    let mut uses = uses_of(&t.heads, book, say);
    uses.iter_mut().zip(&t.private).filter(|(_, p)| **p).for_each(|(u, _)| u.clear());
    let rows = rows_of(&t, &uses, book, l, e, say);
    // A phone number is not kept in the text either.
    let text = if text.chars().count() > LETTERS || t.private.contains(&true) { "" } else { text };
    Ok(Some(Draft { table: Some(t), uses, ..Draft::new("table", text, rows) }))
}

// ---------- changes ----------

pub fn keep(c: &Connection, month: &str, d: &Draft) -> Out<()> {
    ledger::keep(c, month, "draft", &json!(d))
}

fn there(c: &Connection, month: &str) -> Out<(Ledger, Draft)> {
    let l = ledger::open(c, month)?;
    let d = Draft::of(&l.draft).ok_or_else(|| user("error.no_draft"))?;
    Ok((l, d))
}

/// The table the screen shows, named by its `key`: another may have taken its place, with rows of the same ids.
fn shown_there(c: &Connection, v: &Value) -> Out<(Ledger, Draft)> {
    let (l, d) = there(c, &s(v, "month"))?;
    if v["key"].as_str().is_some_and(|k| k != d.key) { Err(user("error.draft_other")) } else { Ok((l, d)) }
}

/// Saying the same person or value again also answers the question about it.
pub fn row(c: &Connection, v: &Value) -> Rpc {
    let month = s(v, "month");
    let (l, mut d) = shown_there(c, v)?;
    let book = Book::load(c)?;
    let id = s(v, "id");
    let r = d.rows.iter_mut().find(|r| r.id == id).ok_or_else(|| user("error.no_row"))?;
    if let Some(x) = v.get("staff") {
        r.staff = x.as_i64();
        let (said, theirs) = (r.said.clone(), r.theirs.clone());
        if r.staff.is_some_and(|id| Names::here(&book, &l).person(id).is_none()) {
            return Err(user("error.not_in_ledger"));
        }
        r.ask_who = false;
        if let Some(staff) = r.staff.filter(|_| !theirs.is_empty()) {
            hours::matched(c, &theirs, &said, staff)?;
            for x in d.rows.iter_mut().filter(|x| !x.theirs.is_empty()) {
                if x.theirs == theirs {
                    x.staff = Some(staff);
                } else if x.staff == Some(staff) {
                    x.staff = None;
                }
            }
        }
    }
    let r = d.rows.iter_mut().find(|r| r.id == id).ok_or_else(|| user("error.no_row"))?;
    if let Some(x) = v.get("item") {
        r.item = x.as_i64();
        if r.item.is_some_and(|id| !book.item(id).is_some_and(|i| i.active && i.kind.entered())) {
            return Err(user("error.no_item"));
        }
    }
    if let Some(x) = v.get("value") {
        let kind = r.item.and_then(|id| book.item(id)).map_or(Kind::Hours, |i| i.kind);
        let read = || hundredths(x).or_else(|| table::read_value(x.as_str()?, kind)).ok_or_else(|| user("bad.number_only"));
        r.value = if x.is_null() || x == "" { None } else { Some(read()?) };
        if let (Some(i), Some(n)) = (r.item.and_then(|id| book.item(id)), r.value) {
            check_value(i.kind, i.pay, &wire(n))?;
        }
        r.ask_value = false;
    }
    if let Some(how) = v["how"].as_str() {
        r.add = how == "add";
    }
    if let Some(on) = v["on"].as_bool() {
        r.on = Some(on);
        let j = judge(&d, &book, &l, &ledger::entries(c, &month)?);
        if on && j.iter().any(|j| j.row.id == id && j.state == "fix") {
            return Err(user("error.fix_first"));
        }
    }
    keep(c, &month, &d)?;
    Ok(json!({ "ok": true }))
}

/// Reads the table again with other columns. What was corrected in the rows until now goes, and the same ids are other rows, so it
/// gets a key of its own.
pub fn columns(c: &Connection, v: &Value, say: &Say) -> Rpc {
    let month = s(v, "month");
    let (l, mut d) = shown_there(c, v)?;
    let book = Book::load(c)?;
    let t = d.table.take().ok_or_else(|| user("error.no_draft"))?;
    t.choose(&mut d.uses, &v["as"], &choices(&book), |u| u != "name");
    let rows = rows_of(&t, &d.uses, &book, &l, &ledger::entries(c, &month)?, say);
    let now = Draft { table: Some(t), uses: d.uses, ..Draft::new("table", &d.text, rows) };
    keep(c, &month, &now)?;
    Ok(json!({ "key": now.key }))
}

/// Cells by person and item, each with the value it has and the one it would get.
type Moves = Vec<((i64, i64), Option<i64>, Option<i64>)>;

/// The key of the table that waits, and how many rows it has.
pub fn left(c: &Connection, month: &str) -> Out<(String, usize)> {
    let d = there(c, month)?.1;
    Ok((d.key, d.rows.len()))
}

/// What `apply` would do, and how many rows would go on waiting.
pub fn waiting(c: &Connection, month: &str) -> Out<(Moves, usize)> {
    let (l, d) = there(c, month)?;
    let (book, e) = (Book::load(c)?, ledger::entries(c, month)?);
    let rows = judge(&d, &book, &l, &e);
    let cells = after(&rows, &e)?;
    if cells.is_empty() {
        return Err(user("error.nothing_on"));
    }
    let moves = cells.into_iter().map(|(at, rec)| (at, e.records.get(&at).map(|r| r.value), rec.map(|r| r.value)));
    Ok((moves.collect(), rows.iter().filter(|j| !j.on && j.state != "same").count()))
}

pub fn apply(c: &Connection, v: &Value) -> Rpc {
    let month = s(v, "month");
    let (l, d) = shown_there(c, v)?;
    let (book, e) = (Book::load(c)?, ledger::entries(c, &month)?);
    let rows = judge(&d, &book, &l, &e);
    let cells = after(&rows, &e)?;
    if cells.is_empty() {
        return Err(user("error.nothing_on"));
    }
    for ((staff, item), rec) in &cells {
        ledger::put_record(c, &month, *staff, *item, rec.as_ref().map(|r| r.value), rec.as_ref().map_or(&[], |r| &r.quotes))?;
    }
    let net = |e: &Entries| ledger::sheet_with(&book, &l, e).totals().net;
    let (n, from, to) = (rows.iter().filter(|j| j.on).count(), net(&e), net(&with(&e, &cells)));
    let changed: Vec<Value> = cells.iter().map(|((p, i), rec)| json!({ "staff": p, "item": i, "was": e.records.get(&(*p, *i)), "is": rec })).collect();
    ledger::keep(c, &month, "undo", &json!({ "n": n, "from": from, "to": to, "cells": changed, "draft": d }))?;
    // A row that says what is there already has nothing left to say.
    let left: Vec<Row> = rows.iter().filter(|j| !j.on && j.state != "same").map(|j| j.row.clone()).collect();
    if left.is_empty() { ledger::keep(c, &month, "draft", &Value::Null)? } else { keep(c, &month, &Draft { rows: left, ..d.clone() })? }
    Ok(json!({ "n": n, "from": from, "to": to }))
}

pub fn clear(c: &Connection, v: &Value) -> Rpc {
    let month = s(v, "month");
    if !ledger::open(c, &month)?.draft.is_null() {
        shown_there(c, v)?;
    }
    ledger::keep(c, &month, "draft", &Value::Null)?;
    Ok(json!({ "ok": true }))
}

/// A cell by person and item, with what it held before.
type Held = ((i64, i64), Option<Rec>);

/// The cells that are still as they were applied, each with what it held before, and how many are not.
fn applied_still(c: &Connection, l: &Ledger) -> Out<(Vec<Held>, usize)> {
    if l.undo.is_null() {
        return Err(user("error.no_undo"));
    }
    let now = ledger::entries(c, &l.month)?.records;
    let (mut still, mut kept) = (vec![], 0);
    for x in l.undo["cells"].as_array().into_iter().flatten() {
        let rec = |k: &str| serde_json::from_value::<Option<Rec>>(x[k].clone()).ok().flatten();
        let at = (x["staff"].as_i64().unwrap_or(0), x["item"].as_i64().unwrap_or(0));
        // Who was deleted since has no cell to keep.
        if db::count(c, "SELECT count(*) FROM staff WHERE id = ?1", [at.0])? == 0 {
            continue;
        }
        if now.get(&at) == rec("is").as_ref() { still.push((at, rec("was"))) } else { kept += 1 }
    }
    Ok((still, kept))
}

/// What `undo` would do, and how many cells were changed since and stay.
pub fn entered(c: &Connection, month: &str) -> Out<(Moves, usize)> {
    let (still, kept) = applied_still(c, &ledger::open(c, month)?)?;
    let now = ledger::entries(c, month)?.records;
    Ok((still.into_iter().map(|(at, was)| (at, now.get(&at).map(|r| r.value), was.map(|r| r.value))).collect(), kept))
}

/// Takes back the cells that are still as they were applied, and puts the rows back to be checked.
pub fn undo(c: &Connection, month: &str) -> Rpc {
    let l = ledger::open(c, month)?;
    let (still, kept) = applied_still(c, &l)?;
    for (at, was) in &still {
        ledger::put_record(c, month, at.0, at.1, was.as_ref().map(|r| r.value), was.as_ref().map_or(&[], |r| &r.quotes))?;
    }
    if let Some(old) = Draft::of(&l.undo["draft"]) {
        match Draft::of(&l.draft) {
            None => keep(c, month, &old)?,
            Some(d) if d.key == old.key => {
                let rows = old.rows.iter().map(|r| d.rows.iter().find(|x| x.id == r.id).unwrap_or(r).clone()).collect();
                keep(c, month, &Draft { rows, ..d })?;
            }
            // Something else was read since.
            Some(_) => {}
        }
    }
    ledger::keep(c, month, "undo", &Value::Null)?;
    Ok(json!({ "n": still.len(), "kept": kept }))
}
