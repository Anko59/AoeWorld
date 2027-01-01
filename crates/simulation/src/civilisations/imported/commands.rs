//! Route research in catalogue order. Several rows can share one completion bit.
use super::*;
use crate::civilisations::NativeEffectCommand as Command;

type Replacements = (ResearchPrerequisites, Vec<(u16, u16)>);

#[derive(Default)]
pub(super) struct Commands {
    service_effect: Option<u16>,
    pub stats: Vec<(Tech, Vec<Command>)>,
    pub prices: Vec<(Tech, Vec<Command>)>,
    pub throughput: Vec<(Tech, Vec<Command>)>,
    pub cards: BTreeMap<Tech, Card>,
    pub age_replacements: [Vec<(u16, u16)>; 3],
    pub counted: BTreeMap<u16, ResearchPrerequisites>,
    unavailable: BTreeMap<u16, u16>,
    unconditional: BTreeSet<u16>,
    pub gates: BTreeMap<u16, Tech>,
    pub replacements: Vec<Replacements>,
}

#[derive(Default)]
pub(super) struct Card {
    pub economy: Vec<Command>,
    pub abilities: BTreeMap<Tech, Vec<Command>>,
}

impl Commands {
    // The DAT building record names research initiated by construction.
    // Only an enable command is a prerequisite for construction.
    pub fn building_gate(&self, id: u16, row: &NativeObject) -> Option<Tech> {
        (!row.enabled)
            .then(|| self.gates.get(&id).copied())
            .flatten()
    }

