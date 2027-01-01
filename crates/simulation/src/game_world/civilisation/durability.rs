use super::{
    BuildingKind, CivilisationRules, GameWorld, NativeUnitEffect, NativeUnitStat, PlayerId, Tech,
    native_stat_value,
};
use serde::{Deserialize, Serialize};

const UNCHANGED_HP_FACTOR: u32 = 10_000;

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(super) struct BuildingDurability {
    age_hp_factor: u32,
    pub(super) effects: Vec<NativeUnitEffect>,
}

impl Default for BuildingDurability {
    fn default() -> Self {
        Self {
            age_hp_factor: UNCHANGED_HP_FACTOR,
            effects: Vec::new(),
        }
    }
}

impl CivilisationRules {
    pub fn set_building_durability(
        &mut self,
        kind: BuildingKind,
        mut effects: Vec<NativeUnitEffect>,
    ) {
        for row in &mut effects {
            if row.tech.advances_to().is_some()
                && row.stat == NativeUnitStat::HitPoints
                && let super::NativeStatChange::Add(amount) = &mut row.change
            {
                *amount =
                    self.building_age_hp_delta(kind, i64::from(*amount))
                        .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
            }
        }
        if !effects.is_empty() {
            self.building_durability.entry(kind).or_default().effects = effects;
        }
    }

    /// Scale additive age HP commands by the match-start HP multiplier, in parts per 10,000.
    pub fn set_building_age_hp_factor(&mut self, kind: BuildingKind, factor: u32) {
        if factor != UNCHANGED_HP_FACTOR {
            self.building_durability
                .entry(kind)
                .or_default()
                .age_hp_factor = factor;
        }
    }

    pub(super) fn building_age_hp_delta(&self, kind: BuildingKind, delta: i64) -> i64 {
        self.building_durability.get(&kind).map_or(delta, |row| {
            (delta * i64::from(row.age_hp_factor) + 5_000).div_euclid(10_000)
        })
    }

    /// Building kinds with researched regeneration, and their effects.
    pub(crate) fn regenerating_buildings(
        &self,
        researched: u128,
    ) -> impl Iterator<Item = (BuildingKind, &[NativeUnitEffect])> {
        self.building_durability
            .iter()
            .filter(move |(_, row)| {
                row.effects.iter().any(|effect| {
                    effect.stat == NativeUnitStat::Regeneration
                        && researched & effect.tech.bit() != 0
                })
            })
            // The dropoff index keeps the service kind for replacements
            // that preserve a queue. Only the current actor supplies effects.
            .flat_map(move |(&actor, row)| {
                BuildingKind::CODES
                    .iter()
                    .copied()
                    .filter(move |&service| self.current_building(service, researched) == actor)
                    .map(move |service| (service, row.effects.as_slice()))
            })
    }

    pub fn building_durability(&self, kind: BuildingKind) -> &[NativeUnitEffect] {
        self.building_durability
            .get(&kind)
            .map_or(&[], |row| row.effects.as_slice())
    }
}

impl GameWorld {
    pub(crate) fn building_durability(
        &self,
        player: PlayerId,
        kind: BuildingKind,
    ) -> &[NativeUnitEffect] {
        self.research_rules(player)
            .building_durability(self.site_actor(player, kind))
    }

    pub(crate) fn native_building_sight_changes(&self, player: PlayerId, tech: Tech) -> bool {
        {
            let rules = self.research_rules(player);
            rules.building_durability.values().any(|row| {
                row.effects
                    .iter()
                    .any(|effect| effect.tech == tech && effect.stat == NativeUnitStat::LineOfSight)
            })
        }
    }

    pub(crate) fn native_hp_targets(
        &self,
        player: PlayerId,
        tech: Tech,
    ) -> impl Iterator<Item = BuildingKind> {
        let rules = self.research_rules(player);
        BuildingKind::CODES.into_iter().filter(move |&service| {
            let actor = self.site_actor(player, service);
            rules
                .building_durability(actor)
                .iter()
                .any(|effect| effect.tech == tech && effect.stat == NativeUnitStat::HitPoints)
        })
    }

    pub(crate) fn building_hp_with_research(
        &self,
        player: PlayerId,
        kind: BuildingKind,
        base: u16,
        researched: u128,
    ) -> u16 {
        let hp = base;
        if researched == 0 {
            return hp;
        }
        let value = native_stat_value(
            self.building_durability(player, kind),
            NativeUnitStat::HitPoints,
            researched,
            i64::from(hp) * 100,
        );
        ((value + 50) / 100).clamp(1, i64::from(u16::MAX)) as u16
    }
}
