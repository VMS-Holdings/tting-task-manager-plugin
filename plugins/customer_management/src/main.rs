//! customer_management: contacts, companies, their conversations and the deals on a board of stages. AI reads what a person pastes and
//! what was said before; everything can also be typed in by hand.
mod app;
mod cx;
mod fields;
mod more;
mod store;
#[cfg(test)]
mod tests;
mod tools;

fn main() {
    plugin_kit::run(app::This);
    more::stopped();
}
