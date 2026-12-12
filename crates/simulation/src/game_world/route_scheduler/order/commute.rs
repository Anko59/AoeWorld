//! Distant AI workers reserve an arrival with a trip time. Their departure
//! body stays live until then, like parked gatherers. A blocked landing,
//! danger or human view switches back to physical navigation.
use crate::game_world::agenda::Phase;
use crate::{GameWorld, UnitKind};
use aoe_core::{ChunkCoord, EntityId, TileRect, WorldPosition};
use aoe_map::LandBucket;

impl GameWorld {
    fn quiet_commute(&self, index: usize, to: WorldPosition) -> bool {
        let unit = &self.units[index].state;
        if unit.kind != UnitKind::Villager
            || unit.hp == 0
            || self.vision.human_seats.is_empty()
            || self.vision.human_seats.contains(&unit.player)
            || unit.attack_target.is_some()
            || self.units[index].formation.is_some()
            || self.embarked(unit.id)
        {
            return false;
        }
        !self.commute_is_visible(unit.position, to) && self.commute_ground(index, to)
    }

    fn commute_is_visible(&self, origin: WorldPosition, to: WorldPosition) -> bool {
        let a = origin.tile_floor();
        let b = to.tile_floor();
        let area = TileRect::from_xywh(
            a.x.min(b.x),
            a.y.min(b.y),
            (a.x - b.x).abs() + 1,
            (a.y - b.y).abs() + 1,
        );
        self.watched_rect(area)
    }

    pub(crate) fn reveal_commutes(&mut self) {
        for (&id, &(_, to)) in &self.economy.commuting {
            if self
                .unit(id)
                .is_some_and(|u| self.commute_is_visible(u.position, to))
            {
                self.active_movers.insert(id);
            }
        }
    }

    fn commute_ground(&self, index: usize, to: WorldPosition) -> bool {
        let unit = &self.units[index].state;
        let a = unit.position.tile_floor();
        let b = to.tile_floor();
        if !self.body_position_clear(unit.kind, to) {
            return false;
        }
        if !self.has_route_navigation() {
            return self.interaction_line_clear(unit.kind, unit.position, to);
        }
        LandBucket::for_radius(unit.kind.collision_radius()).is_some_and(|bucket| {
            self.land_reachable(unit.player, bucket, a, b)
                .unwrap_or(false)
        })
    }

    pub(super) fn arrival_tick(&self, index: usize, to: WorldPosition) -> Option<u64> {
        if self.economy.no_sleep || self.economy.no_trips || !self.quiet_commute(index, to) {
            return None;
        }
        let unit = &self.units[index].state;
        let dx = i64::from(unit.position.x) - i64::from(to.x);
        let dy = i64::from(unit.position.y) - i64::from(to.y);
        let tiles = u64::from(crate::game_path::segment_length(dx, dy)).div_ceil(1024);
        if !(2..=64).contains(&tiles) {
            return None;
        }
        Some(self.tick.0 + self.office_walk_ticks(unit, tiles).max(1))
    }

    pub(crate) fn advance_commute(&mut self, id: EntityId, changed: &mut Vec<EntityId>) -> bool {
        let Some(&(due, to)) = self.economy.commuting.get(&id) else {
            return false;
        };
        let Some(&index) = self.lookup.get(&id) else {
            self.economy.commuting.remove(&id);
            return false;
        };
        let actor = &self.units[index];
        let u = actor.state;
        if actor.order.is_none_or(|o| o.destination != to) || actor.formation.is_some() || u.hp == 0
        {
            self.economy.commuting.remove(&id);
            return false;
        }
        // advance_movement publishes tick + 1 at the end of this phase.
        // Consume an appointment due then during this step.
        let landing = self.tick.0 + 1;
        if landing < due
            && actor.planning_since + 1 >= self.tick.0
            && !self.commute_is_visible(u.position, to)
            && self.combat.chased.binary_search(&id).is_err()
        {
            self.agenda.schedule(Phase::Mover, id, due - 1);
            return true;
        }
        let valid = landing >= due
            && self.quiet_commute(index, to)
            && self.combat.chased.binary_search(&id).is_err()
            && !self.position_occupied(index, to, false);
        self.economy.commuting.remove(&id);
        self.stop_movement(index);
        changed.push(id);
        if !valid {
            self.route_metrics.commute_fallbacks += 1;
            if let Err(error) = self.issue_task_move(id, to) {
                self.set_movement_error(index, Some(error));
            }
            return true;
        }
        let actor = &mut self.units[index];
        actor.state.previous_position = u.position;
        actor.state.position = to;
        let after = actor.state;
        self.track_unit_step(id, u.position.tile_floor(), &after);
        let bucket = ChunkCoord::from_position(to);
        if self.units[index].bucket != bucket {
            self.move_bucket(index, bucket);
        }
        self.update_unit_vision(id);
        self.index_destination(id);
        self.route_metrics.commute_arrivals += 1;
        true
    }
}
