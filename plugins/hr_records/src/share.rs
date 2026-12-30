//! What other plugins may ask for: who is employed, where and since when. Contacts, notes, leaves and reasons stay here.
use crate::app::App;
use crate::book::COMPANY;
use crate::day;
use crate::rpc::Rpc;
use serde_json::{Value, json};

pub fn staff(app: &App) -> Rpc {
    let book = app.book(&app.db()?)?;
    let today = day::today();
    let people: Vec<Value> = book
        .people
        .iter()
        .filter(|p| !p.sample)
        .map(|p| {
            let left = book.exit(p.id).map(|e| e.0);
            let on = left.map_or(today, |l| l.min(today)).max(p.joined);
            let dept = book.org_on(p, on).filter(|o| *o != COMPANY).and_then(|o| book.org(o)).filter(|o| !o.sample).map(|o| &o.name);
            json!({ "id": p.id.to_string(), "name": p.name, "dept": dept, "joined": day::write(p.joined), "left": left.map(day::write) })
        })
        .collect();
    Ok(json!({ "people": people }))
}
