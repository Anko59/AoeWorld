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
    idle: u64,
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

impl GameWorld {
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
                let town = self
                    .steward_controller(u.id)
                    .filter(|id| self.economy.steward_homes.contains_key(id));
                idle.entry(town).or_default().push(u.id);
            }
        }
        let mut by_tree = BTreeMap::<String, (u64, u64)>::new();
        let mut by_means = BTreeMap::<String, u64>::new();
        let mut by_tries = BTreeMap::<String, u64>::new();
        let mut trees = [0_u64; 3];
        for (town, ids) in &idle {
            let count = ids.len() as u64;
            let Some(town) = town else {
                *by_means.entry("in no town".to_owned()).or_default() += count;
                continue;
            };
            let home = &self.economy.steward_homes[town];
            let t = self.lab_town(home, count);
            trees[0] += t.standing as u64;
            trees[1] += t.open as u64;
            trees[2] += 1;
            let stock = match t.open as u64 {
                0 => "no tree with a way in the domain",
                n if n < t.idle => "fewer such trees than idle villagers",
                _ => "as many such trees as idle villagers or more",
            };
            let long = if t.long { ", only by a long way" } else { "" };
            let row = by_tree
                .entry(format!(
                    "nearest tree with a way {}{long} | {stock}",
                    span(t.nearest)
                ))
                .or_default();
            row.0 += 1;
            row.1 += count;
            let player = home.player;
            let Some(p) = self.player_economy(player) else {
                continue;
            };
            let wood = match p.stockpile.wood {
                0..=59 => "under 60 wood",
                60..=299 => "60-299 wood",
                300..=999 => "300-999 wood",
                _ => "1,000 wood or more",
            };
            let first = self
                .steward_priority(player, home.settings.weights)
                .map_or("nothing".to_owned(), |p| format!("{:?}", p.kinds()[0]));
            let full = if self.steward_store_full_of_food(player, home.settings.weights) {
                "store full of food"
            } else {
                "wants food"
            };
            let farms = if home.farms_full.is_some() {
                "no place for a Farm"
            } else {
                "places for Farms"
            };
            *by_means
                .entry(format!("{wood} | wants {first} first | {full} | {farms}"))
                .or_default() += count;
            for id in ids {
                let what =
                    home.unemployed
                        .get(id)
                        .map_or("never searched in vain".to_owned(), |u| {
                            let tries = match u.tries {
                                0 => "0",
                                1 => "1",
                                2..=4 => "2-4",
                                _ => "5 or more",
                            };
                            let due = if u.retry_at > self.tick.0 {
                                "waits for the next try"
                            } else {
                                "next try due"
                            };
                            let shut = if u.closed_in { ", closed in then" } else { "" };
                            format!("{tries} searches in vain, {due}{shut}")
                        });
                *by_tries.entry(what).or_default() += 1;
            }
        }
        let mut work = BTreeMap::<String, u64>::new();
        for task in self.economy.gatherers.values() {
            let what = if task.farm.is_some() {
                "Farm".to_owned()
            } else {
                format!("{:?}", task.kind)
            };
            *work.entry(what).or_default() += 1;
        }
        let mut out = vec![
            format!(
                "villagers of computer players {villagers}, idle {}",
                idle.values().map(|v| v.len()).sum::<usize>()
            ),
            format!(
                "towns with idle villagers {}, trees in their domains {}, with a way {}",
                trees[2], trees[0], trees[1]
            ),
            format!("gatherers of all players: {work:?}"),
        ];
        let mut rows: Vec<_> = by_tree.into_iter().collect();
        rows.sort_by_key(|(_, (_, n))| std::cmp::Reverse(*n));
        out.extend(
            rows.into_iter()
                .map(|(what, (towns, n))| format!("WOOD {n} idle in {towns} towns: {what}")),
        );
        for (name, table) in [("MEANS", by_means), ("TRIES", by_tries)] {
            let mut rows: Vec<_> = table.into_iter().collect();
            rows.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
            out.extend(
                rows.into_iter()
                    .map(|(what, n)| format!("{name} {n} idle: {what}")),
            );
        }
        out
    }

    fn lab_town(&self, home: &super::super::Home, idle: u64) -> Town {
        let mut town = Town {
            standing: 0,
            open: 0,
            nearest: None,
            long: false,
            idle,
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
            if ring > 4 && town.nearest.is_some() {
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
                    here.retain(|n| n.kind == ResourceKind::Wood && overlay.resource_available(*n));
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
                town.standing += usize::from(inside);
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
                town.open += usize::from(inside);
                if town.nearest.is_none_or(|near| far < near) {
                    town.nearest = Some(far);
                    town.long = !way.is_reachable();
                }
            }
        }
        town
    }
}
