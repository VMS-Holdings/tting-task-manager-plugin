//! presentations: from a topic, a text or a file to slides, by the model or by rules, and from there to a window or a file.
mod app;
mod ask;
mod check;
mod cx;
mod drafts;
mod edits;
mod export;
mod files;
mod fit;
mod fonts;
mod forms;
mod import;
mod jobs;
mod llm;
mod make;
mod model;
mod outline;
mod paint;
mod photos;
mod pictures;
mod rules;
mod sample;
mod scene;
mod slides;
mod store;
mod themes;
mod tools;
mod view;
mod web;
mod words;

fn main() {
    plugin_kit::run(app::This::default())
}

#[cfg(test)]
mod tests;
