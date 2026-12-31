//! Risks that are common in four lines of work, ready to be put in a register as drafts.
use crate::store::Cx;
use plugin_kit::serde_json::{Value, json};

/// Likelihood, severity and the types of the controls. The words are one line of each language: title|hazard|category|control|...
type Row = (i64, i64, &'static [&'static str]);

const PACKS: &[(&str, [Row; 6])] = &[
    ("metal", [
        (3, 5, &["engineer", "admin", "admin"]),
        (4, 3, &["engineer", "ppe"]),
        (3, 4, &["isolate", "admin"]),
        (4, 3, &["engineer", "ppe"]),
        (3, 3, &["replace", "engineer", "ppe"]),
        (3, 4, &["engineer", "admin"]),
    ]),
    ("food", [
        (4, 3, &["admin", "ppe", "engineer"]),
        (3, 5, &["engineer", "admin"]),
        (3, 4, &["engineer", "ppe"]),
        (3, 4, &["replace", "isolate", "ppe"]),
        (4, 2, &["engineer", "admin"]),
        (2, 5, &["engineer", "admin"]),
    ]),
    ("store", [
        (3, 5, &["isolate", "engineer", "admin"]),
        (3, 4, &["engineer", "admin"]),
        (4, 3, &["replace", "admin"]),
        (2, 5, &["engineer", "admin"]),
        (3, 4, &["engineer", "admin"]),
        (2, 5, &["engineer", "admin", "admin"]),
    ]),
    ("repair", [
        (3, 5, &["isolate", "admin"]),
        (3, 5, &["engineer", "ppe"]),
        (3, 4, &["isolate", "admin", "admin"]),
        (2, 5, &["engineer", "admin", "admin"]),
        (3, 5, &["isolate", "ppe"]),
        (3, 3, &["replace", "admin"]),
    ]),
];

pub fn all(cx: &Cx) -> Vec<Value> {
    PACKS.iter().map(|(key, rows)| {
        let risks: Vec<Value> = rows.iter().enumerate().map(|(n, (likelihood, severity, types))| {
            let words = cx.list(&format!("pack.{key}.r{}", n + 1));
            let word = |i: usize| words.get(i).cloned().unwrap_or_default();
            let controls: Vec<Value> = types.iter().enumerate().map(|(i, kind)| json!({ "name": word(i + 3), "type": kind })).collect();
            json!({ "title": word(0), "hazard": word(1), "category": word(2), "likelihood": likelihood, "severity": severity, "controls": controls })
        }).collect();
        json!({ "key": key, "name": cx.t(&format!("pack.{key}.name"), &[]), "risks": risks })
    }).collect()
}
