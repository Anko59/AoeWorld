//! The straight road to the Castle Age. Until then the town buys nothing but Villagers, the few
//! buildings the ages ask for and fields; soldiers only against somebody who really comes.
mod needs;
mod rest;
mod support;

use super::{Ai, Ask, Census, Turn, dangerous, near, table};
use aoe_sdk::{Age, BuildingKind as B, Economy, EntityId, Order, Tech, UnitKind as U};
use std::collections::BTreeSet;

const FEUDAL_AT: usize = 19;
const CASTLE_AT: usize = 25;

type Busy = BTreeSet<EntityId>;

/// What the Steward's weights depend on in the boom.
struct Stance {
    advancing: bool,
    saving: bool,
    count: usize,
    market: bool,
}

/// What the last part of a boom decision takes over from the first.
struct Leftover {
    saving: bool,
    armed: bool,
    to_castle: bool,
}

impl Ai {
    /// Runs the realm in the Dark and the Feudal Age of an ordinary start.
    pub(in crate::levels::wind_behind_the_swords) fn run_boom(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        census: Census<'_>,
        busy: &mut Busy,
    ) {
        let Census {
            home,
            count,
            soldiers,
            buildings,
            ..
        } = census;
        let world = turn.world;
        let clock = world.seconds();
        let stock = eco.stockpile();
        let dark = eco.age() == Age::Dark;
        let studying = |tech: Tech| {
            buildings
                .iter()
                .any(|b| b.state.queued_technologies().any(|t| t == tech))
        };
        let done = |kind: B| {
            buildings
                .iter()
                .filter(|b| b.kind() == kind && b.complete())
                .count()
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
        #[allow(clippy::if_same_then_else)] // each case has its own reason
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
        let market = done(B::Market) > 0;
        let stance = Stance {
            advancing: to_feudal || to_castle,
            saving,
            count,
            market,
        };
        self.boom_steward(turn, eco, buildings, stance);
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

        self.boom_needs(turn, eco, census, to_feudal, to_castle, busy);
        let left = Leftover {
            saving,
            armed,
            to_castle,
        };
        self.boom_rest(turn, eco, census, left, busy);
    }
}
