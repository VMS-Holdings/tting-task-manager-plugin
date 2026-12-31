//! Invoices from suppliers against what was ordered or expected: what differs, by how much, and what the person decided.
//! What every plugin does the same way is in `kit/rust`.
mod app;
mod ask;
mod compare;
mod costs;
mod dates;
mod export;
mod extract;
mod files;
mod invoices;
mod limits;
mod list;
mod model;
mod num;
mod orders;
mod pairs;
mod rates;
mod reader;
mod recheck;
mod rules;
mod sample;
mod say;
mod suppliers;
mod tables;
mod tool_edits;
mod tool_reads;
#[cfg(test)]
mod tests;
mod tools;
mod words;
mod world;

fn main() {
    plugin_kit::run(app::This)
}
