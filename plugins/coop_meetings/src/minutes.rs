//! The minutes, put together from the records each time they are read. Only what a person or the model wrote is kept, by the place it
//! stands at. The numbers cannot be typed over: they are the same as everywhere else.
use crate::check::Book;
use crate::matching::State;
use crate::sign::{self, Signer};
use crate::store::{self, Paragraph, Undo, maybe, sql, yes};
use crate::util::{Ctx, flag, id, json as parse, prose};
use crate::{accounts, agenda, dates, rules};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::rusqlite::types::Value as Sql;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{db, unique};
use std::collections::HashMap;

const TEXT_TOP: usize = 20_000;
const OWN_TOP: usize = 200;
const MASK: &str = "○○○";

#[derive(Default)]
struct Para {
    key: String,
    auto: bool,
    head: Option<String>,
    text: String,
    blank: bool,
    ai: bool,
    user: bool,
    skip: bool,
    own: bool,
    go: &'static str,
    item: Option<i64>,
}

impl Para {
    fn json(&self) -> Value {
        let by = if self.ai { "ai" } else if self.user { "user" } else { "" };
        json!({ "key": self.key, "auto": self.auto, "head": self.head, "text": self.text, "blank": self.blank, "by": by, "skip": self.skip, "own": self.own, "go": self.go, "item": self.item })
    }
}

/// Texts from the records on their way into the minutes, without the names of people when it is for the public.
struct Mask {
    names: Vec<String>,
}

impl Mask {
    fn new(book: &Book, signers: &[Signer], public: bool) -> Self {
        if !public {
            return Mask { names: vec![] };
        }
        let m = &book.meeting;
        let mut names: Vec<&str> = vec![&m.chair, &m.clerk];
        names.extend(book.members.iter().flat_map(|x| [&x.name, &x.rep, &x.contact]).map(String::as_str));
        names.extend(book.proxies.iter().flat_map(|x| [&x.principal, &x.holder]).map(String::as_str));
        names.extend(book.attends.iter().map(|x| x.name.as_str()).chain(signers.iter().map(|s| s.name.as_str())));
        let mut names: Vec<String> = names.into_iter().filter(|n| n.chars().count() > 1 && n.chars().any(char::is_alphabetic)).map(String::from).collect();
        names.sort_by_key(|n| std::cmp::Reverse(n.len()));
        names.dedup();
        Mask { names }
    }

    fn of(&self, text: &str) -> String {
        let mut out = text.to_string();
        for n in &self.names {
            let mut from = 0;
            while let Some(at) = out[from..].find(n.as_str()).map(|i| from + i) {
                let end = at + n.len();
                // "Ana" is no part of "Banana". Scripts without spaces have no such border.
                let wide = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() && (c as u32) < 0x1100);
                let inside = (wide(n.chars().next()) && wide(out[..at].chars().next_back())) || (wide(n.chars().next_back()) && wide(out[end..].chars().next()));
                if inside {
                    from = end;
                } else {
                    out.replace_range(at..end, MASK);
                    from = at + MASK.len();
                }
            }
        }
        out
    }
}

struct Maker<'a> {
    ctx: &'a Ctx,
    c: &'a Connection,
    book: &'a Book,
    items: &'a [Value],
    signers: &'a [Signer],
    kept: HashMap<String, Paragraph>,
    mask: Mask,
    public: bool,
    /// What every blank begins with.
    gap: String,
    out: Vec<Para>,
}

/// Thousands set apart the way the language does it. A comma is the decimal sign in three of them.
fn won(lang: &str, n: i64) -> String {
    let mark = match lang.get(..2) {
        Some("es" | "pt") => '.',
        Some("fr") => '\u{202f}',
        _ => ',',
    };
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(mark);
        }
        out.push(d);
    }
    if n < 0 { format!("−{out}") } else { out }
}

fn n(v: &Value) -> String {
    v.as_i64().unwrap_or(0).to_string()
}

