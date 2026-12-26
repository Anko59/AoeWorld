//! Group movement regressions; measurements use the ordinary movement phase.
use super::far_orders::{center, queue_after, wide_world};
use super::*;

fn army(w: &mut GameWorld, count: usize) -> Vec<EntityId> {
    (0..count)
        .map(|n| {
            w.spawn_kind(
                PlayerId(0),
                UnitKind::Militia,
                center(40 + (n % 10) as i32, 40 + (n / 10) as i32),
            )
            .unwrap()
        })
        .collect()
}

mod behavior;
mod block;
mod chokepoint;
mod clash;
mod contact;
mod queued_combat;

mod direct;
mod fallen;
mod heaps;
mod joints;
mod landing;
mod pressure;
mod resting;
mod wake;
