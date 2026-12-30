//! Research.
use super::super::{Ai, Ask, Turn};
use super::State;
use aoe_sdk::{Age, Building, Economy, EntityId, Order, Tech, rules};
use std::collections::BTreeSet;

/// Research in the order it is wanted: fewest Villagers, fewest soldiers, and whether its price is
/// put aside. The bow's own line first, then the swords who stand in front of it.
const STUDIES: [(Tech, usize, usize, bool); 42] = [
    (Tech::Fletching, 0, 4, true),
    (Tech::Crossbowman, 0, 6, true),
    (Tech::HorseCollar, 22, 0, false),
    (Tech::DoubleBitAxe, 20, 0, false),
    (Tech::ManAtArms, 34, 8, false),
    (Tech::LongSwordsman, 0, 12, true),
    (Tech::BodkinArrow, 0, 12, true),
    (Tech::Wheelbarrow, 34, 8, false),
    (Tech::GoldMining, 30, 0, false),
    (Tech::Arbalester, 0, 15, true),
    (Tech::TwoHandedSwordsman, 0, 15, true),
    (Tech::Pikeman, 40, 20, false),
    (Tech::ScaleMailArmor, 34, 16, false),
    (Tech::Forging, 34, 16, false),
    (Tech::PaddedArcherArmor, 30, 16, false),
    (Tech::BowSaw, 40, 6, false),
    (Tech::HeavyPlow, 45, 10, false),
    (Tech::Champion, 0, 30, true),
    (Tech::Bracer, 0, 25, true),
    (Tech::ChainMailArmor, 45, 24, false),
    (Tech::IronCasting, 45, 24, false),
    (Tech::Squires, 45, 24, false),
    (Tech::HandCart, 60, 10, false),
    (Tech::GoldShaftMining, 50, 20, false),
    (Tech::CappedRam, 0, 30, false),
    (Tech::PlateMailArmor, 0, 40, true),
    (Tech::BlastFurnace, 0, 40, true),
    (Tech::LeatherArcherArmor, 50, 36, false),
    (Tech::Arson, 60, 40, false),
    (Tech::Gambesons, 60, 40, false),
    (Tech::Ballistics, 60, 40, false),
    (Tech::TwoManSaw, 80, 20, false),
    (Tech::CropRotation, 70, 20, false),
    (Tech::Halberdier, 70, 50, false),
    (Tech::EliteSkirmisher, 60, 40, false),
    (Tech::Chemistry, 80, 60, false),
    (Tech::RingArcherArmor, 80, 60, false),
    (Tech::SiegeRam, 90, 60, false),
    (Tech::Conscription, 100, 60, false),
    (Tech::Masonry, 130, 90, false),
    (Tech::Guilds, 130, 90, false),
    (Tech::Hoardings, 160, 130, false),
];

impl Ai {
    pub(super) fn study(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        state: &State,
    ) {
        if eco.age() == Age::Dark {
            return;
        }
        let table = rules::technologies();
        let mut used: BTreeSet<EntityId> = BTreeSet::new();
        let mut held = false;
        // Eight studies for four Archers once ate the gold of two hundred swords.
        let bows = turn
            .world
            .my_units(None)
            .iter()
            .filter(|u| u.is_military())
            .map(|u| self.profile(u.kind()))
            .filter(|p| p.ranged && !p.siege && !p.naval)
            .count();
        for (tech, villagers, army, hold) in STUDIES {
            let for_bows = matches!(
                tech,
                Tech::Crossbowman
                    | Tech::BodkinArrow
                    | Tech::Arbalester
                    | Tech::Bracer
                    | Tech::PaddedArcherArmor
                    | Tech::LeatherArcherArmor
                    | Tech::RingArcherArmor
                    | Tech::Ballistics
                    | Tech::Chemistry
                    | Tech::EliteSkirmisher
            );
            if state.count < villagers
                || (for_bows && (bows < 6 || bows * 6 < state.soldiers))
                || state.soldiers < army
                || eco.has_researched(tech)
                || self.bad_techs.contains_key(&(tech as u8))
                || buildings
                    .iter()
                    .any(|b| b.state.queued_technologies().any(|t| t == tech))
                || self.lacks(turn, tech)
            {
                continue;
            }
            let Some(row) = table.iter().find(|r| r.tech == tech) else {
                continue;
            };
            if row.age > eco.age() || row.prerequisite.is_some_and(|p| !eco.has_researched(p)) {
                continue;
            }
            let Some(place) = buildings
                .iter()
                .filter(|b| b.kind() == row.building && b.complete() && !used.contains(&b.id()))
                .min_by_key(|b| b.state.production_queue.len())
            else {
                continue;
            };
            if place.state.production_queue.len() > 2 {
                continue;
            }
            let cost = turn.tech_cost(tech);
            if turn.pay(cost) {
                used.insert(place.id());
                let order = Order::Research {
                    building: place.id(),
                    tech,
                };
                self.send(turn, order, Ask::Study(tech));
            } else if hold && !held && !state.raided && eco.within_reach(cost) {
                // One price at a time, or two arms' upgrades leave nothing for the men.
                held = true;
                turn.save(cost);
            }
        }
    }

    fn lacks(&self, turn: &Turn<'_>, tech: Tech) -> bool {
        turn.world
            .civilisation()
            .is_some_and(|c| !c.technologies().iter().any(|row| row.tech == tech))
    }
}
