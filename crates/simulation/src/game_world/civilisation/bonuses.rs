use super::{
    Age, BuildingKind, CivilisationRules, GameWorld, NativeUnitEffect, NativeUnitStat, PlayerId,
    Stockpile, Tech, UnitCombat, UnitKind, imported,
};
use aoe_core::{DiplomaticStance, EntityId};
use aoe_map::ResourceKind;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod harvest;
pub(crate) use harvest::GatherEffects;

pub(super) const BASE: u32 = 10_000;
pub(crate) const GATHER_SOURCES: usize = 9;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Deserialize, Serialize)]
pub enum CreationTarget {
    Unit(UnitKind),
    Building(BuildingKind),
    Site(BuildingKind),
    Research,
}

/// Gathering jobs with separate native villager work rates.
#[derive(Clone, Copy)]
pub enum GatherSource {
    Resource(ResourceKind),
    Farm,
    Hunt,
    Herd,
    ShoreFish,
    FishingShip,
}

impl GatherSource {
    pub(crate) fn index(self) -> usize {
        match self {
            Self::Resource(kind) => kind as usize,
            Self::Farm => 4,
            Self::Hunt => 5,
            Self::Herd => 6,
            Self::ShoreFish => 7,
            Self::FishingShip => 8,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub(super) struct Bonuses {
    name: Option<String>,
    personal_gather: [Option<u32>; GATHER_SOURCES],
    personal_age_gather: [[Option<u32>; GATHER_SOURCES]; 3],
    team_gather: [Option<u32>; GATHER_SOURCES],
    personal_yield: [Option<u32>; GATHER_SOURCES],
    team_yield: [Option<u32>; GATHER_SOURCES],
    personal_carry: [i16; GATHER_SOURCES],
    fish_trap_food: Option<u16>,
    farm_upgrade_food_factor: Option<u32>,
    farm_production_factor: Option<u32>,
    team_sight: BTreeMap<UnitKind, i16>,
    team_building_sight: BTreeMap<BuildingKind, i16>,
    starting_stockpile: Option<Stockpile>,
    age_resources: [[i32; 4]; 3],
    pub(super) stock_unit_effects: BTreeMap<UnitKind, Vec<NativeUnitEffect>>,
    team_creation: BTreeMap<CreationTarget, u32>,
}

impl Bonuses {
    pub(super) fn valid(&self, id: u16) -> bool {
        id != 0
            && self.name.as_deref().is_none_or(imported::valid_name)
            && self.team_sight.len() <= 256
            && self.team_building_sight.len() <= 256
            && self.team_creation.values().all(|&factor| factor > 0)
            && self
                .personal_carry
                .iter()
                .all(|amount| (-1000..=1000).contains(amount))
            && self
                .farm_upgrade_food_factor
                .is_none_or(|factor| factor <= 10 * BASE)
            && self
                .personal_yield
                .iter()
                .chain(&self.team_yield)
                .flatten()
                .all(|yield_factor| (BASE..=10 * BASE).contains(yield_factor))
            && self
                .team_sight
                .values()
                .chain(self.team_building_sight.values())
                .all(|value| (-64..=64).contains(value))
            && self.stock_unit_effects.iter().all(|(kind, effects)| {
                !kind.is_imported()
                    && effects.len() <= 128
                    && effects.iter().all(|effect| {
                        effect.tech.is_imported()
                            || matches!(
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

    pub fn set_gather_source_multiplier(&mut self, source: GatherSource, permyriad: u32) {
        self.bonuses.personal_gather[source.index()] = Some(permyriad);
    }

    pub fn set_team_gather_source_multiplier(&mut self, source: GatherSource, permyriad: u32) {
        self.bonuses.team_gather[source.index()] = Some(permyriad);
    }

    pub fn set_team_sight(&mut self, kind: UnitKind, tiles: i16) {
        self.bonuses.team_sight.insert(kind, tiles);
    }

    pub fn set_team_building_sight(&mut self, kind: BuildingKind, tiles: i16) {
        self.bonuses.team_building_sight.insert(kind, tiles);
    }

    /// Scale the time needed by this civilisation and its reciprocal allies.
    pub fn set_team_creation_factor(&mut self, target: CreationTarget, permyriad: u32) {
        self.bonuses.team_creation.insert(target, permyriad);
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

    pub fn set_stock_unit_effects(&mut self, kind: UnitKind, effects: Vec<NativeUnitEffect>) {
        if !effects.is_empty() {
            self.bonuses.stock_unit_effects.insert(kind, effects);
        }
    }

    pub fn stock_blast_targets(&self, tech: Tech) -> impl Iterator<Item = UnitKind> + '_ {
        self.bonuses
            .stock_unit_effects
            .iter()
            .filter_map(move |(&kind, effects)| {
                (self.unit_available(kind)
                    && effects.iter().any(|effect| {
                        effect.tech == tech
                            && (effect.stat.changes_blast()
                                || effect.stat == NativeUnitStat::Accuracy)
                    }))
                .then_some(kind)
            })
    }

    /// Native work rate with this civilisation's own bonuses, in parts per 10,000.
    pub fn own_gather_multiplier(&self, source: GatherSource) -> u32 {
        let index = source.index();
        multiply(
            self.bonuses.personal_gather[index].unwrap_or(BASE),
            self.bonuses.team_gather[index].unwrap_or(BASE),
        )
    }

    /// Public baseline with passive age effects. Researched combat upgrades
    /// other than the age transitions are supplied separately by the player.
    pub fn passive_combat(&self, kind: UnitKind, age_techs: u128) -> UnitCombat {
        let base = self
            .unit(kind)
            .copied()
            .unwrap_or(*crate::unit_combat(kind));
        let effects = self.imported_unit(kind).map_or_else(
            || {
                self.bonuses
                    .stock_unit_effects
                    .get(&kind)
                    .map_or(&[][..], Vec::as_slice)
            },
            |unit| unit.stat_effects.as_slice(),
        );
        if kind.is_imported() {
            imported::effects::project(base, effects, age_techs)
        } else {
            imported::effects::project_stock(base, effects, age_techs)
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct TeamBonuses {
    gather: [u32; GATHER_SOURCES],
    sight: BTreeMap<UnitKind, i16>,
    building_sight: BTreeMap<BuildingKind, i16>,
    creation: BTreeMap<CreationTarget, u32>,
}

impl Default for TeamBonuses {
    fn default() -> Self {
        Self {
            gather: [BASE; GATHER_SOURCES],
            sight: BTreeMap::new(),
            building_sight: BTreeMap::new(),
            creation: BTreeMap::new(),
        }
    }
}

impl TeamBonuses {
    fn creation_factor(&self, target: CreationTarget) -> u32 {
        self.creation.get(&target).copied().unwrap_or(BASE)
    }

    pub(crate) fn training_ticks(&self, kind: UnitKind, site: BuildingKind, base: u64) -> u64 {
        let unit = self.creation_factor(CreationTarget::Unit(kind));
        let site = self.creation_factor(CreationTarget::Site(site));
        scale_creation_time(base, multiply(unit, site).max(1))
    }

    pub(crate) fn research_ticks(&self, tech: Tech, site: BuildingKind, base: u64) -> u64 {
        let site = self.creation_factor(CreationTarget::Site(site));
        let factor = if matches!(tech, Tech::FeudalAge | Tech::CastleAge | Tech::ImperialAge) {
            site
        } else {
            multiply(site, self.creation_factor(CreationTarget::Research)).max(1)
        };
        scale_creation_time(base, factor)
    }
}

pub(super) fn multiply(a: u32, b: u32) -> u32 {
    u32::try_from(u64::from(a) * u64::from(b) / u64::from(BASE)).unwrap_or(u32::MAX)
}

pub(crate) fn scale_creation_time(base: u64, factor: u32) -> u64 {
    if factor == BASE || base == 0 {
        return base;
    }
    let scaled = (u128::from(base) * u128::from(factor) + u128::from(BASE / 2)) / u128::from(BASE);
    u64::try_from(scaled.max(1)).unwrap_or(u64::MAX)
}

fn merge_sight<K: Copy + Ord>(total: &mut BTreeMap<K, i16>, bonuses: &BTreeMap<K, i16>) {
    for (&kind, &tiles) in bonuses {
        let value = total.entry(kind).or_default();
        *value = value.saturating_add(tiles).clamp(-64, 64);
    }
}

impl GameWorld {
    pub(crate) fn stock_unit_effects(
        &self,
        player: PlayerId,
        kind: UnitKind,
    ) -> &[NativeUnitEffect] {
        self.civilisation_rules(player)
            .and_then(|rules| rules.bonuses.stock_unit_effects.get(&kind))
            .map_or(&[], Vec::as_slice)
    }

    pub(crate) fn stock_unit_combat(
        &self,
        player: PlayerId,
        researched: u128,
        combat: UnitCombat,
    ) -> UnitCombat {
        imported::effects::project_stock(
            combat,
            self.stock_unit_effects(player, combat.kind),
            researched,
        )
    }

    pub(crate) fn stock_unit_sight(
        &self,
        player: PlayerId,
        kind: UnitKind,
        researched: u128,
        base: u8,
    ) -> u8 {
        if researched == 0 {
            return base;
        }
        let effects = self.stock_unit_effects(player, kind);
        if effects.is_empty() {
            return base;
        }
        imported::effects::line_of_sight(base, effects, researched)
    }

    /// Refresh existing units when research changes their maximum health or sight.
    pub(crate) fn refresh_stock_unit_effects(
        &mut self,
        player: PlayerId,
        tech: Tech,
        changed: &mut Vec<EntityId>,
    ) {
        let Some(profile) = self.civilisation_rules(player) else {
            return;
        };
        let mut current = [0; crate::UNIT_COMBAT.len()];
        let mut sight = [false; crate::UNIT_COMBAT.len()];
        let mut affected = [false; crate::UNIT_COMBAT.len()];
        for (&kind, effects) in &profile.bonuses.stock_unit_effects {
            for effect in effects.iter().filter(|effect| effect.tech == tech) {
                affected[kind as usize] = true;
                match effect.stat {
                    NativeUnitStat::HitPoints => {
                        current[kind as usize] = self.unit_max_hit_points(player, kind)
                    }
                    NativeUnitStat::LineOfSight => sight[kind as usize] = true,
                    _ => {}
                }
            }
        }
        let health_changed = current.iter().any(|&hp| hp != 0);
        if !affected.contains(&true) {
            return;
        }
        let apply = |unit: &mut crate::GameUnit| {
            let maximum = current.get(unit.kind as usize).copied().unwrap_or_default();
            if maximum != 0 && unit.hp != 0 && unit.max_hp != maximum {
                super::set_unit_max_hp(unit, maximum);
            }
        };
        let mut vision = Vec::new();
        let touched = self.units.matching(player, |unit| {
            unit.hp != 0 && affected.get(unit.kind as usize) == Some(&true)
        });
        for at in touched {
            let unit = &mut self.units[at].state;
            apply(unit);
            if sight[unit.kind as usize] {
                vision.push(unit.id);
            }
            changed.push(unit.id);
        }
        if health_changed {
            self.refresh_sheltered_units(player, apply);
        }
        for id in vision {
            self.update_unit_vision(id);
        }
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

    pub(crate) fn team_building_sight(&self, player: PlayerId, kind: BuildingKind, base: u8) -> u8 {
        let Some(bonus) = self
            .economy
            .team_bonuses
            .get(&player)
            .and_then(|b| b.building_sight.get(&kind))
        else {
            return base;
        };
        (i16::from(base) + bonus).clamp(0, 64) as u8
    }

    pub(crate) fn team_creation_factor(&self, player: PlayerId, target: CreationTarget) -> u32 {
        self.economy
            .team_bonuses
            .get(&player)
            .map_or(BASE, |bonuses| bonuses.creation_factor(target))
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
        let mut yields = [BASE; GATHER_SOURCES];
        for bonus in distinct.into_values() {
            for (factor, bonus) in next.gather.iter_mut().zip(bonus.team_gather) {
                if let Some(bonus) = bonus {
                    *factor = multiply(*factor, bonus);
                }
            }
            for (factor, bonus) in yields.iter_mut().zip(bonus.team_yield) {
                if let Some(bonus) = bonus {
                    *factor = multiply(*factor, bonus).min(10 * BASE);
                }
            }
            merge_sight(&mut next.sight, &bonus.team_sight);
            merge_sight(&mut next.building_sight, &bonus.team_building_sight);
            for (&target, &factor) in &bonus.team_creation {
                let total = next.creation.entry(target).or_insert(BASE);
                *total = multiply(*total, factor).max(1);
            }
        }
        self.refresh_team_stats(player);
        let gather_changed = self.refresh_gather_effects(player, next.gather, yields);
        let previous = self.economy.team_bonuses.get(&player);
        let sight_changed =
            previous.map_or(!next.sight.is_empty(), |bonus| bonus.sight != next.sight);
        let prior_building_sight = previous.map(|bonus| &bonus.building_sight);
        let changed_buildings = prior_building_sight
            .into_iter()
            .flat_map(BTreeMap::keys)
            .chain(next.building_sight.keys())
            .copied()
            .filter(|kind| {
                prior_building_sight.and_then(|sight| sight.get(kind))
                    != next.building_sight.get(kind)
            })
            .collect::<BTreeSet<_>>();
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
                .units
                .matching(player, |unit| unit.hp > 0)
                .into_iter()
                .map(|at| self.units[at].state.id)
                .collect();
            for observer in observers {
                self.update_unit_vision(observer);
            }
        }
        for kind in changed_buildings {
            let observers: Vec<_> = self
                .player_buildings_of(player, kind)
                .map(|building| building.id)
                .collect();
            for observer in observers {
                self.wake_construction(observer);
                self.update_building_vision(observer);
            }
        }
    }
}
