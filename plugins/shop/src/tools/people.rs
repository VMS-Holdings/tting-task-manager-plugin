//! Buyers and their inquiries. An assistant knows a buyer by the number, never by the contact.
use super::desk::pick;
use super::{Act, Done, Edit, Plan, Say, one_of, tell, text};
use crate::app::App;
use crate::buyers;
use crate::inquiries::{self, KINDS};
use crate::rpc::{Out, must, opt, s, yes};
use crate::util::clip;
use serde_json::{Value, json};
use std::sync::Arc;

pub const BUYER: Edit = Edit {
    name: "edit_shop_buyer",
    about: "Changes what is kept about buyers.",
    acts: &[
        Act::new("note", "Adds a line to the memo of a buyer. What is there stays.", &["buyer", "text"], &[]),
        Act::new("merge", "Makes one buyer of two that are one person: orders, inquiries and memos go to `buyer`, and `other` is gone.", &["buyer", "other"], &[]).asks(),
        Act::new("not_same", "Notes that two buyers who look like one person are two.", &["buyer", "other"], &[]),
    ],
    props: || {
        json!({ "buyer": text("Buyer number such as C0012, from shop_buyers."), "other": text("Number of the other buyer."), "text": text("What to remember. No phone number, email or address.") })
    },
    plan: buyer,
};

const NOTE: usize = 1000;

