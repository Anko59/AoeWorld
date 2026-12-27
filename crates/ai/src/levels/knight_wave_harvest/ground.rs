//! Tiles: distances, areas and places a unit can stand on.
use super::Ai;
use aoe_sdk::{TileCoord, TileRect, World, distance_squared};

impl Ai {
    /// The nearest tile to `tile` that a unit can stand on and the server did not refuse.
    pub(super) fn standable(&self, world: &World, tile: TileCoord) -> TileCoord {
        self.standable_from(world, tile, None).unwrap_or(tile)
    }

    pub(super) fn standable_from(
        &self,
        world: &World,
        tile: TileCoord,
        origin: Option<TileCoord>,
    ) -> Option<TileCoord> {
        let (w, h) = world.map_size();
        let tile = TileCoord::new(tile.x.clamp(2, w - 3), tile.y.clamp(2, h - 3));
        let area = around(tile, 9);
        let mut taken: Vec<TileRect> = world
            .my_buildings(None)
            .iter()
            .map(|b| b.footprint())
            .chain(self.known.values().map(|k| k.area))
            .filter(|r| {
                r.min.x < area.max.x
                    && r.max.x > area.min.x
                    && r.min.y < area.max.y
                    && r.max.y > area.min.y
            })
            .collect();
        let nodes = world.resources_in(None, area);
        taken.extend(nodes.iter().map(|n| around(n.tile, 0)));
        let mut routes = 0;
        for ring in 0..9_i32 {
            for dy in -ring..=ring {
                for dx in -ring..=ring {
                    let at = TileCoord::new(tile.x + dx, tile.y + dy);
                    if dx.abs().max(dy.abs()) != ring
                        || world.passable(at) != Some(true)
                        || taken.iter().any(|r| r.contains(at))
                        || self.bad_goals.keys().any(|b| near(*b, at, 1))
                    {
                        continue;
                    }
                    if let Some(from) = origin {
                        if routes >= 18 {
                            return None;
                        }
                        routes += 1;
                        if !world.land_reachable(from, at) {
                            continue;
                        }
                    }
                    return Some(at);
                }
            }
        }
        None
    }
}

pub(super) fn around(tile: TileCoord, radius: i32) -> TileRect {
    TileRect::new(
        TileCoord::new(tile.x - radius, tile.y - radius),
        TileCoord::new(tile.x + radius + 1, tile.y + radius + 1),
    )
}

/// Whether two tiles are at most `reach` tiles apart.
pub(super) fn near(a: TileCoord, b: TileCoord, reach: i32) -> bool {
    distance_squared(a, b) <= i64::from(reach) * i64::from(reach)
}

pub(super) fn gap(a: TileCoord, b: TileCoord) -> f64 {
    (distance_squared(a, b) as f64).sqrt()
}

/// The tile `steps` tiles from `from` on the way to `to`.
pub(super) fn toward(from: TileCoord, to: TileCoord, steps: i32) -> TileCoord {
    let part = f64::from(steps) / gap(from, to).max(1.0);
    TileCoord::new(
        from.x + (f64::from(to.x - from.x) * part).round() as i32,
        from.y + (f64::from(to.y - from.y) * part).round() as i32,
    )
}
