//! The one naming of kinds for events, results and records. A kind the standard
//! roster names keeps its identifier; every other one takes the name the loaded
//! civilisation gives it, spelled the same way (`ManAtArms`).
use crate::civilisation::Catalogue;
use crate::{BuildingKind, GameWorld, Tech, UnitKind};
use aoe_core::PlayerId;
use std::collections::BTreeSet;

/// The names of the unit and building kinds of one match. Every seat of a
/// match shares one era, and a kind means the same object throughout an era.
#[derive(Clone, Debug, Default)]
pub struct KindNames {
    units: Vec<String>,
    buildings: Vec<String>,
    own: BTreeSet<String>,
}

/// `Man-at-Arms` as `ManAtArms`: a name that holds no space or punctuation.
fn key(name: &str) -> String {
    name.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .flat_map(|word| {
            let mut letters = word.chars().filter(|&c| c != '\'');
            letters
                .next()
                .into_iter()
                .flat_map(char::to_uppercase)
                .chain(letters)
        })
        .collect()
}

impl KindNames {
    pub fn unit(&self, kind: UnitKind) -> &str {
        self.units.get(kind as usize).map_or("", String::as_str)
    }

    pub fn building(&self, kind: BuildingKind) -> &str {
        self.buildings.get(kind as usize).map_or("", String::as_str)
    }

    /// Whether a unit of this name is one only a civilisation brings.
    pub fn is_civilisation_unit(&self, name: &str) -> bool {
        self.own.contains(name)
    }
}

impl GameWorld {
    pub fn kind_names(&self) -> KindNames {
        let seats: Vec<_> = self
            .economy
            .civilisations
            .iter()
            .flatten()
            .map(|seat| &seat.rules)
            .collect();
        let mut own = BTreeSet::new();
        let units = UnitKind::CODES
            .into_iter()
            .map(|kind| {
                let brought = seats.iter().find_map(|rules| {
                    rules
                        .unit_binding(kind)
                        .map(|row| &row.name)
                        .or_else(|| rules.imported_unit(kind).map(|row| &row.name))
                });
                match brought {
                    Some(name) if Catalogue(None).unit(kind).is_none() => {
                        let name = key(name);
                        own.insert(name.clone());
                        name
                    }
                    _ => kind.to_string(),
                }
            })
            .collect();
        let buildings = (0..BuildingKind::CODES.len())
            .map(|code| {
                let kind = BuildingKind::CODES[code];
                let brought = seats.iter().find_map(|rules| {
                    rules
                        .imported_building(kind)
                        .map(|row| &row.name)
                        .or_else(|| rules.building_binding(kind).map(|row| &row.name))
                });
                match brought {
                    Some(name) if crate::BUILDING_RULES.get(code).is_none() => key(name),
                    _ => kind.to_string(),
                }
            })
            .collect();
        KindNames {
            units,
            buildings,
            own,
        }
    }

    /// A research card's name. Civilisation cards share their command codes,
    /// so the answer depends on the seat.
    pub fn technology_name(&self, player: PlayerId, tech: Tech) -> String {
        self.civilisation_rules(player)
            .and_then(|rules| rules.imported_research(tech))
            .map_or_else(|| format!("{tech:?}"), |card| key(&card.name))
    }
}

#[cfg(test)]
#[path = "../tests/names.rs"]
mod tests;
