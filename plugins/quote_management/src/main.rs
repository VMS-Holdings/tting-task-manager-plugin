//! Quotes, delivery notes and invoices, and which money that came in belongs to which invoice.
#![recursion_limit = "256"]

mod app;
mod bank;
mod dates;
mod docs;
mod files;
mod fonts;
mod import;
mod mail;
mod mime;
mod money;
mod others;
mod paper;
mod pays;
mod pdf;
mod people;
mod reader;
mod recurring;
mod report;
mod sample;
mod sheet;
mod smtp;
mod store;
mod table;
#[cfg(test)]
mod tests;
mod tools;

fn main() {
    plugin_kit::run(app::This)
}
