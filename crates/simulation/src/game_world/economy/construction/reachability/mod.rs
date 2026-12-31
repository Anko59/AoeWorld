//! A construction site is usable from a walkable perimeter tile.

use super::*;
use crate::GameWorldError;
use crate::game_world::movement_step::slots::squared;
use aoe_core::WorldPosition;
use aoe_map::LandBucket;

const NEARBY_VILLAGER_TILES: i32 = 16;
/// Perimeter tiles one approach tries before reporting failure.
const APPROACH_TILE_TRIES: usize = 6;

impl GameWorld {
    pub(crate) fn forget_foundation_worker(&mut self, unit: crate::GameUnit) {
        if unit.kind == UnitKind::Villager
            && let Some(workers) = self.economy.villagers.get_mut(&unit.player)
        {
            workers.remove(&unit.id);
            if workers.is_empty() {
                self.economy.villagers.remove(&unit.player);
            }
        }
    }

    /// Check before spending resources or creating a reservation. Most sites
    /// are served by the named or nearby workers. A missed local search reads
    /// only the owner's villager index, including detached settlements.
    pub(in super::super) fn validate_foundation_reach(
        &self,
        player: PlayerId,
        preferred: &[EntityId],
        footprint: TileRect,
    ) -> Result<(), EconomyError> {
        self.foundation_reach(player, preferred, footprint, true)
    }

    /// `validate_foundation_reach` for an order that names its builders:
    /// only they are sent, so another villager's reach does not count. A
    /// site they cannot reach used to be placed, charged, refunded and
    /// removed in the same call: 92% of the foundations placed on the
    /// owner's Asia game (#978).
    pub(in crate::game_world) fn validate_builders_reach(
        &self,
        player: PlayerId,
        builders: &[EntityId],
        footprint: TileRect,
    ) -> Result<(), EconomyError> {
        self.foundation_reach(player, builders, footprint, false)
    }

    fn foundation_reach(
        &self,
        player: PlayerId,
        preferred: &[EntityId],
        footprint: TileRect,
        others: bool,
    ) -> Result<(), EconomyError> {
        let workers = self.economy.villagers.get(&player);
        if workers.is_none() && preferred.is_empty() {
            return Err(GameWorldError::Unreachable.into());
        }
        let mut goals = perimeter(footprint);
        goals.retain(|&tile| self.tile_passable(tile));
        if goals.is_empty() {
            return Err(GameWorldError::Unreachable.into());
        }
        let bucket = villager_bucket()?;
        // Villagers can share a tile. Prove each distinct route origin once.
        let mut tested = std::collections::BTreeSet::new();
        let mut check = |unit: crate::GameUnit| -> Result<bool, GameWorldError> {
            if unit.hp == 0
                || !(unit.kind == UnitKind::Villager
                    || (unit.kind.builds() && preferred.contains(&unit.id)))
                || unit.player != player
                || self.embarked(unit.id)
            {
                return Ok(false);
            }
            let from = self.route_origin(unit.kind, unit.position).tile_floor();
            if (others || preferred.len() > 1) && !tested.insert(from) {
                return Ok(false);
            }
            self.land_reachable_any(player, bucket, from, &goals)
        };
        for unit in preferred.iter().filter_map(|&id| self.unit(id)) {
            if check(unit)? {
                return Ok(());
            }
        }
        if !others {
            return Err(GameWorldError::Unreachable.into());
        }
        let r = NEARBY_VILLAGER_TILES;
        let near = TileRect::from_xywh(
            footprint.min.x - r,
            footprint.min.y - r,
            footprint.width() + 2 * r,
            footprint.height() + 2 * r,
        )
        .clamp(self.config.width_tiles, self.config.height_tiles);
        for unit in self.query_standing(near).0 {
            if check(unit)? {
                return Ok(());
            }
        }
        for unit in workers
            .into_iter()
            .flatten()
            .filter_map(|&id| self.unit(id))
        {
            if !near.contains(unit.position.tile_floor()) && check(unit)? {
                return Ok(());
            }
        }
        Err(GameWorldError::Unreachable.into())
    }

    /// How many bodies of `kind` fit round `footprint`.
    pub(super) fn site_room(&self, kind: UnitKind, footprint: TileRect) -> usize {
        self.work_places(kind, footprint).inner.len()
    }

    /// Nobody stands at `at` or is on the way to it.
    fn work_place_free(&self, id: EntityId, at: WorldPosition) -> bool {
        !self.destination_point_reserved(at, id)
            && self
                .lookup
                .get(&id)
                .is_some_and(|&index| !self.position_occupied(index, at, true))
    }

    /// Is there a place beside `footprint` that no body holds or is walking
    /// to? A builder sent to a site without one would push at a worker for as
    /// long as that worker builds.
    pub(super) fn foundation_has_free_place(&self, builder: EntityId, footprint: TileRect) -> bool {
        self.unit(builder).is_some_and(|unit| {
            self.work_places(unit.kind, footprint)
                .inner
                .iter()
                .any(|&at| self.work_place_free(builder, at))
        })
    }

