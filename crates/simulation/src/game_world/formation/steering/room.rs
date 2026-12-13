//! How much ground a marching block has across its route (#1935). A tree
//! beside the corridor is not a narrow place: the block flows around it. Only a
//! wall of impassable ground, wide enough that no body can slip past, narrows
//! the block, and then to the free width that is left.
use super::*;

/// Impassable tiles in a row that make a wall rather than a clump.
const WALL_TILES: i32 = 3;
/// Route length between two samples of the room, under a wall's depth.
const SPAN: i64 = 6 * 1024;

impl GameWorld {
    /// Files the block marches in: all of its members across wherever the
    /// ground is as wide as the block, short of walls, and fewer only where a
    /// wall narrows the route. It starts to close ranks early enough to be in
    /// file at the wall: twice its own width ahead, one width behind.
    pub(super) fn marching_files(
        &self,
        group: &mut Group,
        heading: WorldPosition,
        probes: (u8, u8, u8),
    ) -> usize {
        let (clearance, ahead, trailing) = probes;
        let count = group.members.len();
        let width = 2 * group.half_width;
        let near = clearance < 15
            && i32::from(clearance) * 512 < group.half_width
            // Hysteresis: a packed block stays packed while a narrowing lies ahead.
            && ((group.packing_files < count && i32::from(ahead) * 512 < group.half_width)
                || !self.formation_layout_clear(group, heading));
        let deck = trailing < 15 && i32::from(trailing) * 512 < group.half_width;
        if deck {
            return (i32::from(clearance.min(trailing)) * 1024 / group.narrow_gap).max(1) as usize;
        }
        let far = 2 * i64::from(width) + 8 * 1024;
        let mut cursor = group.path_cursor;
        let (end, _) = group
            .path
            .point((group.progress + far).min(group.path.end()), &mut cursor);
        if !near
            && group.packing_files >= count
            && self.static_clearance(UnitKind::Militia, end.tile_floor()) == 15
        {
            return count;
        }
        let mut cursor = group.path_cursor;
        // A packed block is as long as its files: look back to its rearmost
        // member, so the ranks reopen only once the whole block is past the
        // wall (a position on the route, not a timer). Samples lie closer
        // than a wall is deep, so none slips between two of them.
        let back = if group.packing_files < count {
            group
                .members
                .iter()
                .filter(|m| !m.arrived && !m.detached)
                .map(|m| group.progress - m.progress)
                .max()
                .unwrap_or(0)
                .clamp(0, 64 * 1024)
        } else {
            0
        };
        // Sampled once per cell of route, not per tick: the samples lie on a
        // fixed grid along the route, and only a new cell, a longer or shorter
        // block or a new route asks again.
        let key = (
            group.progress / SPAN,
            back / SPAN,
            group.path.end(),
            group.path.points.len(),
        );
        let room = match group.room_cache {
            Some((cached, room)) if cached == key => room,
            _ => {
                let room = (-(back / SPAN)..=far / SPAN)
                    .map(|k| {
                        let at = ((key.0 + k) * SPAN).clamp(0, group.path.end());
                        self.corridor_room(group, at, &mut cursor)
                    })
                    .min()
                    .unwrap_or(1);
                group.room_cache = Some((key, room));
                room
            }
        };
        if room * 1024 >= width {
            return count;
        }
        // The corridor's own tile is the half-tile margin.
        // The room alone sets the files: a count that followed the clearance
        // of the moment would rerank the block at every step of the approach.
        ((room - 1).max(1) * 1024 / group.narrow_gap) as usize
    }

    /// Tiles a body can stand on across the corridor at `progress`, reaching
    /// from the corridor to the nearest wall on either side and no farther than
    /// the block's half width. Obstacles short of a wall do not count against
    /// the room: the members walk around them.
    pub(super) fn corridor_room(&self, group: &Group, progress: i64, cursor: &mut usize) -> i32 {
        let (point, tangent) = group.path.corridor_point(progress, cursor);
        let (tx, ty) = (i64::from(tangent.x), i64::from(tangent.y));
        let length = (tx * tx + ty * ty).isqrt().max(1);
        let (nx, ny) = (-ty * 1024 / length, tx * 1024 / length);
        // Beyond the block's own width: clumps inside it cost room.
        let reach = (group.half_width * 3 / 2 / 1024 + 4).max(4);
        let mut free = 1;
        for side in [-1_i64, 1] {
            let mut run = 0;
            for step in 1..=reach {
                self.group_work.collision(1);
                let at = WorldPosition::new(
                    point.x + (side * nx * i64::from(step)) as i32,
                    point.y + (side * ny * i64::from(step)) as i32,
                );
                if self.static_clearance(UnitKind::Militia, at.tile_floor()) == 0 {
                    run += 1;
                    if run >= WALL_TILES {
                        break;
                    }
                } else {
                    // Free tiles past a clump count; the clump's own do not.
                    free += 1;
                    run = 0;
                }
            }
        }
        free
    }
}
