//! Production, placement and services of a building in a seat catalogue.
use crate::civilisation::Catalogue;
use crate::{Age, BuildingKind, Stockpile, Tech};

#[derive(Clone, Copy, Debug)]
pub struct BuildingEntry<'a> {
    pub kind: BuildingKind,
    pub name: &'a str,
    pub portrait: Option<u16>,
    pub age: Age,
    pub required: Option<Tech>,
    pub requires: Option<BuildingKind>,
    pub buildable: bool,
    pub footprint: [i32; 2],
    pub cost: Stockpile,
    pub hp: u16,
    pub population_support: u16,
    pub accepts: [bool; 4],
    pub shoreline: bool,
    pub garrison: u8,
    pub attacks: bool,
}

impl<'a> Catalogue<'a> {
    /// An existing structure may survive a change of owner even when the new
    /// owner cannot build another. Its services do not depend on buildability.
    pub fn building(self, kind: BuildingKind) -> Option<BuildingEntry<'a>> {
        let available = self.0.is_none_or(|rules| rules.building_available(kind));
        if let Some(row) = self.0.and_then(|rules| rules.imported_building(kind)) {
            return Some(BuildingEntry {
                kind,
                name: &row.name,
                portrait: Some(row.native_id),
                age: row.age,
                required: row.required,
                requires: None,
                buildable: available,
                footprint: row.baseline.footprint.map(i32::from),
                cost: row.baseline.cost,
                hp: row.baseline.hp,
                population_support: row.population_support,
                accepts: row.accepts,
                shoreline: row.shoreline,
                garrison: row.garrison.min(20),
                attacks: row.baseline.attack.is_some(),
            });
        }
        let rule = crate::BUILDING_RULES.get(kind as usize)?;
        let base = self.0.and_then(|rules| rules.building(kind));
        let (name, portrait) = kind.identity()?;
        Some(BuildingEntry {
            kind,
            name,
            portrait,
            age: rule.age,
            required: None,
            requires: rule.requires,
            buildable: rule.buildable && available,
            footprint: base.map_or([rule.side, rule.depth], |base| {
                base.footprint.map(i32::from)
            }),
            cost: base.map_or(rule.cost, |base| base.cost),
            hp: base.map_or(rule.max_hp, |base| base.hp),
            population_support: rule.population_support,
            accepts: rule.accepts,
            shoreline: kind == BuildingKind::Dock,
            garrison: kind.garrison_capacity(),
            attacks: base.map_or_else(
                || crate::building_combat(kind).attack.is_some(),
                |base| base.attack.is_some(),
            ),
        })
    }

    pub fn buildings(self) -> impl Iterator<Item = BuildingEntry<'a>> {
        BuildingKind::CODES
            .iter()
            .copied()
            .filter_map(move |kind| self.building(kind))
    }
}
