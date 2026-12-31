//! The checklists that come with the plugin. Their words are `ready.<key>.<question>`, and that name is also the id of the question.
use crate::form;
use crate::store::Cx;
use plugin_kit::rpc::{Out, user};
use plugin_kit::serde_json::{Value, json};

pub const KEYS: &[(&str, &str)] = &[
    ("incoming", "quality"), ("process", "quality"), ("outgoing", "quality"), ("nonconformity", "quality"),
    ("five", "safety"), ("round", "safety"), ("permit", "safety"), ("hot", "safety"),
];

struct Words<'a> {
    cx: &'a Cx<'a>,
    key: &'a str,
}

impl Words<'_> {
    fn t(&self, name: &str) -> String {
        self.cx.t(&format!("ready.{}.{name}", self.key), &[])
    }

    fn item(&self, name: &str, kind: &str, must: bool) -> Value {
        json!({ "id": name, "ask": self.t(name), "type": kind, "must": must })
    }

    fn option(&self, id: &str, key: &str, score: f64, color: &str, flag: bool) -> Value {
        json!({ "id": id, "text": self.cx.t(key, &[]), "score": score, "color": color, "flag": flag, "na": id == "x" })
    }

    fn pick(&self, name: &str, options: Vec<Value>) -> Value {
        let mut q = self.item(name, "choice", true);
        q["options"] = json!(options);
        q
    }

    /// Yes, no, not applicable. No is the problem.
    fn yes(&self, name: &str) -> Value {
        self.pick(name, vec![self.option("y", "common.yes", 1.0, "green", false), self.option("n", "common.no", 0.0, "red", true), self.option("x", "common.na", 0.0, "blue", false)])
    }

    /// No, yes. Yes is the problem and wants a note.
    fn defect(&self, name: &str) -> Value {
        let q = self.pick(name, vec![self.option("n", "common.no", 1.0, "green", false), self.option("y", "common.yes", 0.0, "red", true)]);
        with_note(q, &["y"])
    }

    /// Pass, with conditions, fail.
    fn judge(&self, name: &str) -> Value {
        let q = self.pick(name, vec![
            self.option("pass", "ready.answer.pass", 1.0, "green", false),
            self.option("part", "ready.answer.part", 0.5, "yellow", false),
            self.option("fail", "ready.answer.fail", 0.0, "red", true),
        ]);
        with_note(q, &["part", "fail"])
    }

    fn measure(&self, name: &str, samples: i64) -> Value {
        let mut q = self.item(name, "measure", true);
        q["samples"] = json!(samples);
        q["spec"] = json!({ "unit": "mm" });
        q["help"] = json!(self.cx.t("ready.answer.again", &[]));
        q
    }

    fn stock(&self, name: &str) -> Value {
        let mut q = self.item(name, "text", false);
        q["stock"] = json!(true);
        q
    }

    fn text(&self, name: &str) -> Value {
        self.item(name, "text", false)
    }

    /// Texts beginning with the name of the list, in their colors, without points.
    fn kinds(&self, name: &str, colors: &[(&str, &str)]) -> Value {
        self.pick(name, colors.iter().map(|(id, color)| self.option(id, &format!("ready.{}.{name}_{id}", self.key), 0.0, color, false)).collect())
    }

    fn sign(&self) -> Value {
        let mut q = self.item("sign", "signature", true);
        q["ask"] = json!(self.cx.t("ready.answer.sign", &[]));
        q
    }

    fn page(&self, name: &str, items: Vec<Value>) -> Value {
        self.page_of(name, vec![("", false, items)])
    }

    fn page_of(&self, name: &str, sections: Vec<(&str, bool, Vec<Value>)>) -> Value {
        let sections: Vec<Value> = sections
            .into_iter()
            .map(|(title, gate, items)| json!({ "title": if title.is_empty() { String::new() } else { self.t(title) }, "gate": gate, "items": items }))
            .collect();
        json!({ "title": self.t(name), "sections": sections })
    }

    fn all(&self, names: &[&str]) -> Vec<Value> {
        names.iter().map(|n| self.yes(n)).collect()
    }
}

fn with_note(mut q: Value, options: &[&str]) -> Value {
    q["rules"] = json!([{ "when": { "op": "is", "options": options }, "need": { "note": true }, "items": [] }]);
    q
}

