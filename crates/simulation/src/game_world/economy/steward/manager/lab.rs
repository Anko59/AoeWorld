//! LAB ONLY, never merged: why the idle villagers of computer players stand.
use super::*;
use crate::Terrain;
use crate::game_world::economy::placement::perimeter;
use aoe_core::{TileCoord, TileRect};
use aoe_map::{CHUNK_TILES, LandBucket, RegionReachability, ResourceKind, ResourceNode};
use std::collections::BTreeMap;

struct Town {
    /// Trees standing inside the domain, those of them with a way from the
    /// Town Center, and how far the nearest with a way is (up to 288 tiles).
    standing: usize,
    open: usize,
    nearest: Option<i32>,
    /// The way to the nearest was not proved in one short search.
    long: bool,
    free: usize,
    mine: bool,
}

fn span(tiles: Option<i32>) -> &'static str {
    match tiles {
        None => "none within 288 tiles",
        Some(0..=16) => "within 16 tiles",
        Some(17..=32) => "17-32 tiles",
        Some(33..=64) => "33-64 tiles",
        Some(65..=100) => "65-100 tiles",
        Some(101..=160) => "101-160 tiles",
        Some(_) => "161-288 tiles",
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(in crate::game_world::economy::steward) struct Trial {
    pub full: bool,
    pub shared: bool,
    pub tried: u8,
    pub bulk: u8,
    pub found: u8,
    pub offered: u8,
    pub farm: &'static str,
    at: u64,
    first: Option<ResourceKind>,
    wood: u32,
    price: u32,
    hired: bool,
    crew: bool,
    bids: Option<usize>,
    timber: &'static str,
}

#[derive(Clone, Debug, Default)]
pub(in crate::game_world::economy::steward) struct History {
    pub at: u64,
    trials: BTreeMap<EntityId, Trial>,
}

fn age(now: u64, tick: u64, hz: u64) -> &'static str {
    match now.saturating_sub(tick) / hz {
        0..=2 => "0-2s",
        3..=9 => "3-9s",
        10..=29 => "10-29s",
        30..=59 => "30-59s",
        _ => "60s+",
    }
}

impl GameWorld {
    pub(super) fn lab_decision(&mut self, worker: EntityId, s: &Snapshot, hired: bool) {
        let mut t = s.trial;
        t.at = self.tick.0;
        t.first = self
            .steward_priority(s.player, s.home.settings.weights)
            .map(|p| p.kinds()[0]);
        t.wood = self
            .player_economy(s.player)
            .map_or(0, |p| p.stockpile.wood);
        t.price = self.building_cost(s.player, BuildingKind::Farm).wood;
        t.hired = hired;
        if s.plot_out_of_reach && !t.shared && t.full {
            t.farm = "walk failed";
        }
        if let Some(h) = self.economy.steward_homes.get_mut(&s.steward) {
            h.lab.trials.insert(worker, t);
        }
    }

