//! Placing buildings, finishing foundations and choosing the hands for it.
use super::super::{Ai, Ask, Turn};
use aoe_sdk::{
    Building, BuildingKind, EntityId, Order, ResourceKind, TileCoord, Unit, UnitTask,
    distance_squared,
};
use std::collections::{BTreeMap, BTreeSet};

/// A building that is wanted: where, how far around, and by how many builders.
#[derive(Clone, Copy)]
pub(super) struct Blueprint {
    kind: BuildingKind,
    at: TileCoord,
    radius: i32,
    hands: usize,
}

pub(super) fn plan(kind: BuildingKind, at: TileCoord, radius: i32, hands: usize) -> Blueprint {
    Blueprint {
        kind,
        at,
        radius,
        hands,
    }
}

impl Ai {
    /// Somebody goes back to every foundation that made no progress for a while.
    pub(super) fn finish_foundations(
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
        for b in buildings.iter().filter(|b| !b.complete()) {
            let at = b.state.progress_permille;
            progress.insert(b.id(), at);
            if self.progress.get(&b.id()) != Some(&at) {
                continue;
            }
            if let Some(v) = free_hand(villagers, b.center(), busy) {
                busy.insert(v.id());
                let order = Order::Construct {
                    builders: vec![v.id()],
                    building: b.id(),
                };
                self.send(turn, order, Ask::Other);
            }
        }
        self.progress = progress;
    }

    /// Finds a site with an approach for the worker selected to start it.
    fn site(
        &self,
        turn: &Turn<'_>,
        kind: BuildingKind,
        at: TileCoord,
        radius: i32,
        walker: TileCoord,
    ) -> Option<(TileCoord, TileCoord)> {
        let world = turn.world;
        let camp = matches!(kind, BuildingKind::LumberCamp | BuildingKind::MiningCamp);
        let layers = if camp {
            [(radius, 0), (radius + 5, 0), (radius + 10, 0)]
        } else {
            [(radius, 1), (radius + 10, 1), (radius + 18, 0)]
        };
        let mut avoid: Vec<_> = self.bad_sites.iter().map(|(tile, _)| *tile).collect();
        let (w, h) = (kind.side(), kind.depth());
        for plot in &turn.planned_sites {
            for y in (plot.min.y - h)..=plot.max.y {
                for x in (plot.min.x - w)..=plot.max.x {
                    avoid.push(TileCoord::new(x, y));
                }
            }
        }
        for (reach, space) in layers {
            for _ in 0..4 {
                let Some(site) = world.find_build_site(kind, at, reach, space, &avoid) else {
                    break;
                };
                let wet = kind != BuildingKind::Dock
                    && (0..w).any(|x| {
                        (0..h).any(|y| world.known_water(TileCoord::new(site.x + x, site.y + y)))
                    });
                let approach = (!wet)
                    .then(|| {
                        (-1..=w)
                            .flat_map(|x| (-1..=h).map(move |y| (x, y)))
                            .filter(|&(x, y)| {
                                ((0..w).contains(&x) && (y == -1 || y == h))
                                    || ((0..h).contains(&y) && (x == -1 || x == w))
                            })
                            .map(|(x, y)| TileCoord::new(site.x + x, site.y + y))
                            .filter(|p| world.passable(*p) == Some(true))
                            .find(|p| !world.land_known(walker) || world.land_reachable(walker, *p))
                    })
                    .flatten();
                if let Some(approach) = approach {
                    return Some((site, approach));
                }
                for dy in -3..=3 {
                    for dx in -3..=3 {
                        avoid.push(TileCoord::new(site.x + dx, site.y + dy));
                    }
                }
            }
        }
        None
    }

