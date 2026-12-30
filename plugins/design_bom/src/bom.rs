//! Bills of materials: every level, quantities along all paths, loops, and rows from a spreadsheet.
use crate::app::{Cx, no};
use crate::history::{self, Mark, Tab, stale};
use crate::items;
use crate::model::{self, Briefs, Exact, Item, id, item, number_arg, qty, qty_text, rows};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::rc::Rc;

pub const MOST_ROWS: usize = 2000;
/// A tree that repeats large assemblies is cut here.
const MOST_SHOWN: usize = 20_000;

// ---------- walking ----------
/// An item with the BOM it has now, with the one of a release, or without any known one.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Node {
    Live(i64),
    Fixed(i64, i64),
    Leaf(i64),
}

impl Node {
    pub fn item(self) -> i64 {
        match self {
            Node::Live(i) | Node::Fixed(i, _) | Node::Leaf(i) => i,
        }
    }
}

type Rows = Rc<Vec<Value>>;

/// Reads the BOM of each node once.
pub struct Walk<'a> {
    cx: &'a Cx<'a>,
    seen: HashMap<Node, Rows>,
}

impl<'a> Walk<'a> {
    pub fn new(cx: &'a Cx<'a>) -> Self {
        Walk { cx, seen: HashMap::new() }
    }

    /// Starts from an item now, or as it was in a row of its history.
    pub fn from(cx: &'a Cx<'a>, item: i64, hist: Option<i64>) -> Out<(Self, Node)> {
        let mut walk = Walk::new(cx);
        if hist.is_none() {
            return Ok((walk, Node::Live(item)));
        }
        let root = Node::Fixed(item, 0);
        walk.seen.insert(root, Rc::new(rows(&history::snap_at(cx, item, hist)?, "bom").to_vec()));
        Ok((walk, root))
    }

    pub fn rows(&mut self, node: Node) -> Out<Rows> {
        if let Some(r) = self.seen.get(&node) {
            return Ok(r.clone());
        }
        let found = Rc::new(match node {
            Node::Live(i) => history::bom_rows(self.cx, i)?,
            Node::Fixed(_, rel) => rows(&history::release_snap(self.cx, rel)?, "bom").to_vec(),
            Node::Leaf(_) => vec![],
        });
        self.seen.insert(node, found.clone());
        Ok(found)
    }
}

/// Where a row leads: a live row follows its item unless it is pinned, a fixed one stays with the release it had.
pub fn child(of: Node, row: &Value) -> Node {
    let item = row["item"].as_i64().unwrap_or(0);
    let rel = if matches!(of, Node::Live(_)) { &row["pin"] } else { &row["rel"] };
    match (of, rel.as_i64()) {
        (_, Some(rel)) => Node::Fixed(item, rel),
        (Node::Live(_), None) => Node::Live(item),
        _ => Node::Leaf(item),
    }
}

fn row_qty(row: &Value) -> Exact {
    Exact::of(row["qty"].as_i64().unwrap_or(0))
}

type Edges<N> = Rc<Vec<(N, Exact)>>;

/// How many of each node go into one `start`: along every path the quantities are multiplied, and the paths are added up.
/// `None` when a number is too large to work out. In the order a reader meets them; a way back to a node above is not followed.
pub fn totals<N: Copy + Eq + Hash>(start: N, mut next: impl FnMut(N) -> Out<Vec<(N, Exact)>>) -> Out<Vec<(N, Option<Exact>)>> {
    let mut edges: HashMap<N, Edges<N>> = HashMap::new();
    let (mut met, mut finished) = (vec![start], vec![]);
    edges.insert(start, Rc::new(next(start)?));
    let mut path: Vec<(N, usize)> = vec![(start, 0)];
    while let Some((node, at)) = path.pop() {
        let Some((to, _)) = edges[&node].get(at).copied() else {
            finished.push(node);
            continue;
        };
        path.push((node, at + 1));
        if let std::collections::hash_map::Entry::Vacant(e) = edges.entry(to) {
            e.insert(Rc::new(next(to)?));
            met.push(to);
            path.push((to, 0));
        }
    }
    let place: HashMap<N, usize> = finished.iter().rev().enumerate().map(|(i, n)| (*n, i)).collect();
    let mut sums: HashMap<N, Option<Exact>> = HashMap::from([(start, Some(Exact::ONE))]);
    for node in finished.iter().rev() {
        let have = sums.get(node).copied().flatten();
        for (to, by) in edges[node].iter().filter(|(to, _)| place[to] > place[node]) {
            let part = have.and_then(|n| n.times(*by));
            let sum = sums.entry(*to).or_insert(Some(Exact::ZERO));
            *sum = sum.zip(part).and_then(|(a, b)| a.plus(b));
        }
    }
    Ok(met.into_iter().map(|n| (n, sums.get(&n).copied().flatten())).collect())
}

