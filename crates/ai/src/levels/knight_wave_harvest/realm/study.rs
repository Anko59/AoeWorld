//! Research: upgrades for the army that stands, counters and the economy.
use super::super::{Ai, Ask, Turn};
use aoe_sdk::{Age, Building, Economy, Order, Tech, UnitKind, rules};

const ECONOMY: [Tech; 9] = [
    Tech::DoubleBitAxe,
    Tech::HorseCollar,
    Tech::GoldMining,
    Tech::BowSaw,
    Tech::HeavyPlow,
    Tech::Wheelbarrow,
    Tech::GoldShaftMining,
    Tech::HandCart,
    Tech::TwoManSaw,
];
const RIDERS: [Tech; 10] = [
    Tech::Bloodlines,
    Tech::ScaleBardingArmor,
    Tech::ChainBardingArmor,
    Tech::Forging,
    Tech::Husbandry,
    Tech::Cavalier,
    Tech::PlateBardingArmor,
    Tech::IronCasting,
    Tech::Paladin,
    Tech::BlastFurnace,
];
const BOWS: [Tech; 9] = [
    Tech::Fletching,
    Tech::Crossbowman,
    Tech::BodkinArrow,
    Tech::PaddedArcherArmor,
    Tech::Arbalester,
    Tech::Bracer,
    Tech::Ballistics,
    Tech::LeatherArcherArmor,
    Tech::Chemistry,
];

/// How the realm stands when it picks what to study.
#[derive(Clone, Copy)]
pub(super) struct Standing {
    pub(super) count: usize,
    pub(super) soldiers: usize,
    pub(super) riders: bool,
    pub(super) saving: bool,
}

impl Ai {
    pub(super) fn study(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        standing: Standing,
    ) {
        let Standing {
            count,
            soldiers,
            riders,
            saving,
        } = standing;
        let civ = turn.world.civilisation();
        let rows = civ.map_or_else(
            || {
                self.table
                    .get_or_insert_with(rules::technologies)
                    .as_slice()
            },
            |c| c.technologies(),
        );
        let army = turn.world.my_units(None);
        let line_count = |line| {
            army.iter()
                .filter(|u| u.is_military() && rules::unit_profile(u.kind()).line == line)
                .count()
        };
        let counter_studies = [
            (Tech::Pikeman, UnitKind::Spearman),
            (Tech::Halberdier, UnitKind::Spearman),
            (Tech::EliteSkirmisher, UnitKind::Skirmisher),
        ];
        let upgrades: Vec<Tech> = if riders && eco.age() >= Age::Castle {
            RIDERS.into_iter().chain(BOWS).collect()
        } else {
            BOWS.into_iter().collect()
        };
        let ranked = upgrades
            .into_iter()
            .filter(|_| soldiers >= 5)
            .chain(
                counter_studies
                    .into_iter()
                    .filter(|(_, line)| line_count(*line) >= 5)
                    .map(|(tech, _)| tech),
            )
            .chain(ECONOMY.into_iter().filter(|_| count >= 17 && !saving))
            .chain(
                [Tech::CappedRam, Tech::SiegeRam]
                    .into_iter()
                    .filter(|_| soldiers >= 18),
            );
        for tech in ranked {
            if eco.state.blocked_research & tech.bit() != 0
                || eco.has_researched(tech)
                || self.bad_techs.contains_key(&(tech as u8))
                || buildings
                    .iter()
                    .any(|b| b.state.queued_technologies().any(|t| t == tech))
            {
                continue;
            }
            let Some(row) = rows.iter().find(|r| r.tech == tech) else {
                continue;
            };
            if row.age > eco.age()
                || !civ.map_or_else(
                    || row.prerequisite.is_none_or(|p| eco.has_researched(p)),
                    |c| c.meets_technology_prerequisite(row, &turn.researched),
                )
            {
                continue;
            }
            if saving && !matches!(tech, Tech::Crossbowman | Tech::Cavalier | Tech::Arbalester) {
                continue;
            }
            let Some(place) = buildings.iter().find(|b| {
                b.kind() == row.building && b.complete() && b.state.production_queue.is_empty()
            }) else {
                continue;
            };
            let cost = turn.tech_cost(tech);
            if turn.pay(cost) {
                let order = Order::Research {
                    building: place.id(),
                    tech,
                };
                self.send(turn, order, Ask::Study(tech));
                break;
            }
            if eco.within_reach(cost)
                && matches!(
                    tech,
                    Tech::Crossbowman | Tech::Cavalier | Tech::Fletching | Tech::Arbalester
                )
            {
                turn.save(cost);
                break;
            }
        }
    }
}
