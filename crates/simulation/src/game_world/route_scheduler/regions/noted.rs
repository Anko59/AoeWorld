//! Many questions of one caller about the same few pieces of ground.
use crate::{GameWorld, GameWorldError};
use aoe_core::{PlayerId, TileCoord};
use aoe_map::{LandBucket, RegionReachability};

/// Pairs of ground (`GameWorld::land_ground`) without a way from the first to
/// the second, for one player and only while nothing opens.
pub(crate) type NoWay = std::collections::BTreeSet<((u32, u16), (u32, u16))>;

impl GameWorld {
    /// `land_reachable_any` for a caller that asks about one place after
    /// another: grounds without a way between them are noted in `none` and
    /// asked about once.
    pub(crate) fn land_reachable_noted(
        &self,
        player: PlayerId,
        bucket: LandBucket,
        from: TileCoord,
        mut contacts: impl Iterator<Item = TileCoord>,
        none: &mut NoWay,
    ) -> Result<bool, GameWorldError> {
        self.with_regions(bucket, |regions, ground| {
            let Some(start) = regions.local_ground(ground, from) else {
                return false;
            };
            contacts.any(|to| {
                let Some(goal) = regions.local_ground(ground, to) else {
                    return false;
                };
                if none.contains(&(start, goal)) {
                    return false;
                }
                let way = regions.reachable(ground, u32::from(player.0), from, to);
                if !way {
                    none.insert((start, goal));
                }
                way
            })
        })
    }

    /// Whether none of `contacts` can be reached from `from`, asked about once
    /// for two pieces of ground. A way that one short look does not find is
    /// not ruled out: a long way round is a way.
    pub(crate) fn land_closed_noted(
        &self,
        player: PlayerId,
        bucket: LandBucket,
        from: TileCoord,
        contacts: &[TileCoord],
        none: &mut NoWay,
    ) -> bool {
        let limit = super::REGION_PROOF_NODES;
        self.with_regions(bucket, |regions, ground| {
            let start = regions.local_ground(ground, from);
            contacts.iter().all(|&to| {
                let Some(goal) = regions.local_ground(ground, to) else {
                    return true;
                };
                let pair = start.map(|start| (start, goal));
                if pair.is_some_and(|pair| none.contains(&pair)) {
                    return true;
                }
                let way = regions.reachable_bounded(ground, u32::from(player.0), from, to, limit);
                let closed = way == RegionReachability::Unreachable;
                if closed {
                    none.extend(pair);
                }
                closed
            })
        })
        // A map that cannot be read refuses the order as well.
        .unwrap_or(true)
    }
}
