//! Observations since load, outside the fleet checkpoint and gameplay hashes.
use super::*;
use crate::game_world::IdMap;
use std::collections::BTreeMap;

#[derive(Debug, Default)]
pub(in crate::game_world) struct Crossings {
    pub(super) loads: u64,
    landed: u64,
    villagers: u64,
    soldiers: u64,
    pub(in crate::game_world) settlements: u64,
    settlers: IdMap<TileCoord>,
}

impl Crossings {
    pub(super) fn land(
        &mut self,
        id: EntityId,
        kind: UnitKind,
        soldier: bool,
        from: TileCoord,
        to: TileCoord,
    ) {
        self.landed += 1;
        if kind == UnitKind::Villager {
            self.villagers += 1;
            if from != to {
                self.settlers.insert(id, from);
            }
        } else if soldier {
            self.soldiers += 1;
        }
    }

    pub(in crate::game_world) fn take(&mut self, id: EntityId) -> Option<TileCoord> {
        self.settlers.remove(&id)
    }

    pub(in crate::game_world) fn report(&self, counters: &mut BTreeMap<String, u64>) {
        for (key, value) in [
            ("transports_loaded", self.loads),
            ("units_landed", self.landed),
            ("villagers_landed", self.villagers),
            ("soldiers_landed", self.soldiers),
            ("settlements_founded_overseas", self.settlements),
        ] {
            counters.insert(key.to_owned(), value);
        }
    }
}

impl GameWorld {
    /// Test only the first Town Center finished by a landed villager. Ignore
    /// a blocked embarkation tile or a failed terrain read. Use the actual
    /// builder's work tile as the destination, since the Town Center may
    /// cover the landing. A bridge connecting the banks counts as land.
    pub(in crate::game_world) fn overseas_landing(
        &self,
        player: PlayerId,
        from: TileCoord,
        to: TileCoord,
    ) -> bool {
        self.tile_passable(from)
            && self.tile_passable(to)
            && matches!(
                self.land_reachable(player, aoe_map::LandBucket::Small, from, to),
                Ok(false)
            )
    }
}
