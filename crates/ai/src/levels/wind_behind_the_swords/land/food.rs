//! Food from the sea, the rescue of the starving, and wild food against fields.
use super::super::{Ai, Ask, Turn, Works, around};
use super::Busy;
use aoe_sdk::{
    Age, Building, BuildingKind as B, Order, ResourceKind as R, TileCoord, Unit, UnitKind as U,
    UnitTask, distance_squared,
};

impl Ai {
    /// A coast with little to eat on land: a Dock and boats feed the town.
    pub fn coast(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        fed: usize,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut Busy,
    ) {
        let world = turn.world;
        let has = |kind: B| buildings.iter().any(|b| b.kind() == kind);
        if world.seconds() > 2400 || !has(B::House) {
            return;
        }
        let (land, sea) = self.wild_food(turn, home);
        if sea < 300 || (land >= 700 && !self.starving) {
            return;
        }
        if !has(B::Dock) {
            if !has(B::Mill) && !self.starving || (fed > villagers.len() * 10 && !self.lean) {
                return;
            }
            let fish = world
                .resources_in(Some(R::Food), around(home, 32))
                .into_iter()
                .filter(|n| world.known_water(n.tile))
                .min_by_key(|n| (distance_squared(n.tile, home), n.id));
            if let Some(fish) = fish {
                self.build(
                    turn,
                    Works {
                        kind: B::Dock,
                        at: fish.tile,
                        radius: 9,
                        hands: 3,
                    },
                    villagers,
                    busy,
                );
            }
            return;
        }
        let boats = world.my_units(Some(U::FishingShip)).len();
        let fleet = if self.woodless || !has(B::Barracks) {
            3
        } else {
            6
        };
        for dock in buildings.iter().filter(|b| b.kind() == B::Dock && b.idle()) {
            if boats < fleet {
                let cost = turn.unit_cost(U::FishingShip);
                if turn.pay(cost) {
                    let order = Order::Train {
                        building: dock.id(),
                        kind: U::FishingShip,
                    };
                    self.send(turn, order, Ask::Other("boat"));
                } else if boats < 3 {
                    turn.save(cost);
                }
            }
        }
    }

    /// Nothing eaten for a minute: whoever walks after food he never reaches cuts wood instead.
    pub fn rescue(&mut self, turn: &mut Turn<'_>, villagers: &[Unit], busy: &mut Busy) {
        if !self.due("rescue", turn.now, 30 * turn.hz) {
            return;
        }
        for v in villagers.iter().filter(|v| {
            v.state.task == UnitTask::Moving
                && v.state.gathering == Some(R::Food)
                && v.state.hunt_target.is_none()
        }) {
            let mut trees = turn.world.resources_in(Some(R::Wood), around(v.tile(), 14));
            trees.retain(|n| !self.bad_nodes.contains_key(&n.id));
            if let Some(tree) = trees
                .iter()
                .min_by_key(|n| (distance_squared(n.tile, v.tile()), n.id))
            {
                busy.insert(v.id());
                let order = Order::Gather {
                    unit: v.id(),
                    resource: tree.id,
                };
                self.send(turn, order, Ask::Node(tree.id));
            }
        }
    }
    /// How many fields: the hands that food needs, less those whom reachable wild food feeds.
    pub fn farms_wanted(
        &mut self,
        turn: &Turn<'_>,
        home: TileCoord,
        count: usize,
        age: Age,
        saving: bool,
    ) -> usize {
        if self.starving {
            return (count * 2 / 3).max(2);
        }
        if (count < 12 && !(self.lean && count >= 8)) || turn.bank.food > 6000 {
            return 0;
        }
        let (wild, _) = self.wild_food(turn, home);
        let fed = (wild / if self.lean { 350 } else { 90 }).min(14) as usize;
        // Swordsmen eat: five parts of food to two of gold.
        let share = match age {
            Age::Dark => 50,
            Age::Feudal if turn.bank.food > 700 && !saving => 40,
            Age::Feudal => 52,
            _ if turn.bank.food > 3000 => 34,
            _ => 56,
        };
        (count * share / 100)
            .saturating_sub(fed)
            .max(if self.lean { 5 } else { 0 })
    }
}
