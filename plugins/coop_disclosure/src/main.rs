//! coop_disclosure: whether a cooperative has to disclose, until when, and where its approved report, its books and its results differ.
//! `edit` changes what is kept, `view` puts together what the screen and the tools show. The rules are in `compare`, `rules`, `business`
//! and `meetings`, without storage.
mod app;
mod business;
mod compare;
mod dates;
mod draft;
mod edit;
mod file;
mod items;
mod mask;
mod meetings;
mod others;
mod parse;
mod reader;
mod roster;
mod rules;
mod sample;
mod sheet;
mod store;
mod take;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_read;
mod tools;
mod view;

fn main() {
    plugin_kit::run(app::This)
}
