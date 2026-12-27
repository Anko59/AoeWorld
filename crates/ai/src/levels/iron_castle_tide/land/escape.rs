//! A stone crew, boats, and the ways out when nothing comes in or the town is boxed in.
use super::super::{Ai, Ask, Plot, Turn, around, near};
use super::{Busy, approach};
use aoe_sdk::{
    Building, BuildingKind as B, Economy, EntityId, Order, ResourceKind as R, TileCoord, Unit,
    UnitKind as U, UnitTask, distance_squared,
};

impl Ai {
    /// Give the first Castle its own crew: the Steward normally has no drop-off on stone.
    pub(in crate::levels::iron_castle_tide) fn quarry(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut Busy,
    ) {
        if !self.due("quarry", turn.now, 8 * turn.hz) {
            return;
        }
        let world = turn.world;
        let miners = villagers
            .iter()
            .filter(|v| v.state.gathering == Some(R::Stone))
            .count();
        let wanted = if villagers.len() < 65 { 4 } else { 7 };
        if miners >= wanted {
            return;
        }
        let depots: Vec<TileCoord> = buildings
            .iter()
            .filter(|b| matches!(b.kind(), B::TownCenter | B::MiningCamp))
            .map(Building::center)
            .collect();
        let mut nodes = world.resources_in(Some(R::Stone), around(home, 42));
        nodes.retain(|n| {
            !self.bad_nodes.contains_key(&n.id)
                && !self.known.values().any(|k| near(n.tile, k.center(), 16))
                && approach(turn, home, n.tile)
        });
        nodes.sort_by_key(|n| {
            let d = depots
                .iter()
                .map(|b| distance_squared(*b, n.tile))
                .min()
                .unwrap_or(1000);
            (d > 49, distance_squared(n.tile, home) + d * 2, n.id)
        });
        let Some(node) = nodes.first() else { return };
        if !depots.iter().any(|b| near(*b, node.tile, 7)) && turn.bank.wood >= 125 {
            self.build(
                turn,
                Plot {
                    kind: B::MiningCamp,
                    at: node.tile,
                    radius: 4,
                    hands: 3,
                },
                villagers,
                busy,
            );
            return;
        }
        let mut hands: Vec<&Unit> = villagers
            .iter()
            .filter(|v| {
                !busy.contains(&v.id())
                    && (v.idle() || v.state.gathering == Some(R::Wood))
                    && v.state.carried.is_none_or(|c| c.amount < 4)
                    && !matches!(v.state.task, UnitTask::Building | UnitTask::Seeding)
            })
            .collect();
        hands.sort_by_key(|v| (!v.idle(), distance_squared(v.tile(), node.tile), v.id()));
        for (i, v) in hands.into_iter().take((wanted - miners).min(2)).enumerate() {
            let n = &nodes[i % nodes.len()];
            busy.insert(v.id());
            self.send(
                turn,
                Order::Gather {
                    unit: v.id(),
                    resource: n.id,
                },
                Ask::Node(n.id),
            );
        }
    }

