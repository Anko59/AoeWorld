//! Which owned building a villager carrying a given resource returns to.
use crate::{BuildingKind, GameWorld};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use aoe_map::ResourceKind;
use std::{cmp::Reverse, collections::BinaryHeap, sync::OnceLock};

#[cfg(test)]
mod tests;

/// A trip's drop-off, per work site (issue 1524 W2 item 2, rule 3): what
/// `trip_dropoff` proved for a site, resource kind and kind of worker is kept
/// until the player's drop-offs change (one built, finished, lost, taken or
/// upgraded) and, for a fishing ship's, until any Dock or bridge changes the
/// water. A villager's also stands only while there is a way, asked at each
/// read. A ship's answer reads water regions, whose first read of a chunk
/// composes its terrain inside the tick. Not saved: a restored game asks
/// again.
#[derive(Debug, Default)]
pub(crate) struct TripDropoffs {
    /// Villagers': (site, resource, works fish) to the drop-off, by player.
    land: aoe_map::FastMap<PlayerId, aoe_map::FastMap<SiteKey, Option<EntityId>>>,
    /// Fishing ships': (site, resource) to the Dock, by player.
    water: aoe_map::FastMap<PlayerId, aoe_map::FastMap<SiteKey, Option<EntityId>>>,
    /// Built on the first query of each resource after a drop-off change.
    /// Readers may run on different workers. No map iteration sets the order.
    sites: aoe_map::FastMap<PlayerId, [OnceLock<DropoffSites>; 4]>,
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
        self.sites.insert(player, Default::default());
    }

    fn water_changed(&mut self) {
        self.water.clear();
    }
}

/// Completed footprints are immutable until the next player change. Keep
/// unfinished sites separate so only those need a projected building read.
#[derive(Debug, Default)]
struct DropoffSites {
    ordinary: Vec<(TileRect, EntityId)>,
    docks: Vec<(TileRect, EntityId)>,
    unfinished: Vec<EntityId>,
    nearby: aoe_map::FastMap<(i32, i32), Vec<usize>>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Scope {
    All,
    NoDocks,
    OnlyDocks,
}

impl DropoffSites {
    fn scores<'a>(
        &'a self,
        world: &'a GameWorld,
        from: TileCoord,
        scope: Scope,
    ) -> impl Iterator<Item = (u64, EntityId)> + 'a {
        let ordinary = if scope == Scope::OnlyDocks {
            &[][..]
        } else {
            self.ordinary.as_slice()
        };
        let docks = if scope == Scope::NoDocks {
            &[][..]
        } else {
            self.docks.as_slice()
        };
        let completed = self.unfinished.iter().filter_map(move |&id| {
            let b = world.building(id)?;
            let allowed = match scope {
                Scope::All => true,
                Scope::NoDocks => b.kind != BuildingKind::Dock,
                Scope::OnlyDocks => b.kind == BuildingKind::Dock,
            };
            (allowed && b.is_complete()).then_some((b.footprint, id))
        });
        ordinary
            .iter()
            .chain(docks)
            .copied()
            .chain(completed)
            .map(move |(rect, id)| (ring_distance(rect, from), id))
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

pub(super) use aoe_core::ring_distance;

impl GameWorld {
    /// A building of `kind` of `player` was placed, finished, lost, taken or
    /// changed kind: the kept trip drop-offs it can change are forgotten.
    pub(crate) fn trip_dropoffs_changed(&mut self, player: PlayerId, kind: BuildingKind) {
        if matches!(kind, BuildingKind::Dock | BuildingKind::Bridge) {
            self.economy.trip_dropoffs.water_changed();
        }
        if crate::civilisation::Catalogue(self.civilisation_rules(player))
            .building(kind)
            .is_some_and(|row| row.accepts.contains(&true))
        {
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
        self.nearest_land_dropoff(player, from, kind, true)
    }

    /// A villager only takes fish to a Dock. The general nearest query
    /// permits every accepting building, including Docks.
    pub(super) fn nearest_land_dropoff(
        &self,
        player: PlayerId,
        from: TileCoord,
        kind: ResourceKind,
        allow_docks: bool,
    ) -> Option<EntityId> {
        let scope = if allow_docks {
            Scope::All
        } else {
            Scope::NoDocks
        };
        self.dropoff_sites(player, kind)?
            .scores(self, from, scope)
            .min()
            .map(|(_, id)| id)
    }

    /// The drop-offs `nearest_land_dropoff` chooses from, nearest first. Only
    /// as many are put in order as are read.
    pub(super) fn land_dropoffs(
        &self,
        player: PlayerId,
        from: TileCoord,
        kind: ResourceKind,
        allow_docks: bool,
    ) -> impl Iterator<Item = EntityId> + '_ {
        let scope = if allow_docks {
            Scope::All
        } else {
            Scope::NoDocks
        };
        let sites = self.dropoff_sites(player, kind);
        let first = sites
            .filter(|_| !allow_docks)
            .and_then(|sites| self.nearby_land_dropoff(sites, from));
        // Only pay for the heap if the walk to the nearest site fails
        // or the local index could not prove a global minimum.
        let mut waiting = None;
        first.into_iter().chain(std::iter::from_fn(move || {
            let heap = waiting.get_or_insert_with(|| {
                sites
                    .into_iter()
                    .flat_map(|sites| sites.scores(self, from, scope))
                    .filter(|&(_, id)| Some(id) != first)
                    .map(Reverse)
                    .collect::<BinaryHeap<_>>()
            });
            heap.pop().map(|Reverse((_, id))| id)
        }))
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
        self.ordered_dropoffs(player, from, kind, Scope::All)
    }

