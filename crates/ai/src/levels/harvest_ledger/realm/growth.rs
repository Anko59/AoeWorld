use super::super::{Ai, Ask, Turn};
use aoe_sdk::{
    Age, Building, BuildingKind as B, Economy, EntityId, Order, Tech, TradeResource, UnitKind as U,
    rules,
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const FEUDAL_AT: usize = 18;
pub(super) const CASTLE_AT: usize = 26;

/// Research in the order it is wanted: fewest Villagers, fewest soldiers, only for Knights.
pub(super) const STUDIES: [(Tech, usize, usize, bool); 39] = [
    (Tech::HorseCollar, 22, 0, false),
    (Tech::DoubleBitAxe, 19, 0, false),
    (Tech::Fletching, 0, 5, false),
    (Tech::Wheelbarrow, 32, 4, false),
    (Tech::Crossbowman, 0, 6, false),
    (Tech::GoldMining, 30, 0, false),
    (Tech::BodkinArrow, 0, 10, false),
    (Tech::BowSaw, 40, 6, false),
    (Tech::HeavyPlow, 45, 8, false),
    (Tech::PaddedArcherArmor, 25, 14, false),
    (Tech::Bloodlines, 60, 20, true),
    (Tech::Arbalester, 0, 15, false),
    (Tech::LeatherArcherArmor, 40, 20, false),
    (Tech::Bracer, 0, 20, false),
    (Tech::HandCart, 60, 14, false),
    (Tech::GoldShaftMining, 50, 20, false),
    (Tech::CappedRam, 0, 20, false),
    (Tech::LightCavalry, 50, 20, true),
    (Tech::Forging, 0, 25, true),
    (Tech::ScaleBardingArmor, 0, 25, true),
    (Tech::Husbandry, 0, 30, true),
    (Tech::IronCasting, 0, 35, true),
    (Tech::ChainBardingArmor, 0, 35, true),
    (Tech::Cavalier, 0, 30, true),
    (Tech::RingArcherArmor, 30, 30, false),
    (Tech::EliteSkirmisher, 60, 30, false),
    (Tech::TwoManSaw, 80, 20, false),
    (Tech::CropRotation, 70, 20, false),
    (Tech::SiegeRam, 60, 40, false),
    (Tech::Pikeman, 40, 20, false),
    (Tech::Halberdier, 70, 40, false),
    (Tech::PlateBardingArmor, 0, 50, true),
    (Tech::BlastFurnace, 0, 50, true),
    (Tech::Paladin, 0, 70, true),
    (Tech::Chemistry, 60, 40, false),
    (Tech::Ballistics, 50, 30, false),
    (Tech::Hussar, 90, 50, true),
    (Tech::ManAtArms, 60, 40, false),
    (Tech::LongSwordsman, 75, 40, false),
];

impl Ai {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::levels::harvest_ledger) fn trade(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        saving: bool,
        farmless: bool,
        towns: usize,
        forting: bool,
    ) {
        let Some(market) = buildings
            .iter()
            .find(|b| b.kind() == B::Market && b.complete())
        else {
            return;
        };
        if !self.due("market", turn.now, turn.hz) {
            return;
        }
        let s = eco.stockpile();
        let prices = eco.market_prices();
        let castle = matches!(eco.age(), Age::Castle | Age::Imperial);
        let building = market.id();
        let buy = |resource| Some(Order::MarketBuy { building, resource });
        let sell = |resource| Some(Order::MarketSell { building, resource });
        let cost = |price: u32| price * 4 / 3 + 5;
        let (wood, food, stone) = (
            cost(u32::from(prices.wood)),
            cost(u32::from(prices.food)),
            cost(u32::from(prices.stone)),
        );
        let debt = self
            .start
            .owed
            .is_some_and(|(kind, _)| s.wood < turn.building_cost(kind).wood);
        let reserve = if saving { 200 } else { 60 };
        let keep = if forting {
            800
        } else if towns < 3 {
            200
        } else {
            100
        };
        let hungry = s.food < if saving { 805 } else { 180 };
        let order = if debt && s.gold >= wood + reserve {
            buy(TradeResource::Wood)
        } else if debt && s.gold < 400 && s.food > if saving { 900 } else { 450 } {
            sell(TradeResource::Food)
        } else if s.stone >= keep + 100 && prices.stone > 40 {
            sell(TradeResource::Stone)
        } else if s.wood > 900 && prices.wood > 30 {
            sell(TradeResource::Wood)
        } else if s.wood < 150
            && s.gold >= wood + reserve + 60
            && (wood < 300 || s.gold > 900 || s.wood < 60)
        {
            buy(TradeResource::Wood)
        } else if hungry
            && s.gold >= food + if farmless { 60 } else { reserve + 100 }
            && (food < 350 || s.gold > 900 || s.food < 60)
            || (s.gold > 1500 && s.food < 700)
        {
            buy(TradeResource::Food)
        } else if forting && s.stone < 650 && s.gold > 900 && stone < 380 {
            buy(TradeResource::Stone)
        } else if !saving
            && prices.food > 25
            && ((s.food > 1800 && s.gold < 1200)
                || (s.food > 900 && (s.gold < 250 || s.wood < 150)))
        {
            sell(TradeResource::Food)
        } else {
            None
        };
        if let Some(order) = order {
            self.send(turn, order, Ask::Other("trade"));
        }
        // Mountains of food and wood beside no gold: any price is a good price.
        if castle && s.gold < 1500 {
            let lots = |have: u32, keep: u32| (have.saturating_sub(keep) / 400).min(4);
            let food_lots = if saving { 0 } else { lots(s.food, 2200) };
            for (resource, n) in [
                (TradeResource::Food, food_lots),
                (TradeResource::Wood, lots(s.wood, 1300)),
            ] {
                for _ in 0..n {
                    let order = Order::MarketSell { building, resource };
                    self.send(turn, order, Ask::Other("trade"));
                }
            }
        }
        // A people without fields eats from the Market: one lot a second fed nobody, and sixty
        // hungry soldiers beside 1,600 wood strike like thirty.
        if farmless && castle && s.food < 600 {
            let fed = (s.gold.saturating_sub(120) / food.max(1)).min(4);
            for _ in 0..fed {
                let order = Order::MarketBuy {
                    building,
                    resource: TradeResource::Food,
                };
                self.send(turn, order, Ask::Other("trade"));
            }
            if s.gold < 700 {
                for _ in 0..(s.wood.saturating_sub(400) / 200).min(3) {
                    let order = Order::MarketSell {
                        building,
                        resource: TradeResource::Wood,
                    };
                    self.send(turn, order, Ask::Other("trade"));
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::levels::harvest_ledger) fn train(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        soldiers: usize,
        count: usize,
        raided: bool,
        lance: bool,
    ) {
        let world = turn.world;
        let known: Vec<Tech> = eco.researched().collect();
        let castle = matches!(eco.age(), Age::Castle | Age::Imperial);
        // A town of twenty Stables asks the same twenty times.
        let mut offers: BTreeMap<B, Vec<U>> = BTreeMap::new();
        let mut pick = |building: B, line: U| {
            let options = offers
                .entry(building)
                .or_insert_with(|| match world.civilisation() {
                    Some(c) => c.training_options(building, eco.age(), &known),
                    None => rules::training_options(building, eco.age(), &known),
                });
            let found = options
                .iter()
                .find(|k| rules::unit_profile(**k).line == line);
            // Some civilisations break walls with something else than rams.
            let other = || {
                options.iter().find(|k| {
                    let p = rules::unit_profile(**k);
                    line == U::BatteringRam && building == B::SiegeWorkshop && p.range <= 2
                })
            };
            found.or_else(other).copied()
        };
        let mut lines: BTreeMap<u16, usize> = BTreeMap::new();
        let mut rams = 0;
        for u in world.my_units(None).iter().filter(|u| u.is_military()) {
            let p = self.profile(u.kind());
            *lines.entry(p.line as u16).or_insert(0) += 1;
            rams += usize::from(p.siege);
        }
        let of_line = |line: U| lines.get(&(line as u16)).copied().unwrap_or(0);
        let (foe_riders, foe_bows, _) = self.foes_seen();
        let spears = of_line(U::Spearman);
        let swords = of_line(U::Militia);
        let skirms = of_line(U::Skirmisher);
        let light = of_line(U::Scout);
        let knight = if lance {
            pick(B::Stable, U::Knight)
        } else {
            None
        };
        // Before the first upgrade he is a Scout, whom no army counts.
        let hussar = pick(B::Stable, U::Scout).filter(|k| *k != U::Scout && castle);
        let spears_wanted = if castle {
            foe_riders.min(soldiers * 2 / 5 + 5)
        } else {
            // The first guard needs no gold and no Range.
            let gate = if soldiers < 4 { 4 } else { 0 };
            (foe_riders + usize::from(foe_riders > 0) * 2).max(gate)
        }
        .min(120);
        let menace = self.start.under_threat(turn.now, turn.hz);
        let limit = match eco.age() {
            Age::Dark => 4,
            Age::Feudal if raided || menace => 14 + count,
            Age::Feudal => 10 + count / 2,
            // No ceiling beside full stores.
            _ if turn.bank.food > 1500 && turn.bank.wood > 1500 => 900,
            _ => (20 + count * 5 / 2).min(600),
        };
        // Food and wood without gold: pikes behind the Skirmishers, a mass that costs no gold.
        let pikes = castle
            && turn.bank.gold < 90
            && turn.bank.food > 700
            && turn.bank.wood > 500
            && spears * 3 < soldiers;
        let crowded = soldiers >= limit || (eco.state.food_upkeep_shortage && soldiers > 30);
        let rams_wanted = match soldiers {
            0..=49 => 4,
            50..=99 => 7,
            _ => 12,
        };
        let mut makers: Vec<&Building> = buildings.iter().filter(|b| b.complete()).collect();
        makers.sort_by_key(|b| {
            let rank = match b.kind() {
                B::Barracks if foe_riders >= 2 && spears < spears_wanted => 0,
                B::SiegeWorkshop => 0,
                B::Stable => 1,
                B::ArcheryRange => 2,
                _ => 3,
            };
            (rank, b.state.production_queue.len(), b.id())
        });
        for b in makers {
            let queue = b.state.production_queue.len();
            let deep = match b.kind() {
                B::Stable if turn.bank.food > 1500 => 4,
                _ if turn.bank.gold > 1500 && turn.bank.wood > 600 => 4,
                _ => 2,
            };
            let kind = match b.kind() {
                B::SiegeWorkshop if rams < rams_wanted && queue == 0 && soldiers >= 8 => {
                    pick(B::SiegeWorkshop, U::BatteringRam)
                }
                _ if queue >= deep => None,
                B::Stable if !crowded => {
                    if turn.bank.gold > 74 && turn.bank.food > 100 && knight.is_some() {
                        knight
                    } else if turn.bank.food > 260
                        && (light < soldiers / 2 + 6 || turn.bank.food > 700)
                    {
                        // Light riders cost food alone, and food is what a grown town has too much of.
                        hussar
                    } else {
                        None
                    }
                }
                B::ArcheryRange if !crowded => {
                    // Beside Stables the last gold is the next Knight's, not an Archer's.
                    let broke = turn.bank.gold < if knight.is_some() { 120 } else { 45 };
                    let share = if menace && foe_bows > foe_riders {
                        2
                    } else {
                        4
                    };
                    if (skirms < foe_bows.min(soldiers / share + 2) || broke)
                        && turn.bank.food > 100
                        && turn.bank.wood > 60
                    {
                        pick(B::ArcheryRange, U::Skirmisher)
                    } else {
                        pick(B::ArcheryRange, U::Archer)
                            .or_else(|| pick(B::ArcheryRange, U::Skirmisher))
                    }
                }
                B::Barracks if eco.age() == Age::Dark => {
                    if raided && soldiers < 4 {
                        pick(B::Barracks, U::Militia)
                    } else {
                        None
                    }
                }
                B::Barracks if (queue == 0 && !crowded) || spears < spears_wanted => {
                    if spears < spears_wanted || pikes {
                        pick(B::Barracks, U::Spearman)
                    } else if (raided && soldiers < 10)
                        || (knight.is_none()
                            && swords < soldiers / 6
                            && turn.bank.food > 400
                            && count >= 45)
                    {
                        pick(B::Barracks, U::Militia)
                    } else {
                        None
                    }
                }
                _ => None,
            };
            let Some(kind) = kind else { continue };
            let price = turn.unit_cost(kind);
            // A second unit in the queue only when money lies about.
            if queue > 0
                && (turn.bank.gold < 250 && price.gold > 0
                    || turn.bank.food < 400 && price.food > 0)
            {
                continue;
            }
            if turn.pay(price) {
                let order = Order::Train {
                    building: b.id(),
                    kind,
                };
                self.send(turn, order, Ask::Other("soldier"));
            } else if b.kind() == B::SiegeWorkshop {
                turn.save(price);
            }
        }
    }

    pub(in crate::levels::harvest_ledger) fn study(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        count: usize,
        soldiers: usize,
        lance: bool,
    ) {
        if eco.age() == Age::Dark {
            return;
        }
        let mut used: BTreeSet<EntityId> = BTreeSet::new();
        for (tech, villagers, army, mounted) in STUDIES {
            if count < villagers
                || soldiers < army
                || (mounted && !lance)
                || eco.has_researched(tech)
                || self.bad_techs.contains_key(&(tech as u8))
                || buildings
                    .iter()
                    .any(|b| b.state.queued_technologies().any(|t| t == tech))
                || self.lacks(turn, tech)
            {
                continue;
            }
            let Some(row) = rules::technology(tech) else {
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
            if place.state.production_queue.len() > 1 {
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
            } else if eco.within_reach(cost)
                && matches!(
                    tech,
                    Tech::Crossbowman | Tech::BodkinArrow | Tech::Arbalester
                )
            {
                turn.save(cost);
            }
        }
    }

    pub(in crate::levels::harvest_ledger) fn lacks(&self, turn: &Turn<'_>, tech: Tech) -> bool {
        turn.world
            .civilisation()
            .is_some_and(|c| !c.technologies().iter().any(|row| row.tech == tech))
    }
}
