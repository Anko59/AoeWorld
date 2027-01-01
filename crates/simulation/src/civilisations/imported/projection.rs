//! One seat's tree and the automatic rows it can reach.
use super::*;

pub(super) struct Projection {
    pub cards: BTreeMap<u16, Tech>,
    pub needs: BTreeMap<u16, Option<ResearchPrerequisites>>,
}

struct Row {
    inputs: BTreeSet<u16>,
    needed: usize,
}

impl Projection {
    pub fn compile(
        civ: &Civilisation,
        active: &[&CivilisationTreeNode],
        slots: &Slots,
        rules: &CivilisationRules,
        techs: &BTreeMap<u16, Tech>,
    ) -> Result<Self, String> {
        let mut rows: BTreeMap<_, _> = civ
            .research
            .iter()
            .map(|(&id, row)| {
                (
                    id,
                    Row {
                        inputs: row.prerequisites.iter().copied().collect(),
                        needed: usize::from(row.required_count),
                    },
                )
            })
            .collect();
        let mut cards = BTreeMap::new();
        let mut ages = BTreeMap::new();
        for node in active {
            for id in node.research_ids() {
                let Some(row) = civ.research.get(&id) else {
                    continue;
                };
                if node.kind == TreeKind::Tech || !ages.contains_key(&id) {
                    ages.insert(id, age(node));
                }
                let Some(tech) = techs.get(&id).copied().or_else(|| built_in_tech(id)) else {
                    continue;
                };
                if row.locations.iter().any(|loc| {
                    loc.can_research()
                        && u16::try_from(loc.building)
                            .ok()
                            .and_then(|b| slots.building(b))
                            .is_some_and(|b| rules.building_available(b))
                }) {
                    cards.insert(id, tech);
                }
            }
        }
        // The pack includes the prerequisites of unavailable branches too.
        // Shared markers belong to the live branch. Standalone automatic
        // bonuses with no tree reference remain civilisation-wide.
        let branch = |available| {
            let mut pending: Vec<_> = civ
                .tree
                .iter()
                .filter(|n| n.available == available)
                .flat_map(|n| n.research_ids())
                .collect();
            let mut seen = BTreeSet::new();
            while let Some(id) = pending.pop() {
                if seen.insert(id)
                    && let Some(row) = rows.get(&id)
                {
                    pending.extend(row.inputs.iter().copied());
                }
            }
            seen
        };
        let live = branch(true);
        let excluded = branch(false);
        let automatic: BTreeSet<_> = civ
            .research
            .iter()
            .filter(|(id, r)| {
                (live.contains(*id) || !excluded.contains(*id))
                    && r.cost == crate::Stockpile::default()
                    && !r.locations.iter().any(|l| l.can_research())
            })
            .map(|(&id, _)| id)
            .collect();
        // Check before projection, which would erase unseeded cycles.
        let mut pending = automatic.clone();
        while let Some(&first) = pending.first() {
            let before = pending.clone();
            pending.retain(|id| !rows[id].inputs.is_disjoint(&before));
            if pending.len() == before.len() {
                return Err(format!(
                    "civilisation {} row {}: cyclic automatic chain",
                    civ.id, first
                ));
            }
        }
        let mut attainable: BTreeSet<_> = cards.keys().copied().collect();
        loop {
            let before = attainable.len();
            for &id in &automatic {
                let row = &rows[&id];
                if row.inputs.intersection(&attainable).count() >= row.needed {
                    attainable.insert(id);
                }
            }
            if before == attainable.len() {
                break;
            }
        }
        for row in rows.values_mut() {
            row.inputs.retain(|key| attainable.contains(key));
            row.needed = row.needed.min(row.inputs.len());
        }
        for &id in ages.keys() {
            if automatic.contains(&id)
                && attainable.contains(&id)
                && let Some(t) = built_in_tech(id)
                && (civ.research[&id].locations.iter().any(|loc| {
                    u16::try_from(loc.building)
                        .ok()
                        .and_then(|b| slots.building(b))
                        .is_some()
                }) || active
                    .iter()
                    .find(|node| node.kind == TreeKind::Tech && node.id == id)
                    .or_else(|| active.iter().find(|node| node.trigger_tech == Some(id)))
                    .and_then(|node| node.building)
                    .and_then(|b| slots.building(b))
                    .is_some())
            {
                cards.insert(id, t);
            }
        }
        // The extractor follows prerequisites recursively. Intermediate
        // automatic rows can carry effects without having a tree node.
        for &id in attainable.intersection(&automatic) {
            if !civ.research[&id].commands.is_empty() {
                ages.entry(id).or_insert(Age::Dark);
            }
        }
        let mut needs = BTreeMap::new();
        for (id, age) in ages {
            if attainable.contains(&id) {
                let mut budget = 10_000usize;
                let age = if cards.contains_key(&id)
                    && rows[&id].inputs.iter().any(|k| !cards.contains_key(k))
                {
                    age
                } else {
                    Age::Dark
                };
                let need = gate(id, age, &rows, &cards, &mut budget, 0)
                    .map_err(|why| format!("civilisation {} research row {id}: {why}", civ.id))?;
                needs.insert(id, need);
            }
        }
        Ok(Self { cards, needs })
    }
    pub fn need(&self, id: u16) -> Option<ResearchPrerequisites> {
        self.needs.get(&id).copied().flatten()
    }
    /// Hidden commands have no separate completion bit. Attach their
    /// effects to the same completion that unlocks their replacement.
    pub fn effect_key(&self, id: u16) -> Option<Tech> {
        let mask = self.trigger(id)?.technologies;
        if mask.count_ones() != 1 {
            return None;
        }
        Tech::from_code(mask.trailing_zeros() as u8)
    }
    pub fn trigger(&self, id: u16) -> Option<ResearchPrerequisites> {
        self.cards
            .get(&id)
            .map(|tech| ResearchPrerequisites {
                technologies: tech.bit(),
                required: 1,
            })
            .or_else(|| self.need(id))
    }
}

