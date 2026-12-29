//! Made-up purchases of the last three months, a few things to buy, and a note to try the reader on.
use crate::day;
use crate::db;
use crate::goods::pairs;
use crate::rpc::{Out, Rpc, user};
use crate::store::{Change, Ctx, Item};
use serde_json::{Value, json};

/// Days before today on which each thing of `sample.bought` was bought, in the order of that text.
const BOUGHT: [&[i64]; 7] = [&[29, 20, 11], &[22, 15, 8], &[12, 8, 4], &[40, 26, 12], &[88, 58, 28], &[80, 50, 20], &[17, 3]];

/// In any language: the app's may have changed after the note was put there.
pub fn is_memo(x: &Ctx, text: &str) -> bool {
    let text = text.trim();
    !text.is_empty() && crate::LANGS.iter().filter_map(|l| x.e.texts.raw(l, "sample.memo")).any(|m| m.trim() == text)
}

pub fn load(x: &Ctx) -> Rpc {
    if db::count(x.c, "SELECT count(*) FROM items", [])? > 0 {
        return Err(user("error.has_data"));
    }
    let mut ch = Change::new(x);
    let row = |name: &str, qty: &str| -> Out<Item> {
        let key = x.key(name);
        Ok(Item { aisle: x.place(&key, name)?, name: name.into(), key, qty: qty.into(), sample: true, added_at: x.now.ms, ..Item::default() })
    };
    for ((name, qty), days) in pairs(&x.t("sample.bought")).iter().zip(BOUGHT) {
        for ago in days {
            let on = day::plus(x.now.today, -ago);
            let at = day::noon(on);
            ch.insert(Item { on: Some((day::write(on), at)), added_at: at, ..row(name, qty)? })?;
        }
        ch.know(&x.key(name), name, true)?;
    }
    for (name, qty) in pairs(&x.t("sample.to_buy")) {
        ch.insert(row(&name, &qty)?)?;
        ch.know(&x.key(&name), &name, true)?;
    }
    let memo = x.t("sample.memo");
    x.put_draft(&memo, &Value::Null)?;
    db::bump(x.c)?;
    Ok(json!({ "memo": memo }))
}

/// Made-up rows, as `(id, rev)`.
pub fn rows(x: &Ctx) -> Out<Vec<(i64, i64)>> {
    Ok(db::all(x.c, "SELECT id, rev FROM items WHERE sample ORDER BY id", [], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

pub fn clear(x: &Ctx) -> Rpc {
    let n = x.c.execute("DELETE FROM items WHERE sample", [])?;
    x.c.execute("DELETE FROM things WHERE sample AND NOT EXISTS (SELECT 1 FROM items WHERE items.key = things.key)", [])?;
    let (text, preview) = x.draft()?;
    let from_memo = preview["text"].as_str().is_some_and(|t| is_memo(x, t));
    x.put_draft(if is_memo(x, &text) { "" } else { &text }, if from_memo { &Value::Null } else { &preview })?;
    db::bump(x.c)?;
    Ok(json!({ "n": n }))
}
