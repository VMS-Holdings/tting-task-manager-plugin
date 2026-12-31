//! social_enterprise_report: the yearly report of a certified social enterprise, from the lists, statements and minutes it is made of.
//! `catalog` holds what the report asks for, `store` keeps it, `calc` and `checks` read it, and everything else goes through these.
mod app;
mod calc;
mod catalog;
mod checks;
mod day;
mod docx;
mod draft;
mod evidence;
#[cfg(test)]
mod io_tests;
mod link;
mod mask;
mod material;
mod out;
mod plain;
mod roster;
mod sample;
mod store;
#[cfg(test)]
mod tests;
mod tools;
mod upload;
mod view;
mod words;
mod xlsx;

fn main() {
    plugin_kit::run(app::This)
}
