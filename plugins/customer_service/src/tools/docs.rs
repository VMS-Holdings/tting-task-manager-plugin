//! Folders answers are looked up in, and the FAQ and reply scripts made from inquiries.
use super::*;

pub const DOCUMENT: Edit = Edit {
    name: "edit_customer_service_document",
    about: "Changes the folders and files answers are looked up in. The user adds a single file in the Documents tab.",
    acts: &[
        Act::new(
            "add_folder",
            "Adds a vault folder and reads its files. An empty `folder` is the whole vault.",
            &["vault"],
            &["folder"],
        )
        .covers(&["docs.add_scope"]),
        Act::new("turn_on", "Looks in a folder or file again.", &["id"], &[])
            .covers(&["docs.set_scope"]),
        Act::new(
            "turn_off",
            "Stops looking in a folder or file for now.",
            &["id"],
            &[],
        )
        .covers(&["docs.set_scope"]),
        Act::new("read_again", "Reads the files that changed.", &[], &["id"])
            .covers(&["docs.reindex"]),
        Act::new(
            "remove",
            "Takes a folder or file off the list.",
            &["id"],
            &[],
        )
        .covers(&["docs.remove_scope"])
        .asks(),
    ],
    props: || {
        json!({
            "id": text("Id of a folder or a file from customer_service_documents"),
            "vault": text("Vault name"),
            "folder": text("Folder in the vault, from customer_service_documents with `folders`"),
        })
    },
    plan: document,
};

pub const ARTICLE: Edit = Edit {
    name: "edit_customer_service_article",
    about: "Changes the FAQ and reply scripts made from inquiries.",
    acts: &[
        Act::new(
            "make_articles",
            "Makes FAQ and reply scripts from the records of an object, with sources in the documents. It takes a few minutes and replaces unsaved drafts nobody changed.",
            &["object"],
            &["kind", "q"],
        )
        .covers(&["docs.kms_generate"]),
        Act::new(
            "change_article",
            "Changes the words of an article: `text` for a FAQ, `steps` for a script. [1] marks a source.",
            &["id"],
            &["title", "text", "steps"],
        )
        .covers(&["docs.kms_update"]),
        Act::new(
            "make_article_again",
            "Writes one article again from the documents.",
            &["id"],
            &[],
        )
        .covers(&["docs.kms_regenerate"]),
        Act::new(
            "save_articles",
            "Saves articles in the vault as Markdown: the ones in `ids`, or every draft.",
            &[],
            &["ids"],
        )
        .covers(&["docs.kms_save"]),
        Act::new(
            "article_to_task",
            "Makes a task from an article.",
            &["id"],
            &[],
        )
        .covers(&["docs.kms_to_task"]),
        Act::new("remove_article", "Removes an article.", &["id"], &[])
            .covers(&["docs.kms_delete"])
            .asks(),
    ],
    props: || {
        json!({
            "id": text("Id of an article from customer_service_documents"),
            "ids": texts("Article ids"),
            "object": text("Object id or name from customer_service_setup"),
            "kind": one_of(&["faq", "script"], "Default: both"),
            "q": text("Only records with this text"),
            "title": text(""),
            "text": text("The whole answer"),
            "steps": { "type": "array", "description": "Every step, in order", "items": object("", json!({ "label": text(""), "text": text("") }), &["text"]) },
        })
    },
    plan: article,
};

fn document(hub: &Arc<Hub>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let all = ask(hub, "docs", "scopes", json!({}))?;
    let of = |key: &str| pick(list_of(&all, "scopes"), key, "folder or file").cloned();
    let key = str_of(args, "id");
    let (method, a, said) = match act {
        "add_folder" => (
            "add_scope",
            json!({ "kind": "vault", "vault": args["vault"], "folder": args["folder"] }),
            "Added. Its files are being read.",
        ),
        "turn_on" | "turn_off" => (
            "set_scope",
            json!({ "id": of(key)?["id"], "enabled": act == "turn_on" }),
            "Saved.",
        ),
        "read_again" => {
            let id = if key.is_empty() {
                Value::Null
            } else {
                of(key)?["id"].clone()
            };
            ("reindex", json!({ "id": id }), "Started.")
        }
        _ => {
            let s = of(key)?;
            let id = s["id"].clone();
            let rows = vec![
                (say.t("alert.ui.name"), str_of(&s, "name").to_string()),
                (say.t("card.note"), say.t("card.remove_docs_note")),
            ];
            return Plan::ask(say.t("card.remove_docs"), rows, move |hub| {
                let v = ask(hub, "docs", "remove_scope", json!({ "id": id }))?;
                done("Removed.", v)
            });
        }
    };
    run(method, a, said)
}

fn run(method: &'static str, a: Value, said: &'static str) -> Out<Plan> {
    Plan::now(move |hub| {
        let v = ask(hub, "docs", method, a)?;
        if v["started"].is_boolean() {
            return begun(v);
        }
        done(said, v)
    })
}

fn article(hub: &Arc<Hub>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let id = str_of(args, "id").to_string();
    let on_article = [
        "change_article",
        "make_article_again",
        "article_to_task",
        "remove_article",
    ];
    if on_article.contains(&act) {
        let all = ask(hub, "docs", "kms_items", json!({}))?;
        let list = list_of(&all, "items");
        let item = list
            .iter()
            .find(|x| x["id"] == id.as_str())
            .ok_or_else(|| tell(format!("There is no article with the id {id}.")))?;
        if act == "make_article_again" && item["edited"] == true {
            return Err(tell(
                "This article was changed by hand, so it is not written again. Change it with `change_article`.",
            ));
        }
        if act == "remove_article" {
            let title = str_of(item, "title");
            let mut rows = vec![(say.t("docs.ui.title"), title.to_string())];
            if let Some(path) = item["saved_path"].as_str() {
                let left = say.with("card.article_note", &[("path", path.into())]);
                rows.push((say.t("card.note"), left));
            }
            return Plan::ask(say.t("card.remove_article"), rows, move |hub| {
                let v = ask(hub, "docs", "kms_delete", json!({ "id": id }))?;
                done("Removed.", v)
            });
        }
    }
    let (method, a, said) = match act {
        "make_articles" => (
            "kms_generate",
            json!({ "object": args["object"], "kind": args["kind"], "q": args["q"] }),
            "Started.",
        ),
        "change_article" => (
            "kms_update",
            inquiries::without_action(args),
            "Saved in the plugin. `save_articles` writes it to the vault.",
        ),
        "make_article_again" => ("kms_regenerate", json!({ "id": id }), "Started."),
        "save_articles" => ("kms_save", json!({ "ids": args["ids"] }), "Saved."),
        _ => ("kms_to_task", json!({ "id": id }), "Made a task."),
    };
    run(method, a, said)
}
