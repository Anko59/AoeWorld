//! A witnessed path answers cheap connected queries before a global build.
//! Failure says nothing about reachability; the region graph then answers it.
use super::{RegionGround, RegionTile, Regions, label};
use aoe_core::TileCoord;

impl Regions {
    /// Look for a walk within one superchunk's span without loading labels.
    /// Failure leaves connectivity unknown.
    pub fn short_walk_witness(
        &self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        to: TileCoord,
    ) -> bool {
        let span = (super::SUPER * super::CHUNK) as u32;
        if self.chunk_of(from).is_none()
            || self.chunk_of(to).is_none()
            || from.x.abs_diff(to.x).max(from.y.abs_diff(to.y)) > span
        {
            return false;
        }
        let clear = |a, b| self.clear_ray(ground, player, a, b);
        if clear(from, to) {
            return true;
        }
        // Rotate the half-segment around its midpoint to try a right-angle
        // detour on each side. Both legs must admit travel in order.
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        [-1, 1].into_iter().any(|side| {
            let via = TileCoord::new(from.x + (dx - side * dy) / 2, from.y + (dy + side * dx) / 2);
            clear(from, via) && clear(via, to)
        })
    }

    /// Whether a straight walk respects the player's gates, terrain and
    /// clearance. A blocked ray can still have a route around the obstacle.
    pub(super) fn clear_ray(
        &self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        to: TileCoord,
    ) -> bool {
        if self.chunk_of(from).is_none() || self.chunk_of(to).is_none() {
            return false;
        }
        let start = ground.tile(from);
        if start == RegionTile::Blocked {
            return false;
        }
        if let RegionTile::Gate(gate) = start
            && ground.gate_locked(gate)
        {
            return false;
        }
        let class = |tile| ground.tile(tile);
        let (dx, dy) = (
            i64::from(to.x) - i64::from(from.x),
            i64::from(to.y) - i64::from(from.y),
        );
        let length = dx.abs().max(dy.abs());
        let mut previous = from;
        for step in 1..=length {
            let next = TileCoord::new(
                (i64::from(from.x) + dx * step / length) as i32,
                (i64::from(from.y) + dy * step / length) as i32,
            );
            let next_class = class(next);
            let admitted = match next_class {
                RegionTile::Blocked => false,
                RegionTile::Open => true,
                RegionTile::Gate(gate) => {
                    !ground.gate_locked(gate)
                        && (player == super::ANY_PLAYER
                            || ground.gate_owner(gate) == player
                            || ground.gate_open(gate)
                            || next_class == start)
                }
            };
            if !admitted
                || !label::step_bucket(ground, &class, previous, next)
                    .is_some_and(|limit| self.bucket <= limit)
            {
                return false;
            }
            previous = next;
        }
        true
    }

    /// The chunks `clear_ray` reads between `from` and `to`: the witness of
    /// the straight answer it gives. `None` when the ray crosses a gate: a
    /// gate's access changes without a ground edit, and `gate_changed` stamps
    /// only the chunks the gate was labelled in, which a ray need not load.
    pub(super) fn ray_chunks(
        &self,
        ground: &dyn RegionGround,
        from: TileCoord,
        to: TileCoord,
    ) -> Option<Vec<u32>> {
        let (dx, dy) = (
            i64::from(to.x) - i64::from(from.x),
            i64::from(to.y) - i64::from(from.y),
        );
        let length = dx.abs().max(dy.abs()).max(1);
        let mut chunks = Vec::new();
        for step in 0..=length {
            let tile = TileCoord::new(
                (i64::from(from.x) + dx * step / length) as i32,
                (i64::from(from.y) + dy * step / length) as i32,
            );
            if matches!(ground.tile(tile), RegionTile::Gate(_)) {
                return None;
            }
            chunks.extend(self.chunk_of(tile));
        }
        chunks.dedup();
        Some(chunks)
    }
}
