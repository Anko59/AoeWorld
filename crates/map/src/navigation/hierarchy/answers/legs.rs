//! Shared tile legs (#1524 W4). A leg the exact tile search found for one
//! order, from its start to the tile it committed, answers the same leg of a
//! later order: an army's carriers leave from the same portal waypoints
//! toward the same ones, and a stack of units ordered from one tile to one
//! goal searches the same first leg (asia14: one 65,545-work leg was
//! searched 167 times in 12 ticks; half of all leg work repeated a leg).
//!
//! A leg is kept with the fingerprint of every chunk its search touched (two
//! tiles of margin, as a step reads around a tile). While all of them read
//! the same, the same search would find the same leg.
use super::*;

/// Legs kept per key: the newest.
const LEGS_PER_KEY: usize = 1;

/// Which search a leg answers: the terrain view (a player's gate admission),
/// the leg's start and target, and whether it kept to the origin's proven
/// component (`RoutePlanner::provisional_map_leg`).
pub(crate) type LegKey = (u32, TileCoord, TileCoord, bool);

/// A leg found in `newest`: where it ends, its steps and their costs, the
/// box of tiles it touched and the work its search spent.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct SharedLeg {
    newest: Reverse<u64>,
    pub(crate) end: TileCoord,
    pub(crate) directions: Vec<u8>,
    pub(crate) costs: Vec<u16>,
    pub(crate) bounds: (TileCoord, TileCoord),
    pub(crate) work: u32,
    chunks: Vec<(Key, [u8; 32])>,
}

/// The chunks a search over `bounds` read, with their fingerprints.
fn read_chunks(
    overlay: &ResourceOverlay,
    (min, max): (TileCoord, TileCoord),
) -> Vec<(Key, [u8; 32])> {
    let (low, high) = (
        chunk_of(TileCoord::new(min.x - 2, min.y - 2)),
        chunk_of(TileCoord::new(max.x + 2, max.y + 2)),
    );
    (low.1..=high.1)
        .flat_map(|y| (low.0..=high.0).map(move |x| (x, y)))
        .map(|key| (key, overlay.navigation_chunk_stamp(key)))
        .collect()
}

impl SharedLeg {
    pub(crate) fn new(
        end: TileCoord,
        directions: Vec<u8>,
        costs: Vec<u16>,
        bounds: (TileCoord, TileCoord),
        work: u32,
    ) -> Self {
        Self {
            newest: Reverse(0),
            end,
            directions,
            costs,
            bounds,
            work,
            chunks: Vec::new(),
        }
    }
}

impl PortalAnswers {
    pub(super) fn forget_legs_before(&self, tick: u64) {
        if let Ok(mut legs) = self.legs.lock() {
            legs.retain(|_, kept| {
                kept.retain(|leg| leg.newest.0 >= tick);
                kept.truncate(LEGS_PER_KEY);
                !kept.is_empty()
            });
        }
    }

    /// The leg `key` found before `tick` whose chunks all still read the
    /// same on `overlay`.
    pub(crate) fn leg(
        &self,
        key: &LegKey,
        tick: u64,
        overlay: &ResourceOverlay,
    ) -> Option<SharedLeg> {
        let legs = self.legs.lock().ok()?;
        let leg = legs.get(key)?.iter().find(|leg| {
            leg.newest.0 < tick
                && leg
                    .chunks
                    .iter()
                    .all(|&(chunk, stamp)| overlay.navigation_chunk_stamp(chunk) == stamp)
        })?;
        self.legs_answered.fetch_add(1, Ordering::Relaxed);
        Some(leg.clone())
    }

    /// Keeps `leg` of `key`, found in `tick` on `overlay`.
    pub(crate) fn keep_leg(
        &self,
        key: LegKey,
        tick: u64,
        overlay: &ResourceOverlay,
        mut leg: SharedLeg,
    ) {
        leg.newest = Reverse(tick);
        leg.chunks = read_chunks(overlay, leg.bounds);
        self.legs_kept.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut legs) = self.legs.lock() {
            let kept = legs.entry(key).or_default();
            if let Err(at) = kept.binary_search(&leg) {
                kept.insert(at, leg);
            }
        }
    }

    /// Legs answered by a kept leg and legs kept, since the start.
    pub fn leg_counts(&self) -> (u64, u64) {
        (
            self.legs_answered.load(Ordering::Relaxed),
            self.legs_kept.load(Ordering::Relaxed),
        )
    }
}
