//! The next age, and what the town cannot live without.
use super::super::{Ai, Ask, Plot, Turn};
use super::{CASTLE_AT, Day, FEUDAL_AT};
use aoe_sdk::{
    Age, BuildingKind as B, Economy, EntityId, Order, ResourceKind, Tech, TradeResource, Unit,
    UnitTask,
};
use std::collections::BTreeSet;

impl Ai {
    /// The age to go for now, if any.
    pub(super) fn next_age(&self, day: &Day<'_>) -> Option<Tech> {
        let (count, soldiers) = (day.town.count, day.town.soldiers);
        match day.age {
            Age::Dark if count >= FEUDAL_AT => Some(Tech::FeudalAge),
            Age::Feudal if count >= CASTLE_AT || (count >= 25 && day.stock.food >= 650) => {
                Some(Tech::CastleAge)
            }
            Age::Castle if count >= 80 && soldiers >= 36 => Some(Tech::ImperialAge),
            _ => None,
        }
        .filter(|t| day.ready(*t) && !day.studying(*t) && !self.bad_techs.contains_key(&(*t as u8)))
    }

    /// Whether the town saves for that age now.
    pub(super) fn saves(
        &mut self,
        turn: &Turn<'_>,
        eco: &Economy,
        day: &Day<'_>,
        next_age: Option<Tech>,
    ) -> bool {
        match next_age {
            None => false,
            // Far from its price a town that only saves stands at 18 Villagers for ten minutes.
            Some(Tech::FeudalAge) => {
                let price = turn.tech_cost(Tech::FeudalAge);
                turn.has(price)
                    || day.town.count >= FEUDAL_AT + 6
                    || self.land.save_for(price, eco, 2.0, turn.now, turn.hz)
            }
            Some(tech) => {
                let price = turn.tech_cost(tech);
                turn.has(price)
                    || (!day.raided && self.land.save_for(price, eco, 2.5, turn.now, turn.hz))
            }
        }
    }

    /// Foundations, a Town Center, a Market, food, wood and what is owed.
    pub(super) fn necessities(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        day: &Day<'_>,
        busy: &mut BTreeSet<EntityId>,
    ) {
        let world = turn.world;
        let (home, count) = (day.town.home, day.town.count);
        let (villagers, buildings) = (day.town.villagers, day.town.buildings);
        let (stock, fed, hewn) = (day.stock, day.fed, day.hewn);
        self.finish_foundations(turn, villagers, buildings, busy);
        if day.total(B::TownCenter) == 0 {
            let at = villagers.first().map_or(home, Unit::tile);
            let plot = Plot {
                kind: B::TownCenter,
                at,
                radius: 30,
                hands: 8,
            };
            self.build(turn, plot, villagers, busy);
        }
        // Gold lies about and there is no wood for fields, camps or Ranges: a Market turns the one
        // into the other, so its price is put aside before anything else is built. Where hardly a
        // tree stands it comes even before the Ranges.
        let treeless = self.land.timber < 1300 && world.seconds() > 240;
        if !day.dark()
            && day.total(B::Market) == 0
            && day.can(B::Market)
            && (treeless || (stock.gold > 450 && day.done(B::Barracks) > 0 && hewn < count * 3))
        {
            let plot = Plot {
                kind: B::Market,
                at: home,
                radius: 26,
                hands: 3,
            };
            self.build(turn, plot, villagers, busy);
        }
        // Nothing eaten for a minute: whoever walks after food he never reaches cuts wood
        // instead, and the wood becomes fields.
        if self.starving
            && fed == 0
            && world.seconds() > 170
            && self.due("rescue", turn.now, 30 * turn.hz)
        {
            let lost: Vec<&Unit> = villagers
                .iter()
                .filter(|v| {
                    v.state.task == UnitTask::Moving
                        && v.state.gathering == Some(ResourceKind::Food)
                        && v.state.hunt_target.is_none()
                })
                .collect();
            for v in lost {
                if let Some(tree) = world.nearest_resource(ResourceKind::Wood, v.tile()) {
                    busy.insert(v.id());
                    let order = Order::Gather {
                        unit: v.id(),
                        resource: tree.id,
                    };
                    self.send(turn, order, Ask::Node(tree.id));
                }
            }
        }
        if day.total(B::LumberCamp) == 0
            && let Some(tree) = world.nearest_resource(ResourceKind::Wood, home)
        {
            let hands = if count < 6 { 1 } else { 2 };
            let plot = Plot {
                kind: B::LumberCamp,
                at: tree.tile,
                radius: 6,
                hands,
            };
            self.build(turn, plot, villagers, busy);
        }
        self.wood_line(turn, eco, &day.town, busy);
        // The camp and the second town have their own places in this list.
        if let Some((kind @ (B::Market | B::Barracks), _)) = self.owed {
            let plot = Plot {
                kind,
                at: home,
                radius: 26,
                hands: 4,
            };
            self.build(turn, plot, villagers, busy);
        }
    }

