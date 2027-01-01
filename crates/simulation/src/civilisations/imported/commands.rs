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
        let mut out = Self::default();
        let mut warnings = BTreeMap::<_, usize>::new();
        for &id in projection.needs.keys() {
            let key = projection.effect_key(id);
            let mut pairs = Vec::new();
            let mut stats = Vec::new();
            let mut prices = Vec::new();
            let mut throughput = Vec::new();
            for &cmd @ (op, target, class, attr, _) in &civ.research[&id].commands {
                if op == 3 && target >= 0 && class >= 0 {
                    pairs.push((target as u16, class as u16));
                    continue;
                }
                // Some attributes affect both an actor and the card's economy or ability.
                let mut handled = true;
                let mut enable = false;
                match (op, attr) {
                    (0 | 4 | 5, 0 | 1 | 5 | 8..=12 | 20 | 22..=24 | 44 | 63 | 109 | 115 | 118)
                    | (4, 102) => stats.push(cmd),
                    (0 | 4 | 5, 103..=106) | (5, 100) => prices.push(cmd),
                    (5, 13 | 101) => throughput.push(cmd),
                    (2, _) if class == 1 && target >= 0 => {
                        enable = true;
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
                    if enable {
                        out.gates.insert(target as u16, tech);
                    }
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
        for ((op, selector), count) in warnings {
            eprintln!(
                "warning: unhandled research command kind {op}, selector {selector:?}, count {count}"
            );
        }
        Ok(out)
    }
}
