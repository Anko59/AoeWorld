//! Walk-cost fields shared by the offices of one player. Offices in different
//! branches divide work independently: e.g. a Steward can gather under a
//! Vassal's protection.
use crate::GameWorld;
use crate::game_world::IdTree;
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use aoe_map::{CHUNK_TILES, RegionChunk};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::super::gathering::BLOCK_TILES;
mod domains;
mod field;
mod ground;
mod groups;
mod holes;
mod office;
mod patches;
mod raster;
mod shape;

use field::Field;
use groups::Groups;
use office::OfficeField;
use patches::{Claim, PatchBlocks, PatchOwners};

pub(crate) use field::RouteGuide;

impl GameWorld {
    /// Original forest identities survive depletion and include starting woods.
    pub(in crate::game_world) fn recovery_forest(&self, tree: TileCoord) -> Option<Arc<[u64]>> {
        PatchBlocks::new(self)?.tree_ids(tree)
    }

    /// Currently owned Vassal forest clearings, sampled by the game benchmark.
    pub fn vassal_forest_clearing_tiles(&self) -> u64 {
        self.economy.walking.vassals.clearing_count()
    }

    pub(crate) fn route_guide(
        &self,
        player: PlayerId,
        origin: TileRect,
        bounds: TileRect,
    ) -> Option<RouteGuide> {
        // Buildings too: a descent into a house is a dead end.
        let blocked = &self.economy.blocked_tiles;
        let buildings = field::tiles(bounds).filter(|tile| blocked.contains(tile));
        let terrain = field::TerrainKey::new(self, player, origin, bounds).with_barriers(buildings);
        Field::new(self, terrain).map(|field| field.into_guide(&self.economy.walking.guide_bytes))
    }
}

const LOCALITY: i32 = 64;
const NEIGHBORS: [(i32, i32); 8] = RegionChunk::STEP_OFFSETS;

fn neighbors(at: TileCoord) -> impl Iterator<Item = TileCoord> {
    NEIGHBORS
        .into_iter()
        .map(move |(dx, dy)| TileCoord::new(at.x + dx, at.y + dy))
}

fn pages(rect: TileRect, side: i32) -> impl Iterator<Item = (i32, i32)> {
    let lo = (rect.min.x.div_euclid(side), rect.min.y.div_euclid(side));
    let hi = (
        (rect.max.x - 1).div_euclid(side),
        (rect.max.y - 1).div_euclid(side),
    );
    (lo.1..=hi.1).flat_map(move |y| (lo.0..=hi.0).map(move |x| (x, y)))
}

fn page(tile: TileCoord, side: i32) -> (i32, i32) {
    (tile.x.div_euclid(side), tile.y.div_euclid(side))
}

#[derive(Debug)]
pub(in super::super) struct Walking {
    sources: Vec<(EntityId, TileRect)>,
    fields: Vec<OfficeField>,
    nearby: BTreeMap<(i32, i32), Vec<usize>>,
    patch_owners: Arc<PatchOwners>,
    clearings: Option<Arc<BTreeMap<TileCoord, EntityId>>>,
    affected: IdTree,
    patch_revision: u64,
}

