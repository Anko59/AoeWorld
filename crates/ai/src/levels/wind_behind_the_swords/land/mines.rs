//! Stone for the first Castle and gold from more than one field.
use super::super::{Ai, Ask, Census, Turn, Works, around, near};
use super::{Busy, approach};
use aoe_sdk::{
    Building, BuildingKind as B, Order, ResourceKind as R, TileCoord, Unit, UnitTask,
    distance_squared,
};

impl Ai {
    /// Give the first Castle its own crew: the Steward normally has no drop-off on stone.
    pub fn quarry(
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
                Works {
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
    /// Gold income grows with the number of fields we hold, not with miners.
    pub fn gold_line(
        &mut self,
        turn: &mut Turn<'_>,
        stock: u32,
        income: usize,
        census: Census<'_>,
        busy: &mut Busy,
    ) {
        let Census {
            home,
            count,
            villagers,
            buildings,
            ..
        } = census;
        let camps: Vec<&Building> = buildings
            .iter()
            .filter(|b| b.kind() == B::MiningCamp)
            .collect();
        if count < 40
            || stock > 900
            || income > count * if self.dry { 14 } else { 6 }
            || camps.iter().filter(|b| !b.complete()).count() > count / 90
            || camps.len() >= (count / if self.dry { 9 } else { 14 }).clamp(2, 16)
        {
            return;
        }
        let world = turn.world;
        if self.due("lode", turn.now, 12 * turn.hz) {
            let towns: Vec<TileCoord> = buildings
                .iter()
                .filter(|b| b.kind() == B::TownCenter && b.complete())
                .map(Building::center)
                .collect();
            let far = |tile: TileCoord| {
                towns
                    .iter()
                    .map(|t| distance_squared(*t, tile))
                    .min()
                    .unwrap_or(0)
            };
            // From EVERY town: a realm of seven towns once lived on the two mines of its first.
            let mut veins = world.resources_in(Some(R::Gold), around(home, 85));
            for town in towns.iter().filter(|t| !near(**t, home, 40)) {
                veins.extend(world.resources_in(Some(R::Gold), around(*town, 45)));
            }
            let mut veins: Vec<(i64, u64, TileCoord)> = veins
                .into_iter()
                .filter(|n| !camps.iter().any(|b| near(b.center(), n.tile, 8)))
                .map(|n| (far(n.tile), n.id, n.tile))
                .collect();
            veins.sort_unstable();
            veins.dedup();
            self.lode = veins.into_iter().map(|(_, _, at)| at).find(|at| {
                !self.known.values().any(|k| near(k.center(), *at, 22))
                    && !self.bad_sites.iter().any(|(t, _)| near(*t, *at, 3))
                    && approach(turn, home, *at)
            });
        }
        if let Some(at) = self.lode {
            self.build(
                turn,
                Works {
                    kind: B::MiningCamp,
                    at,
                    radius: 4,
                    hands: 5,
                },
                villagers,
                busy,
            );
        }
    }
}
