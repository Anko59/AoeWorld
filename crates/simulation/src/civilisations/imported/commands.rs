//! Route research in catalogue order. Several rows can share one completion bit.
use super::*;
use crate::civilisations::NativeEffectCommand as Command;

type Replacements = (ResearchPrerequisites, Vec<(u16, u16)>);

#[derive(Default)]
pub(super) struct Commands {
    pub stats: Vec<(Tech, Vec<Command>)>,
    pub prices: Vec<(Tech, Vec<Command>)>,
    pub throughput: Vec<(Tech, Vec<Command>)>,
    pub cards: BTreeMap<Tech, Card>,
    pub age_replacements: [Vec<(u16, u16)>; 3],
    pub counted: BTreeMap<u16, ResearchPrerequisites>,
    pub gates: BTreeMap<u16, Tech>,
    pub replacements: Vec<Replacements>,
}

#[derive(Default)]
pub(super) struct Card {
    pub economy: Vec<Command>,
    pub abilities: Vec<Command>,
}

impl Commands {
    pub fn compile(civ: &Civilisation, projection: &Projection) -> Result<Self, String> {
        let mut out = Self {
            age_replacements: civ
                .age_passive
                .each_ref()
                .map(|list| super::super::pack::upgrade_pairs(list).collect()),
            ..Self::default()
        };
        let mut warnings = BTreeMap::<_, usize>::new();
        for &id in projection.needs.keys() {
            let key = projection.effect_key(id);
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
            for &cmd @ (op, target, class, attr, _) in &civ.research[&id].commands {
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
                if matches!(op, 0 | 4 | 5)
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
                        if need.technologies.count_ones() > 1
                            && civ.objects.get(&unit).is_some_and(|row| !row.enabled)
                            && civ.tree.iter().any(|node| {
                                node.available && node.id == unit && node.kind == TreeKind::Building
                            })
                        {
                            return Err(format!(
                                "civilisation {} research row {id}: counted building unlock for {unit}",
                                civ.id
                            ));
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
                let ability = matches!(
                    (op, target, attr),
                    (1, 27..=29 | 77 | 178 | 179 | 183 | 192 | 193 | 203, _)
                        | (0, _, 19 | 57)
                        | (5, _, 10 | 108)
                );
                if handled || economy || ability {
                    let tech = key.ok_or_else(|| format!(
                        "civilisation {} research row {id}: hidden effects need a single research trigger", civ.id
                    ))?;
                    if economy {
                        out.cards.entry(tech).or_default().economy.push(cmd);
                    }
                    if ability {
                        out.cards.entry(tech).or_default().abilities.push(cmd);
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
}
