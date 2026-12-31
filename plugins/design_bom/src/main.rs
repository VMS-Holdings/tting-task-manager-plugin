//! design_bom: versions of drawings and bills of materials, from when and from which lot each is used, and what suppliers confirmed.
//! What every plugin does the same way is in `kit/rust`.
mod ai;
mod app;
mod bom;
mod changes;
mod dates;
mod docs;
mod effect;
mod history;
mod home;
mod items;
mod lots;
mod model;
mod out;
mod peers;
mod sample;
mod sheet;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_ai;
mod tools;
mod words;

fn main() {
    plugin_kit::run(app::This);
    app::stopped();
}
