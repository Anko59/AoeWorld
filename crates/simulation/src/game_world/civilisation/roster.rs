//! Information supplied by the civilisation tree. Only the seat owns this
//! data. Moving units carry a small code irrespective of the size of the tree.
use super::{CivilisationRules, TrainingSite, TriggeredUpgrade};
use crate::{Age, BuildingKind, UnitKind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod captain;
mod lines;
mod names;
pub use names::KindNames;
mod timing;
pub use timing::UnitTiming;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Roster {
    units: BTreeMap<UnitKind, UnitBinding>,
    buildings: BTreeMap<BuildingKind, BuildingBinding>,
    upgrades: Vec<BuildingUpgrade>,
    timing: BTreeMap<UnitKind, UnitTiming>,
    stock_upgrades: Option<Vec<TriggeredUpgrade>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitBinding {
    pub name: String,
    pub native_id: u16,
    pub class: i16,
    pub age: Age,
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
    const DEFAULTS: ([Option<Self>; BuildingKind::CODES.len()], u128) = {
        let mut edges = [None; BuildingKind::CODES.len()];
        let mut mask = 0;
        let mut index = 0;
        while index < crate::TECH_RULES.len() {
            let rule = &crate::TECH_RULES[index];
            if let crate::TechEffect::UpgradeBuilding { from, to } = rule.effect {
                assert!(edges[from as usize].is_none());
                edges[from as usize] = Some(Self {
                    from,
                    to,
                    tech: rule.tech,
                });
                mask |= rule.tech.bit();
            }
            index += 1;
        }
        (edges, mask)
    };

    pub(crate) fn mask(steps: &[Self]) -> u128 {
        steps
            .iter()
            .fold(Self::DEFAULTS.1, |bits, step| bits | step.tech.bit())
    }

    pub(crate) fn resolve(kind: BuildingKind, researched: u128, steps: &[Self]) -> BuildingKind {
        Self::terminal(kind, researched, steps).unwrap_or(kind)
    }

    pub(crate) fn valid_steps(steps: &[Self]) -> bool {
        steps.len() <= BuildingKind::CODES.len()
            && steps.iter().enumerate().all(|(i, step)| {
                !steps[..i].iter().any(|other| other.from == step.from)
                    && Self::terminal(step.from, u128::MAX, steps).is_some()
            })
    }

    fn terminal(mut kind: BuildingKind, researched: u128, steps: &[Self]) -> Option<BuildingKind> {
        for _ in BuildingKind::CODES {
            let Some(step) = steps
                .iter()
                .find(|step| step.from == kind)
                .copied()
                .or(Self::DEFAULTS.0[kind as usize])
            else {
                return Some(kind);
            };
            if researched & step.tech.bit() == 0 {
                return Some(kind);
            }
            kind = step.to;
        }
        // Traversing as many edges as there are codes repeats a vertex.
        None
    }
}

impl CivilisationRules {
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
        BuildingUpgrade::valid_steps(&self.upgrades)
            && self.upgrades.iter().all(|step| {
                self.buildings.contains_key(&step.from) && self.buildings.contains_key(&step.to)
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
