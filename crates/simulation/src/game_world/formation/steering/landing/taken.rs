//! The places given so far in one move, looked up by tile: comparing every
//! place a member tries with all of them cost the square of the group's size.
use super::*;
use crate::game_world::movement_step::{CellHasher, tile_key};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::BuildHasherDefault;

#[derive(Default)]
pub(in crate::game_world::formation::steering) struct Taken {
    places: Vec<WorldPosition>,
    filed: RefCell<Filed>,
}

/// The places by tile, filed when somebody first asks: most groups land every
/// member on its slot and never do.
#[derive(Default)]
struct Filed {
    /// The place last given on a tile. Point lookups only.
    last: HashMap<u64, usize, BuildHasherDefault<CellHasher>>,
    /// For each place, the one given before it on its tile.
    before: Vec<Option<usize>>,
}

impl Taken {
    pub(in crate::game_world::formation::steering) fn push(&mut self, place: WorldPosition) {
        self.places.push(place);
    }

    /// Whether `to` is at least `APART` from every place given.
    pub(super) fn apart(&self, to: WorldPosition) -> bool {
        let mut filed = self.filed.borrow_mut();
        let Filed { last, before } = &mut *filed;
        let known = before.len();
        for (at, place) in self.places.iter().enumerate().skip(known) {
            before.push(last.insert(tile_key(place.tile_floor()), at));
        }
        let near = APART as i32 - 1;
        let min = WorldPosition::new(to.x.saturating_sub(near), to.y.saturating_sub(near));
        let max = WorldPosition::new(to.x.saturating_add(near), to.y.saturating_add(near));
        let (min, max) = (min.tile_floor(), max.tile_floor());
        (min.y..=max.y).all(|y| {
            (min.x..=max.x).all(|x| {
                let mut place = last.get(&tile_key(TileCoord::new(x, y))).copied();
                while let Some(at) = place {
                    #[cfg(test)]
                    COMPARED.set(COMPARED.get() + 1);
                    if path::squared(self.places[at], to) < APART * APART {
                        return false;
                    }
                    place = before[at];
                }
                true
            })
        })
    }
}

#[cfg(test)]
thread_local! {
    /// Places compared on this thread.
    static COMPARED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests;
