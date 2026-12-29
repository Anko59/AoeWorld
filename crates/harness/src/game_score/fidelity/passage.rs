//! The search for marches through a narrow place: of all ways from where the men stand to where
//! they go, the widest is taken, and its narrowest place says whether there is a gap to pass.
use super::super::BoxError;
use super::moments::{Cast, Found, Game, Moment};
use super::play;
use super::scenarios::Kind;
use aoe_core::{TileCoord, TileRect};
use aoe_simulation::{GameWorld, UnitKind};
use std::{borrow::Cow, path::Path};

/// Half tiles from the middle of the gap to its side: about as many tiles as it is wide.
const NARROW: u8 = 5;
/// The clearance is told up to here.
const OPEN: u8 = 15;
/// The army fills the ground around its start and its goal: a gap there is not on the way.
const ENDS: i32 = 10;

/// Up to `count` marches of `game` through a gap.
pub(super) fn moments(
    game: &Game,
    packages: &Path,
    count: usize,
    seed: u64,
) -> Result<Vec<Moment>, BoxError> {
    let found = game.found(Kind::Passage);
    if found.is_empty() {
        return Ok(Vec::new());
    }
    // The whole game on its ground once, for all of them.
    let mut world = play::bare(packages, &game.map, game.cut)?;
    play::lay(&mut world, &game.map, Cow::Borrowed(&game.world))?;
    let narrow = |found: &Found| narrow(&world, found);
    let taken = game.apart(&found, count, seed, narrow);
    Ok(taken.into_iter().map(|found| game.cut(found)).collect())
}

pub(super) fn narrow(world: &GameWorld, found: &Found) -> bool {
    gap(world, found).is_some_and(|gap| gap <= NARROW)
}

/// The narrowest place of the widest way of a march; none when no way leads there at all.
fn gap(world: &GameWorld, found: &Found) -> Option<u8> {
    let Cast::March(men) = &found.cast else {
        return None;
    };
    // The man and the goal in the middle of all: one straggler says nothing.
    let middle = |mut tiles: Vec<TileCoord>| {
        let half = tiles.len() / 2;
        tiles.sort_unstable_by_key(|tile| (tile.x + tile.y, tile.x));
        tiles.get(half).copied()
    };
    let stand = men.iter().filter_map(|&(id, _)| world.unit(id));
    let from = middle(stand.map(|unit| unit.position.tile_floor()).collect())?;
    let to = middle(men.iter().map(|&(_, goal)| goal.tile_floor()).collect())?;
    let clear = |tile| world.static_clearance(UnitKind::ManAtArms, tile);
    narrowest(found.place, from, to, clear)
}

/// Of all ways inside `place` from around `from` to around `to`, the one whose narrowest place is
/// the widest: how wide that is. `clear` tells how far the nearest obstacle is.
pub(super) fn narrowest(
    place: TileRect,
    from: TileCoord,
    to: TileCoord,
    clear: impl Fn(TileCoord) -> u8,
) -> Option<u8> {
    let near = |a: TileCoord, b: TileCoord| (a.x - b.x).abs().max((a.y - b.y).abs()) <= ENDS;
    let wide = (place.max.x - place.min.x) as usize;
    let at =
        |tile: TileCoord| (tile.y - place.min.y) as usize * wide + (tile.x - place.min.x) as usize;
    let mut seen = vec![false; wide * (place.max.y - place.min.y) as usize];
    // Tiles reached and not yet looked around from, by their clearance.
    let mut waiting: Vec<Vec<TileCoord>> = vec![Vec::new(); usize::from(OPEN) + 1];
    let mut reach = |tile: TileCoord, waiting: &mut Vec<Vec<TileCoord>>| {
        if place.contains(tile) && !std::mem::replace(&mut seen[at(tile)], true) {
            waiting[usize::from(clear(tile).min(OPEN))].push(tile);
        }
    };
    for (dx, dy) in (-ENDS..=ENDS).flat_map(|x| (-ENDS..=ENDS).map(move |y| (x, y))) {
        reach(TileCoord::new(from.x + dx, from.y + dy), &mut waiting);
    }
    // Always on from the widest tile reached; nobody goes where nothing is clear.
    let mut narrowest = OPEN;
    while let Some(width) = (1..=OPEN)
        .rev()
        .find(|&w| !waiting[usize::from(w)].is_empty())
    {
        narrowest = narrowest.min(width);
        let tile = waiting[usize::from(width)].pop()?;
        if near(tile, to) {
            return Some(narrowest);
        }
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            reach(TileCoord::new(tile.x + dx, tile.y + dy), &mut waiting);
        }
    }
    None
}
