//! Information supplied by the civilisation tree. Only the seat owns this
//! data. Moving units carry a small code irrespective of the size of the tree.
use super::{CivilisationRules, TrainingSite};
use crate::{Age, BuildingKind, UnitKind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod captain;
mod lines;
mod names;
mod prerequisites;
pub use names::KindNames;
pub(super) use prerequisites::Search;
mod timing;
pub use timing::UnitTiming;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Roster {
    units: BTreeMap<UnitKind, UnitBinding>,
    buildings: BTreeMap<BuildingKind, BuildingBinding>,
    upgrades: Vec<BuildingUpgrade>,
    timing: BTreeMap<UnitKind, UnitTiming>,
    unit_abilities: BTreeMap<(crate::Tech, UnitKind), u32>,
    site_abilities: BTreeMap<(crate::Tech, BuildingKind), u32>,
    abilities: BTreeMap<crate::Tech, u32>,
    economy_mask: u128,
    cards: BTreeMap<crate::Tech, (BuildingKind, Age, crate::TechEffect)>,
    exclusions: BTreeMap<crate::Tech, u128>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitBinding {
    pub name: String,
    pub native_id: u16,
    pub class: i16,
    pub age: Age,
    pub counted: Option<super::ResearchPrerequisites>,
    pub required: Option<crate::Tech>,
    pub sites: Vec<TrainingSite>,
    pub buttons: Vec<(BuildingKind, u8)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildingBinding {
    pub name: String,
    pub native_id: u16,
    pub button: u8,
}

/// A new actor for a site whose orders and services carry on across ranks.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BuildingUpgrade {
    pub from: BuildingKind,
    pub to: BuildingKind,
    pub tech: crate::Tech,
}

impl BuildingUpgrade {
    pub(crate) fn mask(steps: &[Self]) -> u128 {
        steps.iter().fold(0, |bits, step| bits | step.tech.bit())
    }

    pub(crate) fn resolve(kind: BuildingKind, researched: u128, steps: &[Self]) -> BuildingKind {
        Self::terminal(kind, researched, steps).unwrap_or(kind)
    }

    pub(crate) fn valid_steps(steps: &[Self]) -> bool {
        if steps.len() > BuildingKind::CODES.len()
            || steps.iter().enumerate().any(|(i, step)| {
                steps[..i]
                    .iter()
                    .any(|other| other.from == step.from && other.tech == step.tech)
            })
        {
            return false;
        }
        // Strip leaves from all branches. A cycle on the second choice
        // would be invisible to a walk that always chose the first one.
        let mut edges = steps.to_vec();
        while !edges.is_empty() {
            let mut sources = [false; BuildingKind::CODES.len()];
            for step in &edges {
                sources[step.from as usize] = true;
            }
            let before = edges.len();
            edges.retain(|step| sources[step.to as usize]);
            if before == edges.len() {
                return false;
            }
        }
        true
    }

    fn terminal(mut kind: BuildingKind, researched: u128, steps: &[Self]) -> Option<BuildingKind> {
        for _ in BuildingKind::CODES {
            let Some(step) = steps
                .iter()
                .find(|step| step.from == kind && researched & step.tech.bit() != 0)
                .copied()
            else {
                return Some(kind);
            };
            kind = step.to;
        }
        // Traversing as many edges as there are codes repeats a vertex.
        None
    }
}

impl CivilisationRules {
    pub(crate) fn bind_card(
        &mut self,
        tech: crate::Tech,
        building: BuildingKind,
        age: Age,
        effect: crate::TechEffect,
        ability: Option<u32>,
    ) {
        if let Some(rate) = ability {
            self.roster.abilities.insert(tech, rate);
        }
        if matches!(effect, crate::TechEffect::VillagerEconomy { .. }) {
            self.roster.economy_mask |= tech.bit();
        }
        self.roster.cards.insert(tech, (building, age, effect));
    }

    pub(crate) fn card(&self, tech: crate::Tech) -> Option<crate::TechRules> {
        use crate::TechRequirement;
        use crate::game_world::research::table::{
            CASTLE_BUILDINGS, FEUDAL_BUILDINGS, IMPERIAL_BUILDINGS,
        };
        let &(building, age, effect) = self.roster.cards.get(&tech)?;
        let base = self.tech(tech)?;
        let requires = match tech.advances_to() {
            Some(next) => TechRequirement::BuildingKinds {
                count: 2,
                kinds: match next {
                    Age::Feudal => FEUDAL_BUILDINGS,
                    Age::Castle => CASTLE_BUILDINGS,
                    Age::Imperial => IMPERIAL_BUILDINGS,
                    Age::Dark => return None,
                },
            },
            _ => match base.requirement {
                Some(need) if need.technologies.count_ones() == 1 => TechRequirement::Technology(
                    crate::Tech::from_code(need.technologies.trailing_zeros() as u8)?,
                ),
                _ if age != Age::Dark => TechRequirement::Age(age),
                _ => TechRequirement::None,
            },
        };
        Some(crate::TechRules {
            spies_service: tech == crate::Tech::Spies && self.spies_service(),
            age,
            tech,
            building,
            cost: base.cost,
            seconds: base.seconds,
            requires,
            effect,
        })
    }

    pub(crate) fn bind_unit_ability(&mut self, tech: crate::Tech, kind: UnitKind, value: u32) {
        self.roster.unit_abilities.insert((tech, kind), value);
    }
    pub(crate) fn bind_site_ability(&mut self, tech: crate::Tech, kind: BuildingKind, value: u32) {
        self.roster.site_abilities.insert((tech, kind), value);
    }
    pub(crate) fn targeted_ability(
        &self,
        tech: crate::Tech,
        mask: u128,
        unit: Option<UnitKind>,
        site: Option<BuildingKind>,
    ) -> Option<u32> {
        if mask & tech.bit() == 0 {
            return None;
        }
        if let Some(kind) = unit {
            return self.roster.unit_abilities.get(&(tech, kind)).copied();
        }
        let kind = self.current_building(site?, mask);
        self.roster.site_abilities.get(&(tech, kind)).copied()
    }
    pub fn spies_service(&self) -> bool {
        self.roster.abilities.contains_key(&crate::Tech::Spies)
    }

    pub(crate) fn ability(&self, tech: crate::Tech, researched: u128) -> Option<u32> {
        if researched & tech.bit() == 0 {
            return None;
        }
        self.roster.abilities.get(&tech).copied()
    }

    pub(crate) fn outcomes(
        &self,
        researched: u128,
    ) -> impl Iterator<Item = crate::TechEffect> + '_ {
        self.economy_cards(researched).map(|(_, effect)| effect)
    }

    pub(crate) fn economy_cards(
        &self,
        researched: u128,
    ) -> impl Iterator<Item = (u8, crate::TechEffect)> + '_ {
        let mut bits = researched & self.roster.economy_mask;
        std::iter::from_fn(move || {
            if bits == 0 {
                return None;
            }
            let tech = crate::Tech::from_code(bits.trailing_zeros() as u8)?;
            bits &= bits - 1;
            Some((tech as u8, self.roster.cards.get(&tech)?.2))
        })
    }

    pub fn exclude_pair(&mut self, a: crate::Tech, b: crate::Tech) {
        if a != b {
            *self.roster.exclusions.entry(a).or_default() |= b.bit();
            *self.roster.exclusions.entry(b).or_default() |= a.bit();
        }
    }

    pub(crate) fn purchase_exclusions(&self, tech: crate::Tech) -> u128 {
        let mut candidates = self
            .roster
            .exclusions
            .keys()
            .fold(0, |mask, t| mask | t.bit());
        for need in self
            .roster
            .cards
            .keys()
            .filter_map(|&t| self.tech(t)?.requirement)
            .chain(self.roster.units.values().filter_map(|u| u.counted))
            .chain(self.replacements().map(|s| s.requirement))
        {
            if need.technologies & tech.bit() != 0 {
                candidates |= need.technologies;
            }
        }
        if self.roster.economy_mask & tech.bit() != 0 {
            candidates |= self.roster.economy_mask;
        }
        let catalogue = super::Catalogue(Some(self));
        for effects in catalogue.units().map(|u| u.effects).chain(
            catalogue
                .buildings()
                .map(|b| self.building_durability(b.kind)),
        ) {
            for target in effects.iter().filter(|e| e.tech == tech) {
                for other in effects.iter().filter(|e| e.stat == target.stat) {
                    candidates |= other.tech.bit();
                }
            }
        }
        for target in self.prices().targets_for(tech) {
            for other in &self.prices().by_target[&target] {
                candidates |= other.tech.bit();
            }
        }
        candidates &= !tech.bit();
        let mut blocked = 0;
        while candidates != 0 {
            let bit = candidates & candidates.wrapping_neg();
            if self.purchase_blocked(tech, bit) {
                blocked |= bit;
            }
            candidates ^= bit;
        }
        blocked
    }

    pub(crate) fn service_kind(&self, kind: BuildingKind, researched: u128) -> BuildingKind {
        let actor = self.current_building(kind, researched);
        // Only interchangeable ranks can change a producer's identity.
        if (actor.is_tower() && kind.is_tower())
            || (actor.is_wall() && kind.is_wall())
            || (actor.is_gate() && kind.is_gate())
        {
            actor
        } else {
            kind
        }
    }

    pub(crate) fn conflicting_choices(&self, mask: u128) -> bool {
        self.roster
            .exclusions
            .iter()
            .any(|(t, rivals)| mask & t.bit() != 0 && mask & rivals != 0)
    }

    pub fn excludes(&self, tech: crate::Tech) -> u128 {
        self.roster.exclusions.get(&tech).copied().unwrap_or(0)
    }

    pub fn add_building_upgrade(&mut self, step: BuildingUpgrade) {
        self.roster.upgrades.push(step);
    }

    pub fn building_upgrades(&self) -> &[BuildingUpgrade] {
        &self.roster.upgrades
    }

    pub fn current_building(&self, kind: BuildingKind, researched: u128) -> BuildingKind {
        BuildingUpgrade::resolve(kind, researched, self.building_upgrades())
    }

    pub fn bind_unit(&mut self, kind: UnitKind, data: UnitBinding) {
        self.roster.units.insert(kind, data);
    }
    pub fn bind_building(&mut self, kind: BuildingKind, data: BuildingBinding) {
        self.roster.buildings.insert(kind, data);
    }
    pub fn unit_binding(&self, kind: UnitKind) -> Option<&UnitBinding> {
        self.roster.units.get(&kind)
    }
    pub fn building_binding(&self, kind: BuildingKind) -> Option<&BuildingBinding> {
        self.roster.buildings.get(&kind)
    }
}

