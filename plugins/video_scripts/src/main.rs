//! Ideas for videos and the scripts that come out of them. What every plugin does the same way is in `kit/rust`.
mod ai;
mod app;
mod channels;
mod common;
mod count;
mod export;
mod files;
mod fonts;
mod home;
mod ideas;
mod jobs;
mod net;
mod pages;
mod paper;
mod planned;
mod sample;
mod scripts;
mod sources;
mod talk;
mod templates;
#[cfg(test)]
mod tests;
mod texts;
mod tools;
mod tube;
mod voices;

fn main() {
    plugin_kit::run(app::This::default())
}
