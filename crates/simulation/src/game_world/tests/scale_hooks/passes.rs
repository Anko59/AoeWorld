//! The whole-population pass counters: diagnostics that count and change nothing.
use super::*;

mod idle;
fn count(world: &GameWorld, name: &str) -> crate::PassCount {
    world
        .pass_counts()
        .into_iter()
        .find_map(|(pass, count)| (pass == name).then_some(count))
        .expect("a named pass")
}
