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
    pub attack: Option<crate::BuildingAttack>,
    pub upkeep_wood: u32,
    pub button: u8,
}

impl<'a> Catalogue<'a> {
    /// An existing structure may survive a change of owner even when the new
    /// owner cannot build another. Its services do not depend on buildability.
    pub fn building(self, kind: BuildingKind) -> Option<BuildingEntry<'a>> {
        let binding = self.0.and_then(|rules| rules.building_binding(kind));
        let button = binding.map_or(0, |row| row.button);
        let available = self.0.is_none_or(|rules| rules.building_available(kind));
        if let Some(row) = self.0.and_then(|rules| rules.imported_building(kind)) {
            return Some(BuildingEntry {
                button,
                kind,
                name: &row.name,
                portrait: Some(row.native_id),
                age: row.age,
                required: row.required,
                requires: None,
                buildable: available
                    && self.0.is_none_or(|rules| {
                        !rules.building_upgrades().iter().any(|step| step.to == kind)
                    }),
                footprint: row.baseline.footprint.map(i32::from),
                cost: row.baseline.cost,
                hp: row.baseline.hp,
                population_support: row.population_support,
                accepts: row.accepts,
                shoreline: row.shoreline,
                garrison: row.garrison.min(20),
                attack: row.baseline.attack,
                upkeep_wood: if row.accepts.contains(&true) {
                    0
                } else {
                    row.baseline.cost.wood
                },
            });
        }
        let rule = crate::BUILDING_RULES.get(kind as usize)?;
        let base = self.0.and_then(|rules| rules.building(kind));
        let (name, portrait) = kind.identity()?;
        Some(BuildingEntry {
            button,
            kind,
            name: binding.map_or(name, |row| row.name.as_str()),
            portrait: binding.map(|row| row.native_id).or(portrait),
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
            upkeep_wood: if kind.is_free_of_upkeep() {
                0
            } else {
                base.map_or(rule.cost, |base| base.cost).wood
            },
            attack: base.map_or_else(|| crate::building_combat(kind).attack, |base| base.attack),
        })
    }

    pub fn buildings(self) -> impl Iterator<Item = BuildingEntry<'a>> {
        BuildingKind::CODES
            .iter()
            .copied()
            .filter_map(move |kind| self.building(kind))
    }
}
