//! A construction site is usable from a walkable perimeter tile.

use super::*;
use crate::GameWorldError;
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
        for unit in self.query(near).0 {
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

    /// The route reserves a tile centre, but a worker can arrive beside
    /// that point. A bystander at the centre need not overlap the worker.
    /// Keep the centre reserved for coordinated Vassal works.
    pub(super) fn builder_contact_free(&self, index: usize, target: EntityId) -> bool {
        let actor = &self.units[index];
        let unit = &actor.state;
        let free = self.arrival_position_free(index);
        if free
            && !self
                .economy
                .dispatch
                .sites
                .get(&target)
                .is_some_and(Option::is_some)
        {
            return true;
        }
        (actor.order.is_none() || free) && !self.work_spot_busy(unit.position.tile_floor(), unit.id)
    }

    /// Is there a walkable contact beside `footprint` that no worker holds or
    /// is walking to? A builder sent to a site without one would push at a
    /// worker for as long as that worker builds.
    pub(super) fn foundation_has_free_contact(
        &self,
        builder: EntityId,
        footprint: TileRect,
    ) -> bool {
        perimeter(footprint)
            .into_iter()
            .any(|tile| self.tile_passable(tile) && !self.work_spot_busy(tile, builder))
    }

    /// A builder beside the site whose ordered contact, or the tile it stands
    /// on, is held by another builder of the site takes the nearest free contact instead of pushing
    /// at the worker. Managers and walkers on a contact never trigger this.
    pub(super) fn shuffle_to_free_contact(
        &mut self,
        id: EntityId,
        footprint: TileRect,
        held: &std::collections::BTreeSet<TileCoord>,
    ) {
        let Some(&index) = self.lookup.get(&id) else {
            return;
        };
        let Some(order) = self.units[index].order else {
            return;
        };
        // A Vassal's works reserve their own spots.
        if self
            .economy
            .builders
            .get(&id)
            .and_then(|t| self.economy.dispatch.sites.get(&t.building))
            .is_some_and(Option::is_some)
        {
            return;
        }
        let here = self.units[index].state.position.tile_floor();
        let goal = order.destination.tile_floor();
        let taken = |tile: TileCoord| held.contains(&tile) || self.economy.builders.holds(tile);
        // A held contact is only a reason to move once the work approach is
        // stalled (twice the wait for the friendly squeeze, as in
        // `stalled_work_approach`); re-check every 16 blocked ticks so a
        // builder is never re-routed each tick.
        let step = self.config.reference_ticks_per_tick();
        let stalled = 2 * crate::game_world::movement_step::settling::PASS_AFTER_TICKS;
        let stuck = (taken(here) || taken(goal))
            && self.units[index].obstruction.is_some_and(|o| {
                o.blocked >= stalled && o.blocked / 16 != o.blocked.saturating_sub(step) / 16
            });
        if !adjacent(footprint, here) || !stuck {
            return;
        }
        // Only other builders of this site reserve a contact against it: an
        // idle manager or walker on the tile is asked to step off.
        let target = self.economy.builders.get(&id).map(|t| t.building);
        let reserved: std::collections::BTreeSet<TileCoord> = self
            .economy
            .builders
            .awake
            .iter()
            .filter(|other| **other != id)
            .filter(|other| self.economy.builders.get(other).map(|t| t.building) == target)
            .filter_map(|other| self.movement_order(*other))
            .map(|order| order.destination.tile_floor())
            .collect();
        let mut free = perimeter(footprint)
            .into_iter()
            .filter(|tile| {
                *tile != goal
                    && !taken(*tile)
                    && !reserved.contains(tile)
                    && self.tile_passable(*tile)
            })
            .collect::<Vec<_>>();
        free.sort_by_key(|tile| (distance_squared(here, *tile), tile.y, tile.x));
        let player = self.units[index].state.player;
        let Ok(bucket) = villager_bucket() else {
            return;
        };
        let mut tried = 0;
        for tile in free {
            if !matches!(self.land_reachable(player, bucket, here, tile), Ok(true)) {
                continue;
            }
            if let Ok(at) = position(tile)
                && self.issue_commute(id, at).is_ok()
            {
                return;
            }
            tried += 1;
            if tried == APPROACH_TILE_TRIES {
                return;
            }
        }
    }

    /// Walk to a reachable contact beside `footprint`. Rotate the choices
    /// when a previous attempt could not use its point.
    pub(super) fn approach_building(
        &mut self,
        id: EntityId,
        footprint: TileRect,
        skip: usize,
    ) -> Result<(), GameWorldError> {
        let unit = self.unit(id).ok_or(GameWorldError::UnknownEntity)?;
        let origin = self.route_origin(unit.kind, unit.position).tile_floor();
        let ship = unit.kind == UnitKind::FishingShip;
        let mut candidates = perimeter(footprint);
        candidates.retain(|tile| {
            if ship {
                self.unit_tile_passable(UnitKind::FishingShip, *tile, &|| false)
                    .unwrap_or(false)
            } else {
                self.tile_passable(*tile)
            }
        });
        candidates.sort_by_key(|tile| {
            (
                self.work_spot_busy(*tile, id),
                distance_squared(origin, *tile),
                tile.y,
                tile.x,
            )
        });
        if !candidates.is_empty() {
            let by = skip % candidates.len();
            candidates.rotate_left(by);
        }
        let mut failure = GameWorldError::Unreachable;
        // Unreachable contact points use no movement attempts.
        let bucket = villager_bucket()?;
        let mut tried = 0;
        for tile in candidates {
            if !ship && !self.land_reachable(unit.player, bucket, origin, tile)? {
                continue;
            }
            tried += 1;
            match self.issue_commute(id, position(tile)?) {
                Ok(_) => return Ok(()),
                Err(error @ GameWorldError::Environment(_)) => return Err(error),
                Err(error) => failure = error,
            }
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
