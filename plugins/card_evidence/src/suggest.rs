//! Offers a purpose and a project for card uses that have none. Nothing is stored in the card until a person takes it.
use crate::ask;
use crate::book::{Book, Card};
use crate::edit;
use plugin_kit::App;
use plugin_kit::db::bump;
use plugin_kit::rpc::Rpc;
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

struct Offer {
    card: i64,
    purpose: Option<i64>,
    project: Option<i64>,
    why: String,
    by: &'static str,
}

fn is_blank(card: &Card) -> bool {
    card.place == "list"
        && !card.locked()
        && matches!(card.splits.as_slice(), [l] if l.purpose.is_none() || l.project.is_none())
}

/// What the same shop was used for the last time.
fn from_past(book: &Book, latest: &HashMap<&str, &Card>, card: &Card, said: &str) -> Option<Offer> {
    let line = latest.get(card.shop_key.as_str())?.splits.first()?;
    let project = book.project(line.project).filter(|p| p.open).map(|p| p.id);
    let now = &card.splits[0];
    let news = (now.purpose.is_none() && line.purpose.is_some())
        || (now.project.is_none() && project.is_some());
    news.then(|| Offer {
        card: card.id,
        purpose: line.purpose,
        project,
        why: said.to_string(),
        by: "past",
    })
}

/// Without `ids` all that are not filled in, the latest 200. The model is asked only about shops nothing is known of.
pub fn run(app: &App, args: &Value) -> Rpc {
    let book = Book::read(&app.db()?)?;
    let mut wanted: Vec<&Card> = match args["ids"].as_array() {
        Some(_) => edit::ids(args, "ids")?
            .iter()
            .filter_map(|id| book.card(*id))
            .filter(|c| is_blank(c))
            .collect(),
        None => book.cards.iter().filter(|c| is_blank(c)).collect(),
    };
    wanted.sort_by_key(|c| std::cmp::Reverse((c.when(), c.id)));
    wanted.truncate(edit::MOST);

    let mut latest: HashMap<&str, &Card> = HashMap::new();
    for card in book
        .cards
        .iter()
        .filter(|c| c.place == "list" && c.splits.first().is_some_and(|l| l.purpose.is_some()))
    {
        let there = latest.entry(&card.shop_key).or_insert(card);
        if (card.when(), card.id) > (there.when(), there.id) {
            *there = card;
        }
    }
    let said = app.t("detail.suggest_past", &[]);
    let mut offers: Vec<Offer> = wanted
        .iter()
        .filter_map(|c| from_past(&book, &latest, c, &said))
        .collect();
    let left: Vec<&Card> = wanted
        .iter()
        .filter(|c| c.splits[0].purpose.is_none() && offers.iter().all(|o| o.card != c.id))
        .copied()
        .collect();
    let mut by_model = false;
    if !left.is_empty() && !book.purposes.is_empty() {
        let uses: Vec<Value> = left.iter().enumerate().map(|(n, c)| json!({ "n": n, "shop": c.shop, "day": c.day, "amount": crate::money::show(c.amount, &c.currency, "en"), "trade": c.trade })).collect();
        let purposes: Vec<&str> = book.purposes.iter().map(|p| p.name.as_str()).collect();
        let projects: Vec<&str> = book
            .projects
            .iter()
            .filter(|p| p.open)
            .map(|p| p.name.as_str())
            .collect();
        if let Some(answers) = ask::purposes(app, &uses, &purposes, &projects) {
            by_model = true;
            for (n, purpose, project, why) in answers {
                let Some(card) = left
                    .get(n)
                    .filter(|c| offers.iter().all(|o| o.card != c.id))
                else {
                    continue;
                };
                // A name that is not on the list is not taken for one that looks like it.
                let purpose = book
                    .purposes
                    .iter()
                    .find(|p| p.name == purpose)
                    .map(|p| p.id);
                let project = book
                    .projects
                    .iter()
                    .find(|p| p.open && p.name == project)
                    .map(|p| p.id);
                if purpose.is_some() || project.is_some() {
                    offers.push(Offer {
                        card: card.id,
                        purpose,
                        project,
                        why,
                        by: "model",
                    });
                }
            }
        }
    }
    let ids: Vec<i64> = wanted.iter().map(|c| c.id).collect();
    app.write(|c| {
        for id in &ids {
            c.execute("DELETE FROM suggestions WHERE card = ?1", [id])?;
        }
        let mut n = 0;
        for o in &offers {
            // The answer took a while: what was removed meanwhile is offered to nobody.
            n += c.execute(
                "INSERT INTO suggestions (card, purpose, project, why, by) SELECT ?1, (SELECT id FROM purposes WHERE id = ?2), (SELECT id FROM projects WHERE id = ?3), ?4, ?5 WHERE EXISTS (SELECT 1 FROM cards WHERE id = ?1)",
                (o.card, o.purpose, o.project, &o.why, o.by),
            )?;
        }
        bump(c)?;
        Ok(json!({ "n": n, "by_model": by_model }))
    })
}
