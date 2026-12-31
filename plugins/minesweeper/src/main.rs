//! minesweeper: the board, its rules and the best times. The server keeps the mines; the screen and the tools get only what is open.
mod app;
mod board;
mod game;
#[cfg(test)]
mod tests;
mod tools;

fn main() {
    plugin_kit::run(app::This)
}