// ---------- reading ----------
/// A newer release than the one a row is pinned to.
pub fn newer(pin: Option<i64>, rev: &str, last: &Value) -> Value {
    let ahead = pin.is_some_and(|p| last["rel"].as_i64().is_some_and(|rel| rel > p)) && last["rev"] != rev;
    if ahead { last["rev"].clone() } else { Value::Null }
}

fn tree_row(row: &Value, item: Value, key: i64, level: usize, parent: Option<i64>, has: bool, live: bool) -> Value {
    let pin = row["pin"].as_i64();
    let rev = row["rev"].as_str().unwrap_or_default();
    let newer = if live { newer(pin, rev, &item["last"]) } else { Value::Null };
    json!({ "key": key, "item": item, "qty": row["qty"].as_i64().map(qty_text), "seq": row["seq"], "refs": row["refs"], "note": row["note"], "pin": pin,
        "rev": rev, "newer": newer, "level": level, "parent_key": parent, "has": has })
}

pub fn tree(cx: &Cx, a: &Value) -> Rpc {
    let top = id(a, "id")?;
    item(cx, top)?;
    let (mut walk, root) = Walk::from(cx, top, a["hist"].as_i64())?;
    let briefs = Briefs::new(cx);
    let depth = a["depth"].as_u64().map_or(usize::MAX, |d| d as usize);
    let (mut out, mut used, mut spare) = (vec![], HashSet::new(), -1);
    let mut todo: Vec<(Node, Value, usize, Option<i64>)> = walk.rows(root)?.iter().rev().map(|r| (root, r.clone(), 1, None)).collect();
    while let Some((of, row, level, parent)) = todo.pop() {
        if depth > 1 && out.len() >= MOST_SHOWN {
            return Ok(json!({ "rows": out, "more": true }));
        }
        let node = child(of, &row);
        let below = walk.rows(node)?;
        // A row of an assembly that is in the tree twice needs its own key, or folding one would fold the other.
        let mut key = row["key"].as_i64().unwrap_or(0);
        if !used.insert(key) {
            (key, spare) = (spare, spare - 1);
        }
        let live = matches!(of, Node::Live(_));
        out.push(tree_row(&row, briefs.kept(node.item(), &row), key, level, parent, !below.is_empty(), live));
        if level < depth {
            todo.extend(below.iter().rev().map(|r| (node, r.clone(), level + 1, Some(key))));
        }
    }
    Ok(json!({ "rows": out }))
}

