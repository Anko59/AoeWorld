use super::super::{Ai, Ask, Turn, around, near};
use super::hands::*;
use aoe_sdk::{
    Age, Building, BuildingKind as B, Economy, EntityId, Order, ResourceKind as R, TileCoord, Unit,
    UnitTask, distance_squared,
};
use std::collections::{BTreeMap, BTreeSet};

impl Ai {
    /// The Steward moves busy workers only under extreme imbalance. Count actual jobs, then take
    /// unloaded hands from a surplus crew to the nearest working drop-off with a free tile.
    pub(in crate::levels::harvest_ledger) fn crews(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut BTreeSet<EntityId>,
    ) {
        let n = villagers.len();
        if n < 7 || !self.due("crew", turn.now, 4 * turn.hz) {
            return;
        }
        let s = eco.stockpile();
        let dark = eco.age() == Age::Dark;
        let castle = eco.age() >= Age::Castle;
        let debt = self
            .start
            .owed
            .is_some_and(|(kind, _)| s.wood < turn.building_cost(kind).wood);
        let jobs = |r| {
            villagers
                .iter()
                .filter(|v| v.state.gathering == Some(r))
                .count()
        };
        let wood = jobs(R::Wood);
        let gold = jobs(R::Gold);
        let timber = if s.wood > 800 {
            n / 6
        } else if dark {
            n / 3
        } else if debt || s.wood < 230 {
            n * 42 / 100
        } else {
            n / 3
        };
        let ore = if dark || s.gold > 1000 {
            0
        } else if s.gold > 430 {
            n / 9
        } else if castle {
            (n * 28 / 100).min(self.gold_room.max(5))
        } else {
            (n / 5).min(self.gold_room.max(5))
        };
        let logs = eco.state.recent_deliveries[1] as usize;
        let pinch = s.wood < 200 && logs < n * 4;
        let (kind, short) = if wood < timber && (pinch || wood + 2 < timber || gold >= ore) {
            (R::Wood, timber - wood)
        } else if gold < ore {
            (R::Gold, ore - gold)
        } else {
            return;
        };
        let (camp, room) = if kind == R::Wood {
            (B::LumberCamp, 2)
        } else {
            (B::MiningCamp, 5)
        };
        let world = turn.world;
        let crowd = |tile: TileCoord| {
            villagers
                .iter()
                .filter(|v| v.state.gathering == Some(kind) && near(v.tile(), tile, 2))
                .count()
        };
        let open = |tile: TileCoord, from: TileCoord| {
            !world.land_known(from)
                || [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| {
                    let beside = TileCoord::new(tile.x + d.0, tile.y + d.1);
                    world.passable(beside) == Some(true) && world.land_reachable(from, beside)
                })
        };
        let Some(home) = self.home else { return };
        let mut spots = Vec::new();
        for b in buildings
            .iter()
            .filter(|b| b.complete() && (b.kind() == camp || b.kind() == B::TownCenter))
            .rev()
            .take(24)
        {
            let at = b.center();
            let mut nodes = world.resources_in(Some(kind), around(at, 9));
            nodes.retain(|r| !self.bad_nodes.contains_key(&r.id));
            nodes.sort_by_key(|r| (distance_squared(at, r.tile), r.id));
            let free = nodes
                .into_iter()
                .take(24)
                .filter(|r| crowd(r.tile) < room && open(r.tile, home));
            for r in free.take(3) {
                spots.push((r, distance_squared(at, r.tile)));
            }
        }
        if (spots.is_empty() || pinch && logs < 30) && (pinch || kind == R::Gold && s.gold < 100) {
            // With less than a camp's cost in stock, bring in the first loads from farther away.
            let mut nodes = world.resources_in(Some(kind), around(home, 45));
            nodes.retain(|node| !self.bad_nodes.contains_key(&node.id));
            nodes.sort_by_key(|r| (distance_squared(home, r.tile), r.id));
            for r in nodes.into_iter().take(64) {
                if open(r.tile, home) {
                    spots.push((r, 0));
                    if spots.len() >= 12 {
                        break;
                    }
                }
            }
        }
        if spots.is_empty() {
            return;
        }
        let glut = s.gold > 1000 && s.wood < 200;
        for _ in 0..short.min(4) {
            let candidate = villagers
                .iter()
                .filter(|v| {
                    !busy.contains(&v.id())
                        && (v.state.hunt_target.is_none() || pinch && s.food > 320)
                        && v.state.carried.is_none_or(|c| c.amount <= 3)
                        && (v.idle()
                            || (v.state.task != UnitTask::Farming
                                && !matches!(v.state.task, UnitTask::Building | UnitTask::Seeding)
                                && match v.state.gathering {
                                    Some(R::Gold) => kind != R::Gold && (gold > ore + 1 || glut),
                                    Some(R::Wood) => kind != R::Wood && wood > timber + 1,
                                    Some(R::Food) => s.food > 350 || (pinch && wood < n / 4),
                                    Some(R::Stone) => s.stone >= 100,
                                    _ => false,
                                }))
                })
                .flat_map(|v| {
                    spots.iter().map(move |(r, d)| {
                        let idle = if v.idle() { 0 } else { 100 };
                        (
                            distance_squared(v.tile(), r.tile) + 3 * d + idle,
                            v.id(),
                            r.id,
                        )
                    })
                })
                .min();
            let Some((score, unit, resource)) = candidate else {
                break;
            };
            if score > 1600 && !pinch {
                break;
            }
            busy.insert(unit);
            self.send(turn, Order::Gather { unit, resource }, Ask::Node(resource));
        }
        if kind == R::Wood {
            // The next pair gets another tree, also while this one is still on the way.
            for (r, _) in spots.iter().take(2) {
                self.bad_nodes.insert(r.id, turn.now + 25 * turn.hz);
            }
        }
    }

