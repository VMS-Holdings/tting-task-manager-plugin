//! purchase_management: how much to order, what has come, and what is owed to whom and when.
mod app;
mod calc;
mod cx;
mod dates;
mod undo;
mod bills;
mod edges;
mod items;
mod need;
mod orders;
mod owed;
mod receipts;
mod report;
mod sample;
mod start;
mod stock;
#[cfg(test)]
mod tests;
mod tools;
mod vendors;

fn main() {
    plugin_kit::run(app::This)
}