fn buyer(app: &Arc<App>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let all = buyers::list(&app.db()?)?;
    let find = |k: &str| {
        let no = must(args, k)?;
        all.iter().find(|r| s(r, "no").eq_ignore_ascii_case(&no) || r["id"] == json!(no)).ok_or_else(|| tell(format!("No buyer `{no}`. Take the `no` from shop_buyers.")))
    };
    let one = find("buyer")?;
    let id = s(one, "id");
    if act == "note" {
        let note = [s(one, "note"), must(args, "text")?].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\n");
        if note.chars().count() > NOTE {
            return Err(tell(format!("The memo of a buyer holds {NOTE} characters, and this would be longer.")));
        }
        return Plan::now(move |app| {
            app.call("buyers.note", &json!({ "id": id, "note": note }))?;
            Ok(Done::new("Added to the memo.", Value::Null))
        });
    }
    let other = find("other")?;
    let gone = s(other, "id");
    if id == gone {
        return Err(tell("`buyer` and `other` are the same buyer."));
    }
    if act == "not_same" {
        return Plan::now(move |app| {
            app.call("buyers.not_same", &json!({ "a": id, "b": gone }))?;
            Ok(Done::new("Noted.", Value::Null))
        });
    }
    let who = |r: &Value| [s(r, "no"), s(r, "name"), s(r, "tel"), s(r, "email")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
    let rows = vec![(say.t("card.keep"), vec![who(one)]), (say.t("card.gone"), vec![who(other)]), (say.t("card.note"), vec![say.t("card.merge_note")])];
    Plan::ask(say.t("card.merge"), rows, move |app| {
        app.call("buyers.merge", &json!({ "keep": id, "gone": gone }))?;
        Ok(Done::new("One buyer now.", Value::Null))
    })
}

pub const INQUIRY: Edit = Edit {
    name: "edit_shop_inquiry",
    about: "Answers inquiries and keeps them in order.",
    acts: &[
        Act::new("pull", "Reads new inquiries now, from every source that is on or from one.", &[], &["source"]),
        Act::new("add", "Adds an inquiry the user pasted, to a source of the kind `file`.", &["source", "message"], &[]),
        Act::new("draft", "Writes the draft answer. It is not sent, and a draft a person wrote is not replaced.", &["id", "text"], &[]).outside(),
        Act::new("send", "Sends the answer to the writer, where the inquiry came from. Without `text` the draft is sent.", &["id"], &["text", "again"]).asks(),
        Act::new("finish", "Closes an inquiry. With `text`, notes that this was answered somewhere else.", &["id"], &["text"]),
        Act::new("reopen", "Puts an inquiry back among the ones that wait.", &["id"], &[]),
        Act::new("kind", "Corrects what it is about.", &["id", "kind"], &[]),
        Act::new("task", "Makes a task of it in the app.", &["id"], &[]),
    ],
    props: || {
        json!({
            "id": text("The `id` of an inquiry, from shop_inquiries."), "text": text("The answer, in the writer's language. Plain text."), "source": text("Name of one source, from shop_setup."),
            "message": text("What the buyer wrote, word for word."),
            "again": { "type": "boolean", "description": "Sends although the answer before may have arrived (`tried`)." }, "kind": one_of(&KINDS, "What it is about."),
        })
    },
    plan: inquiry,
};

const HIDDEN: [&str; 4] = ["[name]", "[phone]", "[email]", "[address]"];
const ANSWER: usize = 4000;

fn inquiry(app: &Arc<App>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let c = app.db()?;
    let inlets = inquiries::inlet_rows(&c)?;
    if act == "add" {
        let name = must(args, "source")?;
        let of = pick("inquiry source", &name, &inlets, |x| x["id"].as_str().unwrap_or_default(), |x| vec![s(x, "name")])?;
        if of["kind"] != "file" {
            return Err(tell(format!("Inquiries of {} are read from there. Use `pull`.", s(of, "name"))));
        }
        let of = json!({ "inlet_id": of["id"], "text": args["message"] });
        return Plan::now(move |app| Ok(Done::new("Added.", app.call("inquiries.paste", &of)?)));
    }
    if act == "pull" {
        let ids = match opt(args, "source") {
            None => vec![],
            Some(name) => {
                let of = inlets.iter().find(|i| i["id"] == json!(name) || s(i, "name").to_lowercase() == name.to_lowercase());
                vec![of.map(|i| s(i, "id")).ok_or_else(|| tell(format!("No source is called `{name}`. There are: {}", inlets.iter().map(|i| s(i, "name")).collect::<Vec<_>>().join(", "))))?]
            }
        };
        return Plan::now(move |app| {
            let r = app.call("inquiries.pull", &json!({ "ids": ids }))?;
            let said = format!("{} new inquiries.", r["n"].as_i64().unwrap_or(0));
            Ok(Done::of(r, said))
        });
    }
    let id = must(args, "id")?;
    let row = inquiries::rows(&c, 5000, false)?.into_iter().find(|r| r["id"] == json!(id)).ok_or_else(|| tell(format!("No inquiry `{id}`. Take the `id` from shop_inquiries.")))?;
    let given = opt(args, "text");
    let waits = || if row["state"] == "new" { Ok(()) } else { Err(tell("The inquiry is answered or closed already.")) };
    if let Some(word) = HIDDEN.iter().find(|h| given.as_ref().is_some_and(|t| t.contains(**h))) {
        return Err(tell(format!("`{word}` stands for something hidden from you. Write the answer without it.")));
    }
    match act {
        "draft" => {
            waits()?;
            let text = given.unwrap_or_default();
            Plan::now(move |app| {
                inquiries::offer_draft(&app.db()?, &id, &text)?;
                Ok(Done::new("The draft is written. It is not sent.", json!({ "id": id })))
            })
        }
        "send" => {
            waits()?;
            let inlet = inlets.iter().find(|i| i["id"] == row["inlet_id"]).ok_or_else(|| tell("The place it came from was removed."))?;
            if inlet["kind"] == "file" {
                return Err(tell(format!("{} takes no answers from here. The user answers there; then `finish` with the text.", s(inlet, "name"))));
            }
            let text = given.or(opt(&row, "draft")).ok_or_else(|| tell("There is no draft. Give `text`."))?;
            if text.chars().count() > ANSWER {
                return Err(tell(format!("An answer can be {ANSWER} characters long.")));
            }
            let (tried, again) = (row["tried"].is_object(), yes(args, "again"));
            if tried && !again {
                return Err(tell("An answer was sent before and nobody knows whether it arrived. Ask the user to look; then use `again`."));
            }
            let asked = row["talk"].as_array().and_then(|t| t.iter().rev().find(|m| m["me"] == false)).map(|m| s(m, "text")).unwrap_or_default();
            let to = [s(&row, "who"), s(inlet, "name")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
            let mut rows = vec![(say.t("card.to"), vec![to]), (say.t("card.asked"), vec![clip(&asked, 500)]), (say.t("card.reply"), vec![text.clone()])];
            if tried {
                rows.push((say.t("card.note"), vec![say.t("card.again")]));
            }
            Plan::ask(say.t("card.answer"), rows, move |app| {
                let r = app.call("inquiries.send", &json!({ "id": id, "text": text, "again": again }))?;
                Ok(Done::of(r, "Sent."))
            })
        }
        "finish" => {
            if given.is_some() || row["state"] == "done" {
                waits()?;
            }
            Plan::now(move |app| {
                let args = match given {
                    Some(text) => json!({ "id": id, "state": "sent", "text": text }),
                    None => json!({ "id": id }),
                };
                app.call("inquiries.finish", &args)?;
                Ok(Done::new("Closed.", json!({ "id": id })))
            })
        }
        "task" => Plan::now(move |app| Ok(Done::new("There is a task now.", app.call("inquiries.task", &json!({ "id": id }))?))),
        _ => {
            let (method, args) = if act == "kind" { ("inquiries.kind_set", json!({ "id": id, "kind": args["kind"] })) } else { ("inquiries.reopen", json!({ "id": id })) };
            Plan::now(move |app| {
                app.call(method, &args)?;
                Ok(Done::new("Saved.", json!({ "id": id })))
            })
        }
    }
}
