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
        let detail = self.0.and_then(|rules| rules.imported_building(kind));
        let rule = kind.rules();
        let base = self.0.and_then(|rules| rules.building(kind));
        let (name, portrait) = detail
            .map(|row| (row.name.as_str(), Some(row.native_id)))
            .or_else(|| kind.identity())?;
        let cost = base.map_or(rule.cost, |base| base.cost);
        let free = detail.map_or_else(
            || kind.is_free_of_upkeep(),
            |row| row.accepts.contains(&true),
        );
        let buildable = detail.map_or(rule.buildable, |_| {
            self.0
                .is_none_or(|rules| !rules.building_upgrades().iter().any(|step| step.to == kind))
        });
        Some(BuildingEntry {
            button,
            kind,
            name: binding.map_or(name, |row| row.name.as_str()),
            portrait: binding.map(|row| row.native_id).or(portrait),
            age: detail.map_or(rule.age, |row| row.age),
            required: binding
                .and_then(|row| row.required)
                .or_else(|| detail.and_then(|row| row.required)),
            requires: rule.requires,
            buildable: buildable && available,
            footprint: base.map_or([rule.side, rule.depth], |base| {
                base.footprint.map(i32::from)
            }),
            cost,
            hp: base.map_or(rule.max_hp, |base| base.hp),
            population_support: detail
                .map_or(rule.population_support, |row| row.population_support),
            accepts: detail.map_or(rule.accepts, |row| row.accepts),
            shoreline: detail.map_or(kind == BuildingKind::Dock, |row| row.shoreline),
            garrison: detail.map_or_else(|| kind.garrison_capacity(), |row| row.garrison.min(20)),
            upkeep_wood: if free { 0 } else { cost.wood },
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
