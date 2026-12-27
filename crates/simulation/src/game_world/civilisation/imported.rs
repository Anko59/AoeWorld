//! Bounded production definitions compiled from a seat's native catalogue.
use super::{BuildingBaseline, ResearchBaseline};
use crate::{Age, BuildingKind, Tech, UnitCombat, UnitKind};
use serde::{Deserialize, Serialize};

mod browser;
mod building;
mod catalogue;
mod source;
pub use building::BuildingEntry;
pub use catalogue::{Catalogue, UnitEntry};
pub(crate) use catalogue::{line_roots, resolve};
pub(crate) use source::DamageEffects;
pub(crate) mod effects;
pub use browser::{NativeBrowserBuilding, NativeBrowserContent, NativeBrowserSeat};
pub use effects::{NativeStatChange, NativeUnitEffect, NativeUnitStat};

pub(super) const BUILT_IN_TECHS: u128 = (1_u128 << Tech::ALL.len()) - 1;

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct ImportedUnit {
    pub native_id: u16,
    pub name: String,
    pub age: Age,
    pub combat: UnitCombat,
    pub training_sites: Vec<TrainingSite>,
    pub required: Option<Tech>,
    pub counted_prerequisites: Option<super::ResearchPrerequisites>,
    pub projectile: Option<ImportedProjectile>,
    pub windup_millis: Option<u16>,
    pub range_hundredths: [u16; 2],
    pub death_millis: Option<u16>,
    pub stat_effects: Vec<NativeUnitEffect>,
    /// The DAT unit class, which decides whether the unit is cavalry.
    pub unit_class: i16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct TrainingSite {
    pub building: BuildingKind,
    pub seconds: u32,
    pub required: Option<Tech>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct ImportedProjectile {
    pub id: u16,
    pub speed_hundredths: u16,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct ImportedBuilding {
    pub native_id: u16,
    pub name: String,
    pub age: Age,
    pub baseline: BuildingBaseline,
    pub required: Option<Tech>,
    pub population_support: u16,
    pub garrison: u8,
    pub accepts: [bool; 4],
    pub shoreline: bool,
    pub projectile: Option<ImportedProjectile>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct UnitUpgrade {
    pub from: UnitKind,
    pub to: UnitKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct TriggeredUpgrade {
    pub requirement: super::ResearchPrerequisites,
    pub upgrade: UnitUpgrade,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct ImportedResearch {
    pub native_id: u16,
    pub name: String,
    pub site: BuildingKind,
    pub age: Age,
    pub baseline: ResearchBaseline,
    pub upgrades: Vec<UnitUpgrade>,
}

impl ImportedUnit {
    pub(crate) fn researched_combat(&self, researched: u128) -> UnitCombat {
        effects::project(self.combat, &self.stat_effects, researched)
    }
}

pub(super) fn valid_name(name: &str) -> bool {
    (1..=128).contains(&name.len()) && !name.chars().any(char::is_control)
}

impl crate::GameWorld {
    pub(crate) fn imported_building_stats(
        &self,
        player: aoe_core::PlayerId,
        kind: BuildingKind,
    ) -> Option<&ImportedBuilding> {
        if !kind.is_imported() {
            return None;
        }
        self.civilisation_rules(player)
            .and_then(|profile| profile.imported_building(kind))
            .or_else(|| {
                self.economy
                    .civilisations
                    .iter()
                    .filter_map(|seat| seat.as_ref())
                    .find_map(|seat| seat.rules.imported_building(kind))
            })
    }

    pub(crate) fn building_garrison_capacity(&self, building: &crate::GameBuilding) -> u8 {
        if building.kind.is_imported() {
            return self
                .imported_building_stats(building.player, building.kind)
                .map_or(0, |row| row.garrison.min(20));
        }
        building.kind.garrison_capacity()
    }

    pub(crate) fn accepts_delivery(
        &self,
        player: aoe_core::PlayerId,
        building: BuildingKind,
        resource: aoe_map::ResourceKind,
    ) -> bool {
        if building.is_imported() {
            return self
                .imported_building_stats(player, building)
                .is_some_and(|row| row.accepts[resource as usize]);
        }
        building.accepts(resource)
    }
}

impl crate::GameWorld {
    pub(crate) fn unit_sight_override(
        &self,
        player: aoe_core::PlayerId,
        kind: UnitKind,
        researched: u128,
    ) -> Option<u8> {
        let (row, known) = self.imported_unit_with_research(player, kind, researched)?;
        Some(effects::line_of_sight(
            row.combat.los,
            &row.stat_effects,
            known,
        ))
    }

    pub(crate) fn native_attack_ranges(
        &self,
        player: aoe_core::PlayerId,
        stats: &UnitCombat,
    ) -> (i64, i64) {
        use aoe_core::FIXED_SUBUNITS_PER_TILE as TILE;
        let researched = || self.player_economy(player).map_or(0, |p| p.researched);
        if stats.kind.is_imported()
            && let Some((native, researched)) =
                self.imported_unit_with_research(player, stats.kind, researched())
        {
            let tile = i64::from(TILE);
            let [minimum, maximum] = native.range_hundredths.map(i64::from);
            let maximum = effects::value(
                &native.stat_effects,
                NativeUnitStat::Range,
                researched,
                maximum,
            )
            .clamp(0, 6400);
            let maximum = if maximum == 0 { 100 } else { maximum };
            return (minimum * tile / 100, maximum * tile / 100);
        }
        (
            i64::from(stats.min_range) * i64::from(TILE),
            crate::game_world::navy::attack_range(stats),
        )
    }

    pub(crate) fn melee_attack_positions(&self, unit: &crate::GameUnit) -> bool {
        if unit.kind.is_imported() {
            return self
                .imported_unit_stats(unit.player, unit.kind)
                .is_some_and(|row| {
                    row.combat.attack_kind == crate::DamageKind::Melee
                        && row.range_hundredths[1] <= 100
                        && row.projectile.is_none()
                });
        }
        Self::uses_melee_position(unit.kind)
    }

    /// A pair of friends can seal the approach even when there are too few
    /// bodies for a crowded ring. A stalled melee fighter on land may use the
    /// ordinary temporary squeeze; enemy radii stay whole.
    pub(crate) fn squeezes_to_strike(&self, unit: &crate::GameUnit) -> bool {
        !unit.kind.is_naval() && self.melee_attack_positions(unit)
    }

    pub(crate) fn unit_damage_profile(
        &self,
        player: aoe_core::PlayerId,
        kind: UnitKind,
    ) -> Option<&super::NativeDamage> {
        let current = self
            .civilisation_rules(player)
            .and_then(|rules| rules.unit_damage(kind));
        if current.is_some() || !kind.is_imported() {
            return current;
        }
        self.economy
            .civilisations
            .iter()
            .filter_map(|seat| seat.as_ref())
            .find_map(|seat| seat.rules.unit_damage(kind))
    }

    pub(crate) fn building_damage_profile(
        &self,
        player: aoe_core::PlayerId,
        kind: BuildingKind,
    ) -> Option<&super::NativeDamage> {
        let kind = self.site_actor(player, kind);
        let current = self
            .civilisation_rules(player)
            .and_then(|rules| rules.building_damage(kind));
        if current.is_some() || !kind.is_imported() {
            return current;
        }
        self.economy
            .civilisations
            .iter()
            .flatten()
            .find_map(|seat| seat.rules.building_damage(kind))
    }
}
