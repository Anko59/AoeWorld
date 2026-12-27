//! The one thing the town owes itself.
use super::super::{Ai, Ask, Census, Turn, Works, near};
use super::Footing;
use aoe_sdk::{Age, BuildingKind as B, Economy, EntityId, Order, Tech, TradeResource};
use std::collections::BTreeSet;

impl Ai {
    /// Fields up to the floor of this stage, then the one thing the town owes itself. Returns
    /// whether the fields still come first.
    pub(super) fn owed_next(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        census: Census<'_>,
        footing: &Footing,
        busy: &mut BTreeSet<EntityId>,
    ) -> bool {
        let Census {
            home,
            count,
            soldiers,
            villagers,
            buildings,
        } = census;
        let &Footing {
            saving,
            emergency,
            threat,
            defend,
            ..
        } = footing;
        let world = turn.world;
        let stock = eco.stockpile();
        let logs = eco.state.recent_deliveries[1] as usize;
        let age = eco.age();
        let dark = age == Age::Dark;
        let castle = matches!(age, Age::Castle | Age::Imperial);
        let farmless = !world
            .civilisation()
            .is_none_or(|c| c.building_available(B::Farm));
        let ageing = census.studying(Tech::FeudalAge) || census.studying(Tech::CastleAge);
        let total = |kind: B| census.total(kind);
        let done = |kind: B| census.done(kind);
        let can = |kind: B| {
            world
                .civilisation()
                .is_none_or(|c| c.building_available(kind))
        };
        let towns = total(B::TownCenter);

        // --- Fields up to the floor of this stage.
        let farms = total(B::Farm);
        let barracks = total(B::Barracks);
        let ranges = total(B::ArcheryRange);
        self.farm_goal = if farmless {
            0
        } else {
            self.farms_wanted(turn, home, count, age, saving || ageing)
        };
        #[allow(clippy::if_same_then_else)] // two stages with the same floor
        let floor = if self.tight {
            2
        } else if dark {
            if self.lean { 5 } else { 3 }
        } else if barracks == 0 {
            2
        } else if total(B::Blacksmith) == 0 {
            6
        } else if total(B::Market) == 0 {
            9
        } else if !castle {
            18
        } else {
            // Fields for a new town, but never so many that no plank is left for a Barracks.
            (18 + 9 * towns.saturating_sub(1)).min(12 + 8 * barracks)
        };
        let sowing = farms < self.farm_goal.min(floor);
        if sowing {
            self.field(turn, home, villagers, buildings, busy);
        }

        // --- The one thing the town owes itself.
        let stranded = dark && count >= 14 && !census.ready(Tech::FeudalAge);
        let feudal = !dark || census.studying(Tech::FeudalAge) || stranded;
        let gold = self
            .near_gold(turn, home)
            .filter(|g| near(g.tile, home, 45));
        // Little timber, or gold beside no wood: the Market turns the one into the other.
        let barter = farmless || self.start.wood < 1500 || (stock.gold > 500 && logs < count * 3);
        let town_goal = match count {
            0..=27 => 1,
            28..=44 => 2,
            45..=74 => 3,
            75..=129 => 4,
            _ => 5,
        };
        let price = turn.building_cost(B::TownCenter);
        // The second town stands before the army does, the next ones behind a guard that grows.
        // (Twenty men and one for every two Villagers kept an older realm on one Town Center for a
        // quarter of an hour after the Castle Age.)
        let watch = match towns {
            0 | 1 => 0,
            2 => 12,
            3 => 24,
            _ => 40,
        };
        let settle = castle
            && towns > 0
            && towns < town_goal.max(2)
            && towns == done(B::TownCenter)
            && soldiers >= watch
            && !(emergency && threat && towns > 1);
        let short = castle && barracks < (count / 13).min(11);
        let settled = towns >= town_goal.min(3);
        let open = |kind: B| {
            can(kind)
                && self
                    .no_site
                    .get(&kind)
                    .is_none_or(|until| *until <= turn.now)
        };
        // A people without a Smith or a Market needs another Feudal building for the Castle Age.
        let spare_school = !dark && !castle && !(can(B::Blacksmith) && can(B::Market));
        let ladder: Vec<(B, bool)> = [
            (
                B::Market,
                !dark && barter && total(B::Market) == 0 && done(B::Mill) > 0,
            ),
            // With gold in reach but no trees the mine pays for every later plank.
            (
                B::MiningCamp,
                self.dry && total(B::MiningCamp) == 0 && gold.is_some(),
            ),
            (
                B::Barracks,
                feudal && barracks == 0 && (!self.tight || stranded),
            ),
            (
                B::MiningCamp,
                feudal && total(B::MiningCamp) == 0 && gold.is_some() && !self.tight,
            ),
            (B::Blacksmith, !dark && total(B::Blacksmith) == 0),
            (
                B::Market,
                !dark && total(B::Market) == 0 && done(B::Mill) > 0,
            ),
            (B::ArcheryRange, spare_school && ranges == 0),
            (B::Stable, spare_school && total(B::Stable) == 0),
            (
                B::TownCenter,
                settle && towns < 2 && barracks > 0 && stock.stone >= price.stone,
            ),
            (B::Barracks, !dark && barracks < 2),
            (B::Barracks, castle && barracks < 3),
            // The wing behind the swords: its first men also shoot from under the roofs.
            (B::ArcheryRange, castle && count >= 52 && ranges == 0),
            (B::Stable, castle && count >= 60 && total(B::Stable) == 0),
            (
                B::SiegeWorkshop,
                settled && castle && count >= 45 && total(B::SiegeWorkshop) == 0,
            ),
            // The Imperial Age asks for it: behind five Barracks it came at minute 49, and the age
            // that could have been paid at 40 at 53.
            (
                B::University,
                castle && count >= 56 && total(B::University) + done(B::Castle) == 0,
            ),
            (B::TownCenter, settle && stock.stone >= price.stone),
            (B::Barracks, short),
        ]
        .into_iter()
        .map(|(kind, missing)| (kind, missing && open(kind)))
        .collect();
        // Four men at the gate come before any debt.
        if !dark && !defend && soldiers < 4 && done(B::Barracks) > 0 {
            self.train(turn, eco, buildings, soldiers, count, emergency);
        }
        if sowing && stock.wood < 60 {
            self.start.owed = None;
        } else if let Some(kind) = self.start.owe(&ladder, turn.now, turn.hz) {
            let (at, reach, hands) = match kind {
                B::MiningCamp => (gold.map_or(home, |g| g.tile), 5, 3),
                B::TownCenter => (self.homestead(turn, home, buildings), 14, 7),
                B::Barracks => (self.gate(home), 20, 3),
                _ => (home, 24, 4),
            };
            self.build(
                turn,
                Works {
                    kind,
                    at,
                    radius: reach,
                    hands,
                },
                villagers,
                busy,
            );
        }
        if settle
            && stock.stone < price.stone
            && let Some(market) = buildings
                .iter()
                .find(|b| b.kind() == B::Market && b.complete())
        {
            // The Market takes about a third more than the quote.
            let gold = u32::from(eco.market_prices().stone) * 4 / 3 + 5;
            if turn.bank.gold >= gold && self.due("stone", turn.now, turn.hz) {
                let order = Order::MarketBuy {
                    building: market.id(),
                    resource: TradeResource::Stone,
                };
                self.send(turn, order, Ask::Other("stone"));
            }
            turn.bank.gold = turn.bank.gold.saturating_sub(gold);
        }
        sowing
    }
}
