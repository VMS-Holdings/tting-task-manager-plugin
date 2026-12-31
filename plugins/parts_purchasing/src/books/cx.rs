//! What every method works with: the connection, today, the texts, and rows of tables as they are stored.
use crate::books::clock;
use crate::num;
use chrono::NaiveDate;
use plugin_kit::rpc::{BAD_PARAMS, Fault, Out, user};
use plugin_kit::rusqlite::types::{Value as Sql, ValueRef};
use plugin_kit::rusqlite::{Connection, Params, params_from_iter};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{Env, db};

pub struct Cx<'a> {
    pub env: &'a Env,
    pub c: &'a Connection,
    pub today: NaiveDate,
    /// Today as it is stored.
    pub day: String,
}

/// An error with values in its text.
pub fn fault(key: &str, vars: Value) -> Fault {
    user(format!("{key}|{vars}"))
}

pub fn gone() -> Fault {
    user("error.gone")
}

pub fn opt_id(args: &Value, key: &str) -> Option<i64> {
    args[key].as_i64()
}

pub fn id(args: &Value, key: &str) -> Out<i64> {
    opt_id(args, key).ok_or_else(|| Fault(BAD_PARAMS, format!("{key} is required")))
}

pub fn list<'v>(args: &'v Value, key: &str) -> &'v [Value] {
    args[key].as_array().map_or(&[], Vec::as_slice)
}

impl<'a> Cx<'a> {
    pub fn new(env: &'a Env, c: &'a Connection) -> Self {
        let today = clock::today();
        Cx {
            env,
            c,
            today,
            day: today.to_string(),
        }
    }

    pub fn t(&self, key: &str) -> String {
        self.env.texts.t(&self.env.lang, key, &[])
    }

    /// An error of ours as people read it, to put it inside another one.
    pub fn say(&self, e: &Fault) -> String {
        let (key, vars) = e.1.split_once('|').unwrap_or((&e.1, "{}"));
        let vars: Map<String, Value> = plugin_kit::serde_json::from_str(vars).unwrap_or_default();
        let vars: Vec<(&str, String)> = vars
            .iter()
            .map(|(k, v)| {
                (
                    k.as_str(),
                    v.as_str().map_or_else(|| v.to_string(), String::from),
                )
            })
            .collect();
        self.env.texts.t(&self.env.lang, key, &vars)
    }

    pub fn row(&self, table: &str, id: i64) -> Out<Option<Row>> {
        Ok(self
            .rows(&format!("SELECT * FROM {table} WHERE id = ?1"), [id])?
            .pop())
    }

    /// The row of a document that has to be there.
    pub fn need(&self, table: &str, id: i64) -> Out<Row> {
        self.row(table, id)?.ok_or_else(gone)
    }

    pub fn rows(&self, sql: &str, p: impl Params) -> Out<Vec<Row>> {
        let mut q = self.c.prepare_cached(sql)?;
        let names: Vec<String> = q.column_names().map(String::from).collect();
        let found = q.query_map(p, |r| {
            let mut out = Map::new();
            for (i, name) in names.iter().enumerate() {
                let v = match r.get_ref(i)? {
                    ValueRef::Integer(n) => json!(n),
                    ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                    ValueRef::Real(n) => json!(n),
                    _ => Value::Null,
                };
                out.insert(name.clone(), v);
            }
            Ok(Row(out))
        })?;
        Ok(found.collect::<Result<_, _>>()?)
    }

    pub fn count(&self, sql: &str, p: impl Params) -> Out<i64> {
        Ok(db::count(self.c, sql, p)?)
    }

    pub fn run(&self, sql: &str, p: impl Params) -> Out<usize> {
        Ok(self.c.prepare_cached(sql)?.execute(p)?)
    }

    pub fn insert(&self, table: &str, row: &Row) -> Out<i64> {
        let keys: Vec<&str> = row.0.keys().map(String::as_str).collect();
        let marks: Vec<String> = (1..=keys.len()).map(|i| format!("?{i}")).collect();
        let sql = format!(
            "INSERT INTO {table} ({}) VALUES ({})",
            keys.join(", "),
            marks.join(", ")
        );
        self.run(&sql, params_from_iter(row.0.values().map(sql_of)))?;
        Ok(self.c.last_insert_rowid())
    }

