//! card_evidence: puts proof and a project to every use of a card, and finds what is missing or there twice.
mod app;
mod ask;
mod book;
mod cards;
mod checks;
mod dates;
mod edit;
mod export;
mod files;
mod fonts;
mod gives;
mod headings;
mod import;
mod inbox;
mod money;
mod others;
mod paint;
mod pictures;
mod projects;
mod purposes;
mod reader;
mod requests;
mod rules;
mod sample;
mod sheet;
mod state;
mod suggest;
mod table;
#[cfg(test)]
mod tests;
mod tools;
mod undo;

fn main() {
    plugin_kit::run(app::This::default())
}
