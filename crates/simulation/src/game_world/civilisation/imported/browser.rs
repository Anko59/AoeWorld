use super::*;
use crate::Stockpile;
use crate::civilisation::{CivilisationRules, ResearchPrerequisites};
use aoe_core::PlayerId;
use std::collections::BTreeMap;

mod codec;
#[cfg(test)]
mod tests;

/// Presentation metadata projected from the active world's saved rules.
pub struct NativeBrowserContent {
    owner: u16,
    seats: Vec<(PlayerId, u16)>,
    civilisations: Vec<(u16, NativeBrowserSeat)>,
}

pub struct NativeBrowserSeat {
    pub units: Vec<(UnitKind, NativeBrowserUnit)>,
    pub buildings: Vec<(BuildingKind, NativeBrowserBuilding)>,
    pub research: Vec<(Tech, NativeBrowserResearch)>,
    pub automatic: Vec<(UnitKind, ResearchPrerequisites)>,
}

pub struct NativeBrowserUnit {
    pub native_id: u16,
    pub name: String,
    pub age: Age,
    pub combat: UnitCombat,
    pub training_sites: Vec<(BuildingKind, Option<Tech>)>,
    pub required: Option<Tech>,
    pub counted_prerequisites: Option<ResearchPrerequisites>,
    pub superseded_by: u128,
}

pub struct NativeBrowserBuilding {
    pub native_id: u16,
    pub name: String,
    pub age: Age,
    pub cost: Stockpile,
    pub footprint: [u8; 2],
    pub hp: u16,
    pub required: Option<Tech>,
    pub population_support: u16,
    pub shoreline: bool,
    pub attacks: bool,
}

pub struct NativeBrowserResearch {
    pub native_id: u16,
    pub name: String,
    pub site: BuildingKind,
    pub age: Age,
    pub cost: Stockpile,
    pub requirement: Option<ResearchPrerequisites>,
}

fn lookup<K: Copy + Ord, V>(entries: &[(K, V)], key: K) -> Option<&V> {
    let index = entries.binary_search_by_key(&key, |row| row.0).ok()?;
    Some(&entries[index].1)
}

impl NativeBrowserContent {
    pub fn decode(bytes: &[u8]) -> Result<Self, &'static str> {
        codec::decode(bytes).ok_or("invalid native presentation")
    }

    pub fn encode(&self) -> Vec<u8> {
        codec::encode(self)
    }

    pub fn owner(&self) -> Option<&NativeBrowserSeat> {
        lookup(&self.civilisations, self.owner)
    }

    pub fn civilisations(&self) -> impl Iterator<Item = &NativeBrowserSeat> {
        self.civilisations.iter().map(|(_, rules)| rules)
    }

    fn player(&self, player: PlayerId) -> Option<&NativeBrowserSeat> {
        lookup(&self.civilisations, *lookup(&self.seats, player)?)
    }

    pub fn unit(&self, player: PlayerId, kind: UnitKind) -> Option<&NativeBrowserUnit> {
        self.player(player)
            .and_then(|rules| rules.unit(kind))
            .or_else(|| self.civilisations().find_map(|rules| rules.unit(kind)))
    }
}

impl NativeBrowserSeat {
    pub fn unit(&self, kind: UnitKind) -> Option<&NativeBrowserUnit> {
        lookup(&self.units, kind)
    }

    pub fn building(&self, kind: BuildingKind) -> Option<&NativeBrowserBuilding> {
        lookup(&self.buildings, kind)
    }

    fn project(rules: &CivilisationRules) -> Self {
        let mut successors = [0_u128; 256];
        for (tech, research) in rules.imported_technologies() {
            for upgrade in &research.upgrades {
                successors[upgrade.from as usize] |= tech.bit();
            }
        }
        Self {
            units: rules
                .imported_units()
                .map(|row| {
                    (
                        row.combat.kind,
                        NativeBrowserUnit {
                            native_id: row.native_id,
                            name: row.name.clone(),
                            age: row.age,
                            combat: row.combat,
                            training_sites: row
                                .training_sites
                                .iter()
                                .map(|site| (site.building, site.required))
                                .collect(),
                            required: row.required,
                            counted_prerequisites: row.counted_prerequisites,
                            superseded_by: successors[row.combat.kind as usize],
                        },
                    )
                })
                .collect(),
            buildings: rules
                .imported_buildings()
                .map(|(kind, row)| {
                    (
                        kind,
                        NativeBrowserBuilding {
                            native_id: row.native_id,
                            name: row.name.clone(),
                            age: row.age,
                            cost: row.baseline.cost,
                            footprint: row.baseline.footprint,
                            hp: row.baseline.hp,
                            required: row.required,
                            population_support: row.population_support,
                            shoreline: row.shoreline,
                            attacks: row.baseline.attack.is_some(),
                        },
                    )
                })
                .collect(),
            research: rules
                .imported_technologies()
                .map(|(tech, row)| {
                    (
                        tech,
                        NativeBrowserResearch {
                            native_id: row.native_id,
                            name: row.name.clone(),
                            site: row.site,
                            age: row.age,
                            cost: row.baseline.cost,
                            requirement: row.baseline.requirement,
                        },
                    )
                })
                .collect(),
            automatic: rules
                .triggered_upgrades()
                .iter()
                .map(|row| (row.upgrade.from, row.requirement))
                .collect(),
        }
    }
}

impl crate::GameWorld {
    pub fn native_browser_content(&self, owner: PlayerId) -> Option<NativeBrowserContent> {
        let owner = self.civilisation_rules(owner)?.id();
        let mut seats = Vec::new();
        let mut civilisations = BTreeMap::new();
        for (index, seat) in self.economy.civilisations.iter().enumerate() {
            if let Some(seat) = seat {
                let id = seat.rules.id();
                seats.push((PlayerId(index as u16), id));
                civilisations
                    .entry(id)
                    .or_insert_with(|| NativeBrowserSeat::project(&seat.rules));
            }
        }
        Some(NativeBrowserContent {
            owner,
            seats,
            civilisations: civilisations.into_iter().collect(),
        })
    }
}
