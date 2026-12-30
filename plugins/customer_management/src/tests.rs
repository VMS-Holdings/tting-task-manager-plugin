use crate::app::{METHODS, This};
use crate::{more, store};
use plugin_kit::App;
use std::sync::Arc;

pub fn open(lang: &str) -> Arc<App> {
    App::test(This, env!("CARGO_MANIFEST_DIR"), lang)
}

#[test]
fn every_method_has_a_place() {
    let mut all: Vec<&str> = [store::READS, store::WRITES, more::METHODS].concat();
    let mut named = METHODS.to_vec();
    all.sort_unstable();
    named.sort_unstable();
    assert_eq!(all, named);
}
