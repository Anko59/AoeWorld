//! The boom's camps, its Steward and its Market.
use super::super::land::approach;
use super::super::{Ai, Ask, Census, Turn, Works, around, near};
use super::{Busy, Stance};
use aoe_sdk::{
    Age, Building, BuildingKind as B, Economy, Order, ResourceKind as R, TileCoord, TradeResource,
    distance_squared,
};
use std::collections::BTreeMap;

impl Ai {
    /// The nearest trees without a camp of ours: walking between forests far apart starves a town.
    pub(super) fn near_grove(
        &self,
        turn: &Turn<'_>,
        home: TileCoord,
        buildings: &[Building],
    ) -> Option<TileCoord> {
        let mut cells: BTreeMap<(i32, i32), (u32, TileCoord)> = BTreeMap::new();
        for n in turn.world.resources_in(Some(R::Wood), around(home, 48)) {
            if self.bad_nodes.contains_key(&n.id)
                || buildings
                    .iter()
                    .any(|b| b.kind() == B::LumberCamp && near(b.center(), n.tile, 7))
            {
                continue;
            }
            let cell = cells
                .entry((n.tile.x / 6, n.tile.y / 6))
                .or_insert((0, n.tile));
            cell.0 += u32::from(n.remaining);
            if distance_squared(n.tile, home) < distance_squared(cell.1, home) {
                cell.1 = n.tile;
            }
        }
        let mut spots: Vec<(i64, TileCoord)> = cells
            .into_values()
            .filter(|(left, at)| {
                *left >= 300 && !self.known.values().any(|k| near(k.center(), *at, 20))
            })
            .map(|(left, at)| {
                (
                    distance_squared(at, home) - i64::from(left.min(1500)) / 6,
                    at,
                )
            })
            .collect();
        spots.sort_unstable();
        spots
            .into_iter()
            .take(16)
            .map(|(_, at)| at)
            .find(|at| approach(turn, home, *at))
    }

    /// Restart mining at a fresh patch near home before the old one is dug out.
    pub(super) fn near_camps(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        census: Census<'_>,
        [_, ore]: [usize; 2],
        busy: &mut Busy,
    ) {
        let Census {
            home,
            villagers,
            buildings,
            ..
        } = census;
        if eco.age() == Age::Dark
            || eco.stockpile().gold >= 340
            || ore >= villagers.len() * 3
            || turn.bank.wood < 100
            || buildings
                .iter()
                .filter(|b| b.kind() == B::MiningCamp)
                .count()
                >= 3
            || buildings
                .iter()
                .any(|b| b.kind() == B::MiningCamp && !b.complete())
        {
            return;
        }
        let mut nodes = turn.world.resources_in(Some(R::Gold), around(home, 60));
        nodes.retain(|n| {
            !buildings.iter().any(|b| {
                matches!(b.kind(), B::MiningCamp | B::TownCenter) && near(b.center(), n.tile, 8)
            }) && !self.known.values().any(|k| near(k.center(), n.tile, 20))
        });
        nodes.sort_by_key(|n| (distance_squared(n.tile, home), n.id));
        let at = nodes
            .iter()
            .step_by(3)
            .take(12)
            .map(|n| n.tile)
            .find(|at| approach(turn, home, *at));
        if let Some(at) = at {
            self.build(
                turn,
                Works {
                    kind: B::MiningCamp,
                    at,
                    radius: 5,
                    hands: 4,
                },
                villagers,
                busy,
            );
        }
    }

    /// What the Steward sends his Villagers to.
    pub(super) fn boom_steward(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        stance: Stance,
    ) {
        let Stance {
            advancing,
            saving,
            count,
            market,
        } = stance;
        let s = eco.stockpile();
        let flow = eco.state.recent_deliveries;
        let dark = eco.age() == Age::Dark;
        let wood_short = s.wood < 175 && flow[1] < 110 && (!dark || count >= 12);
        let dry_gold = s.gold < 250 && flow[2] < (count as u64 * 3).clamp(70, 260);
        let dry_food = s.food < 235 && flow[0] < (count as u64 * 8).max(140);
        let weights: [u8; 4] = if dark {
            if advancing {
                [38, 48, 14, 0]
            } else if saving {
                [74, 26, 0, 0]
            } else if turn.world.seconds() >= 180 && s.food < 100 && flow[0] < 30 {
                [28, 72, 0, 0]
            } else {
                [60, 40, 0, 0]
            }
        } else if !market && wood_short {
            [30, 55, 15, 0]
        } else if dry_food && s.gold > 300 {
            [63, 26, 11, 0]
        } else if dry_gold && !wood_short {
            [43, 26, 31, 0]
        } else if wood_short {
            [39, 43, 18, 0]
        } else if saving {
            [57, 27, 16, 0]
        } else {
            [49, 35, 16, 0]
        };
        if !self.due("steward", turn.now, 4 * turn.hz) {
            return;
        }
        for seat in buildings
            .iter()
            .filter(|b| b.kind() == B::TownCenter)
            .flat_map(|t| t.garrison())
        {
            if let Some(report) = seat.steward
                && (report.weights != weights || report.training || report.cap != 100)
            {
                let order = Order::StewardSettings {
                    unit: seat.id,
                    weights,
                    cap: 100,
                    training: false,
                };
                self.send(turn, order, Ask::Other("steward"));
            }
        }
    }

    /// The Market of a town that saves for the Castle Age: whatever lies idle becomes the price.
    pub(super) fn boom_trade(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        saving: bool,
    ) {
        let Some(market) = buildings
            .iter()
            .find(|b| b.kind() == B::Market && b.complete())
        else {
            return;
        };
        if !self.due("market", turn.now, 3 * turn.hz) {
            return;
        }
        let s = eco.stockpile();
        let flow = eco.state.recent_deliveries;
        let prices = eco.market_prices();
        let building = market.id();
        let price = |base: u16| u32::from(base) * 130 / 100;
        let castle_ready = saving && s.food >= 750 && s.gold >= 190;
        let food_goal = if saving { 800 } else { 350 };
        let scarce_food = flow[0] < 130 || s.food < 110;
        let order = if s.wood < 130 && s.gold >= price(prices.wood) + 210 && !castle_ready {
            turn.bank.gold = turn.bank.gold.saturating_sub(price(prices.wood));
            Order::MarketBuy {
                building,
                resource: TradeResource::Wood,
            }
        } else if s.food < food_goal
            && scarce_food
            && !castle_ready
            && s.gold >= price(prices.food) + 210
        {
            turn.bank.gold = turn.bank.gold.saturating_sub(price(prices.food));
            Order::MarketBuy {
                building,
                resource: TradeResource::Food,
            }
        } else if s.wood
            > (if s.gold < 120 && flow[2] < 60 {
                275
            } else {
                750
            })
            && s.gold < 900
            && prices.wood >= 20
        {
            turn.bank.wood = turn.bank.wood.saturating_sub(100);
            Order::MarketSell {
                building,
                resource: TradeResource::Wood,
            }
        } else if s.stone >= 200 && s.gold < 410 && s.wood < 160 {
            // The other hundred is the second Town Center's.
            turn.bank.stone = turn.bank.stone.saturating_sub(100);
            Order::MarketSell {
                building,
                resource: TradeResource::Stone,
            }
        } else if (s.food > 1500 || (s.food > 900 && flow[0] > 420))
            && s.gold < 200
            && prices.food > 30
        {
            turn.bank.food = turn.bank.food.saturating_sub(100);
            Order::MarketSell {
                building,
                resource: TradeResource::Food,
            }
        } else {
            return;
        };
        self.send(turn, order, Ask::Other("trade"));
    }
}
