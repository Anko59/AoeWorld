//! Exact short swept circles against static tile footprints. Endpoint-only
//! sampling accepts chords through a corner that actual small steps reject.
use crate::{GameWorld, UnitKind};
use aoe_core::{TileCoord, WorldPosition};

fn point_distance(p: WorldPosition, tile: TileCoord) -> i64 {
    let x = i64::from(p.x);
    let y = i64::from(p.y);
    let a = i64::from(tile.x) * 1024;
    let b = i64::from(tile.y) * 1024;
    (x - x.clamp(a, a + 1024)).pow(2) + (y - y.clamp(b, b + 1024)).pow(2)
}

fn crosses_rectangle(a: WorldPosition, b: WorldPosition, tile: TileCoord) -> bool {
    let (mut low, mut high) = ((0_i64, 1_i64), (1_i64, 1_i64));
    for (p, q, edge) in [(a.x, b.x, tile.x), (a.y, b.y, tile.y)] {
        let p = i64::from(p);
        let d = i64::from(q) - p;
        let edge = i64::from(edge) * 1024;
        if d == 0 {
            if p < edge || p > edge + 1024 {
                return false;
            }
            continue;
        }
        let mut first = (edge - p) * d.signum();
        let mut last = (edge + 1024 - p) * d.signum();
        if first > last {
            std::mem::swap(&mut first, &mut last);
        }
        let den = d.abs();
        if first * low.1 > low.0 * den {
            low = (first, den);
        }
        if last * high.1 < high.0 * den {
            high = (last, den);
        }
        if low.0 * high.1 > high.0 * low.1 {
            return false;
        }
    }
    true
}

fn sweeps_corner(a: WorldPosition, b: WorldPosition, tile: TileCoord, radius: i64) -> bool {
    if crosses_rectangle(a, b, tile) {
        return true;
    }
    let dx = i64::from(b.x) - i64::from(a.x);
    let dy = i64::from(b.y) - i64::from(a.y);
    let length = dx * dx + dy * dy;
    for y in [i64::from(tile.y) * 1024, (i64::from(tile.y) + 1) * 1024] {
        for x in [i64::from(tile.x) * 1024, (i64::from(tile.x) + 1) * 1024] {
            let x = x - i64::from(a.x);
            let y = y - i64::from(a.y);
            let dot = x * dx + y * dy;
            let cross = i128::from(x) * i128::from(dy) - i128::from(y) * i128::from(dx);
            if dot > 0
                && dot < length
                && cross * cross < i128::from(radius * radius) * i128::from(length)
            {
                return true;
            }
        }
    }
    false
}

impl GameWorld {
    /// A newly placed building, or a squeeze against a forest, cliff or
    /// shore, can leave a body overlapping a static footprint while its centre
    /// stands on walkable ground. Permit ordinary short steps out of that
    /// existing overlap, never a new overlap or a direction that deepens
    /// penetration: otherwise every small step still overlaps and the body
    /// freezes on the tile edge.
    fn static_overlap_escape(
        &self,
        kind: UnitKind,
        from: WorldPosition,
        to: WorldPosition,
    ) -> bool {
        if kind.is_naval()
            || !self.config.valid_ground_position(to)
            || self.economy.blocked_tiles.contains(&from.tile_floor())
            || self.economy.blocked_tiles.contains(&to.tile_floor())
            || !self
                .unit_tile_passable(kind, to.tile_floor(), &|| false)
                .unwrap_or(false)
        {
            return false;
        }
        let r = kind.terrain_radius();
        let min = WorldPosition::new(to.x - r, to.y - r).tile_floor();
        let max = WorldPosition::new(to.x + r, to.y + r).tile_floor();
        let mut overlapping = false;
        for y in min.y..=max.y {
            for x in min.x..=max.x {
                let tile = TileCoord::new(x, y);
                self.group_work.collision(1);
                if point_distance(to, tile) >= i64::from(r).pow(2) {
                    continue;
                }
                let rect = if self.economy.blocked_tiles.contains(&tile) {
                    let Some(building) =
                        self.building_at_tile(tile).and_then(|id| self.building(id))
                    else {
                        return false;
                    };
                    let Some(rect) = building
                        .kind
                        .collision_rect(building.footprint, building.is_complete())
                    else {
                        return false;
                    };
                    (rect.min, rect.max)
                } else if self
                    .unit_tile_passable(kind, tile, &|| false)
                    .unwrap_or(false)
                {
                    continue;
                } else {
                    (tile, TileCoord::new(tile.x + 1, tile.y + 1))
                };
                let dx =
                    i64::from(from.x) - i64::from(from.x.clamp(rect.0.x * 1024, rect.1.x * 1024));
                let dy =
                    i64::from(from.y) - i64::from(from.y.clamp(rect.0.y * 1024, rect.1.y * 1024));
                if dx * dx + dy * dy >= i64::from(r).pow(2)
                    || dx * (i64::from(to.x) - i64::from(from.x))
                        + dy * (i64::from(to.y) - i64::from(from.y))
                        < 0
                {
                    return false;
                }
                overlapping = true;
            }
        }
        overlapping
    }