    /// Places a building near a tile, or saves for it.
    pub(super) fn build(
        &mut self,
        turn: &mut Turn<'_>,
        wish: Blueprint,
        villagers: &[Unit],
        busy: &mut BTreeSet<EntityId>,
    ) -> bool {
        let Blueprint {
            kind,
            at,
            radius,
            hands,
        } = wish;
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
        let Some(lead) = free_hand(villagers, at, busy) else {
            return false;
        };
        let cost = turn.building_cost(kind);
        if turn.bank.stone < cost.stone {
            return false;
        }
        let needed = cost.wood.saturating_sub(turn.bank.wood);
        let mill_refund = turn.building_cost(BuildingKind::Farm).wood;
        let emergency = matches!(
            kind,
            BuildingKind::Market
                | BuildingKind::LumberCamp
                | BuildingKind::Barracks
                | BuildingKind::Blacksmith
                | BuildingKind::ArcheryRange
        );
        let mut refunds = Vec::new();
        if needed > 0 && emergency && !turn.refunded && mill_refund > 0 {
            let lots = needed.div_ceil(mill_refund) as usize;
            refunds = turn
                .world
                .my_complete_buildings(Some(BuildingKind::Mill))
                .iter()
                .flat_map(|m| std::iter::repeat_n(m.id(), usize::from(m.state.farm_reseeds)))
                .take(lots)
                .collect();
            if refunds.len() < lots {
                refunds.clear();
            }
        }
        let mut salvage = Vec::new();
        if kind == BuildingKind::Market
            && needed > 0
            && !turn.refunded
            && turn
                .world
                .my_complete_buildings(Some(BuildingKind::LumberCamp))
                .len()
                >= 2
        {
            let from_reseeds = mill_refund * refunds.len() as u32;
            let mut covered = from_reseeds;
            let camp_wood = turn.building_cost(BuildingKind::LumberCamp).wood;
            for camp in turn
                .world
                .my_buildings(Some(BuildingKind::LumberCamp))
                .into_iter()
                .filter(|b| !b.complete() && b.state.progress_permille <= 100)
            {
                if covered >= needed {
                    break;
                }
                let refund = camp_wood * (975 - u32::from(camp.state.progress_permille)) / 1000;
                salvage.push((camp.id(), refund));
                covered += refund;
            }
            if covered < needed {
                salvage.clear();
            }
        }
        let salvaged = salvage.iter().map(|(_, wood)| *wood).sum::<u32>();
        if turn.bank.wood + salvaged + mill_refund * (refunds.len() as u32) < cost.wood
            || turn.bank.food < cost.food
            || turn.bank.gold < cost.gold
        {
            turn.save(cost);
            return false;
        }
        self.no_site.insert(kind, turn.now + 3 * turn.hz);
        let Some((origin, approach)) = self.site(turn, kind, at, radius, lead.tile()) else {
            self.no_site.insert(kind, turn.now + 12 * turn.hz);
            return false;
        };
        busy.insert(lead.id());
        let mut builders = vec![lead.id()];
        if hands > 1 {
            let mut candidates: Vec<_> = villagers.iter().filter(|v| available(v, busy)).collect();
            candidates.sort_by_key(|v| work_distance(v, origin));
            for v in candidates.into_iter().take(hands + 3) {
                if builders.len() >= hands {
                    break;
                }
                if turn.world.land_reachable(v.tile(), approach) || !turn.world.land_known(v.tile())
                {
                    busy.insert(v.id());
                    builders.push(v.id());
                }
            }
        }
        for (building, wood) in salvage {
            self.send(turn, Order::CancelConstruction { building }, Ask::Other);
            turn.bank.wood += wood;
            turn.refunded = true;
        }
        for building in refunds {
            let order = Order::FarmReseed {
                building,
                add: false,
            };
            self.send(turn, order, Ask::Other);
            turn.bank.wood += mill_refund;
            turn.refunded = true;
        }
        turn.pay(cost);
        turn.planned_sites.push(aoe_sdk::TileRect::new(
            origin,
            TileCoord::new(origin.x + kind.side(), origin.y + kind.depth()),
        ));
        let order = Order::Build {
            builders,
            kind,
            origin,
        };
        self.send(turn, order, Ask::Site(origin));
        true
    }
}

/// The best Villager to call away: idle or on wood, near, not already building.
fn free_hand<'a>(
    villagers: &'a [Unit],
    at: TileCoord,
    busy: &BTreeSet<EntityId>,
) -> Option<&'a Unit> {
    villagers
        .iter()
        .filter(|v| available(v, busy))
        .min_by_key(|v| work_distance(v, at))
}

pub(super) fn available(v: &Unit, busy: &BTreeSet<EntityId>) -> bool {
    !busy.contains(&v.id()) && !matches!(v.state.task, UnitTask::Building | UnitTask::Seeding)
}

fn work_distance(v: &Unit, at: TileCoord) -> (i64, EntityId) {
    let extra = if v.idle() {
        0
    } else if v.state.task == UnitTask::Farming {
        500
    } else if v.state.gathering == Some(ResourceKind::Wood) {
        60
    } else {
        140
    };
    (distance_squared(v.tile(), at) + extra, v.id())
}
