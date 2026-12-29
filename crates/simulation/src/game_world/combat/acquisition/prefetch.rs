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

#[cfg(test)]
mod tests;

/// What a worker read for one turn.
pub(super) struct Looked {
    /// The unit as the look saw it.
    pub(super) state: GameUnit,
    pub(super) within: Option<bool>,
    pub(super) view: Option<(TargetArea, u8)>,
    look: Option<(bool, BuildingTargets, TargetProbe)>,
}

impl Looked {
    pub(super) fn area(&self, marching: bool) -> Option<TargetArea> {
        (self.look?.0 == marching).then_some(self.view?.0)
    }

    pub(super) fn fits(
        &self,
        world: &GameWorld,
        area: &TargetArea,
        buildings: BuildingTargets,
    ) -> Option<TargetProbe> {
        let (_, mode, probe) = self.look?;
        (self.view?.0 == *area
            && mode == buildings
            && probe
                .target
                .is_none_or(|target| world.target_fits_actor(area, target)))
        .then_some(probe)
    }
}

impl GameWorld {
    /// Batch consecutive turns. Keep one result per input
    /// position, including skipped turns, for ordered application.
    pub(super) fn prefetch_acquisition(
        &mut self,
        ids: &[EntityId],
        idle_period: u64,
    ) -> impl Iterator<Item = Option<Looked>> + use<> {
        let chunks: Vec<_> = ids.chunks(64).collect();
        let reads = crate::game_world::parallel::par_map_each(&chunks, |chunk| {
            let mut scratch = Look::in_place();
            let turns = chunk
                .iter()
                .map(|&id| self.look_ahead(&mut scratch, id, idle_period))
                .collect::<Vec<_>>();
            (turns, scratch.scanned())
        });
        let mut batches = Vec::with_capacity(reads.len());
        for (turns, scanned) in reads {
            self.combat.stats.targeting_scanned += scanned;
            batches.push(turns);
        }
        batches.into_iter().flatten()
    }

    pub(super) fn turn_area(
        &self,
        u: &GameUnit,
        mut area: TargetArea,
        marching: bool,
    ) -> TargetArea {
        if marching {
            let range = self
                .native_attack_ranges(u.player, &self.unit_state_stats(u))
                .1;
            area.max = area.max.min(range);
        }
        area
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
            view: None,
            look: None,
        };
        if (u.moving || u.planning) && !self.combat.attackers.contains_key(&id) {
            let view = self.acquisition_view(&u)?;
            looked.view = Some(view);
            let within = self.enemy_within_area(view.0);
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
                self.economy
                    .buildings
                    .get(&a.target)
                    .map(|b| (a, b.kind.is_obstacle_target()))
            });
        let marching = (u.moving || u.planning || matches!(u.task, UnitTask::Moving))
            && self.offensive_continuation(id).is_some();
        if ((u.moving || u.planning) && building_attack.is_none() && !marching)
            || (!matches!(u.task, UnitTask::Idle) && building_attack.is_none() && !marching)
            || (building_attack.is_some()
                && !(self.tick.0 + u64::from(id.0)).is_multiple_of(self.config.ticks(4)))
        {
            return Some(looked);
        }
        let (area, los) = looked.view.or_else(|| self.acquisition_view(&u))?;
        let area = self.turn_area(&u, area, marching);
        looked.view = Some((area, los));
        let buildings = self.acquisition_buildings(id, index, marching, building_attack);
        let probe = self.acquire_target_in(scratch, &area, buildings);
        looked.look = Some((marching, buildings, probe));
        Some(looked)
    }
}