    pub(in crate::game_world) fn body_step_clear(
        &self,
        kind: UnitKind,
        from: WorldPosition,
        to: WorldPosition,
    ) -> bool {
        if (!self.body_position_clear(kind, to) && !self.static_overlap_escape(kind, from, to))
            || !self.bridge_body_sweep_clear(kind, from, to)
        {
            return false;
        }
        // A half-tile axis step cannot pass a whole solid tile between two
        // clear endpoints. Diagonal edges additionally need the corner sweep.
        if from.x == to.x || from.y == to.y {
            return true;
        }
        let r = kind.terrain_radius();
        let min = WorldPosition::new(from.x.min(to.x) - r, from.y.min(to.y) - r).tile_floor();
        let max = WorldPosition::new(from.x.max(to.x) + r, from.y.max(to.y) + r).tile_floor();
        let mut bridge = None;
        for y in min.y..=max.y {
            for x in min.x..=max.x {
                self.group_work.collision(1);
                let tile = TileCoord::new(x, y);
                if tile == from.tile_floor()
                    || tile == to.tile_floor()
                    || point_distance(from, tile) < i64::from(r).pow(2)
                    || point_distance(to, tile) < i64::from(r).pow(2)
                    || !sweeps_corner(from, to, tile, i64::from(r))
                {
                    continue;
                }
                if self.economy.blocked_tiles.contains(&tile) {
                    return false;
                }
                if !self
                    .unit_tile_passable(kind, tile, &|| false)
                    .unwrap_or(false)
                    && !(*bridge.get_or_insert_with(|| {
                        !kind.is_naval()
                            && self.on_bridge_corridor(from, r)
                            && self.on_bridge_corridor(to, r)
                    }) && self.bridge_water_clear(tile))
                {
                    return false;
                }
            }
        }
        true
    }
}

impl GameWorld {
    /// Whether static terrain, trees and buildings leave the half-tile steps
    /// of a straight walk from `from` to `to` clear, and how many steps were
    /// checked. A walk longer than `max_tiles` is not clear.
    pub(crate) fn straight_walk_clear(
        &self,
        kind: UnitKind,
        from: WorldPosition,
        to: WorldPosition,
        max_tiles: i32,
    ) -> (bool, u64) {
        let (dx, dy) = (i64::from(to.x - from.x), i64::from(to.y - from.y));
        let length = (dx * dx + dy * dy).isqrt();
        if length > i64::from(max_tiles * 1024) {
            return (false, 0);
        }
        let parts = (length / 512).max(1);
        let mut previous = from;
        for n in 1..=parts {
            let next = WorldPosition::new(
                from.x + (dx * n / parts) as i32,
                from.y + (dy * n / parts) as i32,
            );
            // Terrain and trees come from the step check; buildings block tiles
            // only in the economy, which that check does not read.
            if self.economy.blocked_tiles.contains(&next.tile_floor())
                || !self
                    .unit_position_step_clear(kind, previous, next)
                    .unwrap_or(false)
            {
                return (false, n as u64);
            }
            previous = next;
        }
        (true, parts as u64)
    }
}
