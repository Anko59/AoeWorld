//! Research in the order of the study list.
use super::super::{Ai, Ask, Turn, table};
use super::STUDIES;
use aoe_sdk::{Age, Building, Economy, EntityId, Order, Tech};
use std::collections::BTreeSet;

impl Ai {
    pub(super) fn study(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        count: usize,
        soldiers: usize,
    ) {
        if eco.age() == Age::Dark {
            return;
        }
        // A price is put aside only when a minute of harvest brings it, and two at most.
        let (stock, flow) = (eco.stockpile(), eco.state.recent_deliveries);
        let mut held = 0;
        let mut used: BTreeSet<EntityId> = BTreeSet::new();
        // Riders in sight: the pike comes before all other steel, and its price is put aside.
        let cavalry = self.foes_seen().0 >= 8;
        let pikes = [
            (Tech::Pikeman, 0, 10, true),
            (Tech::Halberdier, 0, 30, true),
        ];
        let first = pikes.into_iter().filter(|_| cavalry);
        let mut met: BTreeSet<u8> = BTreeSet::new();
        for (tech, villagers, army, hold) in first.chain(STUDIES) {
            if !met.insert(tech as u8)
                || count < villagers
                || soldiers < army
                || eco.has_researched(tech)
                || self.bad_techs.contains_key(&(tech as u8))
                || buildings
                    .iter()
                    .any(|b| b.state.queued_technologies().any(|t| t == tech))
                || self.lacks(turn, tech)
            {
                continue;
            }
            let Some(row) = table().iter().find(|r| r.tech == tech) else {
                continue;
            };
            if row.age > eco.age() || row.prerequisite.is_some_and(|p| !eco.has_researched(p)) {
                continue;
            }
            let Some(place) = buildings
                .iter()
                .filter(|b| b.kind() == row.building && b.complete() && !used.contains(&b.id()))
                .min_by_key(|b| (b.state.production_queue.len(), b.id()))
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
            } else if hold
                && held < 2
                && u64::from(cost.food) <= u64::from(stock.food) + flow[0]
                && u64::from(cost.gold) <= u64::from(stock.gold) + flow[2]
                && u64::from(cost.wood) <= u64::from(stock.wood) + flow[1]
            {
                held += 1;
                turn.save(cost);
            }
        }
    }

    pub(in crate::levels::iron_castle_tide) fn lacks(&self, turn: &Turn<'_>, tech: Tech) -> bool {
        turn.world
            .civilisation()
            .is_some_and(|c| !c.technologies().iter().any(|row| row.tech == tech))
    }
}
