//! Upgrade lines from the compiled seat catalogue.
use super::CivilisationRules;
use crate::UnitKind;

impl CivilisationRules {
    /// Include each contributor to a counted promotion in the SDK.
    pub fn upgraded_sources(&self, tech: crate::Tech) -> impl Iterator<Item = UnitKind> + '_ {
        self.replacements()
            .filter(move |step| step.requirement.technologies & tech.bit() != 0)
            .map(|step| step.upgrade.from)
    }

    /// Every rank of `kind`'s line this civilisation can field, earliest first.
    pub fn upgrade_line(&self, kind: UnitKind) -> Vec<UnitKind> {
        let roots = self.production_lines();
        let mut depth = [0_usize; UnitKind::COUNT];
        let steps: Vec<_> = self
            .replacements()
            .map(|step| (step.upgrade.from, step.upgrade.to))
            .collect();
        // A rank is as deep as the longest chain of upgrades that reaches it.
        for _ in 0..steps.len() {
            let mut moved = false;
            for &(from, to) in &steps {
                if depth[to as usize] <= depth[from as usize] {
                    depth[to as usize] = depth[from as usize] + 1;
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
        let mut line: Vec<_> = UnitKind::CODES
            .into_iter()
            .filter(|&member| roots[member as usize] == roots[kind as usize])
            .filter(|&member| self.unit_available(member))
            .collect();
        line.sort_by_key(|&member| (depth[member as usize], member as u16));
        line
    }
}

pub(in crate::game_world::civilisation) fn check_chain<K: Ord + Copy + std::fmt::Debug>(
    kind: &str,
    steps: impl Iterator<Item = (K, K)>,
) -> Result<(), String> {
    let mut next = std::collections::BTreeMap::new();
    for (from, to) in steps {
        if next.insert(from, to).is_some_and(|other| other != to) {
            return Err(format!("{kind} row {from:?} has rival replacements"));
        }
    }
    while let Some((&start, _)) = next.first_key_value() {
        let mut current = start;
        let mut path = std::collections::BTreeSet::new();
        while let Some(to) = next.remove(&current) {
            path.insert(current);
            if path.contains(&to) {
                return Err(format!("cyclic {kind} replacement at row {to:?}"));
            }
            current = to;
        }
    }
    Ok(())
}

impl CivilisationRules {
    /// A later rank may list the original actor again. If the earlier
    /// promotion is mandatory, its result is the actual source at purchase.
    pub(crate) fn compile_chains(&mut self) -> Result<(), String> {
        check_chain(
            "building",
            self.building_upgrades().iter().map(|s| (s.from, s.to)),
        )?;
        // Validate the effective queues after merging tree and object sites.
        for edge in self.building_upgrades() {
            if let Some(unit) = self
                .roster
                .units
                .values()
                .find(|row| row.sites.iter().any(|site| site.building == edge.to))
            {
                return Err(format!(
                    "civilisation {} unit row {}: extra training at replacement building",
                    self.id(),
                    unit.native_id
                ));
            }
        }
        let mut steps: Vec<_> = self.replacements().collect();
        for _ in 0..UnitKind::COUNT {
            let Some(first) = steps.iter().copied().find(|step| {
                steps
                    .iter()
                    .any(|s| s.upgrade.from == step.upgrade.from && s.upgrade.to != step.upgrade.to)
            }) else {
                break;
            };
            let from = first.upgrade.from;
            let source = steps.iter().filter(|s| s.upgrade.from == from);
            let Some(next) = source.clone().find(|a| {
                source.clone().all(|b| {
                    a.upgrade.to == b.upgrade.to
                        || (a.requirement != b.requirement
                            && self.necessarily_after(b.requirement, a.requirement))
                })
            }) else {
                return Err(format!(
                    "civilisation {} unit row {from:?} has rival replacements",
                    self.id()
                ));
            };
            let to = next.upgrade.to;
            for step in &mut steps {
                if step.upgrade.from == from && step.upgrade.to != to {
                    step.upgrade.from = to;
                }
            }
        }
        crate::civilisation::TriggeredUpgrade::check_chain(steps.iter().copied())?;
        for step in &steps {
            let edge = step.upgrade;
            if step.requirement.technologies.count_ones() > 1
                && steps.iter().any(|other| {
                    other.upgrade.to == edge.to && other.requirement != step.requirement
                })
            {
                return Err(format!(
                    "civilisation {} unit row {:?} has alternative counted promotions",
                    self.id(),
                    edge.to
                ));
            }
            if let (Some(a), Some(b)) = (self.unit_binding(edge.from), self.unit_binding(edge.to))
                && a.sites.iter().any(|site| {
                    b.sites
                        .iter()
                        .find(|dest| dest.building == site.building)
                        .and_then(|dest| dest.required)
                        .is_some_and(|tech| {
                            Some(tech) != site.required
                                && !self.necessarily_after(
                                    step.requirement,
                                    crate::civilisation::ResearchPrerequisites {
                                        technologies: tech.bit(),
                                        required: 1,
                                    },
                                )
                        })
                })
            {
                return Err(format!(
                    "civilisation {} unit row {}: promotion before site unlock",
                    self.id(),
                    b.native_id
                ));
            }
            if let (Some(a), Some(b)) = (self.unit_binding(edge.from), self.unit_binding(edge.to))
                && a.sites
                    .iter()
                    .any(|site| !b.sites.iter().any(|other| other.building == site.building))
            {
                return Err(format!(
                    "civilisation {} unit row {:?} drops a training site",
                    self.id(),
                    edge.from
                ));
            }
        }
        // Fielded and queued units promote on completion bits. Training also
        // checks age, so the destination age must follow from those bits.
        for step in &steps {
            let Some(unit) = self.unit_binding(step.upgrade.to) else {
                continue;
            };
            if let Some(entry) = crate::civilisation::Catalogue(Some(self)).unit(step.upgrade.to)
                && entry
                    .required
                    .map(|tech| crate::civilisation::ResearchPrerequisites {
                        technologies: tech.bit(),
                        required: 1,
                    })
                    .into_iter()
                    .chain(entry.counted)
                    .any(|gate| !self.necessarily_after(step.requirement, gate))
            {
                return Err(format!(
                    "civilisation {} unit row {}: promotion before training unlock",
                    self.id(),
                    unit.native_id
                ));
            }
            let advance = [
                crate::Tech::FeudalAge,
                crate::Tech::CastleAge,
                crate::Tech::ImperialAge,
            ]
            .into_iter()
            .find(|t| t.advances_to() == Some(unit.age));
            if let Some(age) = advance
                && (!self.tech_available(age)
                    || !self.necessarily_after(
                        step.requirement,
                        crate::civilisation::ResearchPrerequisites {
                            technologies: age.bit(),
                            required: 1,
                        },
                    ))
            {
                return Err(format!(
                    "civilisation {} unit row {}: promotion before destination age",
                    self.id(),
                    unit.native_id
                ));
            }
        }
        for card in self.imported_research.values_mut() {
            card.upgrades.clear();
        }
        self.triggered_upgrades.clear();
        self.steps = Default::default();
        for step in steps {
            if let Some(tech) =
                crate::Tech::from_code(step.requirement.technologies.trailing_zeros() as u8)
                && step.requirement.technologies == tech.bit()
                && let Some(card) = self.imported_research.get_mut(&tech)
            {
                if !card.upgrades.contains(&step.upgrade) {
                    card.upgrades.push(step.upgrade);
                }
            } else {
                self.add_triggered_upgrade(step);
            }
        }
        Ok(())
    }
}
