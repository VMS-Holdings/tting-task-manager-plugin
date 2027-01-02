//! equipment_maintenance: breakdown requests, repair work, machines, spare parts and readings that tell of the next breakdown.
mod ai;
mod alerts;
mod app;
mod args;
mod art;
mod assets;
mod common;
mod export;
mod files;
mod fonts;
mod forecast;
mod import;
mod meters;
mod names;
mod notices;
mod orders;
mod others;
mod parts;
mod report;
mod requests;
mod sample;
mod state;
mod story;
mod tools;
mod works;
mod works_parts;

#[cfg(test)]
mod tests_ai;
#[cfg(test)]
mod tests_assets;
#[cfg(test)]
mod tests_files;
#[cfg(test)]
mod tests_forecast;
#[cfg(test)]
mod tests_meters;
#[cfg(test)]
mod tests_orders;
#[cfg(test)]
mod tests_others;
#[cfg(test)]
mod tests_parts;
#[cfg(test)]
mod tests_report;
#[cfg(test)]
mod tests_requests;
#[cfg(test)]
mod tests_sample;
#[cfg(test)]
mod tests_tools;
#[cfg(test)]
mod tests_works;

fn main() {
    plugin_kit::run(app::This);
    notices::stopped();
}