impl Walking {
    fn new(
        world: &GameWorld,
        player: PlayerId,
        sources: Vec<(EntityId, TileRect)>,
        previous: Option<&Arc<Self>>,
        own_clearings: bool,
    ) -> Option<Self> {
        let cache = &world.economy.walking;
        let same_geography = previous.is_some_and(|old| old.patch_revision == cache.patch_revision);
        let reaches = crate::game_world::office::worker::map_due(&sources, |&(id, origin)| {
            let old = previous.and_then(|old| Some(&old.fields[old.index(id)?]));
            OfficeField::refresh(world, player, origin, old)
        })
        .into_iter()
        .collect::<Option<Vec<_>>>()?;
        // The catalog of patches is one for all realms, behind a lock: held
        // only while claims are made, and never while waiting for a worker.
        let mut blocks = if reaches.iter().all(office::Reach::claimed) {
            None
        } else {
            PatchBlocks::new(world)
        };
        let fields: Vec<_> = reaches
            .into_iter()
            .map(|reach| reach.claim(&mut blocks, cache.patch_revision))
            .collect();
        if blocks.as_ref().is_some_and(|store| !store.available()) {
            return None;
        }
        drop(blocks);
        let mut nearby = BTreeMap::<_, Vec<_>>::new();
        for (i, field) in fields.iter().enumerate() {
            let r = field.active.field.terrain.bounds;
            let expanded =
                TileRect::from_xywh(r.min.x - 1, r.min.y - 1, r.width() + 2, r.height() + 2);
            for cell in pages(expanded, LOCALITY) {
                nearby.entry(cell).or_default().push(i);
            }
        }
        let mut affected = IdTree::new();
        let unchanged = previous.filter(|old| {
            same_geography
                && old.sources == sources
                && fields
                    .iter()
                    .zip(&old.fields)
                    .all(|(field, prior)| Arc::ptr_eq(&field.active.field, &prior.active.field))
        });
        let patch_owners = unchanged.map_or_else(
            || {
                let claims = sources
                    .iter()
                    .zip(&fields)
                    .map(|(&(id, _), field)| (id, field.active.claims.as_ref()))
                    .collect::<Vec<_>>();
                // Same offices over the same patches: only the patches that a
                // changed field claimed, or claimed before, are decided again.
                let dirty = previous
                    .filter(|old| same_geography && old.sources == sources)
                    .map(|old| {
                        let mut dirty = BTreeSet::new();
                        for (field, prior) in fields.iter().zip(&old.fields) {
                            if !Arc::ptr_eq(&field.active.claims, &prior.active.claims) {
                                dirty.extend(field.active.claims.iter().map(Claim::key));
                                dirty.extend(prior.active.claims.iter().map(Claim::key));
                            }
                        }
                        (old, dirty)
                    });
                Arc::new(match dirty {
                    Some((old, dirty)) => {
                        PatchOwners::updated(&claims, &old.patch_owners, &dirty, &mut affected)
                    }
                    None => PatchOwners::new(
                        claims.iter().copied(),
                        previous.map(|old| old.patch_owners.as_ref()),
                        same_geography,
                        &mut affected,
                    ),
                })
            },
            |old| old.patch_owners.clone(),
        );
        let mut walking = Self {
            sources,
            fields,
            nearby,
            patch_owners,
            clearings: unchanged.and_then(|old| old.clearings.clone()),
            affected,
            patch_revision: cache.patch_revision,
        };
        if own_clearings && unchanged.is_none() {
            let clearings = holes::claim(walking.patch_owners.clearings(), |tile| {
                walking.raw_owner(tile)
            });
            walking.clearings = (!clearings.is_empty()).then(|| Arc::new(clearings));
        }
        if let Some(old) = previous.filter(|_| same_geography) {
            walking.mark_changed_fields(old);
            if own_clearings && unchanged.is_none() {
                // A new walk claim may cover a clearing beyond the field
                // of the Vassal that owns the forest around it.
                for (current, other) in [
                    (&walking.clearings, &old.clearings),
                    (&old.clearings, &walking.clearings),
                ] {
                    for (&tile, &office) in current.iter().flat_map(|rows| rows.iter()) {
                        if other.as_ref().and_then(|rows| rows.get(&tile)).copied() != Some(office)
                        {
                            walking.affected.insert(office);
                        }
                    }
                }
            }
        } else {
            walking
                .affected
                .extend(walking.sources.iter().map(|&(id, _)| id));
        }
        Some(walking)
    }

    fn mark_changed_fields(&mut self, old: &Self) {
        // Only tiles whose reach or steps differ can move an owner or a
        // region: a field rebuilt to the same costs moves no zone (#978).
        let mut areas = Vec::new();
        for (&(id, _), field) in old.sources.iter().zip(&old.fields) {
            let before = &field.active.field;
            match self.index(id).map(|i| &self.fields[i].active.field) {
                Some(after) if Arc::ptr_eq(before, after) => {}
                Some(after) => match after.changed_tiles(before) {
                    Some(area) => areas.extend(area),
                    None => areas.extend([before.terrain.bounds, after.terrain.bounds]),
                },
                None => areas.push(before.terrain.bounds),
            }
        }
        for (&(id, _), field) in self.sources.iter().zip(&self.fields) {
            if old.index(id).is_none() {
                areas.push(field.active.field.terrain.bounds);
            }
        }
        for area in areas {
            for page in pages(area, LOCALITY) {
                for &index in self.nearby.get(&page).into_iter().flatten() {
                    let bounds = self.fields[index].active.field.terrain.bounds;
                    if area.min.x < bounds.max.x
                        && area.max.x > bounds.min.x
                        && area.min.y < bounds.max.y
                        && area.max.y > bounds.min.y
                    {
                        self.affected.insert(self.sources[index].0);
                    }
                }
            }
        }
    }

