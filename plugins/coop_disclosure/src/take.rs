//! Puts in what was read from a document and chosen by the person. A place that got another value meanwhile is left alone and named.
use crate::business;
use crate::edit::Ed;
use crate::store;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};

fn tight(text: &str) -> String {
    text.split_whitespace().collect()
}

fn list<'a>(a: &'a Value, key: &str) -> &'a [Value] {
    a[key].as_array().map_or(&[], Vec::as_slice)
}

impl Ed<'_> {
    pub fn take(&self, id: i64, a: &Value) -> Rpc {
        self.open(id)?;
        let doc = s(a, "doc");
        let with_doc = |row: &Value| {
            let mut row = row.clone();
            row["doc"] = json!(doc);
            row
        };
        let (mut n, mut skipped) = (0, vec![]);
        for r in list(a, "rows") {
            let now = store::cell(self.c, id, &s(r, "item"), &s(r, "side"))?;
            if now.as_ref().is_some_and(|c| r["ver"].as_i64() != Some(c.ver)) {
                skipped.push(json!({ "item": r["item"], "side": r["side"], "mine": r["value"], "now": now.as_ref().map(|c| c.value), "ver": now.as_ref().map(|c| c.ver) }));
                continue;
            }
            let mut row = with_doc(r);
            row["ver"] = json!(now.map(|c| c.ver));
            self.value_put(id, &json!({ "rows": [row] }))?;
            n += 1;
        }
        for t in list(a, "texts") {
            let now = store::text(self.c, id, &s(t, "key"))?;
            if now.as_ref().is_some_and(|x| t["ver"].as_i64() != Some(x.ver)) {
                skipped.push(json!({ "item": t["key"], "side": a["side"], "mine": t["value"], "now": now.map(|x| x.value) }));
                continue;
            }
            let mut row = with_doc(t);
            row["ver"] = json!(now.map(|x| x.ver));
            self.text_put(id, &row)?;
            n += 1;
        }
        n += self.take_people(id, a)?;
        for m in list(a, "meetings") {
            self.take_meeting(id, &with_doc(m))?;
            n += 1;
        }
        for b in list(a, "businesses") {
            self.take_business(id, &s(a, "side"), &with_doc(b), &mut skipped)?;
            n += 1;
        }
        Ok(json!({ "n": n, "skipped": skipped }))
    }

    /// Officers and lines of the history. The same one is not put in twice.
    fn take_people(&self, id: i64, a: &Value) -> Out<usize> {
        for o in list(a, "officers") {
            let mut row = o.clone();
            if let Some(same) = store::officers(self.c, id)?.iter().find(|x| x["post"] == o["post"] && tight(&s(x, "name")) == tight(&s(o, "name"))) {
                row["id"] = same["id"].clone();
                if s(o, "career").is_empty() {
                    row["career"] = same["career"].clone();
                }
            }
            self.officer_put(id, &row)?;
        }
        for r in list(a, "records") {
            if !store::records(self.c, id)?.iter().any(|x| x["day"] == r["day"] && tight(&s(x, "body")) == tight(&s(r, "body"))) {
                self.record_put(id, r)?;
            }
        }
        Ok(list(a, "officers").len() + list(a, "records").len())
    }

    /// A meeting that is there already only gets what it did not have.
    fn take_meeting(&self, id: i64, m: &Value) -> Out<()> {
        let same = store::meetings(self.c, id)?.into_iter().find(|x| m["side"] == x.side && m["kind"] == x.kind && m["day"] == x.day && (x.time.is_empty() || s(m, "time").is_empty() || m["time"] == x.time));
        let Some(same) = same else { return self.meeting_put(id, m).map(drop) };
        let mut row = same.json();
        let ticked = same.plan_ok || same.closing_ok;
        for key in ["time", "place", "total", "present", "decided", "note", "doc", "spot"] {
            if row[key].is_null() || row[key] == "" {
                row[key] = m[key].clone();
            }
        }
        if !ticked {
            row["plan_ok"] = m["plan_ok"].clone();
            row["closing_ok"] = m["closing_ok"].clone();
        }
        self.meeting_put(id, &row).map(drop)
    }

    fn take_business(&self, id: i64, from: &str, b: &Value, skipped: &mut Vec<Value>) -> Out<()> {
        let kind = s(b, "type");
        let main = b["main"].as_bool().ok_or_else(|| user("error.undecided"))?;
        if store::table(self.c, id, &kind)?.is_none_or(|t| !t.live) {
            self.change("table.set", &json!({ "id": id, "type": kind, "on": true }))?;
        }
        let fixed = business::is_fixed(&kind);
        let found = store::businesses(self.c, id)?.into_iter().find(|x| x.kind == kind && if fixed { x.main == main } else { tight(&x.name) == tight(&s(b, "name")) });
        let row = match found {
            Some(x) => {
                if x.main != main {
                    self.c.execute("UPDATE businesses SET main = ?2, ver = ver + 1 WHERE id = ?1", params![x.id, main])?;
                }
                x.id
            }
            None => self.business_put(id, &json!({ "type": kind, "main": main, "name": b["name"] }))?["id"].as_i64().unwrap_or_default(),
        };
        for (part, side) in [("plan", if from == "approved" { "approved" } else { "result" }), ("done", if from == "book" { "book" } else { "result" })] {
            let Some(value) = b[part].as_i64() else { continue };
            let item = format!("biz.{row}.{part}");
            if let Some(now) = store::cell(self.c, id, &item, side)?.filter(|c| c.value != value) {
                skipped.push(json!({ "item": item, "side": side, "mine": value, "now": now.value, "ver": now.ver }));
                continue;
            }
            self.value_put(id, &json!({ "rows": [{ "item": item, "side": side, "value": value, "unit": b["unit"], "doc": b["doc"], "spot": b["spot"], "around": b["around"], "by": "rules" }] }))?;
        }
        Ok(())
    }
}
