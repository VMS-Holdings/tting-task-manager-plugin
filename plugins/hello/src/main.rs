//! hello: the plugin every other plugin starts from. It shows each part once: storage, a screen, AI with a way on without it,
//! tools for the app's AI with an approval card, undo and sample data. What every plugin does the same way is in `kit/rust`.
mod app;
mod greet;
mod reader;
#[cfg(test)]
mod tests;
mod tools;

fn main() {
    plugin_kit::run(app::This)
}