    /// Everything the row holds.
    pub fn update(&self, table: &str, id: i64, row: &Row) -> Out<()> {
        let sets: Vec<String> = row
            .0
            .keys()
            .enumerate()
            .map(|(i, k)| format!("{k} = ?{}", i + 2))
            .collect();
        let all = std::iter::once(Sql::Integer(id)).chain(row.0.values().map(sql_of));
        self.run(
            &format!("UPDATE {table} SET {} WHERE id = ?1", sets.join(", ")),
            params_from_iter(all),
        )?;
        Ok(())
    }

    /// A few columns of a document, and its number of changes.
    pub fn set(&self, table: &str, id: i64, cols: Value) -> Out<()> {
        self.update(table, id, &Row::of(cols))?;
        self.run(
            &format!("UPDATE {table} SET ver = ver + 1 WHERE id = ?1"),
            [id],
        )?;
        Ok(())
    }

    pub fn pref(&self, key: &str) -> Out<Value> {
        let v: Option<String> = db::one(
            self.c,
            "SELECT value FROM prefs WHERE key = ?1",
            [key],
            |r| r.get(0),
        )?;
        Ok(v.and_then(|s| plugin_kit::serde_json::from_str(&s).ok())
            .unwrap_or(Value::Null))
    }

    pub fn put_pref(&self, key: &str, value: &Value) -> Out<()> {
        let sql = "INSERT INTO prefs (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value";
        self.run(sql, (key, value.to_string()))?;
        Ok(())
    }

    pub fn base(&self) -> Out<String> {
        let first = if self.env.lang == "ko" { "KRW" } else { "USD" };
        Ok(self.pref("base")?.as_str().unwrap_or(first).into())
    }

    /// The largest total that needs no approval, in the smallest unit of the base currency.
    pub fn limit(&self) -> Out<Option<i64>> {
        let base = self.base()?;
        Ok(self
            .pref("limit")?
            .as_str()
            .and_then(|s| num::parse(s, num::digits(&base))))
    }

    pub fn answer_days(&self) -> Out<i64> {
        Ok(self.pref("late_days")?.as_i64().unwrap_or(3))
    }

    pub fn ship(&self, id: i64) -> Out<Value> {
        let name: Option<String> =
            db::one(self.c, "SELECT name FROM ships WHERE id = ?1", [id], |r| {
                r.get(0)
            })?;
        Ok(json!({ "id": id, "name": name.unwrap_or_default() }))
    }
}

pub fn sql_of(v: &Value) -> Sql {
    match v {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer((*b).into()),
        Value::Number(n) => n.as_i64().map_or(Sql::Null, Sql::Integer),
        Value::String(s) => Sql::Text(s.clone()),
        other => Sql::Text(other.to_string()),
    }
}

/// One row as stored: whole numbers and texts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row(pub Map<String, Value>);

impl Row {
    pub fn of(v: Value) -> Self {
        match v {
            Value::Object(m) => Row(m),
            _ => Row::default(),
        }
    }

    pub fn s(&self, key: &str) -> &str {
        self.0.get(key).and_then(Value::as_str).unwrap_or_default()
    }

    pub fn n(&self, key: &str) -> i64 {
        self.o(key).unwrap_or(0)
    }

    pub fn o(&self, key: &str) -> Option<i64> {
        self.0.get(key).and_then(Value::as_i64)
    }

    /// A text that may be missing, such as a day.
    pub fn d(&self, key: &str) -> Option<&str> {
        self.0.get(key).and_then(Value::as_str)
    }

    pub fn on(&self, key: &str) -> bool {
        self.n(key) != 0 || self.0.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    pub fn v(&self, key: &str) -> Value {
        self.0.get(key).cloned().unwrap_or(Value::Null)
    }

    /// A column that holds JSON.
    pub fn j(&self, key: &str) -> Value {
        plugin_kit::serde_json::from_str(self.s(key)).unwrap_or(Value::Null)
    }

    pub fn put(&mut self, key: &str, v: impl Into<Value>) {
        self.0.insert(key.into(), v.into());
    }

    pub fn without(mut self, keys: &[&str]) -> Self {
        for k in keys {
            self.0.remove(*k);
        }
        self
    }

    /// Only these columns.
    pub fn only(&self, keys: &[&str]) -> Self {
        Row(keys
            .iter()
            .filter_map(|k| Some((k.to_string(), self.0.get(*k)?.clone())))
            .collect())
    }
}

pub fn user_closed() -> Fault {
    user("error.case_closed")
}
