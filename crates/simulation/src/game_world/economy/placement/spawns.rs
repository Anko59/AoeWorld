use super::{GameWorld, TileCoord, TileRect, VILLAGE_RULES, distance_squared, perimeter};
use std::collections::{BTreeSet, VecDeque};

impl GameWorld {
    pub(super) fn village_spawns(
        &self,
        footprint: TileRect,
        scout: Option<TileCoord>,
    ) -> Vec<TileCoord> {
        let edge = perimeter(footprint);
        let roots = scout.map_or_else(|| edge.clone(), |tile| vec![tile]);
        let center = TileCoord::new(footprint.min.x + 2, footprint.min.y + 2);
        let mut surveyed = BTreeSet::<TileCoord>::new();
        let mut best = Vec::new();
        for root in roots {
            if !self.tile_passable(root) || surveyed.contains(&root) {
                continue;
            }
            let mut reached = BTreeSet::from([root]);
            let mut queue = VecDeque::from([root]);
            while let Some(tile) = queue.pop_front() {
                for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                    let next = TileCoord::new(tile.x + dx, tile.y + dy);
                    if next.x.abs_diff(center.x) > 8
                        || next.y.abs_diff(center.y) > 8
                        || footprint.contains(next)
                        || reached.contains(&next)
                        || !self.tile_passable(next)
                        || !self.terrain.crossable(tile, next, self.config)
                    {
                        continue;
                    }
                    reached.insert(next);
                    queue.push_back(next);
                }
            }
            surveyed.extend(&reached);
            let mut free = reached
                .into_iter()
                .filter(|tile| Some(*tile) != scout && self.tile_free(*tile))
                .collect::<Vec<_>>();
            free.sort_by_key(|tile| {
                (
                    !edge.contains(tile),
                    distance_squared(*tile, center),
                    tile.y,
                    tile.x,
                )
            });
            // Keep the original canonical perimeter order when it has room.
            let mut perimeter = edge
                .iter()
                .copied()
                .filter(|tile| free.contains(tile))
                .collect::<Vec<_>>();
            perimeter.extend(free.into_iter().filter(|tile| !edge.contains(tile)));
            if perimeter.len() > best.len() {
                best = perimeter;
            }
            if best.len()
                >= usize::from(VILLAGE_RULES.starting_villagers) + usize::from(scout.is_none())
            {
                break;
            }
        }
        best
    }
}