    /// Test water reachability in the same nearest-first order as a return.
    pub(super) fn trip_dock_order(
        &self,
        player: PlayerId,
        from: TileCoord,
        kind: ResourceKind,
    ) -> Vec<EntityId> {
        self.ordered_dropoffs(player, from, kind, Scope::OnlyDocks)
    }

    fn ordered_dropoffs(
        &self,
        player: PlayerId,
        from: TileCoord,
        kind: ResourceKind,
        scope: Scope,
    ) -> Vec<EntityId> {
        let Some(sites) = self.dropoff_sites(player, kind) else {
            return Vec::new();
        };
        let mut found = sites.scores(self, from, scope).collect::<Vec<_>>();
        found.sort_unstable();
        found.into_iter().map(|(_, id)| id).collect()
    }

    fn dropoff_sites(&self, player: PlayerId, kind: ResourceKind) -> Option<&DropoffSites> {
        // Even a player's first accepting foundation creates these slots.
        // During bulk restore no list is materialized until a query needs it.
        let slots = self.economy.trip_dropoffs.sites.get(&player)?;
        Some(slots[kind as usize].get_or_init(|| self.index_dropoffs(player, kind)))
    }

    fn index_dropoffs(&self, player: PlayerId, kind: ResourceKind) -> DropoffSites {
        let candidates = crate::civilisation::Catalogue(self.civilisation_rules(player))
            .buildings()
            .filter_map(|row| row.accepts[kind as usize].then_some(row.kind))
            .filter_map(|candidate| self.economy.dropoffs.get(&(player, candidate)))
            .flatten()
            .filter_map(|id| self.economy.buildings.get(id));
        let mut sites = DropoffSites::default();
        for b in candidates {
            if !b.is_complete() {
                sites.unfinished.push(b.id);
            } else if b.kind == BuildingKind::Dock {
                sites.docks.push((b.footprint, b.id));
            } else {
                sites.ordinary.push((b.footprint, b.id));
            }
        }
        // The ring is [min-1,max] inclusive. Cover all queries whose
        // squared distance to it is at most 25, including ties on corners.
        if sites.ordinary.len() >= 32 {
            for (i, &(r, _)) in sites.ordinary.iter().enumerate() {
                for y in (r.min.y - 6).div_euclid(8)..=(r.max.y + 5).div_euclid(8) {
                    for x in (r.min.x - 6).div_euclid(8)..=(r.max.x + 5).div_euclid(8) {
                        sites.nearby.entry((x, y)).or_default().push(i);
                    }
                }
            }
        }
        sites
    }

    /// May decline. A positive answer is also the global minimum. Fish
    /// destinations can include Docks and continue through the full search.
    fn nearby_land_dropoff(&self, sites: &DropoffSites, from: TileCoord) -> Option<EntityId> {
        let cell = (from.x.div_euclid(8), from.y.div_euclid(8));
        let local = sites.nearby.get(&cell)?;
        let completed = sites.unfinished.iter().filter_map(|&id| {
            let b = self.building(id)?;
            (b.kind != BuildingKind::Dock && b.is_complete()).then_some((b.footprint, id))
        });
        let (r, id) = local
            .iter()
            .map(|&i| sites.ordinary[i])
            .chain(completed)
            .min_by_key(|&(r, id)| (ring_distance(r, from), id))?;
        (ring_distance(r, from) <= 25).then_some(id)
    }
}
