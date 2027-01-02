//! Templates: the built-in ones, whose texts are in `locales`, and the person's own, which every channel can use.
use crate::common::{self, clip, letters, merge, wrong};
use crate::ai;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db, now_ms};

pub const FREE: &str = "free";
const BUILT_IN: [&str; 19] = [
    FREE, "teach", "documentary", "explain", "commentary", "review", "collection", "fiction", "sales", "ranking", "essay", "news", "experiment", "challenge", "s_teach",
    "s_review", "s_story", "s_viral", "s_ad",
];
const ABOUT: usize = 500;
const BODY_LEAST: usize = 100;
const BODY: usize = 20_000;

#[derive(Debug, Clone, Hash, PartialEq)]
pub struct Template {
    pub id: String,
    pub name: String,
    pub about: String,
    pub body: String,
    pub short: bool,
    pub own: bool,
    pub rev: i64,
}

impl Template {
    pub fn row(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "about": self.about, "short": self.short, "own": self.own, "rev": self.rev })
    }
}

fn own_id(id: &str) -> Option<i64> {
    id.strip_prefix("own:")?.parse().ok()
}

fn built_in(app: &App, key: &str) -> Template {
    let t = |part: &str| app.t(&format!("tpl.{key}.{part}"), &[]);
    Template { id: key.into(), name: t("name"), about: t("about"), body: t("body"), short: key.starts_with("s_"), own: false, rev: 0 }
}

const OWN: &str = "SELECT id, name, about, body, short, rev FROM templates";

fn of(r: &plugin_kit::rusqlite::Row<'_>) -> plugin_kit::rusqlite::Result<Template> {
    Ok(Template { id: format!("own:{}", r.get::<_, i64>(0)?), name: r.get(1)?, about: r.get(2)?, body: r.get(3)?, short: r.get(4)?, own: true, rev: r.get(5)? })
}

pub fn find(app: &App, c: &Connection, id: &str) -> Out<Option<Template>> {
    match own_id(id) {
        Some(n) => Ok(db::one(c, &format!("{OWN} WHERE id = ?1"), [n], of)?),
        None => Ok(BUILT_IN.contains(&id).then(|| built_in(app, id))),
    }
}

pub fn get(app: &App, c: &Connection, id: &str) -> Out<Template> {
    find(app, c, id)?.ok_or_else(|| user("error.gone"))
}

/// A template that is gone counts as the free one.
pub fn or_free(app: &App, c: &Connection, id: &str) -> Out<Template> {
    Ok(find(app, c, id)?.unwrap_or_else(|| built_in(app, FREE)))
}

pub fn is_short(c: &Connection, id: &str) -> Out<bool> {
    match own_id(id) {
        Some(n) => Ok(db::one(c, "SELECT short FROM templates WHERE id = ?1", [n], |r| r.get(0))?.unwrap_or(false)),
        None => Ok(id.starts_with("s_")),
    }
}

pub fn exists(c: &Connection, id: &str) -> Out<bool> {
    match own_id(id) {
        Some(n) => Ok(db::count(c, "SELECT count(*) FROM templates WHERE id = ?1", [n])? > 0),
        None => Ok(BUILT_IN.contains(&id)),
    }
}

/// The id of a template there is, from the screen or a tool.
pub fn known(c: &Connection, v: &Value) -> Out<String> {
    let id = v.as_str().ok_or_else(|| wrong("`template` must be the id of a template"))?;
    if exists(c, id)? { Ok(id.to_string()) } else { Err(user("error.gone")) }
}

pub fn all(app: &App, c: &Connection) -> Out<Vec<Template>> {
    let own = db::all(c, &format!("{OWN} ORDER BY id"), [], of)?;
    Ok(BUILT_IN.iter().map(|key| built_in(app, key)).chain(own).collect())
}

pub fn used(c: &Connection, id: &str) -> Out<i64> {
    Ok(db::count(c, "SELECT count(*) FROM scripts WHERE template = ?1", [id])?)
}

pub fn full(app: &App, c: &Connection, id: &str) -> Rpc {
    let t = get(app, c, id)?;
    let mut row = t.row();
    row["body"] = json!(t.body);
    row["used"] = json!(used(c, id)?);
    Ok(row)
}

fn clean(name: &str, v: &Value) -> Out<Value> {
    let args = json!({ name: v });
    match name {
        "name" => common::text(&args, name, common::TITLE).and_then(|t| if t.is_empty() { Err(user("error.title")) } else { Ok(json!(t)) }),
        "about" => Ok(json!(common::text(&args, name, ABOUT)?)),
        "body" => {
            let body = common::raw(&args, name, BODY)?;
            if letters(body.trim()) < BODY_LEAST { Err(user("error.template_short")) } else { Ok(json!(body)) }
        }
        "short" => v.as_bool().map(|b| json!(b)).ok_or_else(|| wrong("`short` must be true or false")),
        _ => Err(wrong(format!("a template has no `{name}`"))),
    }
}

pub fn add(c: &Connection, args: &Value) -> Out<String> {
    let field = |name: &str| clean(name, &args[name]);
    let (name, about, body) = (field("name")?, field("about")?, field("body")?);
    let now = now_ms();
    c.execute(
        "INSERT INTO templates (name, about, body, short, created, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![name.as_str(), about.as_str(), body.as_str(), args["short"].as_bool().unwrap_or(false), now],
    )?;
    let id = c.last_insert_rowid();
    db::bump(c)?;
    Ok(format!("own:{id}"))
}

pub fn copy(app: &App, c: &Connection, id: &str) -> Out<String> {
    let t = get(app, c, id)?;
    let name = clip(&app.t("templates.copy_name", &[("name", t.name)]), common::TITLE);
    add(c, &json!({ "name": name, "about": t.about, "body": t.body, "short": t.short }))
}

fn own(id: &str) -> Out<i64> {
    own_id(id).ok_or_else(|| user("error.template_fixed"))
}

pub fn save(app: &App, c: &Connection, args: &Value) -> Rpc {
    let id = args["id"].as_str().unwrap_or_default();
    let n = own(id)?;
    let (fields, clashes) = merge(&full(app, c, id)?, args, clean)?;
    if !fields.is_empty() {
        common::update(c, "templates", n, &fields)?;
    }
    Ok(json!({ "row": full(app, c, id)?, "clashes": clashes }))
}

/// Scripts and channels that used it go on with the free one.
pub fn delete(c: &Connection, id: &str) -> Out<()> {
    let n = own(id)?;
    if c.execute("DELETE FROM templates WHERE id = ?1", [n])? == 0 {
        return Err(user("error.gone"));
    }
    c.execute("UPDATE scripts SET template = ?2, rev = rev + 1 WHERE template = ?1", (id, FREE))?;
    c.execute("UPDATE channels SET template = ?2, rev = rev + 1 WHERE template = ?1", (id, FREE))?;
    c.execute("UPDATE ideas SET template = NULL, rev = rev + 1 WHERE template = ?1", [id])?;
    Ok(db::bump(c)?)
}

pub fn draft(app: &App, args: &Value) -> Rpc {
    let texts = common::texts(args, "texts", 5, common::TEXT)?;
    if texts.is_empty() {
        return Err(user("error.nothing"));
    }
    let (name, about, body) = ai::template(app, &texts, &app.env().lang)?;
    Ok(json!({ "name": clip(&name, common::TITLE), "about": clip(&about, ABOUT), "body": clip(&body, BODY) }))
}
