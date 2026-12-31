//! Bind an installation's playable DAT rows to bounded native commands.
use super::{Civilisation, CivilisationTreeNode, NativeObject, NativeResearch, TreeKind, bindings};
use aoe_simulation::{
    Age, BuildingKind, Tech, UnitKind,
    civilisation::{
        CivilisationRules, ImportedBuilding, ImportedResearch, ImportedUnit, ResearchBaseline,
        ResearchPrerequisites, TrainingSite, TriggeredUpgrade, UnitTiming, UnitUpgrade,
    },
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) mod dropped;
mod durability;
pub(super) mod effects;
mod prices;
mod research;
mod rewards;
mod roster;
mod slots;
mod team;
pub(super) use team::compile_sight;
mod throughput;
pub(super) use slots::Slots;
use slots::{imported_building, imported_unit};

fn age(node: &CivilisationTreeNode) -> Age {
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
        let active: Vec<_> = self.tree.iter().filter(|node| node.available).collect();
        let techs = research::compile_slots(self, &active, slots)?;
        let technology = |id| techs.get(&id).copied().or_else(|| built_in_tech(id));
        durability::compile(self, &active, slots, rules, |id| techs.get(&id).copied());
        throughput::compile(self, &active, slots, rules, |id| techs.get(&id).copied());
        let mut gates = BTreeMap::new();
        for (&id, row) in &self.research {
            if let Some(slot) = technology(id) {
                for unit in row.enables() {
                    gates.insert(unit, slot);
                }
            }
        }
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
            let alternate = node.and_then(|n| alternate_castle_site(&active, n, &gates));
            let sites = training_sites(row, slots, alternate);
            let default = aoe_simulation::unit_combat(kind);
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
            // Project research already supplies shared effects on named lines.
            let stat_effects = effects::unit_effects(self, source, row, |id| {
                if kind.is_imported() {
                    technology(id)
                } else {
                    techs.get(&id).copied()
                }
            });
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
                .and_then(|id| self.research.get(&id))
                .and_then(|row| prerequisites(row, technology));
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
            let (Some(node), Some(row)) = (node, self.objects.get(&id)) else {
                continue;
            };
            let construction = if kind == BuildingKind::TownCenter {
                self.objects.get(&bindings::TOWN_CENTER_CONSTRUCTION)
            } else {
                Some(row)
            };
            let fallback = aoe_simulation::BUILDING_RULES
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
                    required: row
                        .required_tech
                        .and_then(technology)
                        .or_else(|| (!row.enabled).then(|| gates.get(&id).copied()).flatten()),
                    population_support: row.housing,
                    garrison: row.garrison,
                    accepts,
                    shoreline: matches!(id, 1189 | 2119 | 2172),
                    projectile: row.combat.as_ref().and_then(|c| c.projectile),
                },
            );
        }
        self.bind_roster(slots, rules, technology);
        roster::building_upgrades(self, &active, rules, slots, technology);
        research::compile_rows(self, rules, &active, slots, &techs, technology)?;
        prices::compile(self, &active, slots, rules, technology);
        if let Some(scout) = self
            .starting_scout_id
            .and_then(|id| slots.units.get(&id).copied())
            && rules.unit_available(scout)
        {
            rules.set_starting_scout(scout);
        }
        let triggers: BTreeSet<_> = active
            .iter()
            .filter(|node| node.kind == TreeKind::Unit && slots.units.contains_key(&node.id))
            .filter_map(|node| node.trigger_tech)
            .filter(|id| !techs.contains_key(id))
            .collect();
        for id in triggers {
            let Some(row) = self.research.get(&id) else {
                continue;
            };
            let requirement = if let Some(tech) = technology(id) {
                Some(ResearchPrerequisites {
                    technologies: tech.bit(),
                    required: 1,
                })
            } else {
                prerequisites(row, technology)
            };
            if let Some(requirement) = requirement {
                let upgrades = native_upgrades(row, slots, rules, &active, id);
                for upgrade in upgrades {
                    rules.add_triggered_upgrade(TriggeredUpgrade {
                        requirement,
                        upgrade,
                    });
                }
            }
        }
        let stock: Vec<_> = bindings::TECHS
            .iter()
            .filter_map(|&(tech, id)| Some((tech, id, self.research.get(&id)?)))
            .flat_map(|(tech, id, row)| {
                native_upgrades(row, slots, rules, &active, id)
                    .into_iter()
                    .map(move |upgrade| TriggeredUpgrade {
                        requirement: ResearchPrerequisites {
                            technologies: tech.bit(),
                            required: 1,
                        },
                        upgrade,
                    })
            })
            .collect();
        rules.set_stock_upgrades(stock);
        for (tech, commands) in [Tech::FeudalAge, Tech::CastleAge, Tech::ImperialAge]
            .into_iter()
            .zip(&self.age_passive)
        {
            for (from, to) in super::pack::upgrade_pairs(commands) {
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
        withhold_empty_research(rules);
        Ok(())
    }
}