fn and(mut a: Vec<Value>, b: Value) -> Vec<Value> {
    a.push(b);
    a
}

pub fn name(cx: &Cx, key: &str) -> String {
    cx.t(&format!("ready.{key}.name"), &[])
}

pub fn about(cx: &Cx, key: &str) -> String {
    cx.t(&format!("ready.{key}.about"), &[])
}

/// The form of one of them, in the person's language.
pub fn form(cx: &Cx, key: &str) -> Out<Value> {
    let w = Words { cx, key };
    let (mut cover, mut approval) = (vec![], false);
    let pages = match key {
        "incoming" => {
            (cover, approval) = (vec![w.text("supplier"), w.text("order"), w.stock("material"), w.item("amount", "number", false)], true);
            vec![
                w.page_of("p_check", vec![
                    ("s_look", false, ["spec", "color", "shape", "label", "package"].map(|n| w.judge(n)).into()),
                    ("s_size", false, vec![w.measure("size", 5)]),
                ]),
                w.page("p_defect", vec![w.defect("minor"), w.defect("major")]),
                w.page("p_end", vec![w.judge("verdict"), w.text("opinion"), w.sign()]),
            ]
        }
        "process" => {
            cover = vec![w.stock("product"), w.text("lot"), w.text("machine")];
            vec![
                w.page("p_ready", w.all(&["standard", "machine_ok", "material_ok"])),
                w.page_of("p_check", vec![
                    ("s_size", false, vec![w.measure("size1", 5), w.measure("size2", 3)]),
                    ("s_look", false, w.all(&["scratch", "edge", "first"])),
                ]),
                w.page("p_end", vec![w.text("opinion"), w.sign()]),
            ]
        }
        "outgoing" => {
            cover = vec![w.stock("product"), w.text("lot"), w.item("amount", "number", false)];
            vec![
                w.page("p_check", w.all(&["same", "count", "label", "lot_label", "package", "look", "papers"])),
                w.page("p_end", vec![w.judge("verdict"), w.text("opinion"), w.sign()]),
            ]
        }
        "nonconformity" => {
            let rank = [("low", "gray"), ("medium", "blue"), ("high", "yellow"), ("urgent", "red")];
            let kind = [("material", "gray"), ("size", "gray"), ("look", "gray"), ("label", "gray"), ("work", "gray"), ("other", "gray")];
            vec![
                w.page("p_found", vec![
                    w.kinds("kind", &kind), w.kinds("rank", &rank), w.item("where", "text", true), w.text("step"),
                    w.item("what", "text", true), w.item("photo", "photo", false),
                ]),
                w.page("p_todo", vec![w.item("todo", "text", true)]),
                w.page("p_result", vec![w.text("result"), w.yes("effect"), w.sign()]),
            ]
        }
        "five" => {
            let asks = ["trained", "rules", "report", "emergency", "aid", "lead", "method", "traffic", "tools", "substance", "crew", "ppe", "access", "heavy"];
            vec![w.page("p_check", and(w.all(&asks), w.sign()))]
        }
        "round" => vec![
            w.page("p_way", w.all(&["aisle", "exit", "exit_sign", "extinguisher"])),
            w.page("p_machine", w.all(&["panel", "cord", "guard", "stop"])),
            w.page("p_people", w.all(&["ppe", "chemical", "sheet", "tidy"])),
        ],
        "permit" => vec![
            w.page("p_place", w.all(&["weather", "tidy", "isolated", "valve", "sign_up"])),
            w.page("p_work", w.all(&["skilled", "tools", "air", "power", "breath", "ppe"])),
        ],
        "hot" => vec![
            w.page_of("p_before", vec![
                ("s_fire", true, w.all(&["extinguisher", "hydrant", "watcher", "alarm"])),
                ("s_place", true, w.all(&["burnable", "cover", "floor", "drain", "gas", "vent", "ppe"])),
            ]),
            w.page("p_after", and(w.all(&["ember", "wait", "tidy"]), w.sign())),
        ],
        _ => return Err(user("error.gone")),
    };
    form::check(&json!({ "description": about(cx, key), "approval": approval, "cover": cover, "pages": pages }))?.map_err(|_| user("error.invalid"))
}