    /// A builder beside the site whose place somebody took meanwhile walks to
    /// the nearest free one instead of pushing at the worker.
    pub(super) fn shuffle_to_free_place(
        &mut self,
        id: EntityId,
        target: EntityId,
        footprint: TileRect,
    ) {
        let Some(&index) = self.lookup.get(&id) else {
            return;
        };
        let stored = &self.units[index];
        let Some(goal) = stored.order.map(|order| order.destination) else {
            return;
        };
        // A taken place is only a reason to move once the approach is stalled
        // (twice the wait for the friendly squeeze, as in
        // `stalled_work_approach`); re-check every 16 blocked ticks so a
        // builder is never re-routed each tick.
        let step = self.config.reference_ticks_per_tick();
        let stalled = 2 * crate::game_world::movement_step::settling::PASS_AFTER_TICKS;
        let stuck = stored.obstruction.is_some_and(|o| {
            o.blocked >= stalled && o.blocked / 16 != o.blocked.saturating_sub(step) / 16
        });
        if stuck
            && adjacent(footprint, stored.state.position.tile_floor())
            && !self.work_place_free(id, goal)
            && self.foundation_has_free_place(id, footprint)
        {
            let _ = self.approach_building(
                id,
                footprint,
                0,
                self.room_for_direct_approach(id, target, 0),
            );
        }
    }

    /// A worker between two ring positions can block both. Use the ring
    /// itself when space is tight, and keep bridge entrances clear.
    pub(super) fn room_for_direct_approach(
        &self,
        id: EntityId,
        target: EntityId,
        incoming: usize,
    ) -> bool {
        let crew = self.economy.builders.assigned_count(target) + incoming;
        let Some(unit) = self.unit(id) else {
            return false;
        };
        self.economy.buildings.get(&target).is_some_and(|b| {
            b.kind != BuildingKind::Bridge && 2 * crew <= self.site_room(unit.kind, b.footprint)
        })
    }

    /// Walk to a reachable place beside `footprint`, a free one first. Rotate
    /// the choices when a previous attempt could not use its place.
    pub(super) fn approach_building(
        &mut self,
        id: EntityId,
        footprint: TileRect,
        skip: usize,
        direct: bool,
    ) -> Result<(), GameWorldError> {
        let unit = self.unit(id).ok_or(GameWorldError::UnknownEntity)?;
        let origin = self.route_origin(unit.kind, unit.position).tile_floor();
        let ship = unit.kind == UnitKind::FishingShip;
        let mut places = self.work_places(unit.kind, footprint).inner.clone();
        // A worker facing a wall can head straight for it. Keep the
        // evenly spaced ring as the fallback for corners and occupied places.
        let p = unit.position;
        let r = unit.kind.collision_radius() + 8;
        let x = p.x.clamp(footprint.min.x * 1024, footprint.max.x * 1024);
        let y = p.y.clamp(footprint.min.y * 1024, footprint.max.y * 1024);
        if direct && !ship && (x == p.x) != (y == p.y) {
            let at = WorldPosition::new(x + (p.x - x).signum() * r, y + (p.y - y).signum() * r);
            if self.interaction_point_free(id, at) && !places.contains(&at) {
                places.push(at);
            }
        }
        places.sort_unstable_by_key(|&at| (squared(unit.position, at), at.y, at.x));
        let (mut candidates, taken): (Vec<_>, Vec<_>) = places
            .into_iter()
            .partition(|&at| self.work_place_free(id, at));
        candidates.extend(taken);
        if !candidates.is_empty() {
            let by = skip % candidates.len();
            candidates.rotate_left(by);
        }
        let mut failure = GameWorldError::Unreachable;
        // Unreachable tiles use no movement attempts, and are proved once.
        let bucket = villager_bucket()?;
        let mut reached = std::collections::BTreeMap::new();
        let mut tried = 0;
        for at in candidates {
            let tile = at.tile_floor();
            let open = match reached.get(&tile) {
                Some(&open) => open,
                None => ship || self.land_reachable(unit.player, bucket, origin, tile)?,
            };
            reached.insert(tile, open);
            if !open {
                continue;
            }
            tried += 1;
            match self.issue_commute(id, at) {
                Ok(_) => return Ok(()),
                Err(error @ GameWorldError::Environment(_)) => return Err(error),
                Err(error) => failure = error,
            }
            // Its neighbours on the tile would be refused the same way.
            reached.insert(tile, false);
            if tried == APPROACH_TILE_TRIES {
                break;
            }
        }
        Err(failure)
    }
}

fn villager_bucket() -> Result<LandBucket, GameWorldError> {
    LandBucket::for_radius(UnitKind::Villager.collision_radius()).ok_or(GameWorldError::Unreachable)
}
