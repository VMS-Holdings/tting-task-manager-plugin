//! voyage_estimate: what a voyage earns before it is fixed, and how far the real one moves away from that until it ends.
//! What every plugin does the same way is in `kit/rust`.
mod act;
mod analyze;
mod app;
mod ask;
mod brief;
mod calc;
mod checks;
mod clock;
mod compare;
mod ctx;
mod diff;
mod edit;
mod estimates;
mod fuel;
mod fx;
mod legs;
mod link;
mod loadable;
mod offhire;
mod paper;
mod pdf;
mod places;
mod pnl;
mod read;
mod route;
mod said;
mod sample;
mod sea;
mod server;
mod shape;
mod sheet;
mod store;
mod tc;
#[cfg(test)]
mod tests;
mod toll;
mod tools;
mod trash;
mod val;
mod vessels;
mod view;
mod voyage;
mod words;

fn main() {
    plugin_kit::run(app::This)
}
