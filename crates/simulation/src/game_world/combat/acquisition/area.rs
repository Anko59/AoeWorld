//! Loaded sight and attack range for target probes and the idle index.
use super::{Goal, MELEE_RANGE_SUBUNITS};
use crate::game_world::combat::targeting::TargetArea;
use crate::{GameUnit, GameWorld};
use aoe_core::CombatStance;

impl GameWorld {
    /// The sight and range window within which an idle unit looks for enemies.
    pub(in crate::game_world::combat) fn acquisition_area(
        &self,
        u: &GameUnit,
    ) -> Option<TargetArea> {
        self.acquisition_view(u).map(|(area, _)| area)
    }

    pub(super) fn acquisition_view(&self, u: &GameUnit) -> Option<(TargetArea, u8)> {
        let (_, _, los) = self.unit_observer(u)?;
        let sight = i64::from(los) * MELEE_RANGE_SUBUNITS;
        // Preserve the player's stance in the sleep index. Only the search
        // radius changes while the company waits for a new commander.
        let holding = u.stance == CombatStance::StandGround
            || (u.task == crate::UnitTask::Idle
                && !u.moving
                && !u.planning
                && self.awaiting_captain(u.id));
        let (min, max) = if holding {
            let (min, range) = self.native_attack_ranges(u.player, &self.unit_state_stats(u));
            (min, range.min(sight))
        } else {
            // Ordinary looks use sight and the profile's unmodified minimum range.
            let min = self.base_minimum_range(u.player, u.kind);
            (min, sight)
        };
        Some((
            TargetArea {
                player: u.player,
                source: Goal::Unit(u.position, u.kind.collision_radius()),
                min,
                max,
                sight: if holding { max } else { sight },
                actor: u.id,
                buildings_only: u.kind.targets_buildings_only(),
            },
            los,
        ))
    }
}