    pub(in crate::game_world::economy::steward) fn lab_crew(
        &mut self,
        s: &Snapshot,
        crew: &[EntityId],
    ) {
        let Some(h) = self.economy.steward_homes.get_mut(&s.steward) else {
            return;
        };
        let history = &mut h.lab;
        for id in crew {
            if let Some(t) = history.trials.get_mut(id) {
                t.crew = true;
                t.bids = None;
            }
        }
    }
    pub(in crate::game_world::economy::steward) fn lab_bids(&mut self, s: &Snapshot, bids: usize) {
        let Some(h) = self.economy.steward_homes.get_mut(&s.steward) else {
            return;
        };
        let history = &mut h.lab;
        for t in history.trials.values_mut() {
            if t.crew && t.at == self.tick.0 {
                t.bids = Some(bids);
            }
        }
    }
    pub(in crate::game_world::economy::steward) fn lab_outcome(
        &mut self,
        s: &Snapshot,
        worker: EntityId,
        reason: &'static str,
    ) {
        if let Some(h) = self.economy.steward_homes.get_mut(&s.steward)
            && let Some(t) = h.lab.trials.get_mut(&worker)
        {
            t.timber = reason;
        }
    }
    pub fn lab_idle(&self) -> Vec<String> {
        let mut idle: BTreeMap<Option<EntityId>, Vec<EntityId>> = BTreeMap::new();
        let mut villagers = 0_u64;
        for stored in self.units.iter() {
            let u = &stored.state;
            if u.hp == 0 || u.kind != UnitKind::Villager {
                continue;
            }
            if self.vision.human_seats.contains(&u.player) || self.embarked(u.id) {
                continue;
            }
            villagers += 1;
            if stored.order.is_none()
                && !u.moving
                && !u.planning
                && matches!(u.task, crate::UnitTask::Idle)
                && !self.economy.gatherers.contains_key(&u.id)
                && !self.economy.builders.contains_key(&u.id)
                && !self.economy.garrison_orders.contains_key(&u.id)
            {
                let town = self.steward_controller(u.id).or_else(|| {
                    self.economy
                        .stewards
                        .by_player
                        .get(&u.player)?
                        .keys()
                        .copied()
                        .find(|id| {
                            self.economy.steward_homes.get(id).is_some_and(|h| {
                                h.owns_resident(u.kind, u.position) && self.active_steward(*id)
                            })
                        })
                });
                idle.entry(town).or_default().push(u.id);
            }
        }
        let now = self.tick.0;
        let hz = u64::from(self.config.tick_hz);
        let mut rows = BTreeMap::<String, usize>::new();
        let mut add = |s: String| *rows.entry(s).or_default() += 1;
        let total: usize = idle.values().map(Vec::len).sum();
        for (office, ids) in idle {
            let Some(id) = office else {
                for _ in ids {
                    add("cause no steward".into());
                }
                continue;
            };
            let h = &self.economy.steward_homes[&id];
            let town = self.lab_town(h, ids[0]);
            let nearest = span(town.nearest);
            for worker in ids {
                let t = h.lab.trials.get(&worker).copied().unwrap_or_default();
                let clock = self.economy.steward_idle_since.get(&(h.player, worker));
                let since = clock.map_or(0, |c| c.since);
                let old = t.at == 0 || t.at < since || t.hired;
                let cap = !h.workers.contains(&worker) && h.workers.len() >= h.cap();
                let waiting = h.unemployed.get(&worker).is_some_and(|u| u.retry_at > now);
                let cause = if old {
                    if cap {
                        "cap"
                    } else if !h.members.contains(&worker) {
                        "not member"
                    } else if !self.steward_worker_idle(worker, id) {
                        "ineligible"
                    } else if h.lab.at < since {
                        "since last meeting"
                    } else if waiting {
                        "waiting previous retry"
                    } else {
                        "no current attempt"
                    }
                } else if t.wood < t.price {
                    "short wood"
                } else if t.farm.is_empty() {
                    "no farm search"
                } else {
                    t.farm
                };
                let method = if old {
                    "none"
                } else if t.shared {
                    "shared"
                } else if t.full {
                    "full"
                } else {
                    "bulk"
                };
                let crew = if !t.timber.is_empty() {
                    t.timber
                } else {
                    match (t.crew, t.bids) {
                        (false, _) => "not surveyed",
                        (true, None) => "resume local",
                        (true, Some(0)) => "no bids",
                        _ => "crew took all bids",
                    }
                };
                let trees = if town.free > 0 {
                    "tree slots"
                } else if town.open > 0 {
                    "full trees"
                } else if town.standing > 0 {
                    "closed trees"
                } else {
                    "cleared"
                };
                let wait = if clock.is_some() {
                    age(now, since, hz)
                } else {
                    "no clock"
                };
                let survey = if h.resources.timber_retry > now {
                    "cooldown"
                } else if h.resources.timber_cursor > 0 {
                    "searching"
                } else {
                    "start"
                };
                add(format!("cause {cause}"));
                add(format!("woods {trees} | {nearest}"));
                add(format!("range {cause} | {nearest}"));
                add(format!("idle {cause} | {wait}"));
                add(format!("meeting {cause} | {}", age(now, h.lab.at, hz)));
                add(format!("capacity {cause} | cap={cap} retry={waiting}"));
                add(format!(
                    "land {cause} | {trees} mines={} uncertain={}",
                    town.mine, town.long
                ));
                if !old {
                    add(format!(
                        "attempt {cause} | {method} tried={} bulk={} found={} offered={}",
                        t.tried, t.bulk, t.found, t.offered
                    ));
                    add(format!("first {cause} | {:?}", t.first));
                    add(format!("farm {cause} | {}", t.farm));
                    add(format!("distance {cause} | {crew} | {nearest}"));
                    add(format!("crew {cause} | {crew} | {survey} | {trees}"));
                    add(format!("last {cause} | {}", age(now, t.at, hz)));
                }
            }
        }
        let mut out = vec![format!("tick {now} villagers {villagers} idle {total}")];
        let mut rows: Vec<_> = rows.into_iter().collect();
        rows.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        out.extend(rows.into_iter().map(|(key, n)| format!("{n} {key}")));
        out
    }

