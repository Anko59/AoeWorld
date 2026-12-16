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
        let (min, max) = if u.stance == CombatStance::StandGround {
            let (min, range) = self.native_attack_ranges(u.player, &self.unit_state_stats(u));
            (min, range.min(sight))
        } else {
            // Ordinary looks use sight and the profile's unmodified minimum range.
            let min = if u.kind.is_imported()
                && let Some(native) = self.imported_unit_stats(u.player, u.kind)
            {
                i64::from(native.range_hundredths[0]) * MELEE_RANGE_SUBUNITS / 100
            } else {
                i64::from(self.base_unit_stats(u.player, u.kind).min_range) * MELEE_RANGE_SUBUNITS
            };
            (min, sight)
        };
        Some((
            TargetArea {
                player: u.player,
                source: Goal::Unit(u.position, u.kind.collision_radius()),
                min,
                max,
                sight: if u.stance == CombatStance::StandGround {
                    max
                } else {
                    sight
                },
                actor: u.id,
                buildings_only: u.kind.targets_buildings_only(),
            },
            los,
        ))
    }
}
