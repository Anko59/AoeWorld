//! Decision logic against a fake world, ported from `ai/tests`.
mod blackboard;
mod brain_absorb;
mod brain_damage;
mod brain_refusals;
mod combat;
mod config;
mod context;
mod context_land;
mod context_orders;
mod fake;
mod geometry;
mod management;
mod play;
mod recorder;
mod roster;
mod scouts;

#[path = "diplomacy/cases.rs"]
mod diplomacy;
mod relics;

/// A fixed sequence of rolls, each below the number of sides asked for: random
/// cases that do not change between runs.
fn rolls(mut state: u64) -> impl FnMut(u64) -> u64 {
    move |sides| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) % sides
    }
}
