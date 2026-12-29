//! Find bottlenecks for traffic counts on the map used by the nightly game.
use super::{Corridor, Grid, Ground, Saddle, across, anchors, clearance, corridor, saddles, steps};

/// The widest saddle looked at, in thirds of a tile of clearance (twelve tiles each side of it).
const WIDEST: u16 = 36;
/// The least ground, in tiles of clearance two or more, a stretch has to hold to count as one side.
const MIN_SIDE: usize = 400;
/// A neck narrower or wider than this (tiles between its ends) is not a choke for an army of
/// hundreds that has to file through it, or is no neck at all.
const WIDTHS: std::ops::RangeInclusive<u32> = 2..=20;
/// The anchors of the detour test: this far from the cross-section, along the march.
const ANCHOR_DISTANCE: i32 = 30;
/// A neck is kept when closing it makes the way between the anchors this much longer, or shuts it.
const MIN_DETOUR: f64 = 1.15;
fn keep(grid: &Grid, clear: &[u16], saddle: Saddle) -> Option<Corridor> {
    let neck = corridor(&|tile| grid.walkable(tile), saddle.tile)?;
    if !WIDTHS.contains(&neck.width) {
        return None;
    }
    let (near, far) = anchors(grid, clear, &neck, ANCHOR_DISTANCE)?;
    let through = steps(grid, near, far, &[]);
    let closed = steps(grid, near, far, &across(neck.ends));
    let detour = match (through, closed) {
        (Some(through), Some(closed)) => f64::from(closed) / f64::from(through.max(1)),
        (Some(_), None) => 99.0,
        _ => return None,
    };
    (detour >= MIN_DETOUR).then_some(neck)
}

/// The necks of `ground` an army must file through: closing one makes the way between its sides
/// much longer or shuts it. A good start for the benchmark has a few (`game_score::pool`).
pub(in crate::game_score) fn necks(ground: &dyn Ground) -> usize {
    neck_lines(ground).len()
}

/// The cross-sections of those necks: where a game played on `ground` is watched for jams
/// (`traffic`).
pub(in crate::game_score) fn neck_lines(ground: &dyn Ground) -> Vec<Corridor> {
    let grid = Grid::of(ground);
    let clear = clearance(&grid);
    let found = saddles(&grid, &clear, WIDEST, MIN_SIDE);
    distinct(&found)
        .into_iter()
        .filter_map(|saddle| keep(&grid, &clear, saddle))
        .collect()
}

/// One saddle for every sixteen tiles: neighbours are one neck seen twice.
fn distinct(found: &[Saddle]) -> Vec<Saddle> {
    let mut distinct: Vec<Saddle> = Vec::new();
    for saddle in found.iter().copied() {
        let near = |other: &Saddle| {
            (other.tile.0 - saddle.tile.0)
                .abs()
                .max((other.tile.1 - saddle.tile.1).abs())
                < 16
        };
        if !distinct.iter().any(near) {
            distinct.push(saddle);
        }
    }
    distinct
}
