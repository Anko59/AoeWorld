//! The realm: Stewards, Town Centers, ages, buildings, research, training, shelter, hunting.
//! Fields come up to a floor for each stage, then the one owed building, then everything else.
mod crews;
mod fields;
mod growth;
mod hands;
mod safety;

use super::{Ai, Ask, Turn, around, dangerous, near};
use aoe_sdk::{
    Age, BuildingKind as B, Economy, EntityId, Order, ResourceKind as R, Tech, Unit, UnitKind as U,
    distance_squared, rules,
};
use fields::gold_room;
use growth::*;
use std::collections::BTreeSet;

impl Ai {
    pub(in crate::levels::harvest_ledger) fn run_realm(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
    ) {
        let world = turn.world;
        let Some(home) = self.home else { return };
        let buildings = world.my_buildings(None);
        let villagers = world.my_units(Some(U::Villager));
        let hidden = buildings
            .iter()
            .flat_map(|b| b.garrison())
            .filter(|g| g.kind == U::Villager)
            .count();
        let count = villagers.len() + hidden;
        let rider = world
            .civilisation()
            .map_or(U::Scout, |c| c.starting_scout());
        let soldiers = world
            .my_units(None)
            .iter()
            .filter(|u| u.is_military() && u.kind() != rider)
            .count();
        let studying = |tech: Tech| {
            buildings
                .iter()
                .any(|b| b.state.queued_technologies().any(|t| t == tech))
        };
        let age = eco.age();
        let dark = age == Age::Dark;
        let castle = matches!(age, Age::Castle | Age::Imperial);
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
        let stock = eco.stockpile();
        let farmless = !can(B::Farm);
        let riders = *self.riders.get_or_insert_with(|| {
            can(B::Stable)
                && world.civilisation().is_none_or(|c| {
                    c.training_options(B::Stable, Age::Castle, &[])
                        .iter()
                        .any(|k| rules::unit_profile(*k).line == U::Knight)
                })
        });
        let lance = riders && castle && (count >= 62 || stock.food > 1100);
        let mut busy: BTreeSet<EntityId> = BTreeSet::new();

        // --- The pulse: what really arrived in the last minute.
        let [fed, logs, ore] = [0, 1, 2].map(|i| eco.state.recent_deliveries[i] as usize);
        let clock = world.seconds();
        self.starving = clock > 170 && stock.food < 120 && fed < 8 + count;
        self.lean = clock > 150 && stock.food < 150 && fed < count * 14;
        self.woodless = count >= 14 && clock > 480 && stock.wood < 130 && logs * 2 < count * 3;
        // A hungry army strikes at half speed and nobody new is trained.
        turn.bank.food = turn
            .bank
            .food
            .saturating_sub((soldiers as u32 * 2).min(200));

        let ageing = studying(Tech::FeudalAge) || studying(Tech::CastleAge);
        self.survey(turn, home, count, ageing);
        self.shelter(turn, home, &buildings);
        self.refuge(turn, home, &villagers, &buildings, &mut busy);
        self.wildlife_guard(turn, &villagers, &mut busy);
        if !dark {
            self.towers(turn, home, stock.stone, &villagers, &buildings, &mut busy);
        }

        // --- The next age, saved for only when it is near.
        let ready = |tech: Tech| {
            rules::technology(tech).is_some_and(|row| {
                row.building_kinds.iter().filter(|k| done(**k) > 0).count() >= row.building_count
            })
        };
        let next_age = match age {
            Age::Dark if count >= FEUDAL_AT || (self.boxed && stock.food >= 550) => {
                Some((Tech::FeudalAge, 2.5))
            }
            Age::Feudal if count >= CASTLE_AT || (count >= 20 && stock.food >= 650) => {
                Some((Tech::CastleAge, if count >= 40 { 3.5 } else { 2.2 }))
            }
            Age::Castle if count >= 75 && soldiers >= 30 => Some((Tech::ImperialAge, 3.5)),
            _ => None,
        }
        .filter(|(t, _)| ready(*t) && !studying(*t) && !self.bad_techs.contains_key(&(*t as u8)));
        let saving = next_age.is_some_and(|(tech, reach)| {
            let price = turn.tech_cost(tech);
            self.start.save_for(price, eco, reach, turn.now, turn.hz)
        });
        // A rich town with a small army is a gift to its neighbours.
        let bare = castle && count >= 60 && soldiers * 5 < count * 2 && soldiers < 140;
        let foe_riders = self.foes_seen().0;
        if self.due("slots", turn.now, 10 * turn.hz) {
            self.gold_room = gold_room(turn, home, &buildings);
        }
        self.stewards(turn, eco, &buildings, saving, count, soldiers, lance, bare);

        let emergency =
            self.home_hit > 0 && turn.now < self.home_hit + 25 * turn.hz && soldiers < 24;
        let alarm = world
            .visible_enemies()
            .iter()
            .filter(|e| dangerous(world, e) && near(e.tile(), home, 36))
            .take(24)
            .count();
        // An army bigger than ours was seen: soldiers before everything that can wait.
        let threat = self.foe_strength(None) > 0.9 * soldiers as f64 && soldiers < 40;
        let defend = !dark && (emergency || soldiers < alarm.min(20));
        if defend {
            self.train(turn, eco, &buildings, soldiers, count, true, lance);
        }

        // --- Villagers without a pause.
        let queued: usize = buildings
            .iter()
            .map(|b| b.state.queued_units().filter(|k| *k == U::Villager).count())
            .sum();
        let cap = match age {
            Age::Dark => FEUDAL_AT + 6,
            Age::Feudal => 60,
            _ => 230,
        };
        let mut aged = false;
        for (at, town) in buildings
            .iter()
            .filter(|b| b.kind() == B::TownCenter && b.complete())
            .enumerate()
        {
            let queue = town.state.production_queue.len();
            if dark
                && (10..FEUDAL_AT).contains(&count)
                && queue <= 1
                && !eco.has_researched(Tech::Loom)
                && !studying(Tech::Loom)
                && !self.bad_techs.contains_key(&(Tech::Loom as u8))
                && !self.lacks(turn, Tech::Loom)
                && turn.bank.food >= 100
                && turn.pay(turn.tech_cost(Tech::Loom))
            {
                let order = Order::Research {
                    building: town.id(),
                    tech: Tech::Loom,
                };
                self.send(turn, order, Ask::Study(Tech::Loom));
                continue;
            }
            if saving
                && !aged
                && let Some((tech, _)) = next_age
            {
                aged = true;
                let cost = turn.tech_cost(tech);
                if queue == 0 && turn.pay(cost) {
                    let order = Order::Research {
                        building: town.id(),
                        tech,
                    };
                    self.send(turn, order, Ask::Study(tech));
                    continue;
                }
                turn.save(cost);
                if turn.bank.food < 50 || queue > 0 {
                    continue;
                }
            }
            if bare && at > 0 {
                continue;
            }
            if queue < 1 + usize::from(turn.bank.food > 200)
                && count + queued < cap
                && turn.pay(turn.unit_cost(U::Villager))
            {
                let order = Order::Train {
                    building: town.id(),
                    kind: U::Villager,
                };
                self.send(turn, order, Ask::Other("villager"));
            }
        }

        // --- What the town cannot live without.
        self.finish_foundations(turn, &villagers, &buildings, &mut busy);
        let towns = total(B::TownCenter);
        if towns == 0 {
            let at = villagers.first().map_or(home, Unit::tile);
            self.build(turn, B::TownCenter, at, 30, 8, &villagers, &mut busy);
        }
        self.coast(turn, home, fed, &villagers, &buildings, &mut busy);
        if self.starving && fed == 0 {
            self.rescue(turn, &villagers, &mut busy);
        }
        self.break_out(turn, eco, &villagers, &buildings, &mut busy);
        if total(B::LumberCamp) == 0
            && let Some(tree) = world.nearest_resource(R::Wood, home)
        {
            let hands = if count < 6 { 1 } else { 2 };
            self.build(
                turn,
                B::LumberCamp,
                tree.tile,
                6,
                hands,
                &villagers,
                &mut busy,
            );
        }
        // Before the Houses: they ate each plank for ten minutes while one camp stood in stumps.
        if done(B::Mill) > 0 || !dark {
            self.wood_line(
                turn, logs, home, count, stock.wood, &villagers, &buildings, &mut busy,
            );
        }
        let open_house = buildings
            .iter()
            .filter(|b| b.kind() == B::House && !b.complete())
            .count();
        let full = eco.free_population() == 0 && open_house == 0;
        if full {
            self.build(turn, B::House, home, 20, 2, &villagers, &mut busy);
        }
        if !full || clock < 200 || stock.wood < 40 || count > 60 {
            self.boxed_since = turn.now;
        }
        self.boxed = turn.now > self.boxed_since + 45 * turn.hz;
        if self.boxed {
            self.open_up(turn, home, &villagers, &buildings, &mut busy);
        }
        // A Mill whose foundation nobody can walk to is none: the next one stands by the town.
        let again = done(B::Mill) == 0
            && self.starving
            && total(B::Mill) < 4
            && self.due("mill again", turn.now, 45 * turn.hz);
        if ((count >= 8 || (count >= 6 && stock.food < 60)) && total(B::Mill) == 0) || again {
            let at = world
                .resources_in(Some(R::Food), around(home, 16))
                .into_iter()
                .filter(|n| !self.starving && !world.known_water(n.tile))
                .min_by_key(|n| (distance_squared(n.tile, home), n.id))
                .map_or(home, |n| n.tile);
            self.build(turn, B::Mill, at, 8, 1, &villagers, &mut busy);
        }
        // --- Fields up to the floor of this stage.
        let farms = total(B::Farm);
        let ranges = total(B::ArcheryRange);
        self.farm_goal = if farmless {
            0
        } else {
            self.farms_wanted(turn, home, count, age, saving || ageing)
        };
        let floor = if dark {
            if self.lean { 5 } else { 3 }
        } else if total(B::Barracks) == 0 {
            2
        } else if ranges == 0 {
            4
        } else if total(B::Market) == 0 {
            6
        } else if !castle {
            if total(B::Blacksmith) == 0 { 8 } else { 14 }
        } else {
            // Fields for a new town, but never so many that no plank is left for a Range.
            (14 + 8 * towns.saturating_sub(1)).min(10 + 6 * (ranges + total(B::Stable)))
        };
        let sowing = farms < self.farm_goal.min(floor);
        if sowing {
            self.field(turn, home, &villagers, &buildings, &mut busy);
        }

        // --- The one thing the town owes itself.
        let stranded = dark && count >= 14 && !ready(Tech::FeudalAge);
        let feudal = !dark || studying(Tech::FeudalAge) || stranded;
        let gold = world
            .nearest_resource(R::Gold, home)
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
        let settle = castle
            && towns > 0
            && towns < town_goal
            && towns == done(B::TownCenter)
            && soldiers >= if towns >= 3 { count / 5 } else { 5 }
            && !(emergency && threat);
        // What arms the town and opens the Imperial Age (two Castle Age buildings) is owed too:
        // a town without timber had 145 Villagers, three Ranges and no way to the next age.
        let schools = ranges + total(B::Stable);
        let short = castle && schools < (count / 16).min(9);
        let settled = towns >= town_goal.min(3);
        let open = |kind: B| {
            can(kind)
                && self
                    .no_site
                    .get(&kind)
                    .is_none_or(|until| *until <= turn.now)
        };
        let ladder: Vec<(B, bool)> = [
            (
                B::Market,
                !dark && barter && total(B::Market) == 0 && done(B::Mill) > 0,
            ),
            (B::Barracks, feudal && total(B::Barracks) == 0),
            (
                B::MiningCamp,
                feudal && total(B::MiningCamp) == 0 && gold.is_some(),
            ),
            (
                B::ArcheryRange,
                !dark && done(B::Barracks) > 0 && ranges == 0,
            ),
            (
                B::Market,
                !dark && total(B::Market) == 0 && done(B::Mill) > 0,
            ),
            // Pikes are the only answer to a hundred Knights that needs no gold.
            (
                B::Barracks,
                castle && foe_riders >= 10 && total(B::Barracks) < 2 + foe_riders / 20,
            ),
            (
                B::Stable,
                settled && short && lance && total(B::Stable) == 0,
            ),
            (
                B::SiegeWorkshop,
                settled && castle && count >= 60 && total(B::SiegeWorkshop) == 0,
            ),
            (B::ArcheryRange, settled && short && ranges < 3),
            (
                B::University,
                castle && !lance && count >= 80 && total(B::University) == 0,
            ),
            (B::TownCenter, settle && stock.stone >= price.stone),
            (B::Stable, short && lance),
            (B::ArcheryRange, short && !lance),
            (
                B::Blacksmith,
                !dark && total(B::Blacksmith) == 0 && ranges > 0,
            ),
            (
                B::ArcheryRange,
                !dark && done(B::Barracks) > 0 && ranges == 1,
            ),
        ]
        .into_iter()
        .map(|(kind, missing)| (kind, missing && open(kind)))
        .collect();
        // Four men at the gate come before any debt: the ladder used to eat their wood, and the
        // town stood without one soldier until minute 27.
        if !dark && !defend && soldiers < 4 && done(B::Barracks) > 0 {
            self.train(turn, eco, &buildings, soldiers, count, emergency, lance);
        }
        if sowing && stock.wood < 60 {
            self.start.owed = None;
        } else if let Some(kind) = self.start.owe(&ladder, turn.now, turn.hz) {
            let (at, reach, hands) = match kind {
                B::MiningCamp => (gold.map_or(home, |g| g.tile), 5, 3),
                B::TownCenter => (self.homestead(turn, home, &buildings), 14, 7),
                B::Barracks => (home, 20, 3),
                _ => (home, 24, 4),
            };
            self.build(turn, kind, at, reach, hands, &villagers, &mut busy);
        }
        if settle
            && stock.stone < price.stone
            && let Some(market) = buildings
                .iter()
                .find(|b| b.kind() == B::Market && b.complete())
        {
            self.buy_stone(turn, eco, market.id());
        }

        let makers =
            done(B::ArcheryRange) + done(B::Stable) + done(B::Barracks) + done(B::TownCenter);
        let margin = 2 + 2 * makers as u32;
        if eco.free_population() + 5 * (open_house as u32) < margin && open_house < 4 {
            self.build(turn, B::House, home, 20, 1, &villagers, &mut busy);
        }

        // --- The first guard.
        let early_guard = !dark && !defend && (soldiers < 8 || threat || bare);
        if early_guard {
            self.train(turn, eco, &buildings, soldiers, count, emergency, lance);
        }
        if soldiers >= 5 || count >= 24 {
            self.study(turn, eco, &buildings, count, soldiers, lance);
        }
        if castle && !emergency {
            self.gold_line(
                turn, stock.gold, ore, home, count, &villagers, &buildings, &mut busy,
            );
        }

        // --- Everything else: what, how many in all, how many builders.
        let mut plans: Vec<(B, usize, usize)> = Vec::new();
        if castle {
            let rich =
                stock.food > 1200 && (stock.gold > 1200 && stock.wood > 400 || stock.wood > 2000);
            let extra = if rich { 5 } else { 0 };
            let fat = if stock.food > 900 { 3 } else { 0 };
            plans.push((B::ArcheryRange, 3, 3));
            if soldiers >= 7 {
                plans.push((B::SiegeWorkshop, 1, 4));
            }
            if lance {
                plans.push((B::Stable, 2, 3));
            }
            let bows = if lance {
                (count / 18).clamp(3, 9)
            } else {
                (count / 11).clamp(3, 15)
            };
            plans.push((B::ArcheryRange, bows + extra, 2));
            if lance {
                plans.push((B::Stable, (count / 14).clamp(2, 11) + fat, 3));
            }
            if count >= 60 {
                plans.push((B::University, 1, 3));
                plans.push((B::Barracks, if rich { 5 } else { 2 }, 2));
            }
            if count >= 80 {
                plans.push((B::SiegeWorkshop, 2, 3));
                plans.push((B::Blacksmith, 2, 2));
            }
            self.forts(turn, home, count, &villagers, &buildings, &mut busy);
        } else if !dark && count >= 36 && stock.wood >= 260 {
            plans.push((B::ArcheryRange, 4, 2));
        }
        for (kind, wanted, hands) in plans {
            let blocked = self
                .no_site
                .get(&kind)
                .is_some_and(|until| *until > turn.now);
            if total(kind) >= wanted || !can(kind) || blocked {
                continue;
            }
            self.build(turn, kind, home, 30, hands, &villagers, &mut busy);
            break;
        }
        if !sowing && farms < self.farm_goal {
            self.field(turn, home, &villagers, &buildings, &mut busy);
        }

        self.trade(
            turn,
            eco,
            &buildings,
            saving,
            farmless,
            towns,
            castle && count >= 80,
        );
        // With the first guard on duty the gold for the Castle Age is not for more Archers, or its
        // price never comes near and nobody ever saves for it.
        let hold = age == Age::Feudal && next_age.is_some() && !emergency && stock.gold < 260;
        if !defend && !early_guard && !hold {
            self.train(turn, eco, &buildings, soldiers, count, emergency, lance);
        }
        if stock.food < 400 && !farmless {
            self.reap(turn, &villagers, &buildings, &mut busy);
        }
        self.crews(turn, eco, &villagers, &buildings, &mut busy);
        self.hands(turn, home, &villagers, &buildings, dark, &mut busy);
    }
}
