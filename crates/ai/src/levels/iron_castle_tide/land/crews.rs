//! Villagers who stray or work at the wrong resource are sent where they are needed.
use super::super::{Ai, Ask, Turn, around, gap, near};
use super::{Busy, approach};
use aoe_sdk::{
    Age, Building, BuildingKind as B, Economy, EntityId, Order, ResourceKind as R, TileCoord, Unit,
    UnitTask, distance_squared,
};

impl Ai {
    /// Nobody earns while walking across the whole valley. Bring unloaded strays back to an
    /// empty field or a free resource tile beside one of our own nearby drop-offs.
    pub(in crate::levels::iron_castle_tide) fn leash(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut Busy,
    ) {
        let pause = if villagers.len() < 60 { 3 } else { 6 };
        if villagers.len() < 9 || !self.due("leash", turn.now, pause * turn.hz) {
            return;
        }
        let world = turn.world;
        let mut towns: Vec<TileCoord> = buildings
            .iter()
            .filter(|b| b.kind() == B::TownCenter && b.complete())
            .map(Building::center)
            .collect();
        if towns.is_empty() {
            towns.push(home);
        }
        let posts: Vec<TileCoord> = buildings
            .iter()
            .filter(|b| {
                b.complete()
                    && matches!(b.kind(), B::LumberCamp | B::MiningCamp | B::Mill)
                    && towns.iter().any(|t| near(*t, b.center(), 52))
            })
            .map(Building::center)
            .collect();
        let mut strays: Vec<&Unit> = villagers
            .iter()
            .filter(|v| {
                let at = v.tile();
                !busy.contains(&v.id())
                    && matches!(v.state.task, UnitTask::Moving | UnitTask::Gathering)
                    && v.state.gathering.is_some()
                    && v.state.hunt_target.is_none()
                    && v.state.carried.is_none_or(|c| c.amount <= 4)
                    && !towns.iter().any(|t| near(*t, at, 22))
                    && !posts.iter().any(|p| near(*p, at, 11))
                    && !(v.state.task == UnitTask::Moving
                        && towns.iter().any(|t| {
                            posts
                                .iter()
                                .any(|p| gap(*t, at) + gap(at, *p) < gap(*t, *p) + 5.0)
                        }))
            })
            .collect();
        // What follows looks at every tree beside every camp: only for somebody astray.
        if strays.is_empty() {
            return;
        }
        strays.sort_by_key(|v| {
            let away = towns
                .iter()
                .map(|t| distance_squared(*t, v.tile()))
                .min()
                .unwrap_or(0);
            (std::cmp::Reverse(away), v.id())
        });
        let mut fields: Vec<(EntityId, TileCoord)> = buildings
            .iter()
            .filter(|b| b.kind() == B::Farm && b.complete() && !self.bad_target(b.id()))
            .map(|b| (b.id(), b.center()))
            .filter(|(_, at)| {
                !villagers.iter().any(|v| {
                    (v.state.task == UnitTask::Farming && near(v.tile(), *at, 12))
                        || (v.state.gathering == Some(R::Food)
                            && v.state.hunt_target.is_none()
                            && v.state.task != UnitTask::Gathering
                            && near(v.tile(), *at, 8))
                })
            })
            .collect();
        let mut spots: Vec<(u64, TileCoord, R)> = Vec::new();
        for b in buildings.iter().filter(|b| {
            b.complete() && matches!(b.kind(), B::LumberCamp | B::MiningCamp | B::TownCenter)
        }) {
            let at = b.center();
            if b.kind() != B::TownCenter && !posts.contains(&at) {
                continue;
            }
            for (kind, room) in [(R::Wood, 2), (R::Gold, 5)] {
                let mut nodes = world.resources_in(Some(kind), around(at, 8));
                nodes.sort_by_key(|n| (distance_squared(at, n.tile), n.id));
                let crew: Vec<TileCoord> = villagers
                    .iter()
                    .filter(|v| v.state.gathering == Some(kind) && near(v.tile(), at, 13))
                    .map(Unit::tile)
                    .collect();
                let free = nodes.iter().filter(|n| {
                    !self.bad_nodes.contains_key(&n.id)
                        && crew.iter().filter(|c| near(**c, n.tile, 2)).count() < room
                        && approach(turn, home, n.tile)
                });
                spots.extend(free.take(4).map(|n| (n.id, n.tile, kind)));
            }
        }
        for v in strays.into_iter().take(6) {
            let from = v.tile();
            let field = fields
                .iter()
                .enumerate()
                .min_by_key(|(_, (id, at))| (distance_squared(*at, from), *id))
                .map(|(i, _)| i);
            if let Some(i) = field {
                let (farm, _) = fields.swap_remove(i);
                busy.insert(v.id());
                self.bad_targets.insert(farm, turn.now + 25 * turn.hz);
                self.send(turn, Order::Farm { unit: v.id(), farm }, Ask::Animal(farm));
                continue;
            }
            let spot = spots
                .iter()
                .enumerate()
                .filter(|(_, (_, _, kind))| *kind == R::Wood || turn.bank.gold < 900)
                .min_by_key(|(_, (id, at, kind))| {
                    let trade = if v.state.gathering == Some(*kind) {
                        0
                    } else {
                        300
                    };
                    (distance_squared(*at, from) + trade, *id)
                })
                .map(|(i, _)| i);
            if let Some(i) = spot {
                let (id, at, _) = spots.swap_remove(i);
                if distance_squared(at, from) < 9 {
                    continue;
                }
                busy.insert(v.id());
                self.send(
                    turn,
                    Order::Gather {
                        unit: v.id(),
                        resource: id,
                    },
                    Ask::Node(id),
                );
            }
        }
    }

    /// The Steward moves busy workers only under extreme imbalance. Count actual jobs, then take
    /// unloaded hands from a surplus crew to the nearest working drop-off with a free tile.
    pub(in crate::levels::iron_castle_tide) fn crews(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut Busy,
    ) {
        let n = villagers.len();
        if n < 7 || !self.due("crew", turn.now, if n < 80 { 4 } else { 6 } * turn.hz) {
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
        let timber = if self.dry {
            n / 12
        } else if s.wood > 800 {
            n / 6
        } else if dark {
            n / 3
        } else if debt || s.wood < 230 {
            n * 42 / 100
        } else {
            n * 30 / 100
        };
        let ore = if dark || s.gold > 1000 {
            0
        } else if self.dry {
            (n * 45 / 100).min(self.gold_room.max(5))
        } else if castle && s.gold > 600 && s.food < 700 && self.purse == 0 {
            // Gold beside an empty larder arms nobody.
            n / 14
        } else if s.gold > 430 {
            n / 9
        } else if castle {
            (n * 22 / 100).min(self.gold_room.max(5))
        } else {
            (n / 6).min(self.gold_room.max(5))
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
            // The last planks for a Market are worth any walk.
            if nodes.is_empty() && kind == R::Wood && self.tight {
                nodes = world.resources_in(Some(kind), around(home, 120));
                nodes.retain(|node| !self.bad_nodes.contains_key(&node.id));
                nodes.sort_by_key(|r| (distance_squared(home, r.tile), r.id));
            }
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
                                    Some(R::Stone) => s.stone >= 700 || pinch,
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
}