    /// A coast with little to eat on land: a Dock and boats feed the town.
    pub(in crate::levels::iron_castle_tide) fn coast(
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
                    Plot {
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
    pub(in crate::levels::iron_castle_tide) fn rescue(
        &mut self,
        turn: &mut Turn<'_>,
        villagers: &[Unit],
        busy: &mut Busy,
    ) {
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

    /// Nothing at all comes in for a minute: the town has built itself in. Away with foundations
    /// nobody reaches, then with a House, and every hand to another tree.
    pub(in crate::levels::iron_castle_tide) fn break_out(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut Busy,
    ) {
        let world = turn.world;
        let earned = eco
            .state
            .recent_deliveries
            .iter()
            .map(|d| *d as usize)
            .sum::<usize>();
        if world.seconds() < 200 || earned > 0 || villagers.is_empty() {
            self.barren_since = turn.now;
            return;
        }
        if turn.now < self.barren_since + 60 * turn.hz
            || !self.due("break out", turn.now, 40 * turn.hz)
        {
            return;
        }
        let from = villagers[0].tile();
        self.escapes += 1;
        let mut gone: Vec<EntityId> = buildings
            .iter()
            .filter(|b| !b.complete())
            .map(Building::id)
            .collect();
        if gone.is_empty() && self.escapes <= 5 {
            gone = buildings
                .iter()
                .filter(|b| b.kind() == B::House)
                .min_by_key(|b| (distance_squared(b.center(), from), b.id()))
                .map(|b| vec![b.id()])
                .unwrap_or_default();
        }
        if !gone.is_empty() {
            self.send(
                turn,
                Order::Delete { entities: gone },
                Ask::Other("make way"),
            );
        }
        for v in villagers {
            let mut trees = world.resources_in(Some(R::Wood), around(v.tile(), 12));
            trees.retain(|n| !self.bad_nodes.contains_key(&n.id));
            let tree = trees
                .iter()
                .min_by_key(|n| (distance_squared(n.tile, v.tile()), n.id));
            if let Some(tree) = tree {
                busy.insert(v.id());
                let order = Order::Gather {
                    unit: v.id(),
                    resource: tree.id,
                };
                self.send(turn, order, Ask::Node(tree.id));
                self.bad_nodes.insert(tree.id, turn.now + 90 * turn.hz);
            }
        }
    }

    /// A town on an islet or a shelf: the shortest bridge to ground nobody can walk to is laid
    /// as soon as no House finds a place.
    pub(in crate::levels::iron_castle_tide) fn open_up(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut Busy,
    ) {
        let bridges = buildings.iter().filter(|b| b.kind() == B::Bridge);
        if bridges.clone().any(|b| !b.complete())
            || bridges.count() >= 4
            || !self.due("open up", turn.now, 12 * turn.hz)
        {
            return;
        }
        let world = turn.world;
        let (w, h) = world.map_size();
        let mut spans: Vec<(i32, TileCoord, TileCoord)> = Vec::new();
        const DIRS: [(i32, i32); 16] = [
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
            (0, -1),
            (1, -1),
            (2, 1),
            (1, 2),
            (-1, 2),
            (-2, 1),
            (-2, -1),
            (-1, -2),
            (1, -2),
            (2, -1),
        ];
        for (dx, dy) in DIRS {
            for dist in [24, 48, 80] {
                let goal = TileCoord::new(
                    (home.x + dx * dist).clamp(1, w - 2),
                    (home.y + dy * dist).clamp(1, h - 2),
                );
                if world.land_known(home) && world.land_reachable(home, goal) {
                    continue;
                }
                let Some(bank) = world.land_frontier(home, goal) else {
                    continue;
                };
                if !world.land_known(bank) || !world.land_reachable(home, bank) {
                    continue;
                }
                for offset in [0, 1, -1, 2, -2] {
                    let at = TileCoord::new(bank.x + dy * offset, bank.y + dx * offset);
                    if world.passable(at) != Some(true) || !world.land_reachable(home, at) {
                        continue;
                    }
                    if let Some((from, to)) = world.find_bridge_site(at, goal)
                        && !world.land_reachable(home, to)
                    {
                        spans.push(((from.x - to.x).abs() + (from.y - to.y).abs(), from, to));
                    }
                }
            }
        }
        spans.sort_unstable();
        spans.dedup();
        spans.retain(|(_, from, _)| !self.bad_sites.iter().any(|(b, _)| b == from));
        if spans.is_empty() {
            return;
        }
        let (_, from, to) = spans[self.spans % spans.len().min(12)];
        self.spans += 1;
        let mut hands: Vec<&Unit> = villagers
            .iter()
            .filter(|v| {
                !busy.contains(&v.id())
                    && (!world.land_known(v.tile()) || world.land_reachable(v.tile(), from))
            })
            .collect();
        hands.sort_by_key(|v| (distance_squared(v.tile(), from), v.id()));
        let builders: Vec<EntityId> = hands.iter().take(4).map(|v| v.id()).collect();
        if !builders.is_empty() {
            busy.extend(builders.iter().copied());
            self.send(
                turn,
                Order::BuildBridge { builders, from, to },
                Ask::Site(B::Bridge, from),
            );
        }
    }
}
