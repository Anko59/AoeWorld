//! Which tiles each layer wrote bodies to since this tick's movement
//! proposals, so an applied step can tell its proposal's body sweep still
//! holds without running it again (#978). The set holds this tick's writes
//! only: it is emptied when the next proposals start.
use super::{CellHasher, CollisionIndex, key};
use aoe_core::{TileCoord, WorldPosition};
use std::collections::HashSet;
use std::hash::BuildHasherDefault;

#[derive(Debug, Default)]
pub(super) struct Stamps(pub(super) HashSet<u64, BuildHasherDefault<CellHasher>>);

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
            layer.0.clear();
        }
        self.proposing = true;
        self.at_proposals = self.maximum_radii;
        self.overfull.eased.clear();
    }

    pub(super) fn stamp(&mut self, tile: TileCoord, naval: bool) {
        if self.proposing {
            self.stamps[usize::from(naval)].0.insert(key(tile));
        }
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
        if !self.proposing
            || self.at_proposals != self.maximum_radii
            || self.overfull.near(from, to, true)
        {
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
        let written = &self.stamps[usize::from(naval)].0;
        written.is_empty()
            || (y0..=y1).all(|y| (x0..=x1).all(|x| !written.contains(&key(TileCoord::new(x, y)))))
    }
}
