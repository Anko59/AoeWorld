//! Work crews: fresh camps, and hands moved from a surplus resource to a short one.
use super::super::{Ai, Ask, Turn, around, near, toward};
use super::build::plan;
use aoe_sdk::{
    Age, Building, BuildingKind, Economy, EntityId, Order, ResourceKind, TileCoord, Unit, UnitTask,
    distance_squared,
};
use std::collections::{BTreeMap, BTreeSet};

impl Ai {
    /// Restarts logging or mining at a fresh patch, with a work party.
    pub(super) fn new_camps(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        home: TileCoord,
        workers: &[Unit],
        buildings: &[Building],
        busy: &mut BTreeSet<EntityId>,
    ) {
        use ResourceKind as R;
        let n = workers.len() as u64;
        let income = eco.state.recent_deliveries;
        let stock = eco.stockpile();
        let spare = workers.iter().filter(|v| v.idle()).count();
        let (kind, camp) = if (stock.wood < 450 || spare > 12) && income[1] < n * 5 {
            (R::Wood, BuildingKind::LumberCamp)
        } else if stock.gold < 340 && income[2] < n * 3 && eco.age() != Age::Dark {
            (R::Gold, BuildingKind::MiningCamp)
        } else {
            return;
        };
        let existing: Vec<_> = buildings
            .iter()
            .filter(|b| b.kind() == camp || b.kind() == BuildingKind::TownCenter)
            .collect();
        if existing.iter().any(|b| !b.complete()) || (turn.bank.wood < 100 && kind != R::Wood) {
            return;
        }
        let enemies = turn.world.visible_enemies();
        let mut patches = BTreeMap::new();
        for r in turn.world.resources_in(Some(kind), around(home, 64)) {
            if self.bad_nodes.contains_key(&r.id)
                || existing.iter().any(|b| near(b.center(), r.tile, 8))
            {
                continue;
            }
            let key = (r.tile.x / 6, r.tile.y / 6);
            let (total, nearest) = patches.entry(key).or_insert((0u32, r.tile));
            *total += u32::from(r.remaining);
            if distance_squared(r.tile, home) < distance_squared(*nearest, home) {
                *nearest = r.tile;
            }
        }
        let mut sites: Vec<_> = patches
            .values()
            .copied()
            .filter(|(amount, _)| *amount >= 400)
            .collect();
        sites.sort_by_key(|(amount, at)| {
            (
                distance_squared(*at, home) - i64::from(*amount).min(1800) / 5,
                *at,
            )
        });
        for (_, at) in sites.into_iter().take(16) {
            if enemies.iter().any(|u| near(u.tile(), at, 15))
                || self.known.values().any(|b| near(b.center(), at, 18))
            {
                continue;
            }
            let edge = self.standable(turn.world, at);
            if !turn.world.land_reachable(home, edge) {
                continue;
            }
            self.build(turn, plan(camp, edge, 5, 4), workers, busy);
            break;
        }
    }

    /// The Steward moves busy workers only under extreme imbalance. Count actual jobs,
    /// then take unloaded hands from a surplus crew to the nearest working drop-off.
    pub(super) fn crews(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut BTreeSet<EntityId>,
    ) {
        use ResourceKind as R;
        let n = villagers.len();
        if n < 7 || !self.due("crew", turn.now, 5 * turn.hz) {
            return;
        }
        let s = eco.stockpile();
        let dark = eco.age() == Age::Dark;
        let advanced = eco.age() >= Age::Castle;
        let jobs = |r| {
            villagers
                .iter()
                .filter(|v| v.state.gathering == Some(r))
                .count()
        };
        let wood = jobs(R::Wood);
        let gold = jobs(R::Gold);
        // The same share serves the Dark Age and a full store.
        #[allow(clippy::if_same_then_else)]
        let timber = if s.wood > 800 {
            n / 6
        } else if dark {
            n / 3
        } else if s.wood < 230 {
            n * 42 / 100
        } else {
            n / 3
        };
        let ore = if dark || s.gold > 1000 {
            0
        } else if s.gold > 430 {
            n / 9
        } else if advanced {
            n * 28 / 100
        } else {
            n / 5
        };
        let pinch = s.wood < 200 && eco.state.recent_deliveries[1] < (n * 4) as u64;
        let (kind, short) = if wood < timber && (pinch || wood + 2 < timber || gold >= ore) {
            (R::Wood, timber - wood)
        } else if gold < ore {
            (R::Gold, ore - gold)
        } else {
            return;
        };
        let camp = if kind == R::Wood {
            BuildingKind::LumberCamp
        } else {
            BuildingKind::MiningCamp
        };
        let mut spots = Vec::new();
        for b in buildings
            .iter()
            .filter(|b| b.complete() && (b.kind() == camp || b.kind() == BuildingKind::TownCenter))
            .take(15)
        {
            let at = b.center();
            let mut nodes = turn.world.resources_in(Some(kind), around(at, 9));
            nodes.retain(|r| !self.bad_nodes.contains_key(&r.id));
            nodes.sort_by_key(|r| (distance_squared(at, r.tile), r.id));
            for r in nodes.into_iter().take(4) {
                spots.push((r, distance_squared(at, r.tile)));
            }
        }
        if (spots.is_empty() || pinch && eco.state.recent_deliveries[1] < 30)
            && (pinch || kind == R::Gold && s.gold < 100)
            && let Some(home) = self.home
        {
            let mut nodes = turn.world.resources_in(Some(kind), around(home, 60));
            nodes.retain(|node| !self.bad_nodes.contains_key(&node.id));
            nodes.sort_by_key(|r| (distance_squared(home, r.tile), r.id));
            for r in nodes.into_iter().take(64) {
                if turn.world.land_reachable(home, toward(r.tile, home, 2)) {
                    spots.push((r, 0));
                    if spots.len() >= 12 {
                        break;
                    }
                }
            }
        }
        for _ in 0..short.min(3) {
            let candidate = villagers
                .iter()
                .filter(|v| {
                    !busy.contains(&v.id())
                        && (v.state.hunt_target.is_none() || pinch && s.food > 320)
                        && v.state
                            .carried
                            .is_none_or(|c| c.amount <= 2 || pinch && wood < n / 4)
                        && (v.idle()
                            || (v.state.task != UnitTask::Farming
                                && (!v.state.moving || pinch)
                                && match v.state.gathering {
                                    Some(R::Gold) => kind != R::Gold && (gold > ore + 1 || pinch),
                                    Some(R::Wood) => kind != R::Wood && wood > timber + 1,
                                    Some(R::Food) => s.food > 350 || (pinch && wood < n / 4),
                                    Some(R::Stone) => s.stone >= 100,
                                    _ => false,
                                }))
                })
                .flat_map(|v| {
                    spots.iter().map(move |(r, d)| {
                        (
                            distance_squared(v.tile(), r.tile)
                                + 3 * d
                                + if v.idle() { 0 } else { 100 },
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
    }
}