    pub fn compile(civ: &Civilisation, projection: &Projection) -> Result<Self, String> {
        let mut out = Self {
            age_replacements: civ
                .age_passive
                .each_ref()
                .map(|list| super::super::pack::upgrade_pairs(list).collect()),
            ..Self::default()
        };
        let mut warnings = BTreeMap::<_, usize>::new();
        // A disabled actor may still name an unavailable card as its
        // sole unlock. Unlisted rows from other trees have no such role.
        let listed: BTreeSet<_> = civ.tree.iter().flat_map(|n| n.research_ids()).collect();
        for (&id, row) in &civ.research {
            let attainable = projection.needs.contains_key(&id);
            if !attainable && !listed.contains(&id) {
                continue;
            }
            let key = projection.effect_key(id);
            let automatic_card = projection.cards.contains_key(&id)
                && !row.locations.iter().any(|loc| loc.can_research());
            let hidden_age = (!projection.cards.contains_key(&id))
                .then(|| {
                    [Tech::FeudalAge, Tech::CastleAge, Tech::ImperialAge]
                        .iter()
                        .position(|&age| Some(age) == key)
                })
                .flatten();
            let mut pairs = Vec::new();
            let mut stats = Vec::new();
            let mut prices = Vec::new();
            let mut throughput = Vec::new();
            for &cmd @ (op, target, class, attr, _) in &row.commands {
                if !attainable {
                    if op == 2 && class == 1 && target >= 0 {
                        out.unavailable.insert(target as u16, id);
                    }
                    continue;
                }
                if automatic_card
                    && (civ.passive.contains(&cmd)
                        || civ.age_passive.iter().any(|a| a.contains(&cmd)))
                {
                    return Err(format!(
                        "civilisation {} research row {id}: automatic card duplicates passive",
                        civ.id
                    ));
                }
                if key == Some(Tech::Spies) && !matches!((op, target, class), (1, 183 | 203, 0)) {
                    out.service_effect = Some(id);
                }
                if op == 2 && class == 1 && target >= 0 && projection.trigger(id).is_none() {
                    out.unconditional.insert(target as u16);
                    continue;
                }
                // The extractor also flattens hidden grants into passive lists.
                // Initial grants already ran. For rank changes consume one
                // passive copy per hidden pair, preserving repeated commands.
                if projection.trigger(id).is_none() && civ.passive.contains(&cmd) {
                    continue;
                }
                if op == 3 && target >= 0 && class >= 0 {
                    let pair = (target as u16, class as u16);
                    if let Some(age) = hidden_age
                        && let Some(index) =
                            out.age_replacements[age].iter().position(|&p| p == pair)
                    {
                        out.age_replacements[age].remove(index);
                    }
                    pairs.push(pair);
                    continue;
                }
                if (matches!(op, 0 | 4 | 5) || (op == 15 && attr == 13))
                    && hidden_age.is_some_and(|age| civ.age_passive[age].contains(&cmd))
                {
                    return Err(format!(
                        "civilisation {} research row {id}: ambiguous age passive",
                        civ.id
                    ));
                }
                // Some attributes affect both an actor and the card's economy or ability.
                let mut handled = true;

                match (op, attr) {
                    (0 | 4 | 5, 0 | 1 | 5 | 8..=12 | 20 | 22..=24 | 44 | 63 | 109 | 115 | 118)
                    | (4, 102) => stats.push(cmd),
                    (0 | 4 | 5, 103..=106) | (5, 100) => prices.push(cmd),
                    (5, 13 | 101) => throughput.push(cmd),
                    (2, _) if class == 1 && target >= 0 => {
                        let unit = target as u16;
                        let Some(mut need) = projection.trigger(id) else {
                            continue;
                        };
                        if let Some(old) = out.counted.get(&unit).copied()
                            && old != need
                        {
                            if old.required != 1 || need.required != 1 {
                                return Err(format!(
                                    "civilisation {} research row {id}: nested enable alternatives for {unit}",
                                    civ.id
                                ));
                            }
                            need.technologies |= old.technologies;
                        }
                        out.counted.insert(unit, need);
                        continue;
                    }
                    _ => handled = false,
                }
                let economy = matches!(
                    (op, target, class, attr),
                    (1, 78 | 46, 0, _)
                        | (1, 69, 1, _)
                        | (4, 13 | 214 | 259, _, 14)
                        | (4, -1, 21, 14)
                        | (5, -1, 4, 5 | 14)
                        | (5 | 15, _, _, 13)
                );
                let ability = match (op, target, class, attr) {
                    (0, _, _, 19) => Some(Tech::Ballistics),
                    (0, _, _, 57) => Some(Tech::Incendiaries),
                    (1, 77 | 178 | 179, 0 | 1, _) => Some(if key == Some(Tech::Faith) {
                        Tech::Faith
                    } else {
                        Tech::Devotion
                    }),
                    (1, 183 | 203, 0, _) if key != Some(Tech::Spies) && cmd.4 <= 0. => None,
                    (1, 193, 0, _) => Some(Tech::Theocracy),
                    (1, 192, 0, _) => Some(Tech::Heresy),
                    (1, 28 | 29, 0, _) => Some(Tech::Redemption),
                    (1, 27, 0, _) => Some(Tech::Atonement),
                    (1, 183 | 203, 0, _) => Some(Tech::Spies),
                    (5, _, _, 108) => Some(Tech::HerbalMedicine),
                    (5, _, _, 10) if key == Some(Tech::Illumination) => Some(Tech::Illumination),
                    _ => None,
                };
                if handled || economy || ability.is_some() {
                    let tech = key.ok_or_else(|| format!(
                        "civilisation {} research row {id}: hidden effects need a single research trigger", civ.id
                    ))?;
                    if economy {
                        out.cards.entry(tech).or_default().economy.push(cmd);
                    }
                    if let Some(role) = ability {
                        out.cards
                            .entry(tech)
                            .or_default()
                            .abilities
                            .entry(role)
                            .or_default()
                            .push(cmd);
                    }
                } else {
                    let selector = match op {
                        0 | 4 | 5 => Some(attr),
                        1 | 6 => Some(target),
                        _ => None,
                    };
                    *warnings.entry((op, selector)).or_default() += 1;
                }
            }
            if !pairs.is_empty() {
                let trigger = projection.trigger(id).ok_or_else(|| {
                    format!(
                        "civilisation {} research row {id}: unconditional hidden replacement",
                        civ.id
                    )
                })?;
                out.replacements.push((trigger, pairs));
            }
            if let Some(tech) = key {
                out.stats.push((tech, stats));
                out.prices.push((tech, prices));
                out.throughput.push((tech, throughput));
            }
        }
        out.counted.retain(|&unit, need| {
            if need.technologies.count_ones() == 1
                && let Some(tech) = Tech::from_code(need.technologies.trailing_zeros() as u8)
            {
                out.gates.insert(unit, tech);
                return false;
            }
            true
        });

        for ((op, selector), count) in warnings {
            eprintln!(
                "warning: unhandled research command kind {op}, selector {selector:?}, count {count}"
            );
        }
        Ok(out)
    }

