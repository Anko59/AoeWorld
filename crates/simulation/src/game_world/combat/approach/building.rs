//! A land melee attack needs legal ground within reach of the footprint.
use super::{Goal, MELEE_RANGE_SUBUNITS};
use crate::{GameUnit, GameWorld};
use aoe_core::{FIXED_SUBUNITS_PER_TILE, WorldPosition};

const CONTACT_DISTANCE: i64 = 3 * MELEE_RANGE_SUBUNITS;

pub(crate) fn in_building_contact(goal: Goal, at: WorldPosition) -> bool {
    goal.distance_squared(at) <= CONTACT_DISTANCE * CONTACT_DISTANCE
}

impl GameWorld {
    pub(crate) fn shares_building_contact(&self, unit: &GameUnit, goal: &Goal) -> bool {
        if !matches!(goal, Goal::Building(_)) || unit.kind.is_naval() {
            return false;
        }
        if unit.kind.is_imported() {
            return self
                .imported_unit_stats(unit.player, unit.kind)
                .is_some_and(|row| {
                    row.combat.attack_kind == crate::DamageKind::Melee && row.projectile.is_none()
                });
        }
        self.melee_attack_positions(unit)
    }

    pub(crate) fn melee_building_assault(&self, unit: &GameUnit) -> Option<Goal> {
        let building = unit
            .attack_target
            .and_then(|id| self.economy.buildings.get(&id))?;
        let goal = Goal::Building(building.footprint);
        self.shares_building_contact(unit, &goal).then_some(goal)
    }

    /// Aim straight at the closest edge, standing clear of its footprint.
    /// If that ground is blocked the normal attack search finds another side.
    pub(in crate::game_world::combat) fn building_contact_point(
        &self,
        unit: &GameUnit,
        goal: &Goal,
        (min, range): (i64, i64),
    ) -> Option<WorldPosition> {
        let Goal::Building(rect) = *goal else {
            return None;
        };
        let at = unit.position;
        let edge = WorldPosition::new(
            at.x.clamp(
                rect.min.x * FIXED_SUBUNITS_PER_TILE,
                rect.max.x * FIXED_SUBUNITS_PER_TILE,
            ),
            at.y.clamp(
                rect.min.y * FIXED_SUBUNITS_PER_TILE,
                rect.max.y * FIXED_SUBUNITS_PER_TILE,
            ),
        );
        let distance = goal.distance_squared(at).isqrt();
        let stand_off = (i64::from(unit.kind.terrain_radius()) + 8).max(min + 2);
        if distance == 0 || stand_off > range {
            return None;
        }
        let along = |from: i32, edge: i32| {
            let offset = (i64::from(from) - i64::from(edge)) * stand_off / distance;
            (i64::from(edge) + offset) as i32
        };
        let point = WorldPosition::new(along(at.x, edge.x), along(at.y, edge.y));
        ((min * min..=range * range).contains(&goal.distance_squared(point))
            && self.interaction_static_clear(unit.kind, point)
            && self.interaction_line_clear(unit.kind, at, point))
        .then_some(point)
    }
}
