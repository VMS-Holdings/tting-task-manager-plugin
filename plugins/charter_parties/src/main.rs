//! charter_parties: the terms of time charters, voyage charters and contracts of affreightment, and the days they ask something of a
//! person. What every plugin does the same way is in `kit/rust`.
mod acts;
mod alerts;
mod app;
mod ask;
mod cargo;
mod check;
mod clock;
mod copy;
mod csv;
mod doc;
mod due;
mod extract;
mod files;
mod fonts;
mod hire;
mod list;
mod num;
mod options;
mod others;
mod paper;
mod period;
mod plan;
mod read;
mod reads;
mod refuse;
mod report;
mod rules;
mod sample;
mod save;
mod schedule;
mod share;
mod store;
mod tasks;
mod tools;
mod turns;
mod view;
mod words;
mod write;
#[cfg(test)]
mod tests;

fn main() {
    plugin_kit::run(app::This)
}
