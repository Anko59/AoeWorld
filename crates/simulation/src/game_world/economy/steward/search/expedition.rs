//! When the local trees run out, search the prepared map one chunk ring at a
//! time. Only AI realms know the map. A survey belongs to the town, so an
//! empty desert is crossed once for the crew, not once per idle villager.
use super::*;
use aoe_map::CHUNK_TILES;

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

    pub(super) fn timber_expedition(
        &self,
        worker: EntityId,
        workers: usize,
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
        let ring = s.home.resources.timber_ring;
        let edge = (self.config.width_tiles.max(self.config.height_tiles) - 1) / CHUNK_TILES;
        let farthest = base.0.max(base.1).max(edge - base.0).max(edge - base.1);
        let mut trees = Vec::new();
        for cursor in (2 * ring).saturating_sub(1).pow(2)..(2 * ring + 1).pow(2) {
            let (dx, dy) = block_offset(cursor);
            let key = (base.0 + dx, base.1 + dy);
            if !(0..=edge).contains(&key.0) || !(0..=edge).contains(&key.1) {
                continue;
            }
            budget.search(work);
            work.resource_blocks += 1;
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
            trees.extend(
                nodes
                    .into_iter()
                    .filter(|n| n.kind == ResourceKind::Wood && overlay.resource_available(*n)),
            );
        }
        trees.sort_unstable_by_key(|n| {
            let dx = i64::from(n.tile.x - center.x);
            let dy = i64::from(n.tile.y - center.y);
            (dx * dx + dy * dy, n.id)
        });
        // One distinct workplace per waiting hand suffices even if each
        // tree has only one slot. Exclude disconnected islands before bidding.
        let trees: Vec<_> = trees
            .into_iter()
            .filter(|n| {
                self.node_has_work_slot(n.id, worker)
                    && self.walking_resource_reachable(worker, n.tile)
            })
            .take(workers)
            .collect();
        if trees.is_empty() {
            s.home.resources.timber_ring = if ring >= farthest as usize {
                0
            } else {
                ring + 1
            };
        }
        trees
    }
}
