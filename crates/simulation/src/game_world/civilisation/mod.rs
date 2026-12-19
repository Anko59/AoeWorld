//! Integer baseline and availability for the fixed gameplay kinds a seat uses.
use crate::{Age, BuildingAttack, BuildingKind, GameWorld, Stockpile, Tech, UnitCombat, UnitKind};
use aoe_core::PlayerId;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod blast;
mod bonuses;
pub use blast::NativeBlast;
pub use bonuses::{CreationTarget, GatherSource};
pub(crate) use bonuses::{GATHER_SOURCES, GatherEffects, TeamBonuses, scale_creation_time};
pub(crate) use team_stats::TeamStats;
mod damage;
mod durability;
mod imported;
mod prices;
mod rewards;
mod team_stats;
mod throughput;
mod traits;
mod world;
pub use damage::NativeDamage;
pub(crate) use imported::effects::{set_unit_max_hp, value as native_stat_value};
pub use imported::{
    ImportedBuilding, ImportedProjectile, ImportedResearch, ImportedUnit, NativeBrowserBuilding,
    NativeBrowserContent, NativeBrowserSeat, NativeStatChange, NativeUnitEffect, NativeUnitStat,
    TrainingSite, TriggeredUpgrade, UnitUpgrade,
};
pub use prices::{NativePriceEffect, NativePrices, PriceTarget, unit_production_price};
pub use traits::NativeTraits;
pub(crate) use traits::{IGNORE_ARMOUR, RESIST_IGNORE_ARMOUR};