    fn lab_town(&self, home: &super::super::Home, worker: EntityId) -> Town {
        let mut town = Town {
            standing: 0,
            open: 0,
            nearest: None,
            long: false,
            free: 0,
            mine: false,
        };
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return town;
        };
        let Some(bucket) = LandBucket::for_radius(UnitKind::Villager.collision_radius()) else {
            return town;
        };
        let center = home.center.tile_floor();
        let grounds = |rect: TileRect| {
            let mut found = BTreeMap::new();
            for tile in perimeter(rect) {
                if self.tile_passable(tile)
                    && let Some(ground) = self.land_ground(bucket, tile)
                {
                    found.entry(ground).or_insert(tile);
                }
            }
            found
        };
        let doors: Vec<TileCoord> = home
            .town_center
            .and_then(|id| self.economy.buildings.get(&id))
            .map_or_else(
                || vec![center],
                |b| grounds(b.footprint).into_values().collect(),
            );
        let base = (
            center.x.div_euclid(CHUNK_TILES),
            center.y.div_euclid(CHUNK_TILES),
        );
        let mut asked = BTreeMap::new();
        for ring in 0..=9_i32 {
            // The domain first; farther rings only while no way to a tree is known.
            if ring > 4 && town.nearest.is_some_and(|d| d <= (ring - 1) * CHUNK_TILES) {
                break;
            }
            let mut nodes: Vec<(i32, ResourceNode)> = Vec::new();
            for dy in -ring..=ring {
                for dx in -ring..=ring {
                    if dx.abs().max(dy.abs()) != ring {
                        continue;
                    }
                    let key = (base.0 + dx, base.1 + dy);
                    let low = TileCoord::new(key.0 * CHUNK_TILES, key.1 * CHUNK_TILES);
                    if key.0 < 0
                        || key.1 < 0
                        || low.x >= self.config.width_tiles
                        || low.y >= self.config.height_tiles
                    {
                        continue;
                    }
                    let Ok(mut here) = generator.chunk_resource_nodes(key) else {
                        continue;
                    };
                    let high = TileCoord::new(low.x + CHUNK_TILES - 1, low.y + CHUNK_TILES - 1);
                    for start in overlay.starting_nodes_in(low, high) {
                        here.retain(|n| n.tile != start.tile);
                        here.push(start);
                    }
                    here.retain(|n| n.kind != ResourceKind::Food && overlay.resource_available(*n));
                    nodes.extend(here.into_iter().map(|n| {
                        (
                            (n.tile.x - center.x).abs().max((n.tile.y - center.y).abs()),
                            n,
                        )
                    }));
                }
            }
            nodes.sort_unstable_by_key(|(far, n)| (*far, n.id));
            for (far, n) in nodes {
                let inside = WorldPosition::from_tile_center(n.tile)
                    .is_ok_and(|at| home.contains(at) && home.owns(at));
                let wood = n.kind == ResourceKind::Wood;
                if !inside && !wood {
                    continue;
                }
                town.standing += usize::from(inside && wood);
                if far > 288 {
                    continue;
                }
                if !inside && town.nearest.is_some_and(|near| near <= far) {
                    continue;
                }
                let mut way = RegionReachability::Unreachable;
                for (ground, tile) in grounds(TileRect::from_xywh(n.tile.x, n.tile.y, 1, 1)) {
                    let answer = *asked.entry(ground).or_insert_with(|| {
                        let mut best = RegionReachability::Unreachable;
                        for &door in &doors {
                            match self.land_reachable_bounded(home.player, bucket, door, tile) {
                                Ok(found) if found.is_reachable() => return found,
                                Ok(RegionReachability::Unknown) => {
                                    best = RegionReachability::Unknown
                                }
                                _ => {}
                            }
                        }
                        best
                    });
                    if answer == RegionReachability::Unknown {
                        asked.remove(&ground);
                    }
                    if answer.is_reachable() {
                        way = answer;
                        break;
                    }
                    if matches!(answer, RegionReachability::Unknown) {
                        way = answer;
                    }
                }
                if matches!(way, RegionReachability::Unreachable) {
                    continue;
                }
                if !way.is_reachable() {
                    town.long = true;
                    continue;
                }
                let free = self.known_work_slot(n.id, n.kind, worker);
                if !wood {
                    town.mine |= free;
                    continue;
                }
                town.open += usize::from(inside);
                town.free += usize::from(inside && free);
                if town.nearest.is_none_or(|near| far < near) {
                    town.nearest = Some(far);
                }
            }
        }
        town
    }
}