// Encode the projected inputs in the gameplay mask. An unnumbered
// automatic marker counts once its own gate has been satisfied.
fn gate(
    id: u16,
    age: Age,
    rows: &BTreeMap<u16, Row>,
    cards: &BTreeMap<u16, Tech>,
    budget: &mut usize,
    depth: usize,
) -> Result<Option<ResearchPrerequisites>, &'static str> {
    if depth > Tech::CODE_COUNT {
        return Err("overlong automatic chain");
    }
    *budget = budget
        .checked_sub(1)
        .ok_or("prerequisite search exceeds 10000 steps")?;
    let row = &rows[&id];
    let mut needed = row.needed;
    let mut groups = Vec::new();
    for &key in &row.inputs {
        if needed == 0 {
            return Ok(None);
        }
        if let Some(t) = cards.get(&key) {
            if t.advances_to().is_some_and(|next| next <= age) {
                needed -= 1;
                continue;
            }
            groups.push(ResearchPrerequisites {
                technologies: t.bit(),
                required: 1,
            });
        } else if let Some(child) = gate(key, age, rows, cards, budget, depth + 1)? {
            groups.push(child);
        } else {
            needed -= 1;
        }
    }
    if needed == 0 {
        return Ok(None);
    }
    // A paid input and an automatic marker can reduce to the same gate.
    for gate in &groups {
        let votes = groups.iter().filter(|g| *g == gate).count();
        if votes >= needed && groups.len() - votes < needed {
            return Ok(Some(*gate));
        }
    }
    let technologies = groups.iter().fold(0, |bits, g| bits | g.technologies);
    let all = |g: &ResearchPrerequisites| g.technologies.count_ones() == u32::from(g.required);
    let required = if needed == groups.len() && groups.iter().all(all) {
        technologies.count_ones() as u8
    } else if needed == 1 && groups.iter().all(|g| g.required == 1) {
        1
    } else if groups.iter().all(|g| g.technologies.count_ones() == 1)
        && groups.len() == technologies.count_ones() as usize
    {
        needed as u8
    } else {
        return Err("nested prerequisite choices cannot be encoded in one research mask");
    };
    Ok(Some(ResearchPrerequisites {
        technologies,
        required,
    }))
}
