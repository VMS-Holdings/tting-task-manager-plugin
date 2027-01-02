//! Inspections, risk assessment, pre-start checks, work permits and corrective actions of one site.
mod actions;
#[cfg(test)]
mod actions_tests;
mod ai;
mod app;
mod checklists;
mod clock;
mod docx;
mod export;
mod fonts;
mod form;
mod guard;
mod inspections;
#[cfg(test)]
mod inspections_tests;
mod jobs;
#[cfg(test)]
mod jobs_tests;
mod others;
mod overview;
mod packs;
mod paper;
mod pdf;
mod permits;
#[cfg(test)]
mod permits_tests;
mod prefs;
mod ptypes;
mod ready;
mod risks;
#[cfg(test)]
mod risks_tests;
mod sample;
mod score;
mod scoring;
mod sheet;
mod store;
#[cfg(test)]
mod tests;
mod times;
mod tools;
mod words;

fn main() {
    plugin_kit::run(app::This);
    store::hold(None);
}