    /// Somebody goes back to every foundation that made no progress for a while.
    pub(in crate::levels::harvest_ledger) fn finish_foundations(
        &mut self,
        turn: &mut Turn<'_>,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut BTreeSet<EntityId>,
    ) {
        if !self.due("foundations", turn.now, 12 * turn.hz) {
            return;
        }
        let mut progress = BTreeMap::new();
        for b in buildings
            .iter()
            .filter(|b| !b.complete() && b.kind() != B::FishTrap)
        {
            let at = b.state.progress_permille;
            progress.insert(b.id(), at);
            if self.progress.get(&b.id()) != Some(&at) {
                continue;
            }
            let hands = if matches!(b.kind(), B::TownCenter | B::Castle) {
                3
            } else {
                1
            };
            let mut builders = Vec::new();
            for _ in 0..hands {
                if let Some(v) = free_hand(villagers, b.center(), busy) {
                    busy.insert(v.id());
                    builders.push(v.id());
                }
            }
            if !builders.is_empty() {
                let order = Order::Construct {
                    builders,
                    building: b.id(),
                };
                self.send(turn, order, Ask::Other("construct"));
            }
        }
        self.progress = progress;
    }

    /// The nearest free site a Villager can walk to; mountains need a wide search.
    pub(in crate::levels::harvest_ledger) fn site(
        &mut self,
        turn: &Turn<'_>,
        kind: B,
        at: TileCoord,
        radius: i32,
        villagers: &[Unit],
    ) -> Option<TileCoord> {
        let world = turn.world;
        let layers = match kind {
            // A camp far from its trees, or a field far from its Mill, is worth nothing.
            B::LumberCamp | B::MiningCamp => [(radius, 0), (radius + 2, 0), (radius + 5, 0)],
            B::Farm if self.starving => [(radius, 0), (radius + 4, 0), (radius + 10, 0)],
            B::Farm => [(radius, 0), (radius + 1, 0), (radius + 3, 0)],
            B::Dock => [(radius, 0), (radius + 8, 0), (radius + 16, 0)],
            _ => [(radius, 1), (radius + 12, 0), (60, 0)],
        };
        let walker = villagers
            .iter()
            .min_by_key(|v| (distance_squared(v.tile(), at), v.id()))?
            .tile();
        let mut avoid: Vec<TileCoord> = self.bad_sites.iter().map(|(tile, _)| *tile).collect();
        let tries = if self.boxed { 12 } else { 3 };
        for (reach, space) in layers {
            for _ in 0..tries {
                let Some(site) = world.find_build_site(kind, at, reach, space, &avoid) else {
                    break;
                };
                if !world.land_known(walker)
                    || beside(kind, site)
                        .iter()
                        .any(|t| world.land_reachable(walker, *t))
                {
                    return Some(site);
                }
                avoid.push(site);
                self.bad_sites.push((site, turn.now + 120 * turn.hz));
            }
        }
        None
    }

