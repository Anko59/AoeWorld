//! Deterministic sub-tile positions around a target's static footprint.
use crate::{GameWorld, UnitKind};
use aoe_core::{EntityId, TileCoord, TileRect, WorldPosition};

pub(crate) fn squared(a: WorldPosition, b: WorldPosition) -> i64 {
    let x = i64::from(a.x) - i64::from(b.x);
    let y = i64::from(a.y) - i64::from(b.y);
    x * x + y * y
}

/// Equal steps around an expanded rectangle. The small corner stand-off is
/// inside the villager's 0.1-tile work reach; ship work reach covers its bow.
/// Attackers of a building use at most 16 a side.
pub(crate) fn perimeter_positions(rect: TileRect, kind: UnitKind) -> Vec<WorldPosition> {
    spaced_positions(rect, kind, 16)
}

/// Work places round a resource or a building: as many as bodies fit, however long the side.
pub(crate) fn work_ring(rect: TileRect, kind: UnitKind) -> Vec<WorldPosition> {
    spaced_positions(rect, kind, i32::MAX)
}

fn spaced_positions(rect: TileRect, kind: UnitKind, most: i32) -> Vec<WorldPosition> {
    let r = kind.collision_radius() + 8;
    let min = WorldPosition::new(rect.min.x * 1024 - r, rect.min.y * 1024 - r);
    let max = WorldPosition::new(rect.max.x * 1024 + r, rect.max.y * 1024 + r);
    let spacing = kind.collision_radius() * 2 + 16;
    let mut points = Vec::new();
    for (from, to) in [
        (min, WorldPosition::new(max.x, min.y)),
        (WorldPosition::new(max.x, min.y), max),
        (max, WorldPosition::new(min.x, max.y)),
        (WorldPosition::new(min.x, max.y), min),
    ] {
        let length = (to.x - from.x).abs().max((to.y - from.y).abs());
        let count = (length / spacing).clamp(1, most);
        for n in 0..count {
            points.push(WorldPosition::new(
                from.x + (to.x - from.x) * n / count,
                from.y + (to.y - from.y) * n / count,
            ));
        }
    }
    points
}

pub(crate) fn footprint_distance_squared(at: WorldPosition, rect: TileRect) -> i64 {
    let x = at.x.clamp(rect.min.x * 1024, rect.max.x * 1024);
    let y = at.y.clamp(rect.min.y * 1024, rect.max.y * 1024);
    squared(at, WorldPosition::new(x, y))
}

pub(crate) fn within_work_reach(kind: UnitKind, at: WorldPosition, rect: TileRect) -> bool {
    let range = i64::from(kind.collision_radius() + if kind.is_naval() { 256 } else { 104 });
    !rect.contains(at.tile_floor()) && footprint_distance_squared(at, rect) <= range * range
}

impl GameWorld {
    /// A bounded static ray proves a cheap nearby endpoint. Other endpoints
    /// use the shared full-search budget instead of unbounded rays.
    pub(crate) fn interaction_line_clear(
        &self,
        kind: UnitKind,
        from: WorldPosition,
        to: WorldPosition,
    ) -> bool {
        let a = from.tile_floor();
        let b = to.tile_floor();
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let count = dx.abs().max(dy.abs());
        if count > 64 {
            return false;
        }
        let mut steps = self.economy.work_positions.steps();
        let mut previous = a;
        for n in 1..=count.max(1) {
            let tile = TileCoord::new(a.x + dx * n / count.max(1), a.y + dy * n / count.max(1));
            if !steps.probe(self, kind, previous, tile).unwrap_or(false) {
                return false;
            }
            previous = tile;
        }
        true
    }

    pub(crate) fn interaction_point_free(&self, id: EntityId, at: WorldPosition) -> bool {
        let Some(&index) = self.lookup.get(&id) else {
            return false;
        };
        let kind = self.units[index].state.kind;
        self.interaction_static_clear(kind, at)
            && !self.destination_point_reserved(at, id)
            && !self.position_occupied(index, at, true)
    }

    pub(crate) fn interaction_static_clear(&self, kind: UnitKind, at: WorldPosition) -> bool {
        self.config.valid_ground_position(at)
            && !self.economy.blocked_tiles.contains(&at.tile_floor())
            && self
                .unit_tile_passable(kind, at.tile_floor(), &|| false)
                .unwrap_or(false)
            && self.body_position_clear(kind, at)
    }

    /// Does `id` touch `rect`, a resource's tile or a building's footprint, with its tools?
    pub(crate) fn at_work_place(&self, id: EntityId, rect: TileRect) -> bool {
        self.unit(id)
            .is_some_and(|unit| within_work_reach(unit.kind, unit.position, rect))
    }

    pub(crate) fn at_work_position(&self, id: EntityId, tile: aoe_core::TileCoord) -> bool {
        self.at_work_place(id, TileRect::from_xywh(tile.x, tile.y, 1, 1))
    }
}
