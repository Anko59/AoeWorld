//! Which owned building a villager carrying a given resource returns to.
use super::{BUILDING_RULES, placement::distance_squared};
use crate::{BuildingKind, GameWorld};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use aoe_map::ResourceKind;
use std::collections::HashMap;

/// A trip's drop-off, per work site (issue 1524 W2 item 2, rule 3): what
/// `trip_dropoff` proved for a site, resource kind and kind of worker is kept
/// until the player's drop-offs change (one built, finished, lost, taken or
/// upgraded) and, for a fishing ship's, until any Dock or bridge changes the
/// water. A ship's answer reads water regions, whose first read of a chunk
/// composes its terrain inside the tick. Not saved: a restored game asks
/// again.
#[derive(Debug, Default)]
pub(crate) struct TripDropoffs {
    /// Villagers': (site, resource, works fish) to the drop-off, by player.
    land: HashMap<PlayerId, HashMap<SiteKey, Option<EntityId>>>,
    /// Fishing ships': (site, resource) to the Dock, by player.
    water: HashMap<PlayerId, HashMap<SiteKey, Option<EntityId>>>,
}

impl TripDropoffs {
    pub(crate) fn get(&self, player: PlayerId, key: TripSite) -> Option<Option<EntityId>> {
        match key {
            TripSite::Land(site) => self.land.get(&player)?.get(&key_of(site)).copied(),
            TripSite::Water((tile, kind)) => self
                .water
                .get(&player)?
                .get(&key_of((tile, kind, true)))
                .copied(),
        }
    }

    pub(crate) fn insert(&mut self, player: PlayerId, key: TripSite, answer: Option<EntityId>) {
        match key {
            TripSite::Land(site) => self
                .land
                .entry(player)
                .or_default()
                .insert(key_of(site), answer),
            TripSite::Water((tile, kind)) => self
                .water
                .entry(player)
                .or_default()
                .insert(key_of((tile, kind, true)), answer),
        };
    }

    fn player_changed(&mut self, player: PlayerId) {
        self.land.remove(&player);
        self.water.remove(&player);
    }

    fn water_changed(&mut self) {
        self.water.clear();
    }
}

/// A work site as a map key: its tile, resource and whether it is fish.
type SiteKey = (i32, i32, u8, bool);

fn key_of((tile, kind, fish): (TileCoord, ResourceKind, bool)) -> SiteKey {
    (tile.x, tile.y, kind as u8, fish)
}

/// What a trip's drop-off answer is kept by.
#[derive(Clone, Copy, Debug)]
pub(crate) enum TripSite {
    Land((TileCoord, ResourceKind, bool)),
    Water((TileCoord, ResourceKind)),
}

/// Squared distance from `tile` to the closest tile of the ring around `rect`.
pub(super) fn ring_distance(rect: TileRect, tile: TileCoord) -> u64 {
    let ring = TileCoord::new(
        tile.x.clamp(rect.min.x - 1, rect.max.x),
        tile.y.clamp(rect.min.y - 1, rect.max.y),
    );
    distance_squared(tile, ring)
}

impl GameWorld {
    /// A building of `kind` of `player` was placed, finished, lost, taken or
    /// changed kind: the kept trip drop-offs it can change are forgotten.
    pub(crate) fn trip_dropoffs_changed(&mut self, player: PlayerId, kind: BuildingKind) {
        if matches!(kind, BuildingKind::Dock | BuildingKind::Bridge) {
            self.economy.trip_dropoffs.water_changed();
        }
        let imported = || {
            self.civilisation_rules(player)
                .into_iter()
                .flat_map(|rules| rules.imported_buildings())
                .any(|(building, row)| building == kind && row.accepts.iter().any(|&a| a))
        };
        let kinds = [
            ResourceKind::Food,
            ResourceKind::Wood,
            ResourceKind::Gold,
            ResourceKind::Stone,
        ];
        if kinds.iter().any(|&resource| kind.accepts(resource)) || imported() {
            self.economy.trip_dropoffs.player_changed(player);
        }
    }

    /// The nearest completed building of `player` that accepts `kind`:
    /// the Town Center takes everything, a Lumber Camp wood, a Mining Camp
    /// gold and stone, a Mill food. Ties break toward the lower id.
    pub fn nearest_dropoff(
        &self,
        player: PlayerId,
        from: TileCoord,
        kind: ResourceKind,
    ) -> Option<EntityId> {
        self.dropoff_order(player, from, kind).first().copied()
    }

    /// Every completed building of `player` that accepts `kind`, nearest first
    /// (squared tile distance to its ring, ties by id). The one rule behind
    /// `nearest_dropoff` and a returning villager's choice and its fallbacks.
    /// The per-player, per-kind index replaces the scan over every building
    /// of every player; the candidate set and order are unchanged.
    pub(crate) fn dropoff_order(
        &self,
        player: PlayerId,
        from: TileCoord,
        kind: ResourceKind,
    ) -> Vec<EntityId> {
        let built_in = BUILDING_RULES
            .iter()
            .map(|rules| rules.kind)
            .filter(|candidate| candidate.accepts(kind));
        let imported = self
            .civilisation_rules(player)
            .into_iter()
            .flat_map(|rules| rules.imported_buildings())
            .filter_map(|(building, row)| row.accepts[kind as usize].then_some(building));
        let mut found = built_in
            .chain(imported)
            .filter_map(|candidate| self.economy.dropoffs.get(&(player, candidate)))
            .flatten()
            // The stored building, not its projection: footprint and kind never
            // change, and only one stored as unfinished can have completed
            // since (#978: projecting every drop-off of the player for each
            // return was most of gathering on the 5x save).
            .filter_map(|&id| self.economy.buildings.get(&id))
            .filter(|building| {
                building.is_complete()
                    || self.building(building.id).is_some_and(|b| b.is_complete())
            })
            .map(|building| (ring_distance(building.footprint, from), building.id))
            .collect::<Vec<_>>();
        found.sort_unstable();
        found.into_iter().map(|(_, id)| id).collect()
    }
}