/// Every lowest part once, with how many go into one of the item.
pub fn rollup(cx: &Cx, a: &Value) -> Rpc {
    let top = id(a, "id")?;
    item(cx, top)?;
    let (mut walk, root) = Walk::from(cx, top, a["hist"].as_i64())?;
    let mut then: HashMap<Node, Value> = HashMap::new();
    let mut lowest = HashSet::new();
    let all = totals(root, |node| {
        let found = walk.rows(node)?;
        if found.is_empty() {
            lowest.insert(node);
        }
        Ok(found
            .iter()
            .map(|r| {
                let to = child(node, r);
                then.entry(to).or_insert_with(|| r.clone());
                (to, row_qty(r))
            })
            .collect())
    })?;
    let mut sums: Vec<(i64, Vec<String>, Option<Exact>, Value)> = vec![];
    for (node, n) in all.into_iter().filter(|(node, _)| *node != root && lowest.contains(node)) {
        let row = then.remove(&node).unwrap_or_default();
        let rev = s(&row, "rev");
        match sums.iter_mut().find(|x| x.0 == node.item()) {
            Some(x) => {
                x.2 = x.2.zip(n).and_then(|(a, b)| a.plus(b));
                if !x.1.contains(&rev) {
                    x.1.push(rev);
                }
            }
            None => sums.push((node.item(), vec![rev], n, row)),
        }
    }
    let briefs = Briefs::new(cx);
    let one = |(item, revs, n, row): (i64, Vec<String>, Option<Exact>, Value)| {
        json!({ "item": briefs.kept(item, &row), "rev": revs.join(", "), "qty": n.map(Exact::shown) })
    };
    Ok(json!({ "rows": sums.into_iter().map(one).collect::<Vec<_>>() }))
}