/// Nobody may pay for a technology that does nothing here: one whose effects
/// the game does not apply is not offered. Withholding one can leave another
/// with nothing to lead to, so look again until none is withheld.
fn withhold_empty_research(rules: &mut CivilisationRules) {
    loop {
        let empty: Vec<_> = rules
            .imported_technologies()
            .filter(|&(tech, row)| {
                rules.tech_available(tech)
                    && !row.baseline.is_automatic()
                    && rules.research_effect(tech).is_empty()
            })
            .map(|(tech, _)| tech)
            .collect();
        if empty.is_empty() {
            break;
        }
        for tech in empty {
            rules.set_tech_available(tech, false);
        }
    }
}

// DAT companion rows encode distinct Castle and secondary-site copies.
fn alternate_castle_site(
    active: &[&CivilisationTreeNode],
    unit: &CivilisationTreeNode,
    gates: &BTreeMap<u16, Tech>,
) -> Option<(u16, Option<Tech>)> {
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
    let required = (site != CASTLE)
        .then(|| {
            [unit.link.unwrap_or(unit.id), other.link.unwrap_or(other.id)]
                .into_iter()
                .find_map(|id| gates.get(&id).copied())
        })
        .flatten();
    Some((site, required))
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

pub(super) fn prerequisites(
    row: &NativeResearch,
    technology: impl Fn(u16) -> Option<Tech>,
) -> Option<ResearchPrerequisites> {
    let technologies = row
        .prerequisites
        .iter()
        .filter_map(|&id| technology(id))
        .fold(0, |bits, tech| bits | tech.bit());
    let required = u32::from(row.required_count).min(technologies.count_ones()) as u8;
    (required > 0).then_some(ResearchPrerequisites {
        technologies,
        required,
    })
}

fn native_upgrades(
    row: &NativeResearch,
    slots: &Slots,
    rules: &CivilisationRules,
    active: &[&CivilisationTreeNode],
    tech: u16,
) -> Vec<UnitUpgrade> {
    // The first predecessor gives the production line. Prefer the visible
    // tree link: effects can start with another civilisation's unit (DAT 521).
    // Keep every effect for existing units and orders, including conversions.
    let previous = active.iter().filter_map(|node| {
        if node.kind != TreeKind::Unit
            || node.trigger_tech != Some(tech)
            || !matches!(
                node.link_kind.as_deref(),
                Some("Unit" | "UnitUpgrade" | "UniqueUnit" | "RegionalUnit")
            )
        {
            return None;
        }
        let from = node.link?;
        active
            .iter()
            .any(|n| n.kind == TreeKind::Unit && n.id == from)
            .then_some((from, node.id))
    });
    let mut result = Vec::new();
    for (from, to) in previous.chain(row.upgrades()) {
        let (Some(from), Some(to)) = (slots.unit(from), slots.unit(to)) else {
            continue;
        };
        let upgrade = UnitUpgrade { from, to };
        if from != to && rules.unit_available(to) && !result.contains(&upgrade) {
            result.push(upgrade);
        }
    }
    result
}

pub(super) fn built_in_tech(id: u16) -> Option<Tech> {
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
/// monk, merchant, the mounted envoy and three heroes. The art importer streams them with
/// the roster.
pub(super) fn manager_art_units(name: &str) -> std::collections::BTreeSet<u16> {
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