    /// Towns before fields, schools and most soldiers. In one game we were in the Castle Age at
    /// minute 24 and had the second town at 43, the rival at 31 and 32: it had twice our
    /// Villagers and soldiers at minute 50 and won.
    pub(super) fn second_town(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        day: &Day<'_>,
        busy: &mut BTreeSet<EntityId>,
    ) {
        let (home, count, soldiers) = (day.town.home, day.town.count, day.town.soldiers);
        let (villagers, buildings) = (day.town.villagers, day.town.buildings);
        let towns = day.total(B::TownCenter);
        let town_goal = match count {
            0..=44 => 2,
            45..=69 => 3,
            70..=119 => 4,
            _ => 5,
        };
        if day.castle()
            && towns > 0
            && towns < town_goal
            && towns == day.done(B::TownCenter)
            && self.trek.is_none()
            && !day.raided
            && soldiers >= if towns >= 3 { count / 5 } else { 5 }
        {
            let price = turn.building_cost(B::TownCenter);
            if day.stock.stone >= price.stone {
                let at = self.expansion(turn, home, buildings);
                let plot = Plot {
                    kind: B::TownCenter,
                    at,
                    radius: 16,
                    hands: 7,
                };
                self.build(turn, plot, villagers, busy);
            } else if let Some(market) = buildings
                .iter()
                .find(|b| b.kind() == B::Market && b.complete())
            {
                // The Market takes about a third more than the quote.
                let gold = u32::from(eco.market_prices().stone) * 4 / 3 + 5;
                if turn.bank.gold >= gold && self.due("stone", turn.now, 2 * turn.hz) {
                    let order = Order::MarketBuy {
                        building: market.id(),
                        resource: TradeResource::Stone,
                    };
                    self.send(turn, order, Ask::Other);
                }
                turn.bank.gold = turn.bank.gold.saturating_sub(gold);
            }
        }
    }

    /// The Castle Age asks for a second kind of Feudal building. Where wood is scarce, Houses
    /// and fields ate its price for ten minutes while sixty Villagers waited.
    pub(super) fn feudal_second(
        &mut self,
        turn: &mut Turn<'_>,
        day: &Day<'_>,
        busy: &mut BTreeSet<EntityId>,
    ) {
        if day.age == Age::Feudal
            && day.town.count >= CASTLE_AT - 5
            && !day.raided
            && day.done(B::ArcheryRange) > 0
            && day.total(B::Market) + day.total(B::Blacksmith) == 0
        {
            let kind = if day.stock.gold > 450 && day.can(B::Market) {
                B::Market
            } else {
                B::Blacksmith
            };
            let plot = Plot {
                kind,
                at: day.town.home,
                radius: 26,
                hands: 3,
            };
            self.build(turn, plot, day.town.villagers, busy);
        }
    }
}