/// Bound on the browser roster endpoint's binary response.
pub const MAX_NATIVE_ROSTER_BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct BuildingBaseline {
    pub cost: Stockpile,
    pub seconds: u32,
    pub hp: u16,
    pub los: u8,
    pub footprint: [u8; 2],
    pub melee_armour: i16,
    pub pierce_armour: u16,
    pub attack: Option<BuildingAttack>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct ResearchPrerequisites {
    pub technologies: u128,
    pub required: u8,
}

impl ResearchPrerequisites {
    pub fn met(self, researched: u128) -> bool {
        (self.technologies & researched).count_ones() >= u32::from(self.required)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct ResearchBaseline {
    pub cost: Stockpile,
    pub seconds: u32,
    pub requirement: Option<ResearchPrerequisites>,
}

impl ResearchBaseline {
    pub fn is_automatic(self) -> bool {
        self.seconds == 0 && self.cost == Stockpile::default()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct CivilisationRules {
    id: u16,
    bonuses: bonuses::Bonuses,
    units: Vec<Option<UnitCombat>>,
    buildings: Vec<Option<BuildingBaseline>>,
    techs: Vec<Option<ResearchBaseline>>,
    unavailable_units: u128,
    unavailable_buildings: u64,
    unavailable_techs: u128,
    unit_damage: BTreeMap<UnitKind, NativeDamage>,
    building_damage: BTreeMap<BuildingKind, NativeDamage>,
    building_durability: BTreeMap<BuildingKind, durability::BuildingDurability>,
    imported_units: BTreeMap<UnitKind, ImportedUnit>,
    imported_buildings: BTreeMap<BuildingKind, ImportedBuilding>,
    imported_research: BTreeMap<Tech, ImportedResearch>,
    starting_scout: Option<UnitKind>,
    triggered_upgrades: Vec<TriggeredUpgrade>,
    prices: NativePrices,
    combat_rewards: rewards::NativeCombatRewards,
    creation_effects: BTreeMap<CreationTarget, Vec<(Option<Tech>, u32)>>,
    unit_traits: BTreeMap<UnitKind, traits::NativeTraits>,
    team_unit_stats: team_stats::TeamStats,
}

impl CivilisationRules {
    pub fn new(id: u16) -> Self {
        Self {
            id,
            bonuses: bonuses::Bonuses::default(),
            units: vec![None; crate::UNIT_COMBAT.len()],
            buildings: vec![None; crate::BUILDING_RULES.len()],
            techs: vec![None; crate::TECH_RULES.len()],
            unavailable_units: 0,
            unavailable_buildings: 0,
            unavailable_techs: 0,
            unit_damage: BTreeMap::new(),
            building_damage: BTreeMap::new(),
            building_durability: BTreeMap::new(),
            imported_units: BTreeMap::new(),
            imported_buildings: BTreeMap::new(),
            imported_research: BTreeMap::new(),
            starting_scout: None,
            triggered_upgrades: Vec::new(),
            prices: NativePrices::default(),
            combat_rewards: rewards::NativeCombatRewards::default(),
            creation_effects: BTreeMap::new(),
            unit_traits: BTreeMap::new(),
            team_unit_stats: BTreeMap::new(),
        }
    }

    pub fn id(&self) -> u16 {
        self.id
    }

    pub fn prices(&self) -> &NativePrices {
        &self.prices
    }

    pub fn set_research_cost_factors(&mut self, factors: [u32; 4]) {
        self.prices.research_cost_factors = (factors != [10_000; 4]).then_some(factors);
    }

    pub fn set_price_effects(&mut self, target: PriceTarget, effects: Vec<NativePriceEffect>) {
        self.prices.set(target, effects);
    }

    pub fn set_unit(&mut self, stats: UnitCombat) {
        self.units[stats.kind as usize] = Some(stats);
    }

    pub fn set_building(&mut self, kind: BuildingKind, mut baseline: BuildingBaseline) {
        // Farm area, like its base food, is a game rule shared by every seat.
        if kind == BuildingKind::Farm {
            let rule = kind.rules();
            baseline.footprint = [rule.side as u8, rule.depth as u8];
        }
        self.buildings[kind as usize] = Some(baseline);
    }

    pub fn set_tech(&mut self, kind: Tech, baseline: ResearchBaseline) {
        self.techs[kind as usize] = Some(baseline);
    }

    pub fn set_unit_damage(&mut self, kind: UnitKind, damage: NativeDamage) {
        self.unit_damage.insert(kind, damage);
    }

    pub fn set_building_damage(&mut self, kind: BuildingKind, damage: NativeDamage) {
        self.building_damage.insert(kind, damage);
    }

    pub fn unit_damage(&self, kind: UnitKind) -> Option<&NativeDamage> {
        self.unit_damage.get(&kind)
    }

    pub fn building_damage(&self, kind: BuildingKind) -> Option<&NativeDamage> {
        self.building_damage.get(&kind)
    }

    pub fn add_imported_unit(&mut self, unit: ImportedUnit) {
        self.imported_units.insert(unit.combat.kind, unit);
    }

    pub fn add_imported_building(&mut self, kind: BuildingKind, building: ImportedBuilding) {
        self.imported_buildings.insert(kind, building);
    }

    pub fn add_imported_research(&mut self, tech: Tech, research: ImportedResearch) {
        self.imported_research.insert(tech, research);
    }

    pub fn imported_unit(&self, kind: UnitKind) -> Option<&ImportedUnit> {
        self.imported_units.get(&kind)
    }

    /// A native unit with a Castle training site, including its upgrades.
    pub fn is_castle_unit(&self, kind: UnitKind) -> bool {
        self.imported_unit(kind).is_some_and(|row| {
            row.training_sites
                .iter()
                .any(|site| site.building == BuildingKind::Castle)
        })
    }

    /// The Castle actor of each unique unit, including its alternate-site copy.
    /// Companion DAT rows share a name and age but keep their own training and combat data.
    pub fn castle_unit_families(&self) -> BTreeMap<UnitKind, UnitKind> {
        let castle: BTreeMap<_, _> = self
            .imported_units()
            .filter(|unit| self.is_castle_unit(unit.combat.kind))
            .map(|unit| ((unit.name.as_str(), unit.age), unit.combat.kind))
            .collect();
        self.imported_units()
            .filter(|unit| !unit.training_sites.is_empty())
            .filter_map(|unit| {
                let kind = unit.combat.kind;
                let primary = if self.is_castle_unit(kind) {
                    kind
                } else {
                    *castle.get(&(unit.name.as_str(), unit.age))?
                };
                Some((kind, primary))
            })
            .collect()
    }

    pub fn imported_building(&self, kind: BuildingKind) -> Option<&ImportedBuilding> {
        self.imported_buildings.get(&kind)
    }

    pub fn imported_research(&self, tech: Tech) -> Option<&ImportedResearch> {
        self.imported_research.get(&tech)
    }

    pub fn imported_units(&self) -> impl Iterator<Item = &ImportedUnit> {
        self.imported_units.values()
    }

    pub fn imported_buildings(&self) -> impl Iterator<Item = (BuildingKind, &ImportedBuilding)> {
        self.imported_buildings
            .iter()
            .map(|(&kind, row)| (kind, row))
    }

    pub fn imported_technologies(&self) -> impl Iterator<Item = (Tech, &ImportedResearch)> {
        self.imported_research
            .iter()
            .map(|(&tech, row)| (tech, row))
    }

    pub fn set_starting_scout(&mut self, unit: UnitKind) {
        self.starting_scout = Some(unit);
    }

    pub fn starting_scout(&self) -> UnitKind {
        self.starting_scout.unwrap_or(UnitKind::Scout)
    }

    pub fn add_triggered_upgrade(&mut self, upgrade: TriggeredUpgrade) {
        if !self.triggered_upgrades.contains(&upgrade) {
            self.triggered_upgrades.push(upgrade);
        }
    }

    pub(crate) fn triggered_upgrades(&self) -> &[TriggeredUpgrade] {
        &self.triggered_upgrades
    }

    pub fn set_unit_available(&mut self, kind: UnitKind, available: bool) {
        let bit: u128 = 1 << kind as u8;
        self.unavailable_units = (self.unavailable_units & !bit) | (u128::from(!available) * bit);
    }

    pub fn set_building_available(&mut self, kind: BuildingKind, available: bool) {
        let bit = 1 << kind as u8;
        self.unavailable_buildings =
            (self.unavailable_buildings & !bit) | (u64::from(!available) * bit);
    }

    pub fn set_tech_available(&mut self, tech: Tech, available: bool) {
        let bit = tech.bit();
        self.unavailable_techs = (self.unavailable_techs & !bit) | (u128::from(!available) * bit);
    }

    pub fn unit_available(&self, kind: UnitKind) -> bool {
        if kind.is_imported() {
            return self.imported_units.contains_key(&kind);
        }
        self.unavailable_units & (1_u128 << kind as u8) == 0
    }

    pub fn building_available(&self, kind: BuildingKind) -> bool {
        if kind.is_imported() {
            return self.imported_buildings.contains_key(&kind);
        }
        self.unavailable_buildings & (1 << kind as u8) == 0
    }

    pub fn tech_available(&self, tech: Tech) -> bool {
        if tech.is_imported() {
            return self.imported_research.contains_key(&tech);
        }
        self.unavailable_techs & tech.bit() == 0
    }

    /// Resolve the identity that an order for this kind will actually queue.
    pub fn upgrade_unit(&self, kind: UnitKind, mut researched: u128) -> UnitKind {
        let mut kind = kind;
        // Each successful native step consumes its technology. This also
        // bounds the walk for a malformed cyclic catalogue.
        for _ in 0..self.imported_research.len() + self.triggered_upgrades.len() {
            let next = self
                .imported_technologies()
                .filter(|(tech, _)| researched & tech.bit() != 0)
                .flat_map(|(_, row)| row.upgrades.iter())
                .chain(
                    self.triggered_upgrades
                        .iter()
                        .filter(|effect| effect.requirement.met(researched))
                        .map(|effect| &effect.upgrade),
                )
                .find(|upgrade| upgrade.from == kind);
            let Some(next) = next else { break };
            kind = next.to;
        }
        loop {
            let next = kind.upgraded(researched);
            if next == kind || self.unit_available(next) {
                return next;
            }
            let Some(tech) = next
                .required_tech()
                .filter(|tech| researched & tech.bit() != 0)
            else {
                return kind;
            };
            researched &= !tech.bit();
        }
    }

    /// A native override of the public unit baseline.
    pub fn unit(&self, kind: UnitKind) -> Option<&UnitCombat> {
        if kind.is_imported() {
            return self.imported_unit(kind).map(|unit| &unit.combat);
        }
        self.units[kind as usize].as_ref()
    }

    /// A native override of the public building baseline.
    pub fn building(&self, kind: BuildingKind) -> Option<BuildingBaseline> {
        if kind.is_imported() {
            return self.imported_building(kind).map(|row| row.baseline);
        }
        self.buildings[kind as usize]
    }

    /// A native override of the public research baseline.
    pub fn tech(&self, tech: Tech) -> Option<ResearchBaseline> {
        if tech.is_imported() {
            return self.imported_research(tech).map(|row| row.baseline);
        }
        self.techs[tech as usize]
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.valid() {
            Ok(())
        } else {
            Err("invalid civilisation profile")
        }
    }

    fn valid(&self) -> bool {
        self.bonuses.valid(self.id)
            && self.prices.valid()
            && self.combat_rewards.valid()
            && self.creation_effects.values().all(|effects| {
                effects.len() <= 128 && effects.iter().all(|&(_, factor)| factor > 0)
            })
            && self
                .starting_scout
                .is_none_or(|kind| kind.is_imported() && self.unit_available(kind))
            && self.team_stats_valid()
            && self.unit_traits.len() <= 256
            && self.unit_traits.values().all(|row| row.valid())
            && self.triggered_upgrades.len() <= 64
            && self.triggered_upgrades.iter().all(|effect| {
                effect.upgrade.from != effect.upgrade.to && self.unit_available(effect.upgrade.to)
            })
            && self.imported_units.iter().all(|(&kind, row)| {
                kind.is_imported()
                    && imported::valid_name(&row.name)
                    && row.native_id != 0
                    && row.combat.kind == kind
                    && row.combat.hp > 0
                    && row.training_sites.len() <= 16
                    && row.stat_effects.len() <= 128
                    && row
                        .projectile
                        .is_none_or(|p| p.id > 0 && p.speed_hundredths > 0)
            })
            && self.imported_buildings.iter().all(|(&kind, row)| {
                kind.is_imported()
                    && imported::valid_name(&row.name)
                    && row.native_id != 0
                    && row.baseline.hp > 0
                    && row
                        .baseline
                        .footprint
                        .iter()
                        .all(|axis| (1..=8).contains(axis))
            })
            && self.imported_research.iter().all(|(&tech, row)| {
                tech.is_imported()
                    && imported::valid_name(&row.name)
                    && row.native_id != 0
                    && row.upgrades.len() <= 16
                    && row
                        .upgrades
                        .iter()
                        .all(|u| u.from != u.to && self.unit_available(u.to))
            })
            && self.units.len() == crate::UNIT_COMBAT.len()
            && self.buildings.len() == crate::BUILDING_RULES.len()
            && self.techs.len() == crate::TECH_RULES.len()
            && self.unit_damage.iter().all(|(&kind, damage)| {
                (!kind.is_imported() || self.unit_available(kind)) && damage.valid()
            })
            && self.building_damage.iter().all(|(&kind, damage)| {
                (!kind.is_imported() || self.building_available(kind)) && damage.valid()
            })
            && self.building_durability.iter().all(|(&kind, row)| {
                (!kind.is_imported() || self.building_available(kind))
                    && row.effects.len() <= 128
                    && row.effects.iter().all(|effect| {
                        matches!(
                            effect.stat,
                            NativeUnitStat::HitPoints
                                | NativeUnitStat::Armour(_)
                                | NativeUnitStat::Projectiles
                                | NativeUnitStat::Regeneration
                        ) && (self.imported_research(effect.tech).is_some()
                            || matches!(
                                effect.tech,
                                Tech::FeudalAge | Tech::CastleAge | Tech::ImperialAge
                            ))
                    })
            })
            && self
                .units
                .iter()
                .enumerate()
                .all(|(index, row)| row.is_none_or(|s| s.kind as usize == index && s.hp > 0))
            && self
                .buildings
                .iter()
                .flatten()
                .all(|row| row.hp > 0 && row.footprint.iter().all(|tiles| (1..=8).contains(tiles)))
            && self.techs.iter().flatten().all(|row| {
                row.requirement
                    .is_none_or(|p| u32::from(p.required) <= p.technologies.count_ones())
            })
    }
}

#[derive(Debug, thiserror::Error)]
#[error("invalid or already installed civilisation rules for seat {0:?}")]
pub struct CivilisationError(PlayerId);

#[derive(Debug)]
pub(crate) struct SeatRules {
    pub(super) rules: CivilisationRules,
    pub(super) digest: [u8; 32],
    pub(super) automatic_research: Vec<Tech>,
    pub(super) castle_unique_units: BTreeSet<UnitKind>,
    /// Traits any unit of this seat can have, so hits skip the lookup (`traits`).
    pub(super) trait_stats: u8,
}

#[cfg(test)]
mod tests;
