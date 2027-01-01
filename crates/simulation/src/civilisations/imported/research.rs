//! Research cards and per-civilisation technology slots.
use super::*;

pub(super) fn compile_slots(
    civ: &Civilisation,
    active: &[&CivilisationTreeNode],
    slots: &Slots,
) -> Result<BTreeMap<u16, Tech>, String> {
    let prerequisites: BTreeSet<_> = active
        .iter()
        .flat_map(|node| {
            node.trigger_tech
                .into_iter()
                .chain((node.kind == TreeKind::Tech).then_some(node.id))
        })
        .filter_map(|id| civ.research.get(&id))
        .filter(|row| row.required_count > 0)
        .flat_map(|row| row.prerequisites.iter().copied())
        .collect();
    let relevant: BTreeSet<_> = active
        .iter()
        .flat_map(|node| node.trigger_tech)
        .chain(civ.research.iter().filter_map(|(&id, row)| {
            (active
                .iter()
                .any(|node| node.kind == TreeKind::Tech && node.id == id)
                && (prerequisites.contains(&id)
                    || row.enables().next().is_some()
                    || row.upgrades().next().is_some()
                    || has_effect(civ, active, slots, row)))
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

fn has_effect(
    civ: &Civilisation,
    active: &[&CivilisationTreeNode],
    slots: &Slots,
    research: &NativeResearch,
) -> bool {
    research.economy(active, slots) != crate::TechEffect::Catalogue
        || prices::has_target(civ, active, slots, &research.commands)
        || has_unit_target(civ, active, slots, &research.commands)
        || super::durability::has_target(civ, active, slots, &research.commands)
        || super::throughput::has_target(civ, active, slots, &research.commands)
}

fn has_unit_target(
    civ: &Civilisation,
    active: &[&CivilisationTreeNode],
    slots: &Slots,
    commands: &[super::super::NativeEffectCommand],
) -> bool {
    use crate::civilisation::NativeUnitStat::{BlastAttackLevel, BlastDamage, BlastRadius};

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
            if commands.iter().any(|&cmd| {
                effects::attribute_change(id, row.unit_class, cmd).is_some()
                    || matches!(
                        effects::blast_change(id, row.unit_class, cmd),
                        Some((crate::civilisation::NativeUnitStat::Accuracy, _))
                    )
            }) {
                return true;
            }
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
        rules.set_tech_available(tech, false);
        let (Some(node), Some(research)) = (node, civ.research.get(&id)) else {
            continue;
        };
        for &(op, _, _, _, other) in &research.commands {
            if op == 102
                && other == f32::from(other as u16)
                && let Some(other) = technology(other as u16)
            {
                rules.exclude_pair(tech, other);
            }
        }
        let usable = |loc: &&super::super::NativeLocation| {
            u16::try_from(loc.building)
                .ok()
                .and_then(|id| slots.building(id))
                .is_some()
                && (loc.can_research() || !tech.is_imported())
        };
        let location = research
            .locations
            .iter()
            .filter(usable)
            .find(|loc| {
                u16::try_from(loc.building)
                    .ok()
                    .and_then(|id| slots.building(id))
                    .is_some_and(|kind| rules.building_available(kind))
            })
            .or_else(|| research.locations.iter().find(usable));
        // The source counts automatic, off-tree markers too. Only
        // player choices belong in a card's purchase requirement. Missing
        // records and paid choices without slots still count.
        let choices = research
            .prerequisites
            .iter()
            .filter(|&&key| {
                technology(key).is_some()
                    || !civ.research.get(&key).is_some_and(|row| {
                        !row.locations.is_empty()
                            && row.locations.iter().all(|loc| loc.building <= 0)
                            && !civ
                                .tree
                                .iter()
                                .any(|n| n.kind == TreeKind::Tech && n.id == key)
                    })
            })
            .count();
        let mut projected = research.clone();
        projected.required_count = usize::from(research.required_count).min(choices) as u16;
        let mut baseline = ResearchBaseline {
            cost: research.cost,
            seconds: location
                .and_then(|loc| u32::try_from(loc.seconds).ok())
                .or_else(|| {
                    (!tech.is_imported() && research.cost == crate::Stockpile::default())
                        .then_some(0)
                })
                .ok_or_else(|| format!("invalid research time for DAT technology {id}"))?,
            requirement: prerequisites(&projected, technology),
        };
        if !baseline.is_automatic() {
            baseline.seconds = baseline.seconds.max(1);
        }
        let site = location
            .and_then(|loc| u16::try_from(loc.building).ok())
            .or(node.building)
            .and_then(|id| slots.building(id));
        if let Some(site) = site {
            // Keep the baseline for prerequisites and scoring, but never offer
            // a paid card whose producer is absent from this seat.
            rules.set_tech_available(
                tech,
                (baseline.is_automatic() || rules.building_available(site))
                    && (projected.required_count == 0 || baseline.requirement.is_some()),
            );
            let economy = research.economy(active, slots);
            if let crate::TechEffect::VillagerEconomy {
                capacity_permyriad, ..
            } = economy
                && !(1..=1_000_000).contains(&capacity_permyriad)
            {
                return Err("invalid villager capacity multiplier".into());
            }
            let ability = research.ability(tech, slots, active, civ, rules);
            // The wire represents ages as an unbroken sequence of advances.
            let minimum = match tech {
                Tech::FeudalAge => Age::Dark,
                Tech::CastleAge => Age::Feudal,
                Tech::ImperialAge => Age::Castle,
                _ => age(node),
            };
            rules.bind_card(tech, site, minimum, economy, ability);
        }
        if !tech.is_imported() {
            rules.set_tech(tech, baseline);
            continue;
        }
        let site = site.ok_or_else(|| format!("no site for DAT technology {id}"))?;
        let upgrades = native_upgrades(research, slots, rules, active);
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

impl NativeResearch {
    // Genie attribute and resource selectors, independent of other commands
    // on the card. Only an applicable target can enable an ability.
    fn ability(
        &self,
        tech: Tech,
        slots: &Slots,
        active: &[&CivilisationTreeNode],
        civ: &Civilisation,
        rules: &mut CivilisationRules,
    ) -> Option<u32> {
        let mut resources = BTreeMap::<i16, f32>::new();
        let mut units = BTreeMap::new();
        let mut sites = BTreeMap::new();
        for &(op, id, class, attribute, value) in &self.commands {
            if !value.is_finite() {
                continue;
            }
            match (tech, op, id, class, attribute) {
                (Tech::Devotion | Tech::Faith, 1, 77 | 178 | 179, 0 | 1, _)
                | (Tech::Theocracy, 1, 193, 0, _)
                | (Tech::Heresy, 1, 192, 0, _)
                | (Tech::Redemption, 1, 28 | 29, 0, _)
                | (Tech::Atonement, 1, 27, 0, _)
                | (Tech::Spies, 1, 183 | 203, 0, _) => {
                    let current = resources.entry(id).or_default();
                    if class == 0 {
                        *current = value;
                    } else {
                        *current += value;
                    }
                }
                (Tech::Ballistics, 0, _, _, 19)
                | (Tech::Incendiaries, 0, _, _, 57)
                | (Tech::HerbalMedicine, 5, _, _, 108)
                | (Tech::Illumination, 5, _, _, 10) => {
                    let mut seen_units = BTreeSet::new();
                    let mut seen_sites = BTreeSet::new();
                    for node in active {
                        let object = civ.objects.get(&node.id);
                        let row_class = object.map_or(-1, |o| o.unit_class);
                        // Some leading commands select the projectile shared by
                        // several actors, others select the firing actor itself.
                        let shot = object.and_then(|o| o.combat.as_ref()?.projectile);
                        let projectile_match = tech == Tech::Ballistics
                            && shot.is_some_and(|p| {
                                let projectile_class =
                                    civ.objects.get(&p.id).map_or(-1, |r| r.unit_class);
                                super::super::passive::matches_object(
                                    p.id,
                                    projectile_class,
                                    id,
                                    class,
                                )
                            });
                        if !projectile_match
                            && !super::super::passive::matches_object(node.id, row_class, id, class)
                        {
                            continue;
                        }
                        let slot = match node.kind {
                            TreeKind::Unit => {
                                let Some(kind) = slots.unit(node.id) else {
                                    continue;
                                };
                                let leading = crate::dat_projectile(kind).map_or_else(
                                    || kind.is_archery() || (kind.is_imported() && shot.is_some()),
                                    |shot| shot.kind.can_lead(),
                                );
                                match tech {
                                    Tech::Ballistics if leading => {}
                                    Tech::Incendiaries if kind.is_fire_line() => {}
                                    Tech::Illumination if kind == UnitKind::Monk => {}
                                    _ => continue,
                                }
                                if !seen_units.insert(kind) {
                                    continue;
                                }
                                units.entry(kind).or_insert(1.0_f64)
                            }
                            TreeKind::Building => {
                                let Some(kind) = slots.building(node.id) else {
                                    continue;
                                };
                                let Some(site) =
                                    crate::civilisation::Catalogue(Some(rules)).building(kind)
                                else {
                                    continue;
                                };
                                match tech {
                                    Tech::Ballistics if site.attack.is_some() => {}
                                    Tech::HerbalMedicine if site.garrison > 0 => {}
                                    _ => continue,
                                }
                                if !seen_sites.insert(kind) {
                                    continue;
                                }
                                sites.entry(kind).or_insert(1.0_f64)
                            }
                            _ => continue,
                        };
                        if op == 5 {
                            *slot *= f64::from(value);
                        } else {
                            *slot = f64::from(value);
                        }
                    }
                }
                _ => {}
            }
        }
        if tech == Tech::Redemption {
            let permissions = resources
                .into_iter()
                .filter(|(_, v)| *v > 0.)
                .fold(0, |bits, (id, _)| bits | 1 << (id - 28));
            return (permissions != 0).then_some(permissions);
        }
        // Only final assignments count. A reset on one target leaves the others intact.
        let mut result = resources.values().any(|&v| v > 0.).then_some(10_000);
        let strength = |value: f64| {
            let rate = (value * 10_000.).round() as u32;
            let threshold = if matches!(tech, Tech::Illumination | Tech::HerbalMedicine) {
                10_000
            } else {
                0
            };
            (rate > threshold).then_some(rate)
        };
        for (kind, value) in units {
            if let Some(rate) = strength(value) {
                rules.bind_unit_ability(tech, kind, rate);
                result = Some(rate);
            }
        }
        for (kind, value) in sites {
            if let Some(rate) = strength(value) {
                rules.bind_site_ability(tech, kind, rate);
                result = Some(rate);
            }
        }
        result
    }

    fn economy(&self, active: &[&CivilisationTreeNode], slots: &Slots) -> crate::TechEffect {
        use super::super::passive::gather::{SOURCES, work_rate};
        use crate::TechEffect::*;
        use crate::civilisation::GatherSource;
        let has = |kind| {
            active
                .iter()
                .any(|node| node.kind == TreeKind::Unit && slots.unit(node.id) == Some(kind))
        };
        let fishing_ship = has(UnitKind::FishingShip);
        let workers_available = has(UnitKind::Villager);
        let market = active.iter().any(|node| {
            node.kind == TreeKind::Building && slots.building(node.id) == Some(BuildingKind::Market)
        });
        let construction = work_rate(&self.commands, [118, 212], 4)
            .filter(|_| workers_available)
            .unwrap_or(10_000)
            .max(1);
        let fishing = work_rate(&self.commands, [13, 13], 21)
            .filter(|_| fishing_ship)
            .unwrap_or(10_000);
        let mut fish_carry = 0_f64;
        let mut commission = None;
        let mut tribute = None;
        let mut food = 0_f64;
        let mut carry = [0_f64; 2];
        let mut capacity = 1.0_f64;
        let mut speed = 1.0_f64;
        for &(op, id, class, attribute, value) in &self.commands {
            match (op, id, class, attribute) {
                (1, 78, 0, _) if market => {
                    commission = Some((value.clamp(0., 1.) * 10_000.).round() as u16)
                }
                (1, 46, 0, _) if market => {
                    tribute = Some((value.clamp(0., 1.) * 10_000.).round() as u16)
                }
                (4, 13, _, 14) | (4, -1, 21, 14) if fishing_ship => fish_carry += f64::from(value),
                _ if !workers_available => continue,
                (1, 69, 1, _) => food += f64::from(value),
                (4, 214 | 259, _, 14) => {
                    let slot = &mut carry[usize::from(id == 259)];
                    *slot += f64::from(value);
                }
                (5, -1, 4, 14) => capacity *= f64::from(value),
                (5, -1, 4, 5) => speed *= f64::from(value),
                _ => {}
            }
        }
        let carry = carry[0].max(carry[1]).round() as u16;
        let food = food.round() as u16;
        let fish_carry = fish_carry.round() as u16;
        let capacity_permyriad = (capacity * 10_000.).round() as u32;
        let speed_percent = (speed * 100.).round() as u16;
        let mut rates = [10_000; 8];
        for (source, workers, _) in SOURCES {
            if workers_available
                && !matches!(source, GatherSource::FishingShip)
                && let Some(rate) = work_rate(&self.commands, workers, 4)
            {
                rates[source.index()] = rate;
            }
        }
        if commission.is_none()
            && tribute.is_none()
            && construction == 10_000
            && fishing == 10_000
            && fish_carry == 0
            && rates == [10_000; 8]
            && food == 0
            && carry == 0
            && capacity_permyriad == 10_000
        {
            return Catalogue;
        }
        VillagerEconomy {
            rates,
            construction,
            fishing,
            fish_carry,
            commission,
            tribute,
            food,
            carry,
            capacity_permyriad,
            speed_percent,
        }
    }
}