impl Maker<'_> {
    fn blank(&self, what: &str) -> String {
        self.ctx.t("doc.blank", &[("what", self.ctx.say(&format!("doc.blank_{what}")))])
    }

    fn or_blank(&self, text: &str, what: &str) -> String {
        if text.trim().is_empty() { self.blank(what) } else { text.to_string() }
    }

    fn auto(&mut self, key: &str, head: Option<String>, text: String, go: &'static str, item: Option<i64>) {
        let blank = text.contains(&self.gap);
        self.out.push(Para { key: key.into(), auto: true, head, text, blank, go, item, ..Para::default() });
    }

    /// A place for words: what was written there, else what the records give, else a blank. None for the public.
    fn free(&mut self, key: &str, head: Option<String>, material: String, go: &'static str, item: Option<i64>) {
        if self.public {
            return;
        }
        let kept = self.kept.get(key);
        let own = kept.and_then(|k| k.text.clone());
        let skip = kept.is_some_and(|k| k.skip);
        let (user, ai) = (own.is_some(), own.is_some() && kept.is_some_and(|k| k.ai));
        let text = own.unwrap_or(material);
        let blank = !skip && text.contains(&self.gap);
        self.out.push(Para { key: key.into(), head, text, blank, ai, user: user && !ai, skip, go, item, ..Para::default() });
    }

    fn join(&self, all: &[String]) -> String {
        all.join(&self.ctx.say("doc.and"))
    }

    fn facts(&mut self) {
        let (ctx, m) = (self.ctx, &self.book.meeting);
        let day = |d: &Option<String>| d.as_ref().map_or(String::new(), |d| dates::shown(ctx, d));
        let mut when = day(&m.date);
        if let Some(t) = m.time.as_ref().filter(|_| !when.is_empty()) {
            when = format!("{when} {}", dates::shown_time(ctx, t));
        }
        let skip = self.kept.get("facts").is_some_and(|k| k.skip);
        let place = self.mask.of(&m.place);
        let lines: Vec<String> = [("notice", "date", day(&m.notice)), ("when", "date", when), ("place", "place", place)]
            .into_iter()
            .filter(|x| !(skip && x.2.is_empty()))
            .map(|(key, var, text)| ctx.t(&format!("doc.{key}"), &[(var, self.or_blank(&text, key))]))
            .collect();
        self.auto("facts", None, lines.join("\n"), "info", None);
        if let Some(p) = self.out.last_mut() {
            p.skip = skip;
        }
    }

    fn present(&mut self) {
        let (ctx, book, t) = (self.ctx, self.book, &self.book.out.tally);
        let board = book.meeting.board();
        let role = |r: &str| ctx.say(&format!("member.{r}"));
        let voters: Vec<usize> = (0..book.members.len()).filter(|i| book.out.votes[*i]).collect();
        let groups = voters.iter().filter(|i| book.members[**i].group).count();
        let mut lines = vec![];
        if t.why == Some("base") || t.why == Some("roster") || (board && !t.settled()) {
            lines.push(ctx.say("doc.open_wait"));
        } else {
            if board {
                lines.push(ctx.t("doc.board", &[("n", t.voters.to_string()), ("present", t.sure.to_string())]));
            } else {
                lines.push(ctx.t("doc.voters", &[("n", t.voters.to_string()), ("person", (voters.len() - groups).to_string()), ("group", groups.to_string())]));
                lines.push(if t.settled() { ctx.t("doc.present_n", &[("n", t.sure.to_string()), ("direct", t.direct.to_string()), ("proxy", t.proxy.to_string())]) } else { ctx.say("doc.open_wait") });
            }
            if t.settled() && !self.public {
                let direct: Vec<String> = book.direct().map(|x| if board { ctx.t("doc.board_one", &[("role", role(&x.role)), ("name", x.name.clone())]) } else { x.name.clone() }).collect();
                let given: Vec<String> = book.out.people.iter().filter_map(|(i, h)| Some(ctx.t("doc.proxy_one", &[("name", book.members[*i].name.clone()), ("holder", h.clone()?)]))).collect();
                let with = |s: State| -> Vec<String> { book.attends.iter().zip(&book.out.attends).filter(|(_, o)| o.0 == Some(s)).map(|(a, _)| a.name.clone()).collect() };
                for (key, names) in [("direct_names", direct), ("proxy_names", given), ("auditors", with(State::Auditor)), ("guests", with(State::Guest))] {
                    if !names.is_empty() {
                        lines.push(ctx.t(&format!("doc.{key}"), &[("names", self.join(&names))]));
                    }
                }
            }
        }
        self.auto("present", Some(ctx.say("doc.present")), lines.join("\n"), "check", None);
    }

    fn agenda(&mut self) {
        let ctx = self.ctx;
        let mut lines = vec![];
        for i in self.items {
            let kind = ctx.say(&format!("item.{}", i["kind"].as_str().unwrap_or("other")));
            lines.push(ctx.t("doc.item_kind", &[("n", n(&i["no"])), ("title", self.mask.of(i["title"].as_str().unwrap_or_default())), ("kind", kind)]));
            for a in i["attach"].as_array().into_iter().flatten() {
                lines.push(ctx.t("doc.attach", &[("n", n(&a["no"])), ("name", self.mask.of(a["name"].as_str().unwrap_or_default()))]));
            }
        }
        let head = ctx.say("doc.agenda");
        let t = &self.book.out.tally;
        if lines.is_empty() && t.settled() && t.state != "met" {
            // A meeting that did not come about needs no agenda.
            return;
        }
        if lines.is_empty() {
            lines.push(ctx.t("doc.blank", &[("what", head.clone())]));
        }
        self.auto("items", Some(head), lines.join("\n"), "agenda", None);
    }

    fn opening(&mut self) {
        let (ctx, m, t) = (self.ctx, &self.book.meeting, &self.book.out.tally);
        let head = Some(ctx.say("doc.open"));
        // Nobody with a vote: one would still have been needed.
        let mut vars = vec![("voters", t.voters.to_string()), ("present", t.sure.to_string()), ("need", t.need.unwrap_or(1).to_string())];
        let (text, go) = if !t.settled() {
            let go = match t.why {
                Some("base") => "info",
                Some("roster") => "members",
                Some(_) => "records",
                None => "check",
            };
            (ctx.say("doc.open_wait"), go)
        } else if t.state != "met" {
            (ctx.t("doc.open_unmet", &vars), "check")
        } else if self.public {
            (ctx.t("doc.open_met_public", &vars), "check")
        } else {
            vars.push(("chair", self.or_blank(&m.chair, "chair")));
            let key = if let Some(time) = &m.time {
                vars.push(("time", dates::shown_time(ctx, time)));
                "doc.open_met"
            } else {
                "doc.open_met_no_time"
            };
            (ctx.t(key, &vars), if m.chair.is_empty() { "info" } else { "check" })
        };
        self.auto("open", head, text, go, None);
    }

    fn clerk(&mut self) {
        let m = &self.book.meeting;
        let elected = !m.board() && m.rules.sign_members > 0;
        let names: Vec<String> = self.signers.iter().filter(|s| (s.here || s.role == "chair") && !(elected && s.role == "chair")).map(|s| s.name.clone()).collect();
        let vars = [("clerk", self.or_blank(&m.clerk, "clerk")), ("signers", self.or_blank(&self.join(&names), "signers"))];
        let text = self.ctx.t(if elected { "doc.clerk_text" } else { "doc.clerk_board" }, &vars);
        self.free("clerk", Some(self.ctx.say("doc.clerk")), text, if m.clerk.is_empty() { "info" } else { "sign" }, None);
    }

    fn item(&mut self, i: &Value) -> Out<()> {
        let ctx = self.ctx;
        let of = i["id"].as_i64().unwrap_or(0);
        let key = |part: &str| format!("item:{of}:{part}");
        let mut head = Some(ctx.t("doc.item", &[("n", n(&i["no"])), ("title", self.mask.of(i["title"].as_str().unwrap_or_default()))]));
        let result = i["result"].as_str().unwrap_or_default();
        // Without a meeting nothing was explained or talked about.
        let held = !(self.book.out.tally.settled() && self.book.out.tally.state != "met");
        for (part, field) in [("intro", "detail"), ("talk", "memo")] {
            let text = i[field].as_str().unwrap_or_default();
            let k = key(part);
            if held || !text.is_empty() || self.kept.get(&k).is_some_and(|k| k.text.is_some()) {
                let skipped = self.kept.get(&k).is_some_and(|k| k.skip);
                let mine = if skipped || self.public { None } else { head.take() };
                self.free(&k, mine, self.or_blank(text, part), "agenda", Some(of));
            }
        }
        let votes = [("present", n(&i["present"])), ("yes", n(&i["yes"])), ("no", n(&i["no_"])), ("abstain", n(&i["abstain"])), ("need", n(&i["need"]))];
        let code = match result {
            "pass" | "fail" | "report" | "discuss" | "other" => result,
            "unmet" | "not_voted" | "nobody" => "none",
            _ => "wait",
        };
        let mut lines = vec![ctx.t(&format!("doc.result_{code}"), &votes)];
        if i["missing"].as_i64().unwrap_or(0) > 0 {
            lines.push(ctx.t("doc.missing", &[("n", n(&i["missing"]))]));
        }
        let here = agenda::here(self.book);
        let out: Vec<String> = i["excluded"].as_array().into_iter().flatten().filter(|e| here.contains(&e["id"].as_i64().unwrap_or(0))).filter_map(|e| e["name"].as_str().map(String::from)).collect();
        if !out.is_empty() && self.book.out.tally.settled() && code != "none" {
            lines.push(if self.public {
                ctx.t("doc.excluded_public", &[("n", out.len().to_string())])
            } else {
                ctx.t("doc.excluded", &[("names", self.join(&out)), ("why", self.or_blank(i["excluded_why"].as_str().unwrap_or_default(), "why"))])
            });
        }
        self.auto(&key("result"), head, lines.join("\n"), "agenda", Some(of));
        if i["attach"].as_array().into_iter().flatten().any(|a| a["kind"] == "accounts")
            && let Some(text) = self.accounts()?
        {
            self.auto(&key("accounts"), None, text, "accounts", Some(of));
        }
        Ok(())
    }

    fn accounts(&self) -> Out<Option<String>> {
        let all = store::accounts(self.c, self.book.meeting.id)?;
        let diff = accounts::diff(&all);
        if diff.lines.is_empty() {
            return Ok(None);
        }
        let mut lines = vec![self.ctx.say("doc.accounts")];
        for l in diff.lines.iter().filter(|l| l.code != "same") {
            let Some(a) = l.after.or(l.before) else { continue };
            let amount = |x: Option<&store::Acc>| x.map_or(String::new(), |x| won(&self.ctx.env.lang, x.amount));
            let change = l.change().map_or(String::new(), |c| if c > 0 { format!("+{}", won(&self.ctx.env.lang, c)) } else { won(&self.ctx.env.lang, c) });
            let vars = [("section", self.mask.of(&a.section)), ("item", self.mask.of(&a.item)), ("before", amount(l.before)), ("after", amount(l.after)), ("change", change)];
            lines.push(self.ctx.t(&format!("doc.account_{}", l.code), &vars).trim().to_string());
        }
        if lines.len() == 1 {
            lines = vec![self.ctx.say("doc.accounts_same")];
        }
        Ok(Some(lines.join("\n")))
    }

    fn signs(&mut self) -> Out<()> {
        let (ctx, m) = (self.ctx, &self.book.meeting);
        let mut lines: Vec<String> = m.date.iter().map(|d| dates::shown(ctx, d)).collect();
        let coop = rules::coop_name(ctx, self.c, m)?;
        if !coop.is_empty() {
            lines.push(coop);
        }
        let chair = self.or_blank(&m.chair, "chair");
        let line = |role: String, name: &str| ctx.t("doc.sign_line", &[("role", role), ("name", name.to_string())]).trim().to_string();
        lines.push(line(ctx.say("sign.chair"), &chair));
        lines.extend(self.signers.iter().filter(|s| s.role != "chair" && s.here).map(|s| line(ctx.say(&format!("sign.{}", s.role)), &s.name)));
        self.auto("sign", Some(ctx.say("doc.sign")), lines.join("\n"), if m.chair.is_empty() { "info" } else { "sign" }, None);
        Ok(())
    }

    /// Paragraphs a person added, each right below the one it was added to. One whose item is gone waits for the item to come back.
    fn own(&mut self, all: &[Paragraph]) {
        for p in all.iter().filter(|p| p.key.starts_with("own:") && !self.public) {
            let anchor = p.after.as_deref().unwrap_or("facts");
            let item = anchor.strip_prefix("item:").and_then(|r| r.split(':').next()).map(|of| format!("item:{of}:result"));
            let Some(at) = self.out.iter().position(|x| x.key == anchor).or_else(|| self.out.iter().position(|x| Some(&x.key) == item.as_ref())) else { continue };
            let text = p.text.clone().unwrap_or_default();
            let blank = text.contains(&self.gap);
            let (go, item) = (self.out[at].go, self.out[at].item);
            self.out.insert(at + 1, Para { key: p.key.clone(), text, blank, ai: p.ai, user: !p.ai, own: true, go, item, ..Para::default() });
        }
    }
}

