//! Bind an installation's playable DAT rows to bounded native commands.
use super::{Civilisation, CivilisationTreeNode, NativeObject, TreeKind, bindings};
use crate::{
    Age, BuildingKind, Tech, UnitKind,
    civilisation::{
        CivilisationRules, ImportedBuilding, ImportedResearch, ImportedUnit, ResearchBaseline,
        ResearchPrerequisites, TrainingSite, TriggeredUpgrade, UnitTiming, UnitUpgrade,
    },
};
use std::collections::{BTreeMap, BTreeSet};

mod commands;
pub mod dropped;
mod durability;
pub(super) mod effects;
mod prices;
mod projection;
use projection::Projection;
mod research;
mod rewards;
mod roster;
mod slots;
mod team;
pub use team::compile_sight;
mod throughput;
pub use slots::Slots;
use slots::{imported_building, imported_unit};

pub(super) fn age(node: &CivilisationTreeNode) -> Age {
    match node.age {
        Some(4..) => Age::Imperial,
        Some(3) => Age::Castle,
        Some(2) => Age::Feudal,
        _ => Age::Dark,
    }
}

impl Civilisation {
    pub(super) fn compile_catalogue(
        &self,
        slots: &Slots,
        rules: &mut CivilisationRules,
    ) -> Result<(), String> {
        if self.research.values().any(|research| {
            research.commands.len() > 4096
                || research
                    .commands
                    .iter()
                    .any(|command| !command.4.is_finite())
        }) {
            return Err(format!(
                "invalid native research effects for civilisation {}",
                self.id
            ));
        }
        team::compile_creation(self, slots, rules);
        compile_sight(self, slots, rules);
        team::compile_stats(self, slots, rules);
        rewards::compile(self, slots, rules);
        let mut active: Vec<_> = self.tree.iter().filter(|node| node.available).collect();
        for node in &active {
            if let Some(id) = node.trigger_tech
                && let Some(row) = self.research.get(&id)
                && (row.cost != crate::Stockpile::default()
                    || row.locations.iter().any(|loc| loc.can_research()))
                && !row.locations.iter().any(|loc| {
                    loc.can_research()
                        && u16::try_from(loc.building)
                            .ok()
                            .and_then(|b| slots.building(b))
                            .is_some()
                })
            {
                return Err(format!(
                    "civilisation {} {:?} row {} paid trigger {id} has no mapped producer",
                    self.id, node.kind, node.id
                ));
            }
        }
        let techs = research::compile_slots(self, &active, slots)?;
        let buildings = slots.buildings.iter().map(|(&id, &kind)| (kind, id));
        for (kind, id) in bindings::BUILDINGS.iter().copied().chain(buildings) {
            let node = active
                .iter()
                .find(|n| n.kind == TreeKind::Building && n.id == id);
            let essential = matches!(
                kind,
                BuildingKind::House
                    | BuildingKind::LumberCamp
                    | BuildingKind::MiningCamp
                    | BuildingKind::Mill
                    // Every realm needs lasting food. Only the Khitans' tree
                    // lacks the Farm, for the Pasture nobody can work yet (#3171).
                    | BuildingKind::Farm
                    | BuildingKind::Monastery
            );
            rules.set_building_available(kind, essential || node.is_some());
        }
        let projection = Projection::compile(self, &active, slots, rules, &techs)?;
        let technology = |id| projection.cards.get(&id).copied();
        let mut commands = commands::Commands::compile(self, &projection)?;
        commands.validate(self, &projection, slots, rules)?;
        active.retain(|node| {
            node.kind != TreeKind::Unit
                || node
                    .trigger_tech
                    .is_none_or(|id| projection.needs.contains_key(&id))
        });
        durability::compile(self, &active, slots, rules, &commands);
        throughput::compile(self, &active, slots, rules, &commands);
        let gates = &commands.gates;
        let shown = |kind, id| {
            active
                .iter()
                .copied()
                .find(|n| n.kind == kind && n.id == id)
        };
        let units = slots.units.iter().map(|(&id, &kind)| (kind, id));
        for (kind, id) in bindings::UNITS.iter().copied().chain(units) {
            let id = bindings::UNIT_ALTERNATES
                .iter()
                .find(|row| row.0 == kind && shown(TreeKind::Unit, row.1).is_some())
                .map_or(id, |row| row.1);
            let node = shown(TreeKind::Unit, id);
            let source = bindings::unit_stats_id(kind, id);
            let row = self.objects.get(&source);
            rules.set_unit_available(kind, node.is_some());
            let Some(row) = row else { continue };
            if kind.is_imported() && node.is_none() {
                continue;
            }
            if kind == UnitKind::TransportShip && row.garrison > 0 {
                rules.transport_capacity = Some(row.garrison);
            }
            let alternate = node.and_then(|n| alternate_castle_site(&active, n, &commands));
            let sites = training_sites(row, slots, alternate.map(|a| (a.site, a.required)));
            let default = crate::unit_combat(kind);
            let seconds = if kind.is_imported() {
                sites.first().map(|site| site.seconds)
            } else {
                default.training.and_then(|_| {
                    row.locations
                        .iter()
                        .find(|l| l.building > 0 && l.seconds > 0)
                        .map(|l| l.seconds as u32)
                })
            };
            let hp = hp(self.id, source, row, default.hp)?;
            let combat = super::compile::unit(rules, kind, row, seconds, hp);
            rules.set_unit_traits(kind, effects::unit_traits(self, source, row));
            // A delay of nothing is no delay: a built-in soldier given one would
            // restart its swing on every blow for no effect.
            let windup = row.combat.as_ref().and_then(|c| c.windup_millis);
            rules.set_unit_timing(
                kind,
                UnitTiming {
                    windup_millis: windup.filter(|&millis| millis > 0 || kind.is_imported()),
                    death_millis: row.death_millis,
                },
            );
            let stat_effects = effects::unit_effects(self, source, row, &commands);
            let Some(node) = node.filter(|_| kind.is_imported()) else {
                rules.set_unit(combat);
                rules.set_stock_unit_effects(kind, stat_effects);
                continue;
            };
            let required = node.trigger_tech.and_then(technology).or_else(|| {
                (alternate.is_none() && !row.enabled)
                    .then(|| gates.get(&id).copied())
                    .flatten()
            });
            let counted_prerequisites = node
                .trigger_tech
                .filter(|_| required.is_none())
                .and_then(|id| projection.need(id))
                .or_else(|| {
                    (required.is_none()
                        && node.trigger_tech.is_none()
                        && !row.enabled
                        && alternate.is_none())
                    .then(|| commands.counted.get(&id).copied())
                    .flatten()
                });
            let secondary = alternate.and_then(|a| a.counted);
            if secondary.is_some() && counted_prerequisites.is_some() {
                return Err(format!(
                    "unit row {id}: counted rank and secondary site gates"
                ));
            }
            let counted_prerequisites = secondary.or(counted_prerequisites);
            rules.add_imported_unit(ImportedUnit {
                native_id: id,
                name: node.name.clone(),
                age: age(node),
                combat,
                training_sites: sites,
                required,
                counted_prerequisites,
                projectile: row.combat.as_ref().and_then(|source| source.projectile),
                range_hundredths: row.combat.as_ref().map_or([0, 0], |source| {
                    [source.min_range_hundredths, source.range_hundredths]
                        .map(|n| n.clamp(0, 6400) as u16)
                }),
                stat_effects,
                unit_class: row.unit_class,
            });
        }
        let buildings = slots.buildings.iter().map(|(&id, &kind)| (kind, id));
        for (kind, id) in bindings::BUILDINGS.iter().copied().chain(buildings) {
            let node = shown(TreeKind::Building, id);
            let (Some(node), Some(row)) = (node, self.objects.get(&id)) else {
                continue;
            };
            let construction = if kind == BuildingKind::TownCenter {
                self.objects.get(&bindings::TOWN_CENTER_CONSTRUCTION)
            } else {
                Some(row)
            };
            let fallback = crate::BUILDING_RULES
                .get(kind as usize)
                .map_or(0, |r| r.max_hp);
            let hp = hp(self.id, id, row, fallback)?;
            let baseline = super::compile::building(rules, kind, row, construction, hp);
            if !kind.is_imported() {
                rules.set_building(kind, baseline);
                continue;
            }
            let accepts = match id {
                2556 => [true; 4],                   // Settlement
                1734 => [true, false, false, false], // Folwark
                1808 => [false, true, true, true],   // Mule Cart
                _ => [false; 4],
            };
            rules.add_imported_building(
                kind,
                ImportedBuilding {
                    native_id: id,
                    name: node.name.clone(),
                    age: age(node),
                    baseline,
                    required: commands.building_gate(id, row),
                    population_support: row.housing,
                    garrison: row.garrison,
                    accepts,
                    shoreline: matches!(id, 1189 | 2119 | 2172),
                    projectile: row.combat.as_ref().and_then(|c| c.projectile),
                },
            );
        }
        research::compile_rows(self, rules, &active, slots, &techs, &projection, &commands)?;
        prices::compile(self, &active, slots, rules, &commands);
        if let Some(scout) = self
            .starting_scout_id
            .and_then(|id| slots.units.get(&id).copied())
            && rules.unit_available(scout)
        {
            rules.set_starting_scout(scout);
        }
        let mut buildings = Vec::new();
        for (requirement, pairs) in std::mem::take(&mut commands.replacements) {
            replacements(pairs, slots, rules, &active, requirement, &mut buildings)?;
        }
        for (tech, pairs) in [Tech::FeudalAge, Tech::CastleAge, Tech::ImperialAge]
            .into_iter()
            .zip(&commands.age_replacements)
        {
            for &(from, to) in pairs {
                if let (Some(from), Some(to)) = (slots.unit(from), slots.unit(to))
                    && from != to
                    && rules.unit_available(to)
                {
                    rules.add_triggered_upgrade(TriggeredUpgrade {
                        requirement: ResearchPrerequisites {
                            technologies: tech.bit(),
                            required: 1,
                        },
                        upgrade: UnitUpgrade { from, to },
                    });
                }
            }
        }
        self.bind_roster(slots, rules, &projection, &commands);
        roster::building_upgrades(rules, &buildings);
        rules.check_search_limit()?;

        rules.compile_chains()?;
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Alternate {
    site: u16,
    required: Option<Tech>,
    counted: Option<ResearchPrerequisites>,
}

// DAT companion rows encode distinct Castle and secondary-site copies.
fn alternate_castle_site(
    active: &[&CivilisationTreeNode],
    unit: &CivilisationTreeNode,
    commands: &commands::Commands,
) -> Option<Alternate> {
    const CASTLE: u16 = 82;
    let site = unit.building?;
    let other = active.iter().find(|other| {
        other.kind == TreeKind::Unit
            && other.id != unit.id
            && other.name == unit.name
            && other.trigger_tech == unit.trigger_tech
            && other.building.is_some_and(|other_site| {
                other_site != site && (site == CASTLE || other_site == CASTLE)
            })
    })?;
    let mut alternate = Alternate {
        site,
        required: None,
        counted: None,
    };
    if site != CASTLE {
        for id in [unit.link.unwrap_or(unit.id), other.link.unwrap_or(other.id)] {
            if let Some(&tech) = commands.gates.get(&id) {
                alternate.required = Some(tech);
                break;
            }
            if let Some(&need) = commands.counted.get(&id) {
                alternate.counted = Some(need);
                break;
            }
        }
    }
    Some(alternate)
}

fn training_sites(
    row: &NativeObject,
    slots: &Slots,
    alternate_site: Option<(u16, Option<Tech>)>,
) -> Vec<TrainingSite> {
    row.locations
        .iter()
        .filter_map(|location| {
            let id = u16::try_from(location.building).ok()?;
            if alternate_site.is_some_and(|(site, _)| site != id) || location.seconds < 0 {
                return None;
            }
            Some(TrainingSite {
                building: slots.building(id)?,
                seconds: (location.seconds as u32).max(1),
                required: alternate_site.and_then(|(_, tech)| tech),
            })
        })
        .collect()
}

fn replacements(
    pairs: Vec<(u16, u16)>,
    slots: &Slots,
    rules: &mut CivilisationRules,
    active: &[&CivilisationTreeNode],
    requirement: ResearchPrerequisites,
    buildings: &mut Vec<crate::civilisation::BuildingUpgrade>,
) -> Result<(), String> {
    // Tree links describe presentation and requirements. Only replacement
    // commands can change a fielded unit or an outstanding order.
    let mut result = Vec::new();
    for (from, to) in pairs {
        if let (Some(a), Some(b)) = (slots.building(from), slots.building(to))
            && a != b
            && rules.building_available(a)
            && rules.building_available(b)
        {
            let mut mask = requirement.technologies;
            if requirement.required != 1 {
                return Err(format!(
                    "building replacement row {from} requires multiple commands"
                ));
            }
            while mask != 0 {
                let tech = Tech::from_code(mask.trailing_zeros() as u8)
                    .ok_or("invalid building replacement technology")?;
                mask &= mask - 1;
                let edge = crate::civilisation::BuildingUpgrade {
                    from: a,
                    to: b,
                    tech,
                };
                if !buildings.contains(&edge) {
                    buildings.push(edge);
                }
            }
        }
        let (Some(from), Some(to)) = (slots.unit(from), slots.unit(to)) else {
            continue;
        };
        let upgrade = UnitUpgrade { from, to };
        if from != to && rules.unit_available(to) && !result.contains(&upgrade) {
            result.push(upgrade);
        }
    }
    // Several commands can converge on the same actor. Prefer its displayed
    // parent for the menu line, preserving command order for each source.
    if result.len() > 1 {
        let linked: BTreeSet<_> = active
            .iter()
            .filter(|n| n.kind == TreeKind::Unit)
            .filter_map(|n| Some((slots.unit(n.link?)?, slots.unit(n.id)?)))
            .filter(|&(from, to)| result.contains(&UnitUpgrade { from, to }))
            .map(|pair| pair.0)
            .collect();
        result.sort_by_key(|step| {
            (
                !rules.unit_available(step.from),
                !linked.contains(&step.from),
            )
        });
    }
    for upgrade in result {
        rules.add_triggered_upgrade(TriggeredUpgrade {
            requirement,
            upgrade,
        });
    }
    Ok(())
}

pub fn built_in_tech(id: u16) -> Option<Tech> {
    bindings::TECHS
        .iter()
        .find_map(|&(kind, native)| (native == id).then_some(kind))
}

fn hp(civ: u16, id: u16, row: &NativeObject, fallback: u16) -> Result<u16, String> {
    u16::try_from(row.hp)
        .ok()
        .filter(|&hp| hp > 0)
        .or((fallback > 0).then_some(fallback))
        .ok_or_else(|| format!("civilisation {civ} has invalid hit points for DAT object {id}"))
}

/// The DE units whose record in this civilisation draws its managers (#1977): its king,
/// monk, merchant, the mounted envoy and four heroes. The art importer streams them with
/// the roster.
pub fn manager_art_units(name: &str) -> std::collections::BTreeSet<u16> {
    aoe_core::TITLE_ROLES
        .iter()
        .filter_map(|role| aoe_core::manager_art_unit(name, role))
        .collect()
}

impl super::CivilisationPack {
    /// The art importer uses the same playable identities as the server.
    pub fn native_art_objects(&self) -> impl Iterator<Item = (u16, u16, bool)> + '_ {
        self.civilisations.iter().flat_map(|civilisation| {
            let tree = civilisation.tree.iter().filter_map(|node| {
                let building = match node.kind {
                    TreeKind::Unit if imported_unit(node) => false,
                    TreeKind::Building if imported_building(node) => true,
                    _ => return None,
                };
                node.available
                    .then_some((civilisation.id, node.id, building))
            });
            tree.chain(
                manager_art_units(&civilisation.name)
                    .into_iter()
                    .map(|unit| (civilisation.id, unit, false)),
            )
        })
    }

    pub fn validate_playable_rules(&self) -> Result<(), String> {
        let slots = Slots::by_era(&self.civilisations)?;
        for civilian in &self.civilisations {
            let rules = civilian.compiled(&slots[civilian.era.as_str()])?;
            rules
                .validate()
                .map_err(|e| format!("civilisation {}: {e}", civilian.id))?;
        }
        Ok(())
    }
}
