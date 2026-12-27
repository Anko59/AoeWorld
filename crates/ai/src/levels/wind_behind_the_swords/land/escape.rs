//! The ways out of a town that built itself in or stands on closed ground.
use super::super::{Ai, Ask, Turn, around};
use super::Busy;
use aoe_sdk::{
    Building, BuildingKind as B, Economy, EntityId, Order, ResourceKind as R, TileCoord, Unit,
    distance_squared,
};

impl Ai {
    /// Nothing at all comes in for a minute: the town has built itself in. Away with foundations
    /// nobody reaches, then with a House, and every hand to another tree.
    pub fn break_out(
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
    pub fn open_up(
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