fn paras(ctx: &Ctx, c: &Connection, book: &Book, items: &[Value], signers: &[Signer], public: bool) -> Out<Vec<Para>> {
    let all = store::paragraphs(c, book.meeting.id)?;
    let gap = ctx.t("doc.blank", &[("what", "\u{1}".into())]);
    let mut mk = Maker {
        ctx,
        c,
        book,
        items,
        signers,
        kept: all.iter().map(|p| (p.key.clone(), p.clone())).collect(),
        mask: Mask::new(book, signers, public),
        public,
        gap: gap.split('\u{1}').next().unwrap_or("〔").to_string(),
        out: vec![],
    };
    mk.facts();
    mk.present();
    mk.agenda();
    mk.opening();
    mk.clerk();
    for i in items {
        mk.item(i)?;
    }
    let close = mk.blank("close");
    mk.free("close", Some(ctx.say("doc.close")), close, "minutes", None);
    if !public {
        mk.signs()?;
    }
    mk.own(&all);
    Ok(mk.out)
}

fn count(all: &[Para]) -> (i64, i64) {
    let n = |f: fn(&Para) -> bool| all.iter().filter(|p| (!p.skip || p.auto) && f(p)).count() as i64;
    (n(|p| p.blank), n(|p| p.ai))
}

/// Blanks and drafts of the model that are left.
pub fn left(ctx: &Ctx, c: &Connection, book: &Book, items: &[Value], signers: &[Signer]) -> Out<(i64, i64)> {
    Ok(count(&paras(ctx, c, book, items, signers, false)?))
}

