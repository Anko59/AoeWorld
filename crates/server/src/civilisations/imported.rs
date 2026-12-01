//! Bind an installation's playable DAT rows to bounded native commands.
use super::{
    Civilisation, CivilisationTreeNode, NativeCombat, NativeObject, NativeResearch, TreeKind,
    bindings,
};
use aoe_simulation::{
    Age, BuildingKind, DamageKind, Tech, UnitCombat, UnitKind, UnitTraining,
    civilisation::{
        BuildingBaseline, CivilisationRules, ImportedBuilding, ImportedResearch, ImportedUnit,
        ResearchBaseline, ResearchPrerequisites, TrainingSite, TriggeredUpgrade, UnitUpgrade,
    },
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) mod effects;
mod slots;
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
    pub(super) fn compile_imported(
        &self,
        slots: &Slots,
        rules: &mut CivilisationRules,
    ) -> Result<(), String> {
        let active: Vec<_> = self.tree.iter().filter(|node| node.available).collect();
        let relevant: BTreeSet<_> = active
            .iter()
            .flat_map(|node| node.trigger_tech)
            .chain(self.research.iter().filter_map(|(&id, row)| {
                (active
                    .iter()
                    .any(|node| node.kind == TreeKind::Tech && node.id == id)
                    && (row.enables.iter().any(|id| slots.units.contains_key(id))
                        || row.upgrades.iter().any(|&(from, to)| {
                            slots.units.contains_key(&from) || slots.units.contains_key(&to)
                        })))
                .then_some(id)
            }))
            .filter(|&id| {
                built_in_tech(id).is_none()
                    && self.research.get(&id).is_some_and(|row| {
                        row.locations.iter().any(|location| {
                            location.seconds > 0
                                && u16::try_from(location.building)
                                    .ok()
                                    .and_then(|id| slots.building(id))
                                    .is_some()
                        })
                    })
            })
            .collect();
        let techs: BTreeMap<_, _> = relevant
            .into_iter()
            .enumerate()
            .map(|(index, id)| {
                Tech::from_imported_slot(index)
                    .map(|slot| (id, slot))
                    .ok_or_else(|| {
                        format!(
                            "civilisation {} has no slot for DAT technology {id}",
                            self.id
                        )
                    })
            })
            .collect::<Result<_, _>>()?;
        let technology = |id| techs.get(&id).copied().or_else(|| built_in_tech(id));
        let mut gates = BTreeMap::new();
        for (&id, row) in &self.research {
            if let Some(slot) = technology(id) {
                for &unit in &row.enables {
                    gates.insert(unit, slot);
                }
            }
        }
        for node in &active {
            let Some(row) = self.objects.get(&node.id) else {
                continue;
            };
            if node.kind == TreeKind::Unit
                && let Some(&kind) = slots.units.get(&node.id)
            {
                let alternate_site = alternate_castle_site(&active, node, &gates);
                let required = node.trigger_tech.and_then(technology).or_else(|| {
                    (alternate_site.is_none() && !row.enabled)
                        .then(|| gates.get(&node.id).copied())
                        .flatten()
                });
                let counted = if required.is_none() {
                    node.trigger_tech
                        .and_then(|id| self.research.get(&id))
                        .and_then(|row| prerequisites(row, technology))
                } else {
                    None
                };
                self.compile_native_unit(
                    rules,
                    node,
                    kind,
                    row,
                    (required, counted),
                    training_sites(row, slots, alternate_site),
                )?;
            }
            if node.kind == TreeKind::Building
                && let Some(&kind) = slots.buildings.get(&node.id)
            {
                self.compile_native_building(
                    rules,
                    node,
                    kind,
                    row,
                    row.required_tech.and_then(technology),
                )?;
            }
        }
        for (&id, &tech) in &techs {
            let research = &self.research[&id];
            let (location, site) = research
                .locations
                .iter()
                .find_map(|location| {
                    if location.seconds <= 0 {
                        return None;
                    }
                    let site = slots.building(u16::try_from(location.building).ok()?)?;
                    Some((location, site))
                })
                .ok_or_else(|| {
                    format!(
                        "civilisation {} has no research site for DAT technology {id}",
                        self.id
                    )
                })?;
            let node = active
                .iter()
                .find(|node| node.kind == TreeKind::Tech && node.id == id)
                .or_else(|| active.iter().find(|node| node.trigger_tech == Some(id)))
                .ok_or_else(|| {
                    format!(
                        "civilisation {} has no card for DAT technology {id}",
                        self.id
                    )
                })?;
            let upgrades = native_upgrades(research, slots, rules).collect();
            rules.add_imported_research(
                tech,
                ImportedResearch {
                    native_id: id,
                    name: node.name.clone(),
                    site,
                    age: age(node),
                    baseline: ResearchBaseline {
                        cost: research.cost,
                        seconds: location.seconds as u32,
                        requirement: prerequisites(research, technology),
                    },
                    upgrades,
                },
            );
        }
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
                let upgrades: Vec<_> = native_upgrades(row, slots, rules).collect();
                for upgrade in upgrades {
                    rules.add_triggered_upgrade(TriggeredUpgrade {
                        requirement,
                        upgrade,
                    });
                }
            }
        }
        Ok(())
    }

    fn compile_native_unit(
        &self,
        rules: &mut CivilisationRules,
        node: &CivilisationTreeNode,
        kind: UnitKind,
        row: &NativeObject,
        (required, counted_prerequisites): (Option<Tech>, Option<ResearchPrerequisites>),
        training_sites: Vec<TrainingSite>,
    ) -> Result<(), String> {
        let mut combat = UnitCombat {
            kind,
            hp: hp(self.id, node.id, row)?,
            attack: 0,
            attack_kind: DamageKind::Melee,
            melee_armour: 0,
            pierce_armour: 0,
            attack_period_centiseconds: 1,
            speed_hundredths: row.speed_hundredths.and_then(|n| u32::try_from(n).ok()),
            range: 1,
            min_range: 0,
            los: super::compile::tiles(row.los_hundredths),
            training: training_sites.first().map(|s| UnitTraining {
                cost: super::compile::unit_price(row.cost),
                seconds: s.seconds,
            }),
        };
        if let Some(source) = &row.combat {
            rules.set_unit_damage(kind, super::compile::damage(source));
            let (kind, attack) = primary_attack(source);
            combat.attack_kind = kind;
            combat.attack = attack;
            combat.melee_armour = class_amount(&source.armours, 4);
            combat.pierce_armour = nonnegative(class_amount(&source.armours, 3));
            combat.attack_period_centiseconds = source.reload_centiseconds.max(1) as u32;
            combat.range = super::compile::tiles(source.range_hundredths).max(1);
            combat.min_range = super::compile::tiles(source.min_range_hundredths);
        }
        rules.add_imported_unit(ImportedUnit {
            native_id: node.id,
            name: node.name.clone(),
            age: age(node),
            combat,
            training_sites,
            required,
            counted_prerequisites,
            projectile: row.combat.as_ref().and_then(|source| source.projectile),
            windup_millis: row.combat.as_ref().and_then(|source| source.windup_millis),
            range_hundredths: row.combat.as_ref().map_or([0, 0], |source| {
                [source.min_range_hundredths, source.range_hundredths]
                    .map(|n| n.clamp(0, 6400) as u16)
            }),
            death_millis: row.death_millis,
            stat_effects: effects::unit_effects(self, node.id, row),
        });
        Ok(())
    }

    fn compile_native_building(
        &self,
        rules: &mut CivilisationRules,
        node: &CivilisationTreeNode,
        kind: BuildingKind,
        row: &NativeObject,
        required: Option<Tech>,
    ) -> Result<(), String> {
        let build = row.locations.iter().find(|loc| loc.seconds > 0);
        let native = row.combat.as_ref();
        if let Some(combat) = native {
            rules.set_building_damage(kind, super::compile::damage(combat));
        }
        let baseline = BuildingBaseline {
            cost: row.cost,
            seconds: build.map_or(1, |l| l.seconds as u32),
            hp: hp(self.id, node.id, row)?,
            los: super::compile::tiles(row.los_hundredths),
            footprint: row
                .footprint_hundredths
                .map(|size| super::compile::tiles(size).clamp(1, 8)),
            melee_armour: native.map_or(0, |c| class_amount(&c.armours, 4)),
            pierce_armour: native.map_or(0, |c| nonnegative(class_amount(&c.armours, 3))),
            attack: native.and_then(super::compile::building_attack),
        };
        let accepts = match node.id {
            2556 => [true; 4],                   // Settlement
            1734 => [true, false, false, false], // Folwark
            1808 => [false, true, true, true],   // Mule Cart
            _ => [false; 4],
        };
        rules.add_imported_building(
            kind,
            ImportedBuilding {
                native_id: node.id,
                name: node.name.clone(),
                age: age(node),
                baseline,
                required,
                population_support: row.housing,
                garrison: row.garrison,
                accepts,
                shoreline: node.id == 1189,
                projectile: native.and_then(|c| c.projectile),
            },
        );
        Ok(())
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

fn prerequisites(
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

fn native_upgrades<'a>(
    row: &'a NativeResearch,
    slots: &'a Slots,
    rules: &'a CivilisationRules,
) -> impl Iterator<Item = UnitUpgrade> + 'a {
    row.upgrades.iter().filter_map(|&(from, to)| {
        let (from, to) = (slots.unit(from)?, slots.unit(to)?);
        (from != to && (from.is_imported() || to.is_imported()) && rules.unit_available(to))
            .then_some(UnitUpgrade { from, to })
    })
}

