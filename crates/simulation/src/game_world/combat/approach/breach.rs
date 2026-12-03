//! An attack order whose target stands behind hostile buildings breaks the
//! first one on the straight line, then attack-moves on to the target. The
//! 11-19 rule for offensive orders: an enemy building on the way is a target,
//! never a wall to walk round (attack-move groups already breach this way,
//! `formation/orders/breach.rs`).
use super::super::tick::Goal;
use crate::game_world::formation::Resume;
use crate::{GameWorld, MovementWaypoint};
use aoe_core::{EntityId, WorldPosition};

impl GameWorld {
    /// The hostile building to break before `target` can be hit: the first on
    /// the straight line from the attacker to the target's centre, unless the
    /// attacker's weapon already reaches the target from the near side of it.
    /// A target the attacker can still reach (a far one) is not worth a
    /// breach when the building can be walked round in a few steps.
    pub(in crate::game_world) fn attack_breach(
        &self,
        id: EntityId,
        target: EntityId,
        goal: &Goal,
        reachable: bool,
    ) -> Option<EntityId> {
        let unit = self.unit(id)?;
        if unit.kind.is_naval() || crate::unit_combat(unit.kind).attack == 0 {
            return None;
        }
        let (approach, blocker) = self.direct_blocker(unit.player, unit.position, goal.centre())?;
        if blocker == target
            || (reachable
                && self.short_way_round(unit.player, unit.kind, approach, blocker, goal.centre()))
        {
            return None;
        }
        let stats = self.unit_state_stats(&unit);
        let (_, range) = self.native_attack_ranges(unit.player, &stats);
        let near_side = WorldPosition::from_tile_center(approach).ok()?;
        (goal.distance_squared(near_side) > range * range).then_some(blocker)
    }

    /// Turns `id`'s attack on `target` into an attack on the building in the
    /// way; the attack then resumes as an attack-move to the target's place,
    /// or the attack-move the unit was already on. False when no building
    /// blocks the straight line or it cannot be attacked. `reachable`: the
    /// search found a far firing tile, so a short way round is preferred.
    pub(in crate::game_world) fn breach_toward(
        &mut self,
        id: EntityId,
        target: EntityId,
        goal: &Goal,
        reachable: bool,
    ) -> bool {
        let Some(blocker) = self.attack_breach(id, target, goal, reachable) else {
            return false;
        };
        let Some(player) = self.unit(id).map(|unit| unit.player) else {
            return false;
        };
        let destination = self.config.snap_ground_position(goal.centre());
        let resume = self.offensive_resume(id).unwrap_or_else(|| {
            Resume::new(destination, MovementWaypoint::individual(destination, true))
        });
        // The player's queued legs stay behind the breach, as behind a repath.
        let queue = self.move_queues.remove(&id);
        let issued = self.issue_attack(player, id, blocker).is_ok();
        if let Some(queue) = queue {
            self.move_queues.insert(id, queue);
        }
        if !issued {
            return false;
        }
        if let Some(attacker) = self.combat.attackers.get_mut(&id) {
            attacker.resume = Some(resume);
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
