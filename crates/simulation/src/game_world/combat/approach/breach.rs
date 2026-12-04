//! Attack the hostile footprint that prevents a direct or short approach.
use super::super::tick::Goal;
use crate::game_world::formation::Resume;
use crate::{GameWorld, MovementWaypoint};
use aoe_core::{EntityId, WorldPosition};

impl GameWorld {
    /// The hostile building to break before `target` can be hit: the first on
    /// the straight line from the attacker to the target's centre, unless the
    /// attacker's weapon already reaches the target from the near side of it.
    /// A local bypass can rule out a building on a route with a long detour.
    pub(in crate::game_world) fn attack_breach(
        &self,
        id: EntityId,
        target: EntityId,
        goal: &Goal,
        check_short_detour: bool,
    ) -> Option<EntityId> {
        let unit = self.unit(id)?;
        if unit.kind.is_naval() || crate::unit_combat(unit.kind).attack == 0 {
            return None;
        }
        let (approach, blocker) = self.direct_blocker(unit.player, unit.position, goal.centre())?;
        if blocker == target {
            return None;
        }
        let stats = self.unit_state_stats(&unit);
        let (_, range) = self.native_attack_ranges(unit.player, &stats);
        let near_side = WorldPosition::from_tile_center(approach).ok()?;
        (goal.distance_squared(near_side) > range * range
            && !(check_short_detour
                && self.short_way_round(unit.player, unit.kind, approach, blocker, goal.centre())))
        .then_some(blocker)
    }

    /// Acquisition rejected the contact itself. Use the blocker if it is
    /// visible and reachable and there is no short bypass around it.
    pub(crate) fn blocked_contact_target(
        &self,
        id: EntityId,
        target: EntityId,
    ) -> Option<EntityId> {
        let unit = self.unit(id)?;
        let goal = self.attack_order_goal(target, unit.player, true)?;
        let blocker = self.attack_breach(id, target, &goal, true)?;
        (self.target_visible_to(unit.player, blocker) && self.attack_spot_free(id, blocker))
            .then_some(blocker)
    }

    /// Keep a pursuing soldier's stance and a march's continuation through
    /// the breach. An explicit attack resumes toward the original target.
    pub(in crate::game_world) fn breach_toward(
        &mut self,
        id: EntityId,
        target: EntityId,
        goal: &Goal,
        check_short_detour: bool,
    ) -> bool {
        let Some(blocker) = self.attack_breach(id, target, goal, check_short_detour) else {
            return false;
        };
        let Some(player) = self.unit(id).map(|unit| unit.player) else {
            return false;
        };
        let attack = self
            .combat
            .attackers
            .get(&id)
            .filter(|a| a.target == target);
        let origin = attack.and_then(|a| a.origin);
        if origin.is_some()
            && (!self.target_visible_to(player, blocker) || !self.attack_spot_free(id, blocker))
        {
            return false;
        }
        let resume = self.offensive_resume(id).or_else(|| {
            origin.is_none().then(|| {
                let at = self.config.snap_ground_position(goal.centre());
                Resume::new(at, MovementWaypoint::individual(at, true))
            })
        });
        // The player's queued legs stay behind the breach, as behind a repath.
        let queue = self.move_queues.remove(&id);
        let issued = self
            .issue_attack_in_combat_phase(player, id, blocker)
            .is_ok();
        if let Some(queue) = queue {
            self.move_queues.insert(id, queue);
        }
        if !issued {
            return false;
        }
        if let Some(attacker) = self.combat.attackers.get_mut(&id) {
            attacker.origin = origin;
            attacker.resume = resume;
        }
        true
    }
}

impl GameWorld {
    /// An enemy building that neither shoots nor obstructs a march: a house,
    /// a farm, a mill. Its owner's soldiers are the fight.
    pub(in crate::game_world) fn harmless_building(&self, id: EntityId) -> bool {
        self.building(id)
            .is_some_and(|b| !b.kind.is_obstacle_target() && self.building_arrow_count(id) == 0)
    }

    /// Whether another player's units stand in a spatial chunk within
    /// `DEFENDED_TILES` of `at`: the fight is with them, not the houses.
    pub(in crate::game_world) fn enemy_units_near(
        &self,
        player: aoe_core::PlayerId,
        at: aoe_core::TileCoord,
    ) -> bool {
        const DEFENDED_TILES: i32 = 16;
        let size = aoe_core::SPATIAL_CHUNK_TILES;
        let (x0, y0) = (
            (at.x - DEFENDED_TILES).div_euclid(size),
            (at.y - DEFENDED_TILES).div_euclid(size),
        );
        let (x1, y1) = (
            (at.x + DEFENDED_TILES).div_euclid(size),
            (at.y + DEFENDED_TILES).div_euclid(size),
        );
        (y0..=y1).any(|y| {
            (x0..=x1).any(|x| {
                self.enemies_present(&self.chunks.presence, aoe_core::ChunkCoord { x, y }, player)
            })
        })
    }
}
