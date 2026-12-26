//! How much ground a marching block has across its route (#1935). A tree
//! beside the corridor is not a narrow place: the block flows around it. Only a
//! wall of impassable ground, wide enough that no body can slip past, narrows
//! the block, and then to the free width that is left.
use super::*;

/// Impassable tiles in a row that make a wall rather than a clump.
const WALL_TILES: i32 = 3;
/// A run this long is a wall wherever it stands, even one tile deep. A shorter
/// run (a building, a blob of tree clumps) is one only where it lasts
/// `DEPTH_TILES` tiles of route in a row: a clump is not a street's wall.
const LONG_WALL_TILES: i32 = 5;
const DEPTH_TILES: usize = 3;
/// Route length of one cell of the room cache; inside it every tile of route
/// is sampled, so a wall of any depth is seen.
const SPAN: i64 = 6 * 1024;
/// The rear of a packed block is looked at in shorter cells: the ranks reopen
/// as soon as its last man is past the wall.
const TAIL: i64 = 1024;

impl GameWorld {
    /// Files the block marches in: all of its members across wherever the
    /// ground is as wide as the block, short of walls, and fewer only where a
    /// wall narrows the route. It starts to close ranks only as far ahead as
    /// the outer files need to walk in at an angle: half its width and eight
    /// tiles. From farther on it marched in a line over open ground (#2317).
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
            return files_for(i32::from(clearance.min(trailing)), group.gap);
        }
        let far = i64::from(group.half_width) + 8 * 1024;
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
        // wall (a position on the route, not a timer).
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
            (group.progress - back).div_euclid(TAIL),
            group.path.end(),
            group.path.points.len(),
            group.half_width,
        );
        let room = match group.room_cache {
            Some((cached, room)) if cached == key => room,
            _ => {
                // Every tile of route in every cell: a wall one tile thick
                // would slip between samples six tiles apart.
                let tiles = SPAN / 1024;
                // Beyond either end of the route the samples repeat: once each.
                let rear = key.1 * (TAIL / 1024) - key.0 * tiles;
                let mut ats: Vec<i64> = (rear..=(far / SPAN + 1) * tiles)
                    .map(|j| (key.0 * SPAN + j * 1024).clamp(0, group.path.end()))
                    .collect();
                ats.dedup();
                let rooms: Vec<(i32, i32)> = ats
                    .into_iter()
                    .map(|at| self.corridor_room(group, at, &mut cursor))
                    .collect();
                let long = rooms.iter().map(|r| r.1).min().unwrap_or(1);
                let lasting = rooms
                    .windows(DEPTH_TILES)
                    .map(|w| w.iter().map(|r| r.0).max().unwrap_or(1))
                    .min()
                    .unwrap_or(long);
                let room = long.min(lasting);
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
        files_for(room - 1, group.gap)
    }

    /// Tiles a body can stand on across the corridor at `progress`, reaching
    /// from the corridor to the nearest wall on either side and no farther than
    /// one and a half half-widths of the block plus four tiles. Obstacles
    /// short of a wall (fewer than `WALL_TILES` in a row) do not count against
    /// the room: the members walk around them.
    /// Returns the room to a wall of `WALL_TILES` and the room to one of
    /// `LONG_WALL_TILES`.
    pub(super) fn corridor_room(
        &self,
        group: &Group,
        progress: i64,
        cursor: &mut usize,
    ) -> (i32, i32) {
        let (point, tangent) = group.path.corridor_point(progress, cursor);
        let (tx, ty) = (i64::from(tangent.x), i64::from(tangent.y));
        let length = (tx * tx + ty * ty).isqrt().max(1);
        let (nx, ny) = (-ty * 1024 / length, tx * 1024 / length);
        // Beyond the block's own width: clumps inside it cost room.
        let reach = (group.half_width * 3 / 2 / 1024 + 4).max(4);
        let (mut short, mut long) = (1, 1);
        for side in [-1_i64, 1] {
            let (mut run, mut short_open) = (0, true);
            for step in 1..=reach {
                self.group_work.collision(1);
                let at = WorldPosition::new(
                    point.x + (side * nx * i64::from(step)) as i32,
                    point.y + (side * ny * i64::from(step)) as i32,
                );
                if self.static_clearance(UnitKind::Militia, at.tile_floor()) == 0 {
                    run += 1;
                    short_open &= run < WALL_TILES;
                    if run >= LONG_WALL_TILES {
                        break;
                    }
                } else {
                    // Free tiles past a clump count; the clump's own do not.
                    long += 1;
                    short += i32::from(short_open);
                    run = 0;
                }
            }
        }
        (short, long)
    }
}

/// Files a passage of `span` units of 1024 holds, never none: a body wider
/// than a tile (a ram, a cavalry step) makes `gap` larger than a tile, and a
/// block cannot be divided into no files.
fn files_for(span: i32, gap: i32) -> usize {
    (span.max(1) * 1024 / gap.max(1)).max(1) as usize
}

#[cfg(test)]
mod tests {
    use super::files_for;

    #[test]
    fn a_narrow_passage_for_wide_bodies_still_holds_one_file() {
        assert_eq!(files_for(1, 1_400), 1);
        assert_eq!(files_for(0, 1_400), 1);
        assert_eq!(files_for(2, 1_100), 1);
        assert_eq!(files_for(5, 1_024), 5);
    }
}
