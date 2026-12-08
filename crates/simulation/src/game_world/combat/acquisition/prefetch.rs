//! The looks of one acquisition turn, decided side by side (#1524 W5,
//! rule 2): the expensive reads of the loop — whether any enemy is within a
//! marcher's look, and which target a look picks — run on workers against
//! the world as the phase starts. The loop then applies the turns in id
//! order as before, and takes a look only while what it read still holds:
//! the unit is as it was, the look covers the same area, and the target
//! still fits (an earlier soldier of the loop may have crowded it). Any
//! other look runs in the loop as before, so a wrong guess only costs the
//! unused look, and the outcome never depends on the worker count.
use super::super::targeting::{BuildingTargets, Look, TargetArea, TargetProbe};
use crate::{GameUnit, GameWorld, UnitKind, UnitTask};
use aoe_core::{CombatStance, EntityId};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

/// What a worker read for one turn.
pub(super) struct Looked {
    /// The unit as the look saw it.
    pub(super) state: GameUnit,
    /// `enemy_within_look`, for a marcher.
    pub(super) within: Option<bool>,
    look: Option<(TargetArea, BuildingTargets, TargetProbe)>,
}

impl Looked {
    /// The look's probe, while it answers the loop's look of `u`.
    pub(super) fn fits(
        &self,
        world: &GameWorld,
        u: &GameUnit,
        area: &TargetArea,
        buildings: BuildingTargets,
    ) -> Option<TargetProbe> {
        let (seen, mode, probe) = self.look?;
        (self.state == *u
            && seen == *area
            && mode == buildings
            && probe
                .target
                .is_none_or(|target| world.target_fits_actor(area, target)))
        .then_some(probe)
    }
}

impl GameWorld {
    pub(super) fn prefetch_acquisition(
        &mut self,
        ids: &[EntityId],
        idle_period: u64,
    ) -> BTreeMap<EntityId, Looked> {
        if ids.is_empty() {
            return BTreeMap::new();
        }
        let world = &*self;
        let looks = crate::game_world::parallel::par_map_each(ids, |&id| {
            let mut scratch = Look::in_place();
            let looked = world.look_ahead(&mut scratch, id, idle_period);
            (looked, scratch)
        });
        let mut out = BTreeMap::new();
        for (&id, (looked, scratch)) in ids.iter().zip(looks) {
            self.absorb_look(scratch);
            if let Some(looked) = looked {
                out.insert(id, looked);
            }
        }
        out
    }

    /// The reads `advance_acquisition` would make for `id` now. It mirrors
    /// the loop's conditions; a wrong guess only costs an unused look.
    fn look_ahead(&self, scratch: &mut Look, id: EntityId, idle_period: u64) -> Option<Looked> {
        let index = *self.lookup.get(&id)?;
        let u = self.units[index].state;
        if self.stands_idle(&u) && !(self.tick.0 + u64::from(id.0)).is_multiple_of(idle_period) {
            return None;
        }
        if u.kind == UnitKind::Villager
            || u.hp == 0
            || u.auto_scout
            || u.stance == CombatStance::NoAttack
            || self.embarked(id)
        {
            return None;
        }
        let mut looked = Looked {
            state: u,
            within: None,
            look: None,
        };
        if (u.moving || u.planning) && !self.combat.attackers.contains_key(&id) {
            let within = self.enemy_within_look(&u);
            looked.within = Some(within);
            if !within {
                return Some(looked);
            }
        }
        let building_attack = self
            .combat
            .attackers
            .get(&id)
            .copied()
            .filter(|a| a.origin.is_some())
            .and_then(|a| {
                self.building(a.target)
                    .map(|b| (a, b.kind.is_obstacle_target()))
            });
        let marching = (u.moving || u.planning || matches!(u.task, UnitTask::Moving))
            && self.offensive_continuation(id).is_some();
        if ((u.moving || u.planning) && building_attack.is_none() && !marching)
            || (!matches!(u.task, UnitTask::Idle) && building_attack.is_none() && !marching)
            || (building_attack.is_some()
                && !(self.tick.0 + u64::from(id.0)).is_multiple_of(self.config.ticks(4)))
            || self.civic_scout_stays_clear(&u)
        {
            return Some(looked);
        }
        let mut area = self.acquisition_area(&u)?;
        if marching {
            let range = self
                .native_attack_ranges(u.player, &self.unit_state_stats(&u))
                .1;
            area.max = area.max.min(range);
        }
        let buildings = self.acquisition_buildings(id, index, marching, building_attack);
        let probe = self.acquire_target_in(scratch, &area, buildings);
        looked.look = Some((area, buildings, probe));
        Some(looked)
    }
}
