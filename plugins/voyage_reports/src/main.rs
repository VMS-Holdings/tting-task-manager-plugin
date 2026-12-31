//! voyage_reports: departure, noon and arrival reports of a ship, written on board and read ashore.
mod app;
mod bundle;
mod calc;
mod check;
mod data;
mod files;
mod fonts;
mod inbox;
mod label;
mod letter;
mod mail;
mod model;
mod moment;
mod number;
mod paper;
mod pdf;
mod ports;
mod read;
mod rules;
mod sample;
mod say;
mod sheet;
mod store;
#[cfg(test)]
mod tests;
mod tools;
mod value;
mod view;

fn main() {
    plugin_kit::run(app::This)
}