fn parents(cx: &Cx, item: i64) -> Out<Vec<(i64, i64)>> {
    Ok(db::all(cx.c, "SELECT parent, qty FROM bom WHERE child = ?1 ORDER BY parent", [item], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

/// What an item is in: assemblies that hold it themselves, and products with everything on the way added up.
pub fn used(cx: &Cx, a: &Value) -> Rpc {
    let me = id(a, "id")?;
    let briefs = Briefs::new(cx);
    if item(cx, me)?.kind() == "doc" {
        let on = model::ids(cx, "SELECT item FROM links WHERE doc = ?1 ORDER BY item", &[me.into()])?;
        let rows: Vec<Value> = briefs.all(&on)?.into_iter().map(|b| json!({ "item": b, "qty": null, "indirect": false })).collect();
        return Ok(json!({ "rows": rows }));
    }
    let mut direct: HashMap<i64, i64> = HashMap::new();
    for (p, q) in parents(cx, me)? {
        *direct.entry(p).or_default() += q;
    }
    let all = totals(me, |i| Ok(parents(cx, i)?.into_iter().map(|(p, q)| (p, Exact::of(q))).collect()))?;
    let mut out = vec![];
    for (p, n) in all.into_iter().skip(1) {
        let b = briefs.get(p)?;
        let own = direct.get(&p);
        if b["kind"] == "product" {
            out.push(json!({ "item": b, "qty": n.map(Exact::shown), "indirect": own.is_none() }));
        } else if let Some(q) = own {
            out.push(json!({ "item": b, "qty": qty_text(*q), "indirect": false }));
        }
    }
    out.sort_by_key(|r| (r["item"]["kind"] == "product", s(&r["item"], "number")));
    Ok(json!({ "rows": out }))
}

// ---------- loops ----------
fn above(cx: &Cx, item: i64) -> Out<HashSet<i64>> {
    Ok(totals(item, |i| Ok(parents(cx, i)?.into_iter().map(|(p, _)| (p, Exact::ZERO)).collect()))?.into_iter().map(|x| x.0).skip(1).collect())
}

/// Whether `parent` is somewhere inside `start`, also in the version a row is pinned to.
fn holds(cx: &Cx, start: Node, parent: i64) -> Out<bool> {
    let (mut walk, mut seen, mut todo) = (Walk::new(cx), HashSet::from([start]), vec![start]);
    while let Some(node) = todo.pop() {
        if node.item() == parent {
            return Ok(true);
        }
        todo.extend(walk.rows(node)?.iter().map(|r| child(node, r)).filter(|n| seen.insert(*n)));
    }
    Ok(false)
}

pub fn can_add(cx: &Cx, a: &Value) -> Rpc {
    let me = id(a, "id")?;
    let up = above(cx, me)?;
    let mut out = Map::new();
    for i in rows(a, "items").iter().filter_map(Value::as_i64) {
        if i == me || up.contains(&i) {
            out.insert(i.to_string(), json!(if i == me { "self" } else { "loop" }));
        }
    }
    Ok(json!({ "no": out }))
}

#[derive(Default)]
pub struct New {
    pub key: Option<i64>,
    pub item: i64,
    pub qty: i64,
    pub seq: String,
    pub refs: String,
    pub note: String,
    pub pin: Option<i64>,
}

fn new_row(cx: &Cx, r: &Value) -> Out<New> {
    let text = number_arg(&r["qty"], &cx.env.lang);
    if text.is_empty() {
        return Err(user("error.qty_empty"));
    }
    let short = |k: &str| s(r, k).chars().take(500).collect::<String>();
    let seq = if r["seq"].is_number() { r["seq"].to_string() } else { short("seq") };
    Ok(New { key: r["key"].as_i64(), item: id(r, "item")?, qty: qty(&text).ok_or(user("error.qty"))?, seq, refs: short("refs"), note: short("note"), pin: r["pin"].as_i64() })
}

/// Nothing may hold itself, however deep.
fn check_row(cx: &Cx, parent: &Item, row: &New) -> Out<()> {
    if row.item == parent.id {
        return Err(user("error.self"));
    }
    let what = item(cx, row.item)?;
    if what.kind() == "doc" {
        return Err(user("error.doc_child"));
    }
    if let Some(pin) = row.pin {
        db::one(cx.c, "SELECT 1 FROM releases WHERE id = ?1 AND item = ?2", (pin, row.item), |_| Ok(()))?.ok_or(user("error.gone"))?;
    }
    let start = row.pin.map_or(Node::Live(row.item), |pin| Node::Fixed(row.item, pin));
    if holds(cx, start, parent.id)? { Err(no("loop", json!({ "name": what.title() }))) } else { Ok(()) }
}

fn highest_seq(cx: &Cx, parent: i64) -> Out<i64> {
    let all: Vec<String> = db::all(cx.c, "SELECT seq FROM bom WHERE parent = ?1", [parent], |r| r.get(0))?;
    Ok(all.iter().filter_map(|t| t.parse::<i64>().ok()).max().unwrap_or(0))
}

/// Adds rows after those already there. Only `replace` gives keys, which are free by then.
pub fn append(cx: &Cx, parent: &Item, new: Vec<New>) -> Out<()> {
    if new.is_empty() {
        return Ok(());
    }
    if !model::has_bom(&parent.category) {
        return Err(user("error.no_bom"));
    }
    let mut seq = highest_seq(cx, parent.id)?;
    let mut pos = db::count(cx.c, "SELECT coalesce(max(pos), 0) FROM bom WHERE parent = ?1", [parent.id])?;
    let mut checked = HashSet::new();
    let mut placed = vec![];
    for mut r in new {
        if checked.insert((r.item, r.pin)) {
            check_row(cx, parent, &r)?;
        }
        if r.seq.is_empty() {
            r.seq = (seq + 1).to_string();
        }
        seq = seq.max(r.seq.parse().unwrap_or(seq));
        pos += 1;
        placed.push((pos, r));
    }
    // A row without a key takes the next free one, which must not be a key still to come.
    placed.sort_by_key(|(_, r)| r.key.is_none());
    let sql = "INSERT INTO bom (id, parent, child, qty, seq, refs, note, pin, pos) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)";
    for (pos, r) in placed {
        cx.c.prepare_cached(sql)?.execute((r.key, parent.id, r.item, r.qty, r.seq, r.refs, r.note, r.pin, pos))?;
    }
    Ok(())
}

pub fn clear(cx: &Cx, parent: i64) -> Out<()> {
    cx.c.execute("DELETE FROM bom WHERE parent = ?1", [parent])?;
    Ok(())
}

/// Puts these rows in place of the whole BOM. Rows that stay keep their key.
pub fn replace(cx: &Cx, parent: &Item, list: &[Value]) -> Out<()> {
    let mine: HashSet<i64> = model::ids(cx, "SELECT id FROM bom WHERE parent = ?1", &[parent.id.into()])?.into_iter().collect();
    let mut new = list.iter().map(|r| new_row(cx, r)).collect::<Out<Vec<_>>>()?;
    let mut taken = HashSet::new();
    for r in &mut new {
        r.key = r.key.filter(|k| mine.contains(k) && taken.insert(*k));
    }
    clear(cx, parent.id)?;
    append(cx, parent, new)
}

// ---------- rows of a spreadsheet ----------
/// The values of one spreadsheet row by what its columns are.
struct Line<'a> {
    cells: &'a [Value],
    columns: &'a [Value],
}

impl Line<'_> {
    fn get(&self, column: &str) -> String {
        let at = self.columns.iter().position(|c| c == column);
        let v = at.and_then(|i| self.cells.get(i)).unwrap_or(&Value::Null);
        if v.is_number() { v.to_string() } else { v.as_str().unwrap_or_default().trim().to_string() }
    }
}

/// `2`, or `1.2.1` for the third level. 0 is the assembly itself.
fn level_of(text: &str) -> Option<usize> {
    let parts: Vec<usize> = text.trim_matches('.').split('.').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    match parts[..] {
        [n] => Some(n),
        [.., 0] => Some(parts.len() - 1),
        _ => Some(parts.len()),
    }
}

fn find_one(cx: &Cx, line: &Line) -> Out<(Vec<i64>, &'static str)> {
    let by = |sql: &str, word: String| if word.is_empty() { Ok(vec![]) } else { model::ids(cx, sql, &[word.into()]) };
    let (number, ext, name) = (line.get("number"), line.get("ext"), line.get("name"));
    let ext_sql = "SELECT id FROM items WHERE trim(ext) <> '' AND lower(trim(ext)) = lower(?1)";
    for (sql, word, how) in [
        ("SELECT id FROM items WHERE number = upper(?1)", number.clone(), "number"),
        (ext_sql, ext, "ext"),
        (ext_sql, number, "ext"),
        ("SELECT id FROM items WHERE name = ?1 AND category <> 'doc' ORDER BY number", name, "name"),
    ] {
        let hits = by(sql, word)?;
        if !hits.is_empty() {
            return Ok((hits, how));
        }
    }
    Ok((vec![], ""))
}

fn match_row(cx: &Cx, briefs: &Briefs, line: &Line, at: usize, given: Option<(i64, &'static str)>) -> Rpc {
    let (hits, how) = match given {
        Some((item, how)) => (vec![item], how),
        None => find_one(cx, line)?,
    };
    let sure = hits.len() == 1;
    let mut name = line.get("name");
    if name.is_empty() && hits.is_empty() {
        name = Some(line.get("number")).filter(|t| !t.is_empty()).unwrap_or_else(|| line.get("ext"));
    }
    let text = number_arg(&json!(line.get("qty")), &cx.env.lang);
    let amount = qty(&text).map(qty_text);
    let level = line.get("level");
    let level = if level.is_empty() { Some(1) } else { level_of(&level) };
    let act = match (hits.len(), level) {
        (_, Some(0)) => "skip",
        (0, _) => "new",
        (1, _) => "link",
        _ => "choose",
    };
    let problem = if level.is_none() {
        Some("level")
    } else if hits.is_empty() && name.is_empty() {
        Some("name")
    } else if amount.is_none() {
        Some("qty")
    } else {
        None
    };
    Ok(json!({ "line": at, "level": level.unwrap_or(1), "number": line.get("number"), "ext": line.get("ext"), "name": name, "qty": amount.unwrap_or(text),
        "refs": line.get("refs"), "seq": line.get("seq"), "note": line.get("note"), "item": if sure { briefs.get(hits[0])? } else { Value::Null },
        "choices": if sure { vec![] } else { briefs.all(&hits)? }, "how": if sure { json!(how) } else { Value::Null }, "act": act, "problem": problem, "kept_bom": false }))
}

/// Marks jumps of level, loops, drawings, and assemblies whose own BOM stays as it is. Nothing is wrong with a row under such an
/// assembly or under one left out, since it does not go in.
fn check_levels(cx: &Cx, top: Option<i64>, out: &mut [Value]) -> Out<()> {
    let mut holders: HashMap<i64, HashSet<i64>> = HashMap::new();
    let mut path: Vec<(Option<i64>, bool)> = vec![];
    let levels: Vec<usize> = out.iter().map(level_in).collect();
    for i in 0..out.len() {
        let level = levels[i];
        if level == 0 {
            continue;
        }
        if level > path.len() + 1 {
            out[i]["problem"] = json!("level");
            continue;
        }
        path.truncate(level - 1);
        let item = out[i]["item"]["id"].as_i64();
        let shut = path.iter().any(|x| x.1);
        if shut {
            out[i]["problem"] = Value::Null;
        } else if out[i]["item"]["kind"] == "doc" {
            out[i]["problem"] = json!("doc");
        } else if let Some(item) = item {
            for parent in top.into_iter().chain(path.iter().filter_map(|x| x.0)) {
                if let std::collections::hash_map::Entry::Vacant(e) = holders.entry(parent) {
                    e.insert(above(cx, parent)?);
                }
                if item == parent || holders[&parent].contains(&item) {
                    out[i]["problem"] = json!("loop");
                }
            }
        }
        let below = levels.get(i + 1).is_some_and(|next| *next > level);
        let kept = below && item.is_some() && keeps_bom(&out[i]["item"]);
        out[i]["kept_bom"] = json!(kept);
        path.push((item, shut || kept || out[i]["act"] == "skip"));
    }
    Ok(())
}

fn level_in(row: &Value) -> usize {
    row["level"].as_u64().unwrap_or(1) as usize
}

/// Rows from a file do not go into an assembly that was released, is waiting for approval, or cannot hold any.
fn keeps_bom(item: &Value) -> bool {
    !item["last"].is_null() || item["lock"]["state"] == "open" || !model::has_bom(item["category"].as_str().unwrap_or_default())
}

/// The body of `bom.match`. `picks` and `hints` (`{ line: item }`) are rows the person and the model have already linked.
pub fn match_rows(cx: &Cx, a: &Value) -> Rpc {
    let (all, columns) = (rows(a, "rows"), rows(a, "columns"));
    let first = a["header"].as_u64().map_or(0, |h| h as usize + 1);
    let blank = |r: &Value| r.as_array().is_none_or(|c| c.iter().all(|v| v.is_null() || v.as_str().is_some_and(|t| t.trim().is_empty())));
    let filled: Vec<(usize, &Value)> = all.iter().enumerate().skip(first).filter(|(_, r)| !blank(r)).collect();
    if filled.len() > MOST_ROWS {
        return Err(user("error.rows_many"));
    }
    let briefs = Briefs::new(cx);
    let mut out = vec![];
    for (at, r) in filled {
        let line = Line { cells: r.as_array().map_or(&[], Vec::as_slice), columns };
        let given = |k: &str, how| a[k][at.to_string()].as_i64().map(|item| (item, how));
        out.push(match_row(cx, &briefs, &line, at, given("picks", "pick").or_else(|| given("hints", "ai")))?);
    }
    check_levels(cx, a["id"].as_i64(), &mut out)?;
    let errors = out.iter().filter(|r| !r["problem"].is_null() && r["act"] != "skip").count();
    Ok(json!({ "rows": out, "errors": errors }))
}

/// Writes matched rows into BOMs, one assembly at a time.
struct Import<'a> {
    cx: &'a Cx<'a>,
    replace: bool,
    made: HashMap<String, i64>,
    /// How many rows went into a BOM.
    put: usize,
    kept: Vec<String>,
    /// Assemblies the file already filled: a second place with the same one adds nothing.
    filled: HashSet<i64>,
}

impl Import<'_> {
    /// The item of a row, made when it is a new one.
    fn item_of(&mut self, r: &Value, holds: bool) -> Out<i64> {
        if r["act"] == "link" {
            return id(&r["item"], "id");
        }
        let (name, number, ext) = (s(r, "name"), s(r, "number"), s(r, "ext"));
        let key = format!("{}|{}|{}", number.to_lowercase(), ext.to_lowercase(), name.to_lowercase());
        if let Some(item) = self.made.get(&key) {
            return Ok(*item);
        }
        let ext = if ext.is_empty() { number } else { ext };
        let ext = if items::ext_free(self.cx, &ext, None)? { ext } else { String::new() };
        let category = if holds { "assembly" } else { "other" };
        let item = items::create(self.cx, &json!({ "name": name, "category": category, "ext": ext }))?;
        self.made.insert(key, item);
        Ok(item)
    }

    /// Fills `parent` with the rows at `level`, and each of them with the rows below it.
    fn fill(&mut self, parent: i64, list: &[Value], level: u64, clear_first: bool) -> Out<()> {
        self.filled.insert(parent);
        let (mut new, mut below, mut at) = (vec![], vec![], 0);
        while at < list.len() {
            let r = &list[at];
            let end = list[at + 1..].iter().position(|x| x["level"].as_u64().unwrap_or(1) <= level).map_or(list.len(), |n| at + 1 + n);
            let inner = &list[at + 1..end];
            at = end;
            if r["act"] == "skip" {
                continue;
            }
            if r["level"].as_u64().unwrap_or(1) != level {
                return Err(user("error.rows_open"));
            }
            let item = self.item_of(r, inner.iter().any(|x| x["act"] != "skip"))?;
            new.push(new_row(self.cx, &json!({ "item": item, "qty": r["qty"], "seq": r["seq"], "refs": r["refs"], "note": r["note"] }))?);
            if !inner.is_empty() {
                below.push((item, inner));
            }
        }
        self.put += new.len();
        let i = item(self.cx, parent)?;
        history::edit(self.cx, parent, Mark::default(), || {
            if clear_first {
                clear(self.cx, parent)?;
            }
            append(self.cx, &i, new)
        })?;
        for (item, inner) in below {
            let b = model::brief(self.cx, item)?;
            if keeps_bom(&b) {
                self.kept.push(format!("{} {}", s(&b, "number"), s(&b, "name")));
            } else if !self.filled.contains(&item) {
                self.fill(item, inner, level + 1, self.replace)?;
            }
        }
        Ok(())
    }
}

