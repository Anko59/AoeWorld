//! Bind tree identity and card locations to command codes once, including
//! units that use a different producer in a different era.
use super::*;
use crate::civilisation::{BuildingBinding, Catalogue, UnitBinding};

impl Civilisation {
    pub(super) fn bind_roster(
        &self,
        slots: &Slots,
        rules: &mut CivilisationRules,
        projection: &Projection,
        commands: &commands::Commands,
    ) {
        let technology = |id| projection.cards.get(&id).copied();
        let active: Vec<_> = self.tree.iter().filter(|n| n.available).collect();
        for &node in &active {
            let Some(row) = self.objects.get(&node.id) else {
                continue;
            };
            if node.kind == TreeKind::Building
                && let Some(kind) = slots.building(node.id)
            {
                rules.bind_building(
                    kind,
                    BuildingBinding {
                        required: commands.building_gate(node.id, row),
                        name: node.name.clone(),
                        native_id: node.id,
                        button: row
                            .locations
                            .iter()
                            .find(|l| l.seconds > 0)
                            .map_or(0, |l| l.button),
                    },
                );
            }
            if node.kind != TreeKind::Unit {
                continue;
            }
            let Some(kind) = slots.unit(node.id) else {
                continue;
            };
            let Some(entry) = Catalogue(Some(rules)).unit(kind) else {
                continue;
            };
            let alternate = alternate_castle_site(&active, node, commands);
            let mut sites = entry.sites.to_vec();
            if rules.imported_unit(kind).is_none() && entry.combat.training.is_some() {
                let locations = training_sites(row, slots, None);
                if !locations.is_empty() {
                    sites = locations;
                }
            }
            let mut buttons: Vec<_> = row
                .locations
                .iter()
                .filter_map(|location| {
                    let producer = slots.building(u16::try_from(location.building).ok()?)?;
                    Some((producer, location.button))
                })
                .collect();
            // The object can refer to the generic producer even when the
            // tree replaces it (e.g. Fortified Church) or adds a second site.
            // Keep the object's timing, command position and unlock.
            let shown = |id| {
                self.tree
                    .iter()
                    .any(|n| n.available && n.kind == TreeKind::Building && n.id == id)
            };
            let listed: Vec<_> = self
                .tree
                .iter()
                .filter(|n| n.available && n.kind == TreeKind::Unit && n.id == node.id)
                .filter_map(|n| n.building.filter(|&id| shown(id)))
                .filter_map(|id| slots.building(id))
                .collect();
            if let Some(&example) = sites.first()
                && !listed.is_empty()
            {
                let button = buttons
                    .iter()
                    .find(|row| row.0 == example.building)
                    .map_or(0, |row| row.1);
                sites.retain(|site| {
                    self.tree.iter().any(|n| {
                        n.kind == TreeKind::Building
                            && n.available
                            && slots.building(n.id) == Some(site.building)
                    })
                });
                for producer in listed {
                    if !sites.iter().any(|site| site.building == producer) {
                        sites.push(TrainingSite {
                            building: producer,
                            ..example
                        });
                        buttons.push((producer, button));
                    }
                }
            }
            let replacement = rules.replacements().find_map(|step| {
                let need = step.requirement;
                if step.upgrade.to == kind
                    && need.required == 1
                    && need.technologies.count_ones() == 1
                {
                    Tech::from_code(need.technologies.trailing_zeros() as u8)
                } else {
                    None
                }
            });
            let counted_replacement = rules.replacements().find_map(|step| {
                (step.upgrade.to == kind && step.requirement.technologies.count_ones() > 1)
                    .then_some(step.requirement)
            });
            rules.bind_unit(
                kind,
                UnitBinding {
                    name: node.name.clone(),
                    native_id: node.id,
                    class: row.unit_class,
                    age: node.age.map_or(entry.age, |_| age(node)),
                    // A shared command code can represent a rank reached
                    // through a different research card in another era.
                    counted: node
                        .trigger_tech
                        .filter(|&id| technology(id).is_none())
                        .and_then(|id| projection.need(id))
                        .filter(|need| need.technologies.count_ones() > 1)
                        .or_else(|| {
                            (node.trigger_tech.is_none()
                                && alternate.is_none()
                                && !row.enabled
                                && entry.required.is_none()
                                && replacement.is_none()
                                && !commands.gates.contains_key(&node.id))
                            .then(|| {
                                counted_replacement
                                    .or_else(|| commands.counted.get(&node.id).copied())
                            })
                            .flatten()
                        }),
                    required: node
                        .trigger_tech
                        .and_then(|id| {
                            technology(id).or_else(|| {
                                let requirement = projection.need(id)?;
                                (requirement.technologies.count_ones() == 1)
                                    .then(|| {
                                        Tech::from_code(
                                            requirement.technologies.trailing_zeros() as u8
                                        )
                                    })
                                    .flatten()
                            })
                        })
                        .or(entry.required)
                        .or(replacement.filter(|_| !row.enabled))
                        .or_else(|| {
                            (!row.enabled && alternate.is_none() && !kind.is_imported())
                                .then(|| commands.gates.get(&node.id).copied())
                                .flatten()
                        }),
                    sites,
                    buttons,
                },
            );
        }
    }
}

/// DAT upgrade commands, unlike a tree link, distinguish replacing a
/// building from merely needing that building as a prerequisite. Keep
/// services, wall segments and production queues on their original site.
pub(super) fn building_upgrades(
    rules: &mut CivilisationRules,
    edges: &[crate::civilisation::BuildingUpgrade],
) {
    // A later rank may upgrade both its predecessor and every earlier
    // actor. Keep the adjacent edge when the predecessor is mandatory.
    for &edge in edges {
        let shortcut = edges.iter().any(|first| {
            first.from == edge.from
                && first.to != edge.to
                && edges.iter().any(|last| {
                    last.from == first.to && last.to == edge.to && last.tech == edge.tech
                })
                && rules
                    .tech(edge.tech)
                    .and_then(|r| r.requirement)
                    .is_some_and(|need| {
                        need.technologies & first.tech.bit() != 0
                            && need.technologies.count_ones() == u32::from(need.required)
                    })
        });
        if !shortcut {
            rules.add_building_upgrade(edge);
        }
    }
}
