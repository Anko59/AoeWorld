//! Villagers without a pause, and a coast that can feed them.
use super::super::{Ai, Ask, Plot, Turn, Village, around};
use super::{FEUDAL_AT, State, crowd};
use aoe_sdk::{
    Age, Building, BuildingKind as B, Economy, EntityId, Order, ResourceKind, Tech, UnitKind as U,
    distance_squared,
};
use std::collections::BTreeSet;

impl Ai {
    /// Villagers without a pause: by hand until the Stewards take over in the Castle Age.
    pub(super) fn villagers(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        state: &State,
        next_age: Option<Tech>,
    ) {
        let stock = eco.stockpile();
        let dark = eco.age() == Age::Dark;
        let queued: usize = buildings
            .iter()
            .map(|b| b.state.queued_units().filter(|k| *k == U::Villager).count())
            .sum();
        let towns: Vec<&Building> = buildings
            .iter()
            .filter(|b| b.kind() == B::TownCenter && b.complete())
            .collect();
        let cap = match eco.age() {
            Age::Dark => FEUDAL_AT + 6,
            Age::Feudal => 64,
            _ => crowd(towns.len()),
        };
        let mut aged = false;
        // Near the roof the Steward puts up the next House, with the wood for what is owed.
        let orders: usize = buildings
            .iter()
            .map(|b| b.state.queued_units().count())
            .sum();
        let roofless = self.debt(turn, eco)
            && eco.population() as usize + orders + 4 > eco.population_cap() as usize;
        for (at, town) in towns.into_iter().enumerate() {
            let queue = town.state.production_queue.len();
            if let Some(tech) = next_age
                && !aged
                && state.saving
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
                // The wait for Feudal is just long enough to dress the Villagers.
                if dark
                    && queue == 0
                    && stock.food < 400
                    && !eco.has_researched(Tech::Loom)
                    && !self.bad_techs.contains_key(&(Tech::Loom as u8))
                    && turn.pay(turn.tech_cost(Tech::Loom))
                {
                    let order = Order::Research {
                        building: town.id(),
                        tech: Tech::Loom,
                    };
                    self.send(turn, order, Ask::Study(Tech::Loom));
                    turn.save(cost);
                    continue;
                }
                let paid = turn.has(cost);
                turn.save(cost);
                // While the price is far off a Villager pays for itself.
                if paid || turn.bank.food < 50 || queue > 0 {
                    continue;
                }
            }
            if roofless || state.bare && at > 0 {
                continue;
            }
            if queue < 1 + usize::from(turn.bank.food > 200)
                && state.count + queued < cap
                && turn.pay(turn.unit_cost(U::Villager))
            {
                let order = Order::Train {
                    building: town.id(),
                    kind: U::Villager,
                };
                self.send(turn, order, Ask::Other);
            }
        }
    }

    /// A coast with little to eat on land: a Dock and boats feed the town, as nothing else can.
    pub(super) fn coast(
        &mut self,
        turn: &mut Turn<'_>,
        &Village {
            home,
            villagers,
            buildings,
            ..
        }: &Village<'_>,
        state: &State,
        dark: bool,
        busy: &mut BTreeSet<EntityId>,
    ) {
        let world = turn.world;
        let (land_food, sea_food) = self.wild_food(turn, home);
        let coast = sea_food > 300 && land_food < 700;
        let houses = buildings.iter().any(|b| b.kind() == B::House);
        let docks: Vec<&Building> = buildings.iter().filter(|b| b.kind() == B::Dock).collect();
        if dark && coast && houses && docks.is_empty() {
            let fish = world
                .resources_in(Some(ResourceKind::Food), around(home, 28))
                .into_iter()
                .filter(|n| world.known_water(n.tile))
                .min_by_key(|n| (distance_squared(n.tile, home), n.id));
            if let Some(fish) = fish {
                let plot = Plot {
                    kind: B::Dock,
                    at: fish.tile,
                    radius: 9,
                    hands: 3,
                };
                self.build(turn, plot, villagers, busy);
            }
        }
        // The first Range is worth more than the fourth boat.
        let ranged = buildings.iter().any(|b| b.kind() == B::ArcheryRange);
        let most = if dark || ranged { 6 } else { 2 };
        if (coast || self.starving) && !state.raided {
            let boats = world.my_units(Some(U::FishingShip)).len();
            for dock in docks.iter().filter(|b| b.complete()) {
                if boats < most && dock.state.production_queue.is_empty() && sea_food > 0 {
                    let cost = turn.unit_cost(U::FishingShip);
                    if turn.pay(cost) {
                        let order = Order::Train {
                            building: dock.id(),
                            kind: U::FishingShip,
                        };
                        self.send(turn, order, Ask::Other);
                    } else if boats < 2 {
                        turn.save(cost);
                    }
                }
            }
        }
    }
}
