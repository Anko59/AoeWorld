//! When the local trees run out, search the prepared map one bounded slice at a
//! time. Only AI realms know the map. A survey belongs to the town, so an
//! empty desert is crossed once for the crew, not once per idle villager.
use super::*;
use aoe_map::CHUNK_TILES;

const CHUNKS: usize = 8;
const CHECKS: usize = 4;

impl GameWorld {
    // The first available tree represents its chunk for this crew only.
    // Gather admission still validates each individual workplace.
    pub(super) fn timber_accessible(
        &self,
        worker: EntityId,
        node: &ResourceNode,
        access: &mut BTreeMap<(i32, i32), bool>,
        work: &mut StewardWork,
    ) -> bool {
        let key = (
            node.tile.x.div_euclid(CHUNK_TILES),
            node.tile.y.div_euclid(CHUNK_TILES),
        );
        *access.entry(key).or_insert_with(|| {
            work.timber_checks += 1;
            self.walking_resource_reachable(worker, node.tile)
        })
    }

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

    pub(super) fn timber_expedition(
        &self,
        worker: EntityId,
        workers: usize,
        access: &mut BTreeMap<(i32, i32), bool>,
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
        let mut probes = access.len()..CHECKS;
        for _ in 0..CHUNKS {
            if search.timber_cursor >= end || probes.is_empty() {
                break;
            }
            let cursor = search.timber_cursor;
            search.timber_cursor += 1;
            let (dx, dy) = block_offset(cursor);
            let key = (base.0 + dx, base.1 + dy);
            if !(0..=xmax).contains(&key.0) || !(0..=ymax).contains(&key.1) {
                continue;
            }
            if access.get(&key) == Some(&false) {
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
                    && self.node_has_work_slot(n.id, worker)
            });
            let distance = |n: &ResourceNode| {
                let dx = i64::from(n.tile.x - center.x);
                let dy = i64::from(n.tile.y - center.y);
                (dx * dx + dy * dy, n.id)
            };
            let Some(first) = nodes.iter().min_by_key(|n| distance(n)) else {
                continue;
            };
            probes.next();
            if self.timber_accessible(worker, first, access, work) {
                trees.extend(nodes);
                trees.sort_unstable_by_key(distance);
                trees.truncate(workers);
                break;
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