pub fn make(ctx: &Ctx, c: &Connection, book: &Book, public: bool) -> Rpc {
    let (items, signers) = (agenda::items(ctx, c, book)?, sign::signers(c, book)?);
    let all = paras(ctx, c, book, &items, &signers, public)?;
    let draft = !book.meeting.done;
    let name = Mask::new(book, &signers, public).of(&book.meeting.name);
    let title = ctx.t("doc.title", &[("name", name.clone())]);
    let file = match (public, draft) {
        (false, false) => "doc.file",
        (false, true) => "doc.file_draft",
        (true, false) => "doc.file_public",
        (true, true) => "doc.file_public_draft",
    };
    let mut text = vec![if draft { format!("{title} {}", ctx.say("doc.draft_mark")) } else { title.clone() }];
    for p in all.iter().filter(|p| (!p.skip || p.auto) && !p.text.is_empty()) {
        text.push(p.head.iter().chain([&p.text]).cloned().collect::<Vec<_>>().join("\n"));
    }
    let (blanks, ai) = count(&all);
    Ok(json!({ "title": title, "draft": draft, "file": ctx.t(file, &[("name", name)]), "blanks": blanks, "ai": ai, "paras": all.iter().map(Para::json).collect::<Vec<_>>(), "text": text.join("\n\n") }))
}

