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
                && (!is_choice(civ, active, row)
                    || row.enables().any(|id| slots.units.contains_key(&id))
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

/// One of a set of which a player takes only one (DAT command 102 closes the
/// others). The game has no such choice yet, so offering all of them would
/// give more than the source does.
fn is_choice(civ: &Civilisation, active: &[&CivilisationTreeNode], row: &NativeResearch) -> bool {
    row.commands.iter().any(|&(op, _, _, _, other)| {
        op == 102
            && active.iter().any(|node| {
                node.kind == TreeKind::Tech
                    && f32::from(node.id) == other
                    && civ.research.contains_key(&node.id)
            })
    })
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
    let extra = techs.iter().map(|(&id, &tech)| (tech, id));
    for (tech, id) in bindings::TECHS.iter().copied().chain(extra) {
        let node = active
            .iter()
            .find(|node| node.kind == TreeKind::Tech && node.id == id)
            .or_else(|| active.iter().find(|node| node.trigger_tech == Some(id)));
        rules.set_tech_available(tech, node.is_some());
        let (Some(node), Some(research)) = (node, civ.research.get(&id)) else {
            continue;
        };
        let default = aoe_simulation::TECH_RULES.get(tech as usize);
        let location = research
            .locations
            .iter()
            .find(|loc| {
                let site = u16::try_from(loc.building)
                    .ok()
                    .and_then(|id| slots.building(id));
                site.is_some_and(|kind| {
                    default.map_or_else(|| loc.can_research(), |r| r.building == kind)
                })
            })
            .or_else(|| research.locations.iter().find(|loc| loc.building > 0));
        let baseline = ResearchBaseline {
            cost: research.cost,
            seconds: location
                .and_then(|loc| u32::try_from(loc.seconds).ok())
                .or_else(|| default.map(|row| row.seconds))
                .ok_or_else(|| format!("invalid research time for DAT technology {id}"))?,
            requirement: prerequisites(research, technology),
        };
        if default.is_some() {
            rules.set_tech(tech, baseline);
            continue;
        }
        let site = location
            .and_then(|loc| u16::try_from(loc.building).ok())
            .and_then(|id| slots.building(id))
            .ok_or_else(|| format!("no site for DAT technology {id}"))?;
        let upgrades = native_upgrades(research, slots, rules, active, id);
        rules.add_imported_research(
            tech,
            ImportedResearch {
                native_id: id,
                name: node.name.clone(),
                site,
                age: age(node),
                baseline,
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
