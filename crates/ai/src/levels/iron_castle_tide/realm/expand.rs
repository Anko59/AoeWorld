//! The building the town owes itself, the other buildings and the work for every hand.
use super::super::{Ai, Ask, Plot, Turn, Village, near, table};
use super::{Needs, Stage};
use aoe_sdk::{Age, BuildingKind as B, EntityId, Order, Tech, TradeResource};
use std::collections::BTreeSet;

impl Ai {
    /// The owed building, the first men, the other buildings, trade and work.
    pub(super) fn expand(
        &mut self,
        turn: &mut Turn<'_>,
        &Stage {
            eco,
            home,
            count,
            soldiers,
            villagers,
            buildings,
            logs,
            ore,
            saving,
            next_age_near,
            bare,
            emergency,
            threat,
            defend,
            steel,
            ..
        }: &Stage<'_>,
        sowing: bool,
        busy: &mut BTreeSet<EntityId>,
    ) {
        let world = turn.world;
        let age = eco.age();
        let dark = age == Age::Dark;
        let castle = matches!(age, Age::Castle | Age::Imperial);
        let stock = eco.stockpile();
        let studying = |tech: Tech| {
            buildings
                .iter()
                .any(|b| b.state.queued_technologies().any(|t| t == tech))
        };
        let total = |kind: B| buildings.iter().filter(|b| b.kind() == kind).count();
        let done = |kind: B| {
            buildings
                .iter()
                .filter(|b| b.kind() == kind && b.complete())
                .count()
        };
        let can = |kind: B| {
            world
                .civilisation()
                .is_none_or(|c| c.building_available(kind))
        };
        let farmless = !can(B::Farm);
        let ready = |tech: Tech| {
            table()
                .iter()
                .find(|row| row.tech == tech)
                .is_some_and(|row| {
                    row.building_kinds.iter().filter(|k| done(**k) > 0).count()
                        >= row.building_count
                })
        };
        let farms = total(B::Farm);
        let barracks = total(B::Barracks);
        let towns = total(B::TownCenter);
        let open_house = buildings
            .iter()
            .filter(|b| b.kind() == B::House && !b.complete())
            .count();

        // --- The one thing the town owes itself.
        let stranded = dark && count >= 14 && !ready(Tech::FeudalAge);
        let feudal = !dark || studying(Tech::FeudalAge) || stranded;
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
            (B::Stable, spare_school && total(B::Stable) == 0),
            (B::ArcheryRange, spare_school && total(B::ArcheryRange) == 0),
            (
                B::TownCenter,
                settle && towns < 2 && barracks > 0 && stock.stone >= price.stone,
            ),
            (B::Barracks, !dark && barracks < 2),
            (B::Barracks, castle && barracks < 3),
            (B::Stable, castle && count >= 60 && total(B::Stable) == 0),
            (
                B::SiegeWorkshop,
                settled && castle && count >= 45 && total(B::SiegeWorkshop) == 0,
            ),
            // The Imperial Age asks for it, so it comes before the further Barracks.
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
                Plot {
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

        let makers = done(B::Barracks) + done(B::SiegeWorkshop) + done(B::TownCenter);
        let margin = 3 + 2 * makers as u32;
        if eco.free_population() + 5 * (open_house as u32) < margin && open_house < 4 + barracks / 5
        {
            self.build(
                turn,
                Plot {
                    kind: B::House,
                    at: home,
                    radius: 20,
                    hands: 1,
                },
                villagers,
                busy,
            );
        }

        // --- The first men of the tide.
        let first =
            !dark && !defend && (soldiers < if count >= 24 { 12 } else { 8 } || threat || bare);
        if first {
            self.train(turn, eco, buildings, soldiers, count, emergency);
        }
        if !steel && (soldiers >= 3 || count >= 24) {
            self.study(turn, eco, buildings, count, soldiers);
        }
        if castle && !emergency {
            self.gold_line(
                turn,
                stock.gold,
                ore,
                &Village {
                    home,
                    count,
                    soldiers,
                    villagers,
                    buildings,
                },
                busy,
            );
        }

        // --- Everything else: what, how many in all, how many builders.
        let mut plans: Vec<(B, usize, usize)> = Vec::new();
        if castle {
            let rich = stock.food > 1200 && stock.wood > 400;
            let idle_schools = self.rests(buildings, B::Barracks);
            let schools = (count / 9).clamp(3, 24) + if rich { 6 } else { 0 };
            if soldiers >= 10 {
                plans.push((B::SiegeWorkshop, 1, 4));
            }
            if !idle_schools || barracks < 4 {
                plans.push((B::Barracks, schools, 3));
            }
            if count >= 90 {
                plans.push((B::Stable, 3, 3));
            }
            if count >= 80 {
                plans.push((B::SiegeWorkshop, 2, 3));
                plans.push((B::Blacksmith, 2, 2));
            }
            if count >= 43 && total(B::Castle) < towns && can(B::Castle) && stock.stone < 700 {
                self.quarry(turn, home, villagers, buildings, busy);
            }
            self.forts(turn, home, count, villagers, buildings, busy);
        } else if !dark && count >= 34 && stock.wood >= 260 {
            plans.push((B::Barracks, 4, 2));
        }
        for (kind, wanted, hands) in plans {
            let blocked = self
                .no_site
                .get(&kind)
                .is_some_and(|until| *until > turn.now);
            if total(kind) >= wanted || !can(kind) || blocked {
                continue;
            }
            let at = if kind == B::Barracks {
                self.gate(home)
            } else {
                home
            };
            self.build(
                turn,
                Plot {
                    kind,
                    at,
                    radius: 30,
                    hands,
                },
                villagers,
                busy,
            );
            break;
        }
        if castle {
            self.develop(turn, home, villagers, buildings, busy);
        }
        if !sowing && farms < self.farm_goal {
            self.field(turn, home, villagers, buildings, busy);
        }

        self.trade(
            turn,
            eco,
            buildings,
            Needs {
                saving,
                farmless,
                towns,
                forting: castle && count >= 80,
            },
        );
        // With the first men on duty the food for the Castle Age is not for more of them, or its
        // price never comes near and nobody ever saves for it.
        let hold = age == Age::Feudal
            && next_age_near
            && !emergency
            && stock.food < 900
            && soldiers * 2 >= count;
        if !defend && !first && !hold {
            self.train(turn, eco, buildings, soldiers, count, emergency);
        }
        if stock.food < 500 && !farmless {
            self.reap(turn, villagers, buildings, busy);
        }
        self.leash(turn, home, villagers, buildings, busy);
        self.crews(turn, eco, villagers, buildings, busy);
        self.hands(turn, home, villagers, buildings, dark, busy);
    }
}
