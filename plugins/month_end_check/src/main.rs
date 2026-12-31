//! month_end_check: compares the member list, the bank, project spending and service records of a month and keeps the items a
//! person has to look at. What every plugin does the same way is in `kit/rust`.
mod ai;
mod app;
mod change;
mod check;
mod close;
mod columns;
mod detail;
mod figures;
mod import;
mod link;
mod read;
mod rows;
mod sample;
mod save;
mod sheet;
#[cfg(test)]
mod tests;
mod tools;
mod words;

fn main() {
    plugin_kit::run(app::This::default())
}
