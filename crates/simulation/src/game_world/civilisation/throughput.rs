use super::bonuses::{BASE, multiply};
use super::{
    BuildingKind, CivilisationRules, CreationTarget, GameWorld, PlayerId, Tech, scale_creation_time,
};
use crate::{ProductionEntry, UnitKind};

impl CivilisationRules {
    pub fn set_creation_effects(
        &mut self,
        target: CreationTarget,
        effects: Vec<(Option<Tech>, u32)>,
    ) {
        if !effects.is_empty() {
            self.creation_effects.insert(target, effects);
        }
    }

    pub(super) fn personal_creation_factor(&self, target: CreationTarget, researched: u128) -> u32 {
        self.creation_effects
            .get(&target)
            .into_iter()
            .flatten()
            .filter(|(tech, _)| tech.is_none_or(|tech| researched & tech.bit() != 0))
            .fold(BASE, |total, &(_, factor)| multiply(total, factor).max(1))
    }

    pub(crate) fn changes_queue_time(&self, tech: Tech) -> bool {
        self.creation_effects
            .values()
            .flatten()
            .any(|&(trigger, _)| trigger == Some(tech))
    }

    pub(crate) fn personal_queue_factor(
        &self,
        site: BuildingKind,
        unit: Option<UnitKind>,
        researched: u128,
    ) -> u32 {
        if self.creation_effects.is_empty() {
            return BASE;
        }
        let site = self.personal_creation_factor(CreationTarget::Site(site), researched);
        let unit = unit.map_or(BASE, |kind| {
            self.personal_creation_factor(CreationTarget::Unit(kind), researched)
        });
        multiply(site, unit).max(1)
    }
}

impl GameWorld {
    pub(crate) fn scale_personal_queue_time(
        &self,
        player: PlayerId,
        site: BuildingKind,
        unit: Option<UnitKind>,
        researched: u128,
        base: u64,
    ) -> u64 {
        {
            let rules = self.research_rules(player);
            scale_creation_time(base, rules.personal_queue_factor(site, unit, researched))
        }
    }

    pub(crate) fn refresh_personal_queue_time(
        &mut self,
        player: PlayerId,
        site: aoe_core::EntityId,
        previous: u128,
        researched: u128,
    ) {
        let rules = self
            .economy
            .civilisations
            .get(usize::from(player.0))
            .and_then(Option::as_ref)
            .map(|seat| &seat.rules)
            .unwrap_or_else(|| CivilisationRules::public());
        let Some(building) = self.economy.buildings.get_mut(&site) else {
            return;
        };
        let mut changed = false;
        for entry in &mut building.production_queue {
            let unit = entry.kind.unit();
            let old = rules.personal_queue_factor(building.kind, unit, previous);
            let new = rules.personal_queue_factor(building.kind, unit, researched);
            if old != new {
                *entry = retime(*entry, old, new);
                changed = true;
            }
        }
        if changed {
            self.mark_building_changed(site);
        }
    }
}

fn retime(mut entry: ProductionEntry, old: u32, new: u32) -> ProductionEntry {
    let total = u128::from(entry.total_ticks);
    let next = ((total * u128::from(new) + u128::from(old / 2)) / u128::from(old))
        .max(1)
        .min(u128::from(u64::MAX));
    entry.progress_ticks = (u128::from(entry.progress_ticks) * next / total.max(1)) as u64;
    entry.total_ticks = next as u64;
    entry
}