pub fn import(cx: &Cx, a: &Value) -> Rpc {
    let list = rows(a, "rows");
    if list.len() > MOST_ROWS {
        return Err(user("error.rows_many"));
    }
    if list.iter().any(|r| r["act"] == "choose" || r["act"] == "link" && r["item"].is_null()) {
        return Err(user("error.rows_open"));
    }
    // The assembly itself, on level 0, is not one of its rows, and what is under it stays.
    let list: Vec<Value> = list.iter().filter(|r| r["level"] != 0).cloned().collect();
    if list.iter().all(|r| r["act"] == "skip") {
        return Err(user("error.sheet_empty"));
    }
    let top = match a["id"].as_i64() {
        Some(top) => {
            if let Some(conflict) = stale(cx, Tab::Items, top, a)? {
                return Ok(conflict);
            }
            model::free(cx, top)?.id
        }
        None => items::create(cx, &a["parent"])?,
    };
    let mut work = Import { cx, replace: a["mode"] == "replace", made: HashMap::new(), put: 0, kept: vec![], filled: HashSet::new() };
    let clear_first = work.replace;
    work.fill(top, &list, 1, clear_first)?;
    work.kept.sort_unstable();
    work.kept.dedup();
    let left = list.iter().filter(|r| r["act"] != "skip").count() - work.put;
    Ok(json!({ "id": top, "v": item(cx, top)?.v, "put": work.put, "made": work.made.len(), "left": left, "kept": work.kept }))
}
