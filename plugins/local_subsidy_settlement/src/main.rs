//! local_subsidy_settlement: from the bank statement of a local subsidy project to the settlement its city asks for.
mod ai;
mod app;
mod bank;
mod form;
mod grant;
mod lines;
mod money;
mod project;
mod report;
mod review;
mod sample;
mod spend;
mod store;
mod table;
#[cfg(test)]
mod tests;
mod tools;
mod undo;
mod xlsx;

fn main() {
    plugin_kit::run(app::This)
}
