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
    pub fn set_building_durability(&mut self, kind: BuildingKind, effects: Vec<NativeUnitEffect>) {
        if !effects.is_empty() {
            self.building_durability.entry(kind).or_default().effects = effects;
        }
    }

    /// Scale the generic age HP increase by the match-start HP multiplier, in parts per 10,000.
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
            .map(|(&kind, row)| (kind, row.effects.as_slice()))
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
        self.civilisation_rules(player)
            .map_or(&[], |rules| rules.building_durability(kind))
    }

    pub(crate) fn native_building_sight_changes(&self, player: PlayerId, tech: Tech) -> bool {
        self.civilisation_rules(player).is_some_and(|rules| {
            rules.building_durability.values().any(|row| {
                row.effects
                    .iter()
                    .any(|effect| effect.tech == tech && effect.stat == NativeUnitStat::LineOfSight)
            })
        })
    }

    pub(crate) fn native_hp_targets(
        &self,
        player: PlayerId,
        tech: Tech,
    ) -> impl Iterator<Item = BuildingKind> {
        self.civilisation_rules(player)
            .into_iter()
            .flat_map(move |rules| {
                rules
                    .building_durability
                    .iter()
                    .filter_map(move |(&kind, row)| {
                        row.effects
                            .iter()
                            .any(|effect| {
                                effect.tech == tech && effect.stat == NativeUnitStat::HitPoints
                            })
                            .then_some(kind)
                    })
            })
    }

    pub(crate) fn building_hp_with_research(
        &self,
        player: PlayerId,
        kind: BuildingKind,
        base: u16,
        researched: u128,
    ) -> u16 {
        let bonuses = self.building_modifiers(player, kind, researched);
        let hp = crate::game_world::research::building_hp_from_base(kind, base, bonuses);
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
