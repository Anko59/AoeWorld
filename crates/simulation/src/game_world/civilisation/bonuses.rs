use super::{
    Age, CivilisationRules, GameWorld, NativeUnitEffect, PlayerId, Stockpile, Tech, UnitCombat,
    UnitKind, imported,
};
use aoe_core::{DiplomaticStance, EntityId};
use aoe_map::ResourceKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const BASE: u32 = 10_000;

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub(super) struct Bonuses {
    name: Option<String>,
    personal_gather: [Option<u32>; 4],
    team_gather: [Option<u32>; 4],
    team_sight: BTreeMap<UnitKind, i16>,
    starting_stockpile: Option<Stockpile>,
    age_resources: [[i32; 4]; 3],
    age_unit_effects: BTreeMap<UnitKind, Vec<NativeUnitEffect>>,
}

impl Bonuses {
    pub(super) fn valid(&self, id: u16) -> bool {
        id != 0
            && self.name.as_deref().is_none_or(imported::valid_name)
            && self.team_sight.len() <= 256
            && self
                .team_sight
                .values()
                .all(|value| (-64..=64).contains(value))
            && self.age_unit_effects.iter().all(|(kind, effects)| {
                !kind.is_imported()
                    && effects.len() <= 128
                    && effects.iter().all(|effect| {
                        matches!(
                            effect.tech,
                            Tech::FeudalAge | Tech::CastleAge | Tech::ImperialAge
                        )
                    })
            })
    }
}

impl CivilisationRules {
    pub fn name(&self) -> Option<&str> {
        self.bonuses.name.as_deref()
    }

    pub fn set_name(&mut self, name: String) {
        self.bonuses.name = Some(name);
    }

    pub fn set_gather_multiplier(&mut self, resource: ResourceKind, permyriad: u32) {
        self.bonuses.personal_gather[resource as usize] = Some(permyriad);
    }

    pub fn set_team_gather_multiplier(&mut self, resource: ResourceKind, permyriad: u32) {
        self.bonuses.team_gather[resource as usize] = Some(permyriad);
    }

    pub fn set_team_sight(&mut self, kind: UnitKind, tiles: i16) {
        self.bonuses.team_sight.insert(kind, tiles);
    }

    pub fn set_starting_stockpile(&mut self, stockpile: Stockpile) {
        self.bonuses.starting_stockpile = Some(stockpile);
    }

    /// Ordered food, wood, gold and stone additions on entering this age.
    pub fn set_age_resources(&mut self, age: Age, resources: [i32; 4]) {
        if age > Age::Dark {
            self.bonuses.age_resources[age as usize - 1] = resources;
        }
    }

