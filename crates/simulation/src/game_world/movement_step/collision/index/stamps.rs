//! Which bodies each layer wrote since this tick's movement proposals, by tile,
//! so an applied step asks only them whether its proposal's body sweep still
//! holds (#978, #2434). The set holds this tick's writes only: it is emptied
//! when the next proposals start.
use super::{BodyBox, CellHasher, CollisionIndex, key};
use crate::game_world::route_scheduler::GroupWork;
use aoe_core::{EntityId, TileCoord, WorldPosition};
use std::collections::HashMap;
use std::hash::BuildHasherDefault;

/// For each written tile the last body written there, as its place in `bodies`
/// plus one; each body names the one before it on its tile the same way.
#[derive(Debug, Default)]
pub(super) struct Stamps {
    tiles: HashMap<u64, u32, BuildHasherDefault<CellHasher>>,
    bodies: Vec<(EntityId, u32)>,
}

impl Stamps {
    pub(super) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::{hash, vector};
        hash(&self.tiles) + vector(&self.bodies)
    }

    fn clear(&mut self) {
        self.tiles.clear();
        self.bodies.clear();
    }

    fn write(&mut self, tile: TileCoord, id: EntityId) {
        let last = self.tiles.entry(key(tile)).or_default();
        self.bodies.push((id, *last));
        *last = self.bodies.len() as u32;
    }

    fn on(&self, tile: TileCoord) -> impl Iterator<Item = EntityId> + '_ {
        let mut at = self.tiles.get(&key(tile)).copied().unwrap_or(0);
        std::iter::from_fn(move || {
            let (id, before) = *self.bodies.get((at as usize).checked_sub(1)?)?;
            at = before;
            Some(id)
        })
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
    /// Starts a new set: every body written from here on is noted.
    pub(crate) fn begin_proposals(&mut self) {
        for layer in &mut self.stamps {
            layer.clear();
        }
        self.proposing = true;
        self.at_proposals = self.maximum_radii;
        self.overfull.eased.clear();
    }

    /// A body took a new place on `tile`. One that left needs no note: a sweep
    /// that passed with it there passes without it.
    pub(super) fn stamp(&mut self, tile: TileCoord, naval: bool, id: EntityId) {
        if self.proposing {
            self.stamps[usize::from(naval)].write(tile, id);
        }
    }

    /// Whether a sweep that passed at the proposals has only the bodies written
    /// since to fear: every cell it reads is read whole, then and now, and the
    /// largest hull is the same.
    pub(crate) fn proposals_stand(&self, from: WorldPosition, to: WorldPosition) -> bool {
        self.proposing
            && self.at_proposals == self.maximum_radii
            && !self.overfull.near(from, to, true)
    }

    /// Whether `test` finds a body among those written since the proposals to
    /// the tiles of `window`. One taken off the map since is not asked.
    pub(in crate::game_world::movement_step::collision) fn written_blocks(
        &self,
        window: BodyBox,
        naval: bool,
        work: &GroupWork,
        mut test: impl FnMut(EntityId) -> bool,
    ) -> bool {
        let written = &self.stamps[usize::from(naval)];
        if written.bodies.is_empty() {
            return false;
        }
        let tile = |v: i32| v.div_euclid(1024);
        let mut probes = 0;
        let blocked = (tile(window.2)..=tile(window.3)).any(|y| {
            (tile(window.0)..=tile(window.1)).any(|x| {
                probes += 1;
                written.on(TileCoord::new(x, y)).any(|id| {
                    probes += 1;
                    self.sampling_slot(id) != u64::MAX && test(id)
                })
            })
        });
        work.collision(probes);
        blocked
    }
}
