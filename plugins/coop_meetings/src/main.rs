//! coop_meetings: counts who was at a co-op's meeting from its roster, proxies and attendance list, and drafts the minutes.
mod accounts;
mod agenda;
mod ai;
mod app;
mod check;
mod dates;
mod files;
mod import;
mod matching;
mod meetings;
mod minutes;
mod rows;
mod rules;
mod sample;
mod sign;
mod store;
mod table;
#[cfg(test)]
mod tests;
mod tools;
mod util;

fn main() {
    plugin_kit::run(app::This)
}