    pub fn set_age_unit_effects(&mut self, kind: UnitKind, effects: Vec<NativeUnitEffect>) {
        if !effects.is_empty() {
            self.bonuses.age_unit_effects.insert(kind, effects);
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct TeamBonuses {
    gather: [u32; 4],
    sight: BTreeMap<UnitKind, i16>,
}

impl Default for TeamBonuses {
    fn default() -> Self {
        Self {
            gather: [BASE; 4],
            sight: BTreeMap::new(),
        }
    }
}

fn multiply(a: u32, b: u32) -> u32 {
    u32::try_from(u64::from(a) * u64::from(b) / u64::from(BASE)).unwrap_or(u32::MAX)
}

impl GameWorld {
    pub(crate) fn age_unit_effects(&self, player: PlayerId, kind: UnitKind) -> &[NativeUnitEffect] {
        self.civilisation_rules(player)
            .and_then(|rules| rules.bonuses.age_unit_effects.get(&kind))
            .map_or(&[], Vec::as_slice)
    }

    pub(crate) fn age_unit_combat(
        &self,
        player: PlayerId,
        researched: u128,
        combat: UnitCombat,
    ) -> UnitCombat {
        imported::effects::project(
            combat,
            self.age_unit_effects(player, combat.kind),
            researched,
        )
    }

    /// Recompute live health on the age transition while retaining damage.
    pub(crate) fn refresh_age_unit_effects(
        &mut self,
        player: PlayerId,
        tech: Tech,
        changed: &mut Vec<EntityId>,
    ) {
        let Some(profile) = self.civilisation_rules(player) else {
            return;
        };
        let mut current = [0; crate::UNIT_COMBAT.len()];
        for (&kind, effects) in &profile.bonuses.age_unit_effects {
            if effects.iter().any(|effect| effect.tech == tech) {
                current[kind as usize] = self.unit_max_hit_points(player, kind);
            }
        }
        if current.iter().all(|&hp| hp == 0) {
            return;
        }
        let apply = |unit: &mut crate::GameUnit| {
            let maximum = current.get(unit.kind as usize).copied().unwrap_or_default();
            if maximum != 0 && unit.hp != 0 {
                super::set_unit_max_hp(unit, maximum);
                true
            } else {
                false
            }
        };
        for stored in &mut self.units {
            if stored.state.player == player && apply(&mut stored.state) {
                changed.push(stored.state.id);
            }
        }
        self.refresh_sheltered_units(player, |unit| {
            apply(unit);
        });
    }

    pub fn civilisation_id(&self, player: PlayerId) -> Option<u16> {
        self.civilisation_rules(player).map(CivilisationRules::id)
    }

    pub(crate) fn civilisation_starting_stockpile(&self, player: PlayerId) -> Stockpile {
        self.civilisation_rules(player)
            .and_then(|rules| rules.bonuses.starting_stockpile)
            .unwrap_or(crate::VILLAGE_RULES.starting_stockpile)
    }

    pub(crate) fn civilisation_age_resources(&mut self, player: PlayerId, age: Age) {
        let Some(resources) = self
            .civilisation_rules(player)
            .map(|rules| rules.bonuses.age_resources)
        else {
            return;
        };
        let Some(state) = self.economy.players.get_mut(&player) else {
            return;
        };
        if state.age >= age {
            return;
        }
        for [food, wood, gold, stone] in &resources[state.age as usize..age as usize] {
            state.stockpile.food = state.stockpile.food.saturating_add_signed(*food);
            state.stockpile.wood = state.stockpile.wood.saturating_add_signed(*wood);
            state.stockpile.gold = state.stockpile.gold.saturating_add_signed(*gold);
            state.stockpile.stone = state.stockpile.stone.saturating_add_signed(*stone);
        }
        state.clear_funded_shortage();
    }

    pub(crate) fn civilisation_gather_multiplier(
        &self,
        player: PlayerId,
        resource: ResourceKind,
    ) -> u32 {
        let index = resource as usize;
        let personal = self
            .civilisation_rules(player)
            .and_then(|rules| rules.bonuses.personal_gather[index])
            .unwrap_or(BASE);
        let team = self
            .economy
            .team_bonuses
            .get(&player)
            .map_or(BASE, |bonuses| bonuses.gather[index]);
        multiply(personal, team)
    }

    pub(crate) fn team_sight(&self, player: PlayerId, kind: UnitKind, base: u8) -> u8 {
        let bonus = self
            .economy
            .team_bonuses
            .get(&player)
            .and_then(|bonuses| bonuses.sight.get(&kind))
            .copied()
            .unwrap_or_default();
        (i16::from(base) + bonus).clamp(0, 64) as u8
    }

    pub(crate) fn refresh_team_bonuses(&mut self, player: PlayerId) {
        let sources = self
            .diplomatic_overrides(player)
            .filter(|&(ally, stance)| {
                stance == DiplomaticStance::Ally && self.allied_seats(ally, player)
            })
            .map(|(ally, _)| ally);
        let mut distinct = BTreeMap::new();
        for source in std::iter::once(player).chain(sources) {
            if let Some(rules) = self.civilisation_rules(source) {
                distinct.entry(rules.id()).or_insert(&rules.bonuses);
            }
        }
        let mut next = TeamBonuses::default();
        for bonus in distinct.into_values() {
            for (factor, bonus) in next.gather.iter_mut().zip(bonus.team_gather) {
                if let Some(bonus) = bonus {
                    *factor = multiply(*factor, bonus);
                }
            }
            for (&kind, &tiles) in &bonus.team_sight {
                let total = next.sight.entry(kind).or_default();
                *total = total.saturating_add(tiles).clamp(-64, 64);
            }
        }
        let previous = self.economy.team_bonuses.get(&player);
        let gather_changed = previous.map_or([BASE; 4], |bonus| bonus.gather) != next.gather;
        let sight_changed =
            previous.map_or(!next.sight.is_empty(), |bonus| bonus.sight != next.sight);
        if next == TeamBonuses::default() {
            self.economy.team_bonuses.remove(&player);
        } else {
            self.economy.team_bonuses.insert(player, next);
        }
        if gather_changed {
            self.wake_player_gatherers(player);
        }
        if sight_changed {
            let observers: Vec<_> = self
                .units()
                .filter(|unit| unit.player == player && unit.hp > 0)
                .map(|unit| unit.id)
                .collect();
            for observer in observers {
                self.update_unit_vision(observer);
            }
        }
    }
}
