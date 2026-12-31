//! laytime_demurrage: counts the laytime of a voyage charter and what it comes to in money. `app.rs` is what the screen can ask for.
mod app;
mod ask;
mod begin;
mod calc;
mod clause;
mod doc;
mod edit;
mod holidays;
mod import;
mod num;
mod paper;
mod pdf;
mod sample;
mod sof;
mod store;
mod tools;
mod view;
mod widths;

#[cfg(test)]
mod tests;

fn main() {
    plugin_kit::run(app::This)
}
