//! drawing_quotes: reads the dimensions and tolerances of a drawing, and makes a first cost from the actual times of similar past
//! work. The person sets the margin and the price.
mod actuals;
mod app;
mod ask;
mod check;
mod cost;
mod draft;
mod files;
mod finding;
mod history;
mod import;
mod lines;
mod num;
mod others;
mod parts;
mod read;
mod rules;
mod sample;
mod scan;
mod setup;
mod similar;
#[cfg(test)]
mod tests;
mod tools;

fn main() {
    plugin_kit::run(app::This)
}