/// As they are now, or as they were when they were made final.
pub fn get(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let m = store::meeting(c, id(args, "meeting")?)?;
    let public = flag(args, "public")?;
    if m.done {
        let kept: Option<String> = db::one(c, "SELECT final_text FROM meetings WHERE id = ?1", [m.id], |r| r.get(0))?.flatten();
        let mut kept = parse(&kept.unwrap_or_default());
        let one = kept[if public { "public" } else { "original" }].take();
        if one.is_object() {
            return Ok(one);
        }
    }
    make(ctx, c, &Book::of(c, m)?, public)
}

// ---------- changing ----------
struct Place {
    meeting: i64,
    key: String,
    row: Option<(i64, Paragraph)>,
    auto: bool,
}

/// The paragraph a call names, which has to be there.
fn place(ctx: &Ctx, c: &Connection, args: &Value, field: &str) -> Out<Place> {
    let m = store::draft(c, id(args, "meeting")?)?;
    let key = args[field].as_str().unwrap_or_default().to_string();
    let now = make(ctx, c, &Book::of(c, m.clone())?, false)?;
    let para = now["paras"].as_array().into_iter().flatten().find(|p| p["key"] == key).cloned().ok_or_else(|| user("error.gone"))?;
    let of: Option<i64> = db::one(c, "SELECT id FROM paragraphs WHERE meeting = ?1 AND key = ?2", (m.id, &key), |r| r.get(0))?;
    let row = of.zip(store::paragraphs(c, m.id)?.into_iter().find(|p| p.key == key));
    Ok(Place { meeting: m.id, auto: para["auto"] == true, key, row })
}

