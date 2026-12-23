//! Which tiles each layer wrote bodies to since this tick's movement
//! proposals, so an applied step can tell its proposal's body sweep still
//! holds without running it again (#978). The set holds this tick's writes
//! only: it is emptied when the next proposals start.
use super::{BodyBox, CellHasher, CollisionIndex, key};
use aoe_core::{EntityId, TileCoord, WorldPosition};
use std::collections::HashMap;
use std::hash::BuildHasherDefault;

/// The written tiles and, for each, the bodies written there: the last one's
/// place in `bodies` plus one, and from there the ones before it.
#[derive(Debug, Default)]
pub(super) struct Stamps {
    tiles: HashMap<u64, u32, BuildHasherDefault<CellHasher>>,
    bodies: Vec<(EntityId, u32)>,
}

impl Stamps {
    pub(super) fn clear(&mut self) {
        self.tiles.clear();
        self.bodies.clear();
    }

    /// A body left `tile`.
    pub(super) fn left(&mut self, tile: TileCoord) {
        self.tiles.entry(key(tile)).or_default();
    }

    /// A body took a new place in `tile`.
    pub(super) fn wrote(&mut self, tile: TileCoord, id: EntityId) {
        let last = self.tiles.entry(key(tile)).or_default();
        self.bodies.push((id, *last));
        *last = self.bodies.len() as u32;
    }

    fn holds(&self, tile: TileCoord) -> bool {
        self.tiles.contains_key(&key(tile))
    }

    fn any_in(&self, tile: TileCoord, mut test: impl FnMut(EntityId) -> bool) -> bool {
        let mut at = self.tiles.get(&key(tile)).copied().unwrap_or(0);
        while at != 0 {
            let (id, before) = self.bodies[at as usize - 1];
            if test(id) {
                return true;
            }
            at = before;
        }
        false
    }
}

/// The cells with more bodies than a query samples, counted by 16-tile block,
/// and the blocks where one stopped being overfull since the proposals.
#[derive(Debug, Default)]
pub(super) struct Overfull {
    now: aoe_map::FastMap<(i32, i32), u32>,
    eased: aoe_map::FastMap<(i32, i32), ()>,
}

impl Overfull {
    fn block(tile: TileCoord) -> (i32, i32) {
        (tile.x >> 4, tile.y >> 4)
    }

    pub(super) fn filled(&mut self, tile: TileCoord) {
        *self.now.entry(Self::block(tile)).or_default() += 1;
    }

    pub(super) fn eased(&mut self, tile: TileCoord, proposing: bool) {
        let block = Self::block(tile);
        if let Some(count) = self.now.get_mut(&block) {
            *count -= 1;
            if *count == 0 {
                self.now.remove(&block);
            }
        }
        if proposing {
            self.eased.insert(block, ());
        }
    }

    /// Whether one lies near the sweep between two points, or did `since` the
    /// proposals. Two tiles round a sweep hold every cell it reads.
    pub(super) fn near(&self, from: WorldPosition, to: WorldPosition, since: bool) -> bool {
        if self.now.is_empty() && (!since || self.eased.is_empty()) {
            return false;
        }
        const REACH: i32 = 2 * 1024;
        let block = |v: i32| v.div_euclid(16 * 1024);
        let (x0, x1) = (
            block(from.x.min(to.x).saturating_sub(REACH)),
            block(from.x.max(to.x).saturating_add(REACH)),
        );
        let (y0, y1) = (
            block(from.y.min(to.y).saturating_sub(REACH)),
            block(from.y.max(to.y).saturating_add(REACH)),
        );
        (y0..=y1).any(|y| {
            (x0..=x1).any(|x| {
                self.now.contains_key(&(x, y)) || since && self.eased.contains_key(&(x, y))
            })
        })
    }
}

impl CollisionIndex {
    /// Starts a new set: every body written from here on marks its tile.
    pub(crate) fn begin_proposals(&mut self) {
        for layer in &mut self.stamps {
            layer.clear();
        }
        self.proposing = true;
        self.at_proposals = self.maximum_radii;
        self.overfull.eased.clear();
    }

    pub(super) fn stamp(&mut self, tile: TileCoord, naval: bool, id: EntityId) {
        if self.proposing {
            self.stamps[usize::from(naval)].wrote(tile, id);
        }
    }

    /// Whether a sweep that passed at the proposals has only the bodies
    /// written since then to fear: none of the sampled cells overflows, and
    /// the largest hull is the same.
    pub(crate) fn proposals_stand(&self, from: WorldPosition, to: WorldPosition) -> bool {
        self.proposing
            && self.at_proposals == self.maximum_radii
            && !self.overfull.near(from, to, true)
    }

    /// Whether `test` finds a body among those written since the proposals
    /// to the tiles of `window`.
    pub(in crate::game_world::movement_step) fn written_blocks(
        &self,
        window: BodyBox,
        naval: bool,
        mut test: impl FnMut(EntityId) -> bool,
    ) -> bool {
        let written = &self.stamps[usize::from(naval)];
        if written.bodies.is_empty() {
            return false;
        }
        let tile = |v: i32| v.div_euclid(1024);
        (tile(window.2)..=tile(window.3)).any(|y| {
            (tile(window.0)..=tile(window.1))
                .any(|x| written.any_in(TileCoord::new(x, y), &mut test))
        })
    }

    /// Whether no body was written in the window a body sweep from `from` to
    /// `to` reads, and its global inputs are unchanged, since the proposals:
    /// a sweep that passed then passes again (#978).
    pub(crate) fn quiet_since_proposals(
        &self,
        from: WorldPosition,
        to: WorldPosition,
        own_radius: i32,
        naval: bool,
    ) -> bool {
        if !self.proposals_stand(from, to) {
            return false;
        }
        let reach = i64::from(own_radius + self.maximum_radii[usize::from(naval)]);
        let tile = |v: i64| v.div_euclid(1024) as i32;
        let (x0, x1) = (
            tile(i64::from(from.x.min(to.x)) - reach),
            tile(i64::from(from.x.max(to.x)) + reach),
        );
        let (y0, y1) = (
            tile(i64::from(from.y.min(to.y)) - reach),
            tile(i64::from(from.y.max(to.y)) + reach),
        );
        let written = &self.stamps[usize::from(naval)];
        written.tiles.is_empty()
            || (y0..=y1).all(|y| (x0..=x1).all(|x| !written.holds(TileCoord::new(x, y))))
    }
}