fn built_in_tech(id: u16) -> Option<Tech> {
    bindings::TECHS
        .iter()
        .find_map(|&(kind, native)| (native == id).then_some(kind))
}

fn hp(civ: u16, id: u16, row: &NativeObject) -> Result<u16, String> {
    u16::try_from(row.hp)
        .ok()
        .filter(|&hp| hp > 0)
        .ok_or_else(|| format!("civilisation {civ} has invalid hit points for DAT object {id}"))
}

fn class_amount(classes: &[(i16, i16)], kind: i16) -> i16 {
    classes
        .iter()
        .find_map(|&(id, value)| (kind == id).then_some(value))
        .unwrap_or(0)
}

fn nonnegative(value: i16) -> u16 {
    u16::try_from(value).unwrap_or(0)
}

fn primary_attack(native: &NativeCombat) -> (DamageKind, u16) {
    let melee = nonnegative(class_amount(&native.attacks, 4));
    let pierce = nonnegative(class_amount(&native.attacks, 3));
    if pierce > melee {
        (DamageKind::Pierce, pierce)
    } else {
        (DamageKind::Melee, melee)
    }
}

impl super::CivilisationPack {
    /// The art importer uses the same playable identities as the server.
    pub fn native_art_objects(&self) -> impl Iterator<Item = (u16, u16, bool)> + '_ {
        self.civilisations.iter().flat_map(|civilisation| {
            civilisation.tree.iter().filter_map(|node| {
                let building = match node.kind {
                    TreeKind::Unit if imported_unit(civilisation, node) => false,
                    TreeKind::Building if imported_building(node) => true,
                    _ => return None,
                };
                node.available
                    .then_some((civilisation.id, node.id, building))
            })
        })
    }

    pub fn validate_playable_rules(&self) -> Result<(), String> {
        let slots = Slots::by_era(&self.civilisations)?;
        for civilian in &self.civilisations {
            let mut rules = civilian.compile_rules();
            civilian.compile_imported(&slots[civilian.era.as_str()], &mut rules)?;
            rules
                .validate()
                .map_err(|e| format!("civilisation {}: {e}", civilian.id))?;
        }
        Ok(())
    }
}
