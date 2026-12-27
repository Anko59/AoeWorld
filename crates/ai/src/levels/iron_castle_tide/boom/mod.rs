//! The straight road to the Castle Age. Until then the town buys nothing but Villagers, the few
//! buildings the ages ask for and fields; soldiers only against somebody who really comes.
mod supply;

use super::{Ai, Ask, Plot, Turn, Village, around, dangerous, near, table};
use aoe_sdk::{
    Age, BuildingKind as B, Economy, EntityId, Order, ResourceKind as R, Tech, UnitKind as U,
    distance_squared,
};
use std::collections::BTreeSet;

const FEUDAL_AT: usize = 19;
const CASTLE_AT: usize = 25;

type Busy = BTreeSet<EntityId>;

/// What the Steward's weights depend on in the boom.
struct Outlook {
    advancing: bool,
    saving: bool,
    market: bool,
}

impl Ai {
    /// Runs the realm in the Dark and the Feudal Age of an ordinary start.
    pub(in crate::levels::iron_castle_tide) fn run_boom(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        village: &Village<'_>,
        busy: &mut Busy,
    ) {
        let world = turn.world;
        let &Village {
            home,
            count,
            soldiers,
            villagers,
            buildings,
        } = village;
        let clock = world.seconds();
        let stock = eco.stockpile();
        let [fed, logs, ore] = [0, 1, 2].map(|i| eco.state.recent_deliveries[i] as usize);
        let dark = eco.age() == Age::Dark;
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
        let ready = |tech: Tech| {
            table()
                .iter()
                .find(|row| row.tech == tech)
                .is_some_and(|row| {
                    row.building_kinds.iter().filter(|k| done(**k) > 0).count()
                        >= row.building_count
                })
        };
        let to_feudal = studying(Tech::FeudalAge);
        let to_castle = studying(Tech::CastleAge);

        // --- Who is at the gate, and how many men that asks for.
        let alarm = world
            .visible_enemies()
            .iter()
            .filter(|e| dangerous(world, e) && near(e.tile(), home, 40))
            .take(30)
            .count();
        let menace = self.start.under_threat(turn.now, turn.hz);
        let bleeding = self.worker_losses.len() >= 2;
        #[allow(clippy::if_same_then_else)]
        let screen = if dark {
            0
        } else if alarm > 1 || bleeding {
            (alarm + alarm / 3 + 3).min(24)
        } else if menace {
            6
        } else if alarm > 0 {
            // One man looking round is no raid: a dozen recruits are the price of the age.
            4
        } else if clock > 1500 {
            // Whoever is this late has neighbours with an army.
            8
        } else if clock > 1200 {
            4
        } else {
            0
        };
        let armed = soldiers >= screen;
        if !armed && (alarm > soldiers || bleeding) {
            self.train(turn, eco, buildings, soldiers, count, true);
        }

        // --- The next age: its whole price is put aside, but the town grows while it is far.
        let next_age = match eco.age() {
            Age::Dark if count >= FEUDAL_AT || (count >= 10 && stock.food >= 630) => {
                Some(Tech::FeudalAge)
            }
            Age::Feudal
                if (alarm <= soldiers + 2 || stock.food >= 950)
                    && (count >= CASTLE_AT || (count >= 18 && stock.food >= 700)) =>
            {
                Some(Tech::CastleAge)
            }
            _ => None,
        }
        .filter(|t| ready(*t) && !studying(*t) && !self.bad_techs.contains_key(&(*t as u8)));
        let saving = next_age.is_some();
        self.boom_steward(
            turn,
            eco,
            buildings,
            Outlook {
                advancing: to_feudal || to_castle,
                saving,
                market: done(B::Market) > 0,
            },
            count,
        );
        if !dark {
            self.boom_trade(turn, eco, buildings, saving);
        }

        // --- Villagers without a pause.
        let queued: usize = buildings
            .iter()
            .map(|b| b.state.queued_units().filter(|k| *k == U::Villager).count())
            .sum();
        let cap = if dark { FEUDAL_AT + 5 } else { 42 };
        let mut aged = false;
        for town in buildings
            .iter()
            .filter(|b| b.kind() == B::TownCenter && b.complete())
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
            if let Some(tech) = next_age
                && !aged
            {
                aged = true;
                let cost = turn.tech_cost(tech);
                if queue == 0 && turn.pay(cost) {
                    self.send(
                        turn,
                        Order::Research {
                            building: town.id(),
                            tech,
                        },
                        Ask::Study(tech),
                    );
                    continue;
                }
                // While the price is far off another Villager pays for himself.
                let far = stock.food * 2 < cost.food && count < CASTLE_AT + 8;
                if !far {
                    turn.save(cost);
                    continue;
                }
            }
            if queue < 1 + usize::from(turn.bank.food > 150 && !saving)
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
        self.finish_foundations(turn, villagers, buildings, busy);
        let open_house = buildings
            .iter()
            .filter(|b| b.kind() == B::House && !b.complete())
            .count();
        let full = eco.free_population() == 0 && open_house == 0;
        let makers = done(B::TownCenter) + usize::from(!dark) * done(B::Barracks).min(2);
        if eco.free_population() + 5 * (open_house as u32) < 2 + 2 * makers as u32 && open_house < 2
        {
            self.build(
                turn,
                Plot {
                    kind: B::House,
                    at: home,
                    radius: 20,
                    hands: if full { 2 } else { 1 },
                },
                villagers,
                busy,
            );
        }
        if !full || clock < 200 || stock.wood < 40 {
            self.boxed_since = turn.now;
        }
        self.boxed = turn.now > self.boxed_since + 45 * turn.hz;
        let weak_wood = logs < 70.max(count * 3) && stock.wood < 175;
        if total(B::LumberCamp) == 0 {
            if let Some(tree) = world.nearest_resource(R::Wood, home) {
                let hands = if count < 6 { 1 } else { 2 };
                self.build(
                    turn,
                    Plot {
                        kind: B::LumberCamp,
                        at: tree.tile,
                        radius: 6,
                        hands,
                    },
                    villagers,
                    busy,
                );
            }
        } else if weak_wood
            && count >= 14
            && done(B::Mill) > 0
            && total(B::LumberCamp) == done(B::LumberCamp)
            && total(B::LumberCamp) < 2 + count / 9
        {
            if self.due("near wood", turn.now, 20 * turn.hz) {
                self.grove = self.near_grove(turn, home, buildings);
            }
            if let Some(at) = self.grove
                && self.build(
                    turn,
                    Plot {
                        kind: B::LumberCamp,
                        at,
                        radius: 5,
                        hands: 3,
                    },
                    villagers,
                    busy,
                )
            {
                self.grove = None;
            }
        }
        if (count >= 8 || (count >= 6 && stock.food < 60)) && total(B::Mill) == 0 {
            let at = world
                .resources_in(Some(R::Food), around(home, 16))
                .into_iter()
                .filter(|n| !world.known_water(n.tile))
                .min_by_key(|n| (distance_squared(n.tile, home), n.id))
                .map_or(home, |n| n.tile);
            self.build(
                turn,
                Plot {
                    kind: B::Mill,
                    at,
                    radius: 8,
                    hands: 1,
                },
                villagers,
                busy,
            );
        }
        self.coast(turn, home, fed, villagers, buildings, busy);
        if self.starving && fed == 0 {
            self.rescue(turn, villagers, busy);
        }
        self.break_out(turn, eco, villagers, buildings, busy);

        // --- Fields that keep the Town Center busy come before the first school.
        let farms = total(B::Farm);
        let hungry = stock.food < 155 && fed < (count * 8).max(85);
        let established = done(B::Market) > 0 && done(B::Blacksmith) > 0;
        let seed = if dark || !established {
            count / 4
        } else {
            count * 2 / 5
        };
        if hungry && count >= 9 && done(B::Mill) > 0 && farms < seed && farms < done(B::Farm) + 2 {
            self.field(turn, home, villagers, buildings, busy);
        }

        // --- What the ages ask for.
        let stranded = dark && count >= 14 && !ready(Tech::FeudalAge);
        let market_first = !dark && weak_wood && stock.gold >= 250;
        if market_first && done(B::Mill) > 0 && total(B::Market) == 0 {
            self.build(
                turn,
                Plot {
                    kind: B::Market,
                    at: home,
                    radius: 24,
                    hands: 3,
                },
                villagers,
                busy,
            );
        }
        if to_feudal || !dark || stranded {
            if total(B::Barracks) == 0 {
                self.build(
                    turn,
                    Plot {
                        kind: B::Barracks,
                        at: self.gate(home),
                        radius: 22,
                        hands: 3,
                    },
                    villagers,
                    busy,
                );
            }
            if total(B::MiningCamp) == 0
                && let Some(gold) = self.near_gold(turn, home)
                && near(gold.tile, home, 45)
            {
                self.build(
                    turn,
                    Plot {
                        kind: B::MiningCamp,
                        at: gold.tile,
                        radius: 5,
                        hands: 2,
                    },
                    villagers,
                    busy,
                );
            }
        }
        if !dark {
            if can(B::Blacksmith) && total(B::Blacksmith) == 0 {
                self.build(
                    turn,
                    Plot {
                        kind: B::Blacksmith,
                        at: home,
                        radius: 24,
                        hands: 3,
                    },
                    villagers,
                    busy,
                );
            }
            if can(B::Market) && done(B::Mill) > 0 && total(B::Market) == 0 {
                self.build(
                    turn,
                    Plot {
                        kind: B::Market,
                        at: home,
                        radius: 24,
                        hands: 3,
                    },
                    villagers,
                    busy,
                );
            }
            // A people without a Smith or a Market needs another Feudal building.
            if !(can(B::Blacksmith) && can(B::Market)) {
                for kind in [B::Stable, B::ArcheryRange] {
                    if can(kind) && total(kind) == 0 && !ready(Tech::CastleAge) {
                        self.build(
                            turn,
                            Plot {
                                kind,
                                at: home,
                                radius: 24,
                                hands: 3,
                            },
                            villagers,
                            busy,
                        );
                        break;
                    }
                }
            }
        }

        // --- The Castle Age is paid: its Barracks and the timber of the second town.
        if to_castle {
            if total(B::Barracks) < 2 {
                self.build(
                    turn,
                    Plot {
                        kind: B::Barracks,
                        at: self.gate(home),
                        radius: 25,
                        hands: 3,
                    },
                    villagers,
                    busy,
                );
            }
            if soldiers >= 6 {
                turn.save(turn.building_cost(B::TownCenter));
            }
        }

        // --- Fields in step with the town.
        if done(B::Mill) > 0 && !dark {
            let berries: u32 = world
                .resources_in(Some(R::Food), around(home, 17))
                .iter()
                .filter(|n| !world.known_water(n.tile))
                .map(|n| u32::from(n.remaining))
                .sum();
            let share = if saving { 45 } else { 40 };
            let mut goal = (count * share / 100).saturating_sub((berries / 140) as usize);
            if stock.food > 600 && total(B::Market) == 0 {
                goal = 0;
            }
            self.farm_goal = goal;
            if farms < goal && farms < done(B::Farm) + 3 {
                self.field(turn, home, villagers, buildings, busy);
            }
        }
        if count >= 20 && self.due("new camps", turn.now, 24 * turn.hz) {
            self.near_camps(turn, eco, village, ore, busy);
        }

        if !dark && !saving && established {
            for tech in [
                Tech::DoubleBitAxe,
                Tech::HorseCollar,
                Tech::GoldMining,
                Tech::ManAtArms,
            ] {
                if tech == Tech::ManAtArms && soldiers < 4 {
                    continue;
                }
                if eco.has_researched(tech)
                    || studying(tech)
                    || self.lacks(turn, tech)
                    || self.bad_techs.contains_key(&(tech as u8))
                {
                    continue;
                }
                let Some(row) = table().iter().find(|r| r.tech == tech) else {
                    continue;
                };
                let place = buildings.iter().find(|b| {
                    b.kind() == row.building && b.complete() && b.state.production_queue.is_empty()
                });
                if let Some(place) = place
                    && turn.pay(turn.tech_cost(tech))
                {
                    self.send(
                        turn,
                        Order::Research {
                            building: place.id(),
                            tech,
                        },
                        Ask::Study(tech),
                    );
                    break;
                }
            }
        }
        // While the Town Center studies, the whole harvest becomes the first men of the tide.
        if !armed || (to_castle && soldiers < 30) {
            self.train(turn, eco, buildings, soldiers, count, !armed);
        }

        if stock.food < 400 {
            self.reap(turn, villagers, buildings, busy);
        }
        self.leash(turn, home, villagers, buildings, busy);
        self.crews(turn, eco, villagers, buildings, busy);
        self.hands(turn, home, villagers, buildings, dark, busy);
    }
}
