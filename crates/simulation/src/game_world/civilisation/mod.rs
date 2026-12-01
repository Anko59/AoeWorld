//! Integer baseline and availability for the fixed gameplay kinds a seat uses.
use crate::{Age, BuildingAttack, BuildingKind, GameWorld, Stockpile, Tech, UnitCombat, UnitKind};
use aoe_core::PlayerId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod bonuses;
pub use bonuses::GatherSource;
pub(crate) use bonuses::TeamBonuses;
mod damage;
mod imported;
pub use damage::NativeDamage;
pub(crate) use imported::effects::{set_unit_max_hp, value as native_stat_value};
pub use imported::{
    ImportedBuilding, ImportedProjectile, ImportedResearch, ImportedUnit, NativeBrowserBuilding,
    NativeBrowserContent, NativeBrowserSeat, NativeStatChange, NativeUnitEffect, NativeUnitStat,
    TrainingSite, TriggeredUpgrade, UnitUpgrade,
};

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

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct CivilisationRules {
    id: u16,
    bonuses: bonuses::Bonuses,
    units: Vec<Option<UnitCombat>>,
    buildings: Vec<Option<BuildingBaseline>>,
    techs: Vec<Option<ResearchBaseline>>,
    unavailable_units: u64,
    unavailable_buildings: u64,
    unavailable_techs: u128,
    unit_damage: BTreeMap<UnitKind, NativeDamage>,
    building_damage: BTreeMap<BuildingKind, NativeDamage>,
    imported_units: BTreeMap<UnitKind, ImportedUnit>,
    imported_buildings: BTreeMap<BuildingKind, ImportedBuilding>,
    imported_research: BTreeMap<Tech, ImportedResearch>,
    starting_scout: Option<UnitKind>,
    triggered_upgrades: Vec<TriggeredUpgrade>,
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
            imported_units: BTreeMap::new(),
            imported_buildings: BTreeMap::new(),
            imported_research: BTreeMap::new(),
            starting_scout: None,
            triggered_upgrades: Vec::new(),
        }
    }

    pub fn id(&self) -> u16 {
        self.id
    }

    pub fn set_unit(&mut self, stats: UnitCombat) {
        self.units[stats.kind as usize] = Some(stats);
    }

    pub fn set_building(&mut self, kind: BuildingKind, baseline: BuildingBaseline) {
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
        let bit = 1 << kind as u8;
        self.unavailable_units = (self.unavailable_units & !bit) | (u64::from(!available) * bit);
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
        self.unavailable_units & (1 << kind as u8) == 0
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

    pub(crate) fn upgrade_unit(&self, kind: UnitKind, mut researched: u128) -> UnitKind {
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

    pub(crate) fn unit(&self, kind: UnitKind) -> Option<&UnitCombat> {
        if kind.is_imported() {
            return self.imported_unit(kind).map(|unit| &unit.combat);
        }
        self.units[kind as usize].as_ref()
    }

    pub(crate) fn building(&self, kind: BuildingKind) -> Option<BuildingBaseline> {
        if kind.is_imported() {
            return self.imported_building(kind).map(|row| row.baseline);
        }
        self.buildings[kind as usize]
    }

    pub(crate) fn tech(&self, tech: Tech) -> Option<ResearchBaseline> {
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
            && self
                .starting_scout
                .is_none_or(|kind| kind.is_imported() && self.unit_available(kind))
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
}

impl GameWorld {
    /// Install rules before placing this seat. The immutable baselines also
    /// travel with the snapshot, so restoring needs no installed DAT.
    pub fn set_civilisation_rules(
        &mut self,
        player: PlayerId,
        rules: CivilisationRules,
    ) -> Result<(), CivilisationError> {
        let index = usize::from(player.0);
        if !rules.valid()
            || self.civilisation_rules(player).is_some()
            || self.economy.players.contains_key(&player)
            || (self.next_entity_id != 0 && self.units().any(|unit| unit.player == player))
        {
            return Err(CivilisationError(player));
        }
        let bytes = postcard::to_allocvec(&rules).map_err(|_| CivilisationError(player))?;
        self.economy
            .civilisations
            .resize_with(self.economy.civilisations.len().max(index + 1), || None);
        self.economy.civilisations[index] = Some(SeatRules {
            rules,
            digest: *blake3::hash(&bytes).as_bytes(),
        });
        self.refresh_team_bonuses(player);
        Ok(())
    }

    pub fn civilisation_rules(&self, player: PlayerId) -> Option<&CivilisationRules> {
        self.economy
            .civilisations
            .get(usize::from(player.0))?
            .as_ref()
            .map(|seat| &seat.rules)
    }

    pub(crate) fn base_unit_stats(&self, player: PlayerId, kind: UnitKind) -> &UnitCombat {
        if kind.is_imported() {
            return self
                .imported_unit_stats(player, kind)
                .map_or_else(|| crate::unit_combat(kind), |row| &row.combat);
        }
        self.civilisation_rules(player)
            .and_then(|rules| rules.unit(kind))
            .unwrap_or_else(|| crate::unit_combat(kind))
    }

    /// Converted units retain their unit identity even if the receiving
    /// civilisation cannot produce that line itself.
    pub(crate) fn imported_unit_stats(
        &self,
        player: PlayerId,
        kind: UnitKind,
    ) -> Option<&ImportedUnit> {
        self.civilisation_rules(player)
            .and_then(|profile| profile.imported_unit(kind))
            .or_else(|| {
                self.economy
                    .civilisations
                    .iter()
                    .filter_map(|seat| seat.as_ref())
                    .find_map(|seat| seat.rules.imported_unit(kind))
            })
    }

    pub(crate) fn upgrade_unit_kind(
        &self,
        player: PlayerId,
        kind: UnitKind,
        researched: u128,
    ) -> UnitKind {
        self.civilisation_rules(player).map_or_else(
            || kind.upgraded(researched),
            |profile| profile.upgrade_unit(kind, researched),
        )
    }

    pub(crate) fn building_baseline(
        &self,
        player: PlayerId,
        kind: BuildingKind,
    ) -> Option<BuildingBaseline> {
        if kind.is_imported() {
            return self
                .imported_building_stats(player, kind)
                .map(|row| row.baseline);
        }
        self.civilisation_rules(player)?.building(kind)
    }

    pub(crate) fn building_footprint(&self, player: PlayerId, kind: BuildingKind) -> [i32; 2] {
        self.building_baseline(player, kind).map_or_else(
            || [kind.rules().side, kind.rules().depth],
            |base| base.footprint.map(i32::from),
        )
    }

    pub(crate) fn building_cost(&self, player: PlayerId, kind: BuildingKind) -> Stockpile {
        self.building_baseline(player, kind)
            .map_or(kind.rules().cost, |base| base.cost)
    }

    pub(crate) fn building_age_stats(
        &self,
        player: PlayerId,
        kind: BuildingKind,
        age: Age,
    ) -> (u16, u8) {
        if kind.is_imported()
            && let Some(base) = self.building_baseline(player, kind)
        {
            return (base.hp, base.los);
        }
        let (hp, los) = kind.age_stats(age);
        let Some(base) = self.building_baseline(player, kind) else {
            return (hp, los);
        };
        let (generic_hp, generic_los) = kind.age_stats(kind.rules().age);
        (
            (i32::from(hp) + i32::from(base.hp) - i32::from(generic_hp)).clamp(1, 60_000) as u16,
            (i32::from(los) + i32::from(base.los) - i32::from(generic_los)).clamp(0, 64) as u8,
        )
    }

    pub(crate) fn research_baseline(&self, player: PlayerId, tech: Tech) -> ResearchBaseline {
        let generic = tech.rules();
        self.civilisation_rules(player)
            .and_then(|rules| rules.tech(tech))
            .unwrap_or(ResearchBaseline {
                cost: generic.cost,
                seconds: generic.seconds,
                requirement: None,
            })
    }
}

#[cfg(test)]
mod tests;