    fn index(&self, id: EntityId) -> Option<usize> {
        self.sources
            .binary_search_by_key(&id, |&(source, _)| source)
            .ok()
    }

    pub(in super::super) fn zone_changed(&self, id: EntityId) -> bool {
        self.affected.contains(&id)
    }

    fn current(&self, world: &GameWorld, player: PlayerId) -> bool {
        let cache = &world.economy.walking;
        self.patch_revision == cache.patch_revision
            && self.fields.iter().all(|field| field.current(world, player))
    }

    pub(in super::super) fn offices(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.sources.iter().map(|&(id, _)| id)
    }

    pub(in super::super) fn regions(&self, id: EntityId) -> Option<(TileRect, Vec<u32>)> {
        let index = self.index(id)?;
        let field = &self.fields[index].active.field;
        Some((field.terrain.bounds, field.regions(|| self.owned(index))?))
    }

    fn candidates(&self, at: TileCoord) -> impl Iterator<Item = (EntityId, &Field)> {
        self.nearby
            .get(&page(at, LOCALITY))
            .into_iter()
            .flatten()
            .map(|&i| (self.sources[i].0, self.fields[i].active.field.as_ref()))
    }

    pub(in super::super) fn owns(&self, id: EntityId, at: TileCoord) -> bool {
        self.owner(at) == Some(id)
    }

    pub(in super::super) fn patch_owner(&self, at: TileCoord) -> Option<EntityId> {
        self.patch_owners.owner(at)
    }

    pub(super) fn owner(&self, at: TileCoord) -> Option<EntityId> {
        self.raw_owner(at)
            .or_else(|| self.clearings.as_ref()?.get(&at).copied())
    }

    fn raw_owner(&self, at: TileCoord) -> Option<EntityId> {
        self.patch_owner(at).or_else(|| {
            self.candidates(at)
                .filter_map(|(id, field)| Some((field.cost(at)?, id)))
                .min()
                .map(|(_, id)| id)
        })
    }
}

#[derive(Debug, Default)]
pub(crate) struct ZoneCache {
    revision: u64,
    patch_revision: u64,
    /// One charge per immutable guide, released with its last shared handle.
    guide_bytes: Arc<std::sync::atomic::AtomicUsize>,
    changed: BTreeMap<(i32, i32), GroundRevision>,
    walls: BTreeSet<TileCoord>,
    ground: std::sync::Mutex<ground::Ground>,
    domains: std::sync::Mutex<domains::Walks>,
    atlas: std::sync::Mutex<domains::Atlas>,
    patches: std::sync::Mutex<patches::PatchCatalog>,
    /// Until this tick the Stewards' first looks follow `FIRST_LOOK_SECONDS`.
    first_looks_until: u64,
    pub(in super::super) stewards: Groups,
    pub(in super::super) vassals: Groups,
    /// Units that stepped onto another tile this tick, while any Steward or
    /// Vassal domain exists: the only input of domain membership.
    pub(in crate::game_world) moved: Vec<EntityId>,
}

#[derive(Debug, Default)]
struct GroundRevision {
    barriers: u64,
    bridges: u64,
}

impl ZoneCache {
    /// Whether the Steward groups are still staggering their first looks.
    pub(in crate::game_world) fn staggering(&self, tick: u64) -> bool {
        tick < self.first_looks_until
    }