fn words(args: &Value) -> Out<String> {
    let text = prose(args["text"].as_str().unwrap_or_default());
    if text.is_empty() {
        return Err(user("error.nothing"));
    }
    if text.chars().count() > TEXT_TOP { Err(user("error.too_long")) } else { Ok(text) }
}

fn put(undo: &mut Undo, p: &Place, text: Option<String>, ai: bool, skip: bool) -> Out<()> {
    let cols = [("text", maybe(&text)), ("by", sql(if ai { "ai" } else { "user" })), ("skip", yes(skip))];
    match &p.row {
        Some((of, _)) => undo.update("paragraphs", *of, &cols),
        None => {
            let mut all = vec![("meeting", Sql::Integer(p.meeting)), ("key", sql(&p.key))];
            all.extend(cols);
            undo.insert("paragraphs", &all).map(|_| ())
        }
    }
}

pub fn save(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let p = place(ctx, c, args, "key")?;
    if p.auto {
        return Err(user("error.auto"));
    }
    let text = words(args)?;
    let mut undo = Undo::new(c, p.meeting);
    put(&mut undo, &p, Some(text), false, false)?;
    Ok(json!({ "undo": undo.done()? }))
}

pub fn add(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let p = place(ctx, c, args, "after")?;
    let text = words(args)?;
    if store::paragraphs(c, p.meeting)?.iter().filter(|x| x.key.starts_with("own:")).count() >= OWN_TOP {
        return Err(user("error.too_many"));
    }
    let key = format!("own:{}", unique());
    let mut undo = Undo::new(c, p.meeting);
    undo.insert("paragraphs", &[("meeting", Sql::Integer(p.meeting)), ("key", sql(&key)), ("after_key", sql(&p.key)), ("text", sql(&text))])?;
    Ok(json!({ "key": key, "undo": undo.done()? }))
}

/// Those that stood below a paragraph that goes stand below the one before it.
fn take(c: &Connection, undo: &mut Undo, p: &Place) -> Out<()> {
    let Some((of, row)) = &p.row else { return Ok(()) };
    let below = db::all(c, "SELECT id FROM paragraphs WHERE meeting = ?1 AND after_key = ?2", (p.meeting, &p.key), |r| r.get::<_, i64>(0))?;
    for x in below {
        undo.update("paragraphs", x, &[("after_key", maybe(&row.after))])?;
    }
    undo.delete("paragraphs", *of)
}

pub fn skip(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let p = place(ctx, c, args, "key")?;
    let on = flag(args, "on")?;
    // Of the first one only the lines without anything are left out.
    if p.auto && p.key != "facts" {
        return Err(user("error.auto"));
    }
    let mut undo = Undo::new(c, p.meeting);
    if p.key.starts_with("own:") {
        take(c, &mut undo, &p)?;
    } else {
        let row = p.row.as_ref().map(|r| &r.1);
        put(&mut undo, &p, row.and_then(|r| r.text.clone()), row.is_some_and(|r| r.ai), on)?;
    }
    Ok(json!({ "undo": undo.done()? }))
}

pub fn approve(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let p = place(ctx, c, args, "key")?;
    if let Some((of, _)) = p.row {
        store::update(c, "paragraphs", of, &[("by", sql("user"))])?;
        db::bump(c)?;
    }
    Ok(json!({}))
}

/// Back to what the records give.
pub fn reset(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let p = place(ctx, c, args, "key")?;
    if p.auto {
        return Err(user("error.auto"));
    }
    let mut undo = Undo::new(c, p.meeting);
    // Its text is all there is of an added one.
    if !p.key.starts_with("own:")
        && let Some((of, _)) = &p.row
    {
        undo.delete("paragraphs", *of)?;
    }
    Ok(json!({ "undo": undo.done()? }))
}

/// Puts a draft of the model where nobody has written. Says whether it did.
pub fn draft(ctx: &Ctx, c: &Connection, undo: &mut Undo, meeting: i64, item: i64, text: &str) -> Out<bool> {
    let p = place(ctx, c, &json!({ "meeting": meeting, "key": format!("item:{item}:talk") }), "key")?;
    if p.row.as_ref().is_some_and(|(_, r)| r.skip || (r.text.is_some() && !r.ai)) {
        return Ok(false);
    }
    put(undo, &p, Some(text.to_string()), true, false)?;
    Ok(true)
}