    /// The Steward prepays up to two Farm reseeds per Mill. Borrow only enough of that wood to
    /// place a critical foundation on this very turn.
    pub(in crate::levels::harvest_ledger) fn reclaim_wood(
        &mut self,
        turn: &mut Turn<'_>,
        needed: u32,
    ) {
        let amount = turn.building_cost(B::Farm).wood;
        if amount == 0 || turn.refunded || turn.sent >= 39 {
            return;
        }
        let count = needed.div_ceil(amount) as usize;
        let mills = turn.world.my_complete_buildings(Some(B::Mill));
        let refunds: Vec<_> = mills
            .iter()
            .flat_map(|m| std::iter::repeat_n(m.id(), usize::from(m.state.farm_reseeds)))
            .take(count)
            .collect();
        if refunds.len() < count {
            return;
        }
        for building in refunds {
            self.send(
                turn,
                Order::FarmReseed {
                    building,
                    add: false,
                },
                Ask::Other("refund"),
            );
            turn.bank.wood += amount;
        }
        turn.refunded = true;
    }

    /// Places a building near a tile, or saves for it.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::levels::harvest_ledger) fn build(
        &mut self,
        turn: &mut Turn<'_>,
        kind: B,
        at: TileCoord,
        radius: i32,
        hands: usize,
        villagers: &[Unit],
        busy: &mut BTreeSet<EntityId>,
    ) -> bool {
        // What cannot be placed must not hold back the wood for everything else.
        if self
            .no_site
            .get(&kind)
            .is_some_and(|until| *until > turn.now)
            || turn
                .world
                .civilisation()
                .is_some_and(|c| !c.building_available(kind))
        {
            return false;
        }
        let cost = turn.building_cost(kind);
        let owed = self.start.owed.is_some_and(|(k, _)| k == kind) || kind == B::LumberCamp;
        if turn.bank.wood < cost.wood && owed {
            self.reclaim_wood(turn, cost.wood - turn.bank.wood);
        }
        if !turn.pay(cost) {
            turn.save(cost);
            return false;
        }
        // The verdict and the foundation arrive a decision later.
        self.no_site.insert(kind, turn.now + 3 * turn.hz);
        let Some(origin) = self.site(turn, kind, at, radius, villagers) else {
            self.no_site.insert(kind, turn.now + 10 * turn.hz);
            return false;
        };
        // Only hands that can walk there: a far colony's Villager stands for ever at a river.
        let world = turn.world;
        let sides = beside(kind, origin);
        let able: Vec<Unit> = villagers
            .iter()
            .filter(|v| {
                !world.land_known(v.tile())
                    || sides.iter().any(|t| world.land_reachable(v.tile(), *t))
            })
            .copied()
            .collect();
        let mut builders = Vec::new();
        for _ in 0..hands {
            if let Some(v) = free_hand(&able, origin, busy) {
                busy.insert(v.id());
                builders.push(v.id());
            }
        }
        if builders.is_empty() {
            return false;
        }
        let order = Order::Build {
            builders,
            kind,
            origin,
        };
        self.send(turn, order, Ask::Site(kind, origin));
        true
    }
}