impl Roster {
    pub(super) fn valid(&self) -> bool {
        self.economy_mask
            == self
                .cards
                .iter()
                .filter(|(_, (_, _, effect))| {
                    matches!(effect, crate::TechEffect::VillagerEconomy { .. })
                })
                .fold(0, |bits, (tech, _)| bits | tech.bit())
            && self.cards.values().all(|(_, _, effect)| match effect {
                crate::TechEffect::Catalogue => true,
                crate::TechEffect::VillagerEconomy {
                    commission,
                    tribute,
                    capacity_permyriad,
                    construction,
                    ..
                } => {
                    commission.is_none_or(|fee| fee <= 10_000)
                        && tribute.is_none_or(|fee| fee <= 10_000)
                        && (1..=1_000_000).contains(capacity_permyriad)
                        && *construction > 0
                }
            })
            && self.exclusions.iter().all(|(tech, others)| {
                others & tech.bit() == 0
                    && self
                        .exclusions
                        .iter()
                        .filter(|(other, _)| others & other.bit() != 0)
                        .fold(0, |mask, (other, back)| {
                            if back & tech.bit() != 0 {
                                mask | other.bit()
                            } else {
                                mask
                            }
                        })
                        == *others
            })
            && BuildingUpgrade::valid_steps(&self.upgrades)
            && self.upgrades.iter().enumerate().all(|(i, step)| {
                self.upgrades[..i]
                    .iter()
                    .filter(|other| other.from == step.from)
                    .all(|other| {
                        self.exclusions
                            .get(&step.tech)
                            .is_some_and(|mask| mask & other.tech.bit() != 0)
                    })
            })
            && self.upgrades.iter().all(|step| {
                [step.from, step.to]
                    .iter()
                    .all(|kind| !kind.is_imported() || self.buildings.contains_key(kind))
            })
            && self.units.values().all(|row| {
                row.native_id > 0
                    && super::imported::valid_name(&row.name)
                    && row.sites.len() <= 16
                    && row.buttons.len() <= 16
            })
            && self
                .buildings
                .values()
                .all(|row| row.native_id > 0 && super::imported::valid_name(&row.name))
    }
}
