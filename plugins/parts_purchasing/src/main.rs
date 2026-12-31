//! Buying spare parts and stores for ships: from what is low on board to what was received.
mod acts;
mod answers;
mod app;
mod books;
mod export;
mod files;
mod importing;
mod letters;
mod num;
mod others;
mod outside;
#[cfg(test)]
mod outside_tests;
mod rates;
mod reading;
#[cfg(test)]
mod tests;
mod tools;
mod words;

fn main() {
    plugin_kit::run(app::This)
}