    /// Reopen a restored AI office on its own second, independent of
    /// the tick phase already assigned by the office registry. The clock
    /// disappears with the normal initial walking-field interval.
    pub(in crate::game_world) fn opens_later(
        &self,
        now: u64,
        hz: u32,
        id: aoe_core::EntityId,
    ) -> bool {
        if !self.staggering(now) {
            return false;
        }
        let seconds = groups::FIRST_LOOK_SECONDS;
        let start = self
            .first_looks_until
            .saturating_sub((seconds + 2) * u64::from(hz));
        let phase = (u64::from(id.0.wrapping_mul(2654435761)) * seconds) >> 32;
        now < start.saturating_add(phase * u64::from(hz))
    }

    fn latest(&self, rect: TileRect) -> u64 {
        pages(rect, CHUNK_TILES)
            .filter_map(|page| self.changed.get(&page))
            .map(|change| change.barriers.max(change.bridges))
            .max()
            .unwrap_or(0)
    }

    fn bridge_revision(&self, rect: TileRect) -> u64 {
        pages(rect, CHUNK_TILES)
            .filter_map(|page| self.changed.get(&page))
            .map(|change| change.bridges)
            .max()
            .unwrap_or(0)
    }
}

impl GameWorld {
    /// A restore left every group without a zone: spread their first looks.
    pub(in crate::game_world) fn stagger_steward_looks(&mut self, tick: u64) {
        let hz = u64::from(self.config.tick_hz);
        self.economy.walking.first_looks_until = tick + (groups::FIRST_LOOK_SECONDS + 2) * hz;
    }

    /// Movement's tile change of one unit, kept only while domains exist.
    pub(crate) fn management_tile_changed(&mut self, id: EntityId) {
        if !self.economy.stewards.active.is_empty() || self.vassal_domains_exist() {
            self.economy.walking.moved.push(id);
        }
    }
    pub(crate) fn management_ground_changed(&mut self, area: TileRect) {
        let cache = &mut self.economy.walking;
        cache.revision += 1;
        cache
            .atlas
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .invalidate(area);
        for page in pages(area, CHUNK_TILES) {
            cache.changed.entry(page).or_default().bridges = cache.revision;
        }
        cache.stewards.ground_changed();
        cache.vassals.ground_changed();
    }

    /// Fog was switched: every domain looks again within a second.
    pub(crate) fn management_fog_changed(&mut self) {
        let cache = &mut self.economy.walking;
        cache.stewards.ground_changed();
        cache.vassals.ground_changed();
    }

    pub(in crate::game_world) fn management_barrier_changed(&mut self, area: TileRect) {
        let cache = &mut self.economy.walking;
        cache.revision += 1;
        cache
            .atlas
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .invalidate(area);
        for page in pages(area, CHUNK_TILES) {
            cache.changed.entry(page).or_default().barriers = cache.revision;
        }
    }

    pub(in crate::game_world) fn management_wall_changed(&mut self, area: TileRect, blocked: bool) {
        for tile in field::tiles(area) {
            if blocked {
                self.economy.walking.walls.insert(tile);
            } else {
                self.economy.walking.walls.remove(&tile);
            }
        }
        self.management_barrier_changed(area);
    }

    pub(in crate::game_world) fn management_resources_changed(&mut self) {
        self.economy.walking.patch_revision += 1;
    }
}

#[cfg(test)]
mod tests;

impl ZoneCache {
    pub(crate) fn storage_bytes(&self, out: &mut BTreeMap<&'static str, usize>) {
        let mut geography = patches::memory::Geography::default();
        let (stewards, first) = self.stewards.storage_bytes(&mut geography);
        let (vassals, second) = self.vassals.storage_bytes(&mut geography);
        out.insert("steward_fields", stewards);
        out.insert("vassal_fields", vassals);
        out.insert("office_claims", first + second);
        let ground = self
            .ground
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .storage_bytes();
        let patches = self
            .patches
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .storage_bytes(&mut geography);
        out.insert(
            "guide_costs",
            self.guide_bytes.load(std::sync::atomic::Ordering::Relaxed),
        );
        out.insert("office_patches", geography.bytes);
        let domains = self
            .domains
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .bytes();
        let atlas = self.atlas.lock().unwrap_or_else(|e| e.into_inner()).bytes();
        out.insert("office_terrain", ground + patches + domains + atlas);
    }
}
