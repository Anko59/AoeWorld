//! When the local trees run out, search the prepared map one bounded slice at a
//! time. Only AI realms know the map. A survey belongs to the town, so an
//! empty desert is crossed once for the crew, not once per idle villager.
use super::*;
use aoe_map::{CHUNK_TILES, RegionReachability};
use std::collections::BTreeSet;

const CHUNKS: usize = 8;
pub(super) const CHECKS: usize = 4;

#[derive(Debug, PartialEq)]
pub(super) enum Stand {
    Found(usize),
    Resume(usize),
    Exhausted,
}

// A river can divide even adjacent trees. `reachable` says `None` for a tree
// that an earlier answer already covers: it costs no probe.
pub(super) fn probe_stand(
    trees: &[ResourceNode],
    probes: &mut usize,
    mut reachable: impl FnMut(&ResourceNode) -> Option<bool>,
) -> Stand {
    for (index, tree) in trees.iter().enumerate() {
        if *probes == 0 {
            return Stand::Resume(index);
        }
        let Some(reachable) = reachable(tree) else {
            continue;
        };
        *probes -= 1;
        if reachable {
            return Stand::Found(index);
        }
    }
    Stand::Exhausted
}

// A bounded search can run out of work even when the next tree on
// the same ground has a clear straight path. Only share a proved refusal.
pub(super) fn probe_ground(
    grounds: Vec<(u32, u16)>,
    closed: &mut BTreeSet<(u32, u16)>,
    walk: impl FnOnce() -> RegionReachability,
) -> Option<bool> {
    if grounds.iter().all(|ground| closed.contains(ground)) {
        return None;
    }
    let way = walk();
    if way == RegionReachability::Unreachable {
        closed.extend(grounds);
    }
    Some(way.is_reachable())
}

// Slots and depletion change between visits. Resume by the inclusive sort key
// so removing either an earlier tree or the next tree cannot skip its successor.
pub(super) fn resume_stand(
    trees: &mut Vec<ResourceNode>,
    center: aoe_core::TileCoord,
    next: Option<(i64, u64)>,
) {
    trees.retain(|node| next.is_none_or(|key| tree_key(node, center) >= key));
    trees.sort_unstable_by_key(|node| tree_key(node, center));
}

pub(super) fn tree_key(n: &ResourceNode, center: aoe_core::TileCoord) -> (i64, u64) {
    let dx = i64::from(n.tile.x - center.x);
    let dy = i64::from(n.tile.y - center.y);
    (dx * dx + dy * dy, n.id)
}

impl GameWorld {
    /// An empty wood stock can persist while every villager mines surplus
    /// ore. Redirect miners only from severe surpluses, leaving paid
    /// fields, loads in transit and manually assigned workers alone.
    pub(super) fn recruit_woodcutters(&self, s: &Snapshot, crew: &mut Vec<EntityId>) {
        let Some(priority) = self.steward_priority(s.player, s.home.settings.weights) else {
            return;
        };
        let home = &self.economy.steward_homes[&s.steward];
        crew.extend(
            s.units
                .iter()
                .filter(|u| {
                    u.carried.is_none()
                        && !u.planning
                        && !u.moving
                        && !home.held_jobs.contains_key(&u.id)
                        && !home.stalls.get(&u.id).is_some_and(|entry| entry.stalled)
                        && self.gathering_kind(u.id).is_some_and(|kind| {
                            matches!(kind, ResourceKind::Gold | ResourceKind::Stone)
                                && priority.severe(ResourceKind::Wood, kind)
                        })
                        && self.steward_controller(u.id) == Some(s.steward)
                })
                .map(|u| u.id),
        );
    }

    /// Skip trees enclosed by other trees or across a known barrier.
    pub(super) fn timber_probe(
        &self,
        worker: EntityId,
        tree: &ResourceNode,
        asked: &mut BTreeSet<(u32, u16)>,
        work: &mut StewardWork,
    ) -> Option<bool> {
        let grounds = self.grounds_beside(tree.tile);
        probe_ground(grounds, asked, || {
            work.timber_checks += 1;
            self.resource_way(worker, tree.tile, |_| true)
        })
    }

    pub(super) fn timber_expedition(
        &self,
        worker: EntityId,
        workers: usize,
        mut probes: usize,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> Vec<ResourceNode> {
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return Vec::new();
        };
        let center = s.home.center.tile_floor();
        let base = (
            center.x.div_euclid(CHUNK_TILES),
            center.y.div_euclid(CHUNK_TILES),
        );
        let search = &mut s.home.resources;
        let now = self.tick().0;
        if now < search.timber_retry {
            return Vec::new();
        }
        search.timber_retry = 0;
        let xmax = (self.config.width_tiles - 1) / CHUNK_TILES;
        let ymax = (self.config.height_tiles - 1) / CHUNK_TILES;
        let farthest = base.0.max(base.1).max(xmax - base.0).max(ymax - base.1);
        let end = (2 * farthest as usize + 1).pow(2);
        let mut trees = Vec::new();
        // Count off-map positions too so even a clipped perimeter is bounded.
        // Empty chunks advance the cursor without spending a walking probe.
        for _ in 0..CHUNKS {
            if search.timber_cursor >= end || probes == 0 {
                break;
            }
            let cursor = search.timber_cursor;
            search.timber_cursor += 1;
            let next = search.timber_next.take();
            let (dx, dy) = block_offset(cursor);
            let key = (base.0 + dx, base.1 + dy);
            if !(0..=xmax).contains(&key.0) || !(0..=ymax).contains(&key.1) {
                continue;
            }
            budget.search(work);
            work.resource_blocks += 1;
            work.timber_chunks += 1;
            let Ok(nodes) = generator.chunk_resource_nodes(key) else {
                continue;
            };
            let low = aoe_core::TileCoord::new(key.0 * CHUNK_TILES, key.1 * CHUNK_TILES);
            let high = aoe_core::TileCoord::new(low.x + CHUNK_TILES - 1, low.y + CHUNK_TILES - 1);
            let mut nodes = nodes;
            for start in overlay.starting_nodes_in(low, high) {
                nodes.retain(|n| n.tile != start.tile);
                nodes.push(start);
            }
            budget.queried_nodes(work, nodes.len());
            nodes.retain(|n| {
                n.kind == ResourceKind::Wood
                    && overlay.resource_available(*n)
                    && self.known_work_slot(n.id, n.kind, worker)
            });
            resume_stand(&mut nodes, center, next);
            let mut asked = BTreeSet::new();
            match probe_stand(&nodes, &mut probes, |tree| {
                self.timber_probe(worker, tree, &mut asked, work)
            }) {
                Stand::Resume(next) => {
                    search.timber_next = Some(tree_key(&nodes[next], center));
                    search.timber_cursor -= 1;
                    return trees;
                }
                Stand::Found(index) => {
                    // Gather admission validates each additional crew member's order.
                    let open = |n: &ResourceNode| !self.grounds_beside(n.tile).is_empty();
                    trees.extend(nodes.into_iter().skip(index).filter(open).take(workers));
                    break;
                }
                Stand::Exhausted => {}
            }
        }
        if !trees.is_empty() {
            // Revisit this stand until its available slots run out.
            search.timber_cursor -= 1;
        } else if search.timber_cursor >= end {
            search.timber_cursor = 0;
            search.timber_retry = now.saturating_add(300 * u64::from(self.config.tick_hz));
        }
        trees
    }
}
