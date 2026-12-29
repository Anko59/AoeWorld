//! One read-only pass over an unchanged region graph. Exact endpoints
//! matter for straight paths, bridges and gates. A collision replaces a
//! hint, never a search. Nothing survives into the serial reservations.
use super::{GameWorld, GameWorldError, LandBucket, PlayerId, REGION_PROOF_NODES, TileCoord};
use aoe_map::RegionReachability;
use std::sync::Mutex;

type Key = (PlayerId, u8, TileCoord, TileCoord);
type Entry = Option<(Key, RegionReachability)>;

#[derive(Debug)]
pub(crate) struct RegionAnswers(Box<[Mutex<Entry>]>);

impl Default for RegionAnswers {
    fn default() -> Self {
        Self((0..16384).map(|_| Mutex::new(None)).collect())
    }
}

impl RegionAnswers {
    fn get(
        &self,
        key: Key,
        query: impl FnOnce() -> Result<RegionReachability, GameWorldError>,
    ) -> Result<RegionReachability, GameWorldError> {
        use std::hash::{Hash, Hasher};
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        key.hash(&mut hash);
        let slot = &self.0[hash.finish() as usize % self.0.len()];
        let mut entry = slot.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, answer)) = *entry
            && at == key
        {
            return Ok(answer);
        }
        let answer = query()?;
        *entry = Some((key, answer));
        Ok(answer)
    }
}

impl GameWorld {
    /// Optional route certificates cannot traverse a continent synchronously.
    /// This bounds only the shortcut; unknown leaves ordinary planning intact.
    pub(crate) fn land_reachable_bounded(
        &self,
        player: PlayerId,
        bucket: LandBucket,
        from: TileCoord,
        to: TileCoord,
    ) -> Result<aoe_map::RegionReachability, GameWorldError> {
        let query = || {
            self.with_regions(bucket, |regions, ground| {
                regions.reachable_bounded(ground, u32::from(player.0), from, to, REGION_PROOF_NODES)
            })
        };
        match &self.combat.region_answers {
            Some(memo) => memo.get((player, bucket as u8, from, to), query),
            None => query(),
        }
    }
}

impl GameWorld {
    /// Work contacts in preference order. The iterator must not re-enter the region lock.
    pub(crate) fn land_contact_way(
        &self,
        player: PlayerId,
        bucket: LandBucket,
        from: TileCoord,
        contacts: impl Iterator<Item = TileCoord>,
    ) -> Result<RegionReachability, GameWorldError> {
        self.with_regions(bucket, |regions, ground| {
            regions.reachable_contacts_bounded(
                ground,
                u32::from(player.0),
                from,
                contacts,
                REGION_PROOF_NODES,
            )
        })
    }

    pub(crate) fn land_border_way(
        &self,
        player: PlayerId,
        bucket: LandBucket,
        from: TileCoord,
        rect: aoe_core::TileRect,
    ) -> Result<RegionReachability, GameWorldError> {
        self.with_regions(bucket, |regions, ground| {
            regions.reachable_border_bounded(
                ground,
                u32::from(player.0),
                from,
                rect,
                REGION_PROOF_NODES,
            )
        })
    }
}