    // Check once, after all rows have contributed their gates. A partial
    // building or site requirement would make an order available too soon.
    pub fn validate(
        &self,
        civ: &Civilisation,
        projection: &Projection,
        slots: &Slots,
        rules: &CivilisationRules,
    ) -> Result<(), String> {
        if self
            .cards
            .get(&Tech::Spies)
            .and_then(|card| card.abilities.get(&Tech::Spies))
            .is_some_and(|cmds| Card::resources(cmds).values().any(|&v| v > 0.))
        {
            let service = Tech::Spies.bit();
            let depends = projection.needs.iter().find_map(|(&id, need)| {
                need.is_some_and(|n| n.technologies & service != 0)
                    .then_some(id)
            });
            let trigger = civ
                .tree
                .iter()
                .filter(|n| n.available)
                .filter_map(|n| n.trigger_tech)
                .find(|id| projection.cards.get(id) == Some(&Tech::Spies));
            if let Some(id) = depends.or(trigger).or(self.service_effect) {
                return Err(format!(
                    "civilisation {} research row {id}: repeatable service has no completion bit",
                    civ.id
                ));
            }
        }
        let buildings: BTreeSet<_> = civ
            .tree
            .iter()
            .filter(|n| n.available && n.kind == TreeKind::Building)
            .map(|n| n.id)
            .collect();
        for &(from, to) in self.age_replacements.iter().flatten() {
            if buildings.contains(&from) && buildings.contains(&to) {
                return Err(format!(
                    "civilisation {} building row {from}: passive building replacement",
                    civ.id
                ));
            }
        }
        // An upgraded actor is not a new order site. The original building
        // still owns the queue and is the identity used on the wire.
        let successors: BTreeSet<_> = self
            .replacements
            .iter()
            .flat_map(|(_, pairs)| pairs)
            .filter(|(from, to)| from != to && buildings.contains(from) && buildings.contains(to))
            .filter_map(|&(_, to)| slots.building(to))
            .collect();
        // The extractor flattens forced player and team research grants.
        // Keeping a selectable copy would apply the same source twice.
        let forced: BTreeSet<_> = civ
            .passive
            .iter()
            .filter_map(|&(op, target, attr, _, state)| {
                (matches!(op, 8 | 18) && attr == 12 && state == 2.)
                    .then(|| u16::try_from(target).ok())
                    .flatten()
            })
            .collect();
        for (&id, &tech) in &projection.cards {
            let producers: BTreeSet<_> = civ.research[&id]
                .locations
                .iter()
                .filter(|l| l.can_research())
                .filter(|l| u16::try_from(l.building).is_ok_and(|id| buildings.contains(&id)))
                .filter_map(|l| slots.building(u16::try_from(l.building).ok()?))
                .filter(|&b| rules.building_available(b))
                .collect();
            let unsupported = self.cards.get(&tech).is_some_and(|c| {
                c.abilities.keys().any(|&role| {
                    role != tech
                        && !matches!(role, Tech::Ballistics | Tech::Incendiaries | Tech::Devotion)
                })
            });
            let reason = match () {
                _ if forced.contains(&id)
                    && civ.research[&id].locations.iter().any(|l| l.can_research()) =>
                {
                    "forced selectable grant"
                }
                _ if !producers.is_disjoint(&successors) => "research at replacement building",
                _ if producers.len() > 1
                    && civ
                        .tree
                        .iter()
                        .any(|n| n.available && n.kind == TreeKind::Tech && n.id == id) =>
                {
                    "multiple selectable producers"
                }
                _ if unsupported => "unsupported ability source",
                _ => continue,
            };
            return Err(format!(
                "civilisation {} research row {id}: {reason}",
                civ.id
            ));
        }
        let mut triggers = BTreeMap::new();
        let active: Vec<_> = civ.tree.iter().filter(|n| n.available).collect();
        for &node in &active {
            let id = node.id;
            let row = civ.objects.get(&id);
            let direct = row.and_then(|r| r.required_tech);
            let disabled = row.is_some_and(|r| !r.enabled);
            let missing = disabled
                && node.trigger_tech.is_none()
                && self.unavailable.contains_key(&id)
                && !self.unconditional.contains(&id)
                && !self.gates.contains_key(&id)
                && !self.counted.contains_key(&id);
            let overlap = self.unconditional.contains(&id)
                && (self.gates.contains_key(&id) || self.counted.contains_key(&id));
            let mixed = node.kind == TreeKind::Unit
                && triggers
                    .insert(id, node.trigger_tech)
                    .is_some_and(|t| t != node.trigger_tech);
            let hidden_rank = node.trigger_tech.is_some_and(|id| {
                !projection.cards.contains_key(&id) && projection.need(id).is_some()
            });
            let enable = self.counted.get(&id).copied().or_else(|| {
                self.gates.get(&id).map(|t| ResearchPrerequisites {
                    technologies: t.bit(),
                    required: 1,
                })
            });
            let reason = match node.kind {
                TreeKind::Unit
                    if disabled
                        && node.trigger_tech.is_none()
                        && enable.is_some()
                        && alternate_castle_site(&active, node, self).is_none()
                        && (self.replacements.iter().any(|(need, pairs)| {
                            Some(*need) != enable && pairs.iter().any(|p| p.1 == id)
                        }) || self.age_replacements.iter().flatten().any(|p| p.1 == id)) =>
                {
                    "promotion shadows enable"
                }
                TreeKind::Unit
                    if disabled
                        && node.trigger_tech.is_some_and(|k| {
                            enable.is_some() && projection.trigger(k) != enable
                        })
                        && alternate_castle_site(&active, node, self).is_none() =>
                {
                    "conflicting trigger and enable"
                }
                TreeKind::Unit
                    if hidden_rank
                        && alternate_castle_site(&active, node, self)
                            .is_some_and(|a| a.counted.is_some()) =>
                {
                    "hidden rank with counted secondary site"
                }
                TreeKind::Unit
                    if slots.unit(id).is_some_and(|kind| !kind.is_imported())
                        && alternate_castle_site(&active, node, self)
                            .is_some_and(|a| a.required.is_some() || a.counted.is_some()) =>
                {
                    "built-in secondary gate"
                }
                TreeKind::Unit
                    if row.is_none()
                        && (node.trigger_tech.is_some()
                            || self.gates.contains_key(&id)
                            || self.counted.contains_key(&id)
                            || self.unavailable.contains_key(&id)
                            || self
                                .replacements
                                .iter()
                                .any(|(_, pairs)| pairs.iter().any(|p| p.1 == id))
                            || self.age_replacements.iter().flatten().any(|p| p.1 == id)) =>
                {
                    "missing unit object"
                }
                TreeKind::Building
                    if row.is_none()
                        && (self.gates.contains_key(&id)
                            || self.counted.contains_key(&id)
                            || self.unavailable.contains_key(&id)) =>
                {
                    "missing gated building object"
                }
                TreeKind::Unit if mixed => "different triggers on one unit",
                TreeKind::Unit | TreeKind::Building if overlap => {
                    "conditional and unconditional enables"
                }
                TreeKind::Unit | TreeKind::Building if missing => "unattainable enable command",
                TreeKind::Tech if node.trigger_tech.is_some_and(|t| t != id) => {
                    "separate technology trigger"
                }
                TreeKind::Unit
                    if node
                        .building
                        .and_then(|id| slots.building(id))
                        .is_some_and(|b| successors.contains(&b)) =>
                {
                    "training at replacement building"
                }
                TreeKind::Unit if direct.is_some() => "unit object prerequisite outside tree",
                TreeKind::Building if disabled && self.counted.contains_key(&id) => {
                    "counted building unlock"
                }
                TreeKind::Building
                    if node.trigger_tech.is_some()
                        && slots
                            .building(id)
                            .is_some_and(|b| b.is_imported() || b.rules().buildable) =>
                {
                    "buildable site tree trigger"
                }
                _ => continue,
            };
            return Err(format!(
                "civilisation {} {:?} row {id}: {reason}",
                civ.id, node.kind
            ));
        }
        Ok(())
    }
}
