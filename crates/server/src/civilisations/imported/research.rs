//! Research cards and per-civilisation technology slots.
use super::*;

pub(super) fn compile_slots(
    civ: &Civilisation,
    active: &[&CivilisationTreeNode],
    slots: &Slots,
) -> Result<BTreeMap<u16, Tech>, String> {
    let relevant: BTreeSet<_> = active
        .iter()
        .flat_map(|node| node.trigger_tech)
        .chain(civ.research.iter().filter_map(|(&id, row)| {
            (active
                .iter()
                .any(|node| node.kind == TreeKind::Tech && node.id == id)
                && (row.enables().any(|id| slots.units.contains_key(&id))
                    || is_supported_unique(civ, active, slots, id, row)
                    || row.upgrades().any(|(from, to)| {
                        slots.units.contains_key(&from)
                            || slots.units.contains_key(&to)
                            || (slots.building(from).is_some()
                                && slots.buildings.contains_key(&to)
                                && active
                                    .iter()
                                    .any(|node| node.kind == TreeKind::Building && node.id == to))
                    })))
            .then_some(id)
        }))
        .filter(|&id| {
            built_in_tech(id).is_none()
                && civ.research.get(&id).is_some_and(|row| {
                    row.locations.iter().any(|location| {
                        location.can_research()
                            && u16::try_from(location.building)
                                .ok()
                                .and_then(|id| slots.building(id))
                                .is_some()
                    })
                })
        })
        .collect();
    relevant
        .into_iter()
        .enumerate()
        .map(|(index, id)| {
            Tech::from_imported_slot(index)
                .map(|slot| (id, slot))
                .ok_or_else(|| {
                    format!(
                        "civilisation {} has no slot for DAT technology {id}",
                        civ.id
                    )
                })
        })
        .collect()
}

fn is_supported_unique(
    civ: &Civilisation,
    active: &[&CivilisationTreeNode],
    slots: &Slots,
    id: u16,
    research: &NativeResearch,
) -> bool {
    active.iter().any(|node| {
        node.id == id
            && node.kind == TreeKind::Tech
            && node.node_type.as_deref() == Some("UniqueTech")
    }) && (active.iter().any(|node| {
        node.kind == TreeKind::Unit
            && slots.unit(node.id).is_some()
            && civ.objects.get(&node.id).is_some_and(|unit| {
                research.commands.iter().any(|&command| {
                    effects::attribute_change(node.id, unit.unit_class, command).is_some()
                })
            })
    }) || (!research.commands.iter().any(|&(op, _, _, _, _)| op == 102)
        && (prices::has_target(civ, active, slots, &research.commands)
            || has_blast_target(civ, active, slots, &research.commands)
            || super::durability::has_target(civ, active, slots, &research.commands)
            || super::throughput::has_target(civ, active, slots, &research.commands))))
}

fn has_blast_target(
    civ: &Civilisation,
    active: &[&CivilisationTreeNode],
    slots: &Slots,
    commands: &[super::super::NativeEffectCommand],
) -> bool {
    use aoe_simulation::civilisation::NativeUnitStat::{
        BlastAttackLevel, BlastDamage, BlastRadius,
    };

    active.iter().any(|node| {
        if node.kind != TreeKind::Unit || slots.unit(node.id).is_none() {
            return false;
        }
        // The buildable Trebuchet's attack uses its unpacked DAT object.
        let deployed = (slots.unit(node.id) == Some(UnitKind::Trebuchet))
            .then(|| bindings::unit_stats_id(UnitKind::TrebuchetUnpacked, node.id));
        std::iter::once(node.id).chain(deployed).any(|id| {
            let Some(row) = civ.objects.get(&id) else {
                return false;
            };
            let Some(combat) = &row.combat else {
                return false;
            };
            combat.blast.supports_circular_area()
                && commands.iter().any(|&cmd| {
                    match effects::blast_change(id, row.unit_class, cmd) {
                        Some((BlastRadius, _)) => true,
                        Some((BlastAttackLevel | BlastDamage, _)) => {
                            combat.blast.radius_hundredths != 0
                        }
                        _ => false,
                    }
                })
        })
    })
}

pub(super) fn compile_rows(
    civ: &Civilisation,
    rules: &mut CivilisationRules,
    active: &[&CivilisationTreeNode],
    slots: &Slots,
    techs: &BTreeMap<u16, Tech>,
    technology: impl Fn(u16) -> Option<Tech> + Copy,
) -> Result<(), String> {
    for (&id, &tech) in techs {
        let research = &civ.research[&id];
        let (location, site) = research
            .locations
            .iter()
            .find_map(|location| {
                if !location.can_research() {
                    return None;
                }
                let site = slots.building(u16::try_from(location.building).ok()?)?;
                Some((location, site))
            })
            .ok_or_else(|| {
                format!(
                    "civilisation {} has no research site for DAT technology {id}",
                    civ.id
                )
            })?;
        let node = active
            .iter()
            .find(|node| node.kind == TreeKind::Tech && node.id == id)
            .or_else(|| active.iter().find(|node| node.trigger_tech == Some(id)))
            .ok_or_else(|| {
                format!(
                    "civilisation {} has no card for DAT technology {id}",
                    civ.id
                )
            })?;
        let upgrades = native_upgrades(research, slots, rules, active, id);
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
    Ok(())
}

impl super::super::NativeLocation {
    fn can_research(&self) -> bool {
        self.seconds > 0 || (self.seconds == 0 && self.button > 0)
    }
}
