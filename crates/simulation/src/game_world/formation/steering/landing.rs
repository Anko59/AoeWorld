//! Where an unwatched member may land (#1524 W1). A refused placement makes
//! its whole group steer every member for a ride turn, and it was refused
//! again on the next: 80% of the steering members on the asia14 replay. Two
//! causes are removed here: the open-ground test judged neighbouring tiles
//! only (`ride_segment_clear`), and a final slot in a wood refused arrival
//! for good (`beside_final_slot`).
use super::*;

/// Bodies closer than this to another member's landing are refused (half a
/// tile: two neighbouring slots are 1,040 apart).
const APART: i64 = 512;
/// Tile rings searched round a refused final slot.
const BESIDE_RINGS: i32 = 2;

impl GameWorld {
    /// A clear tile centre beside a refused final slot `goal`, nearest ring
    /// first, on the formation's side of any wall (a straight step from the
    /// group's `centre`) and clear of `taken`.
    pub(super) fn beside_final_slot(
        &self,
        kind: crate::UnitKind,
        goal: WorldPosition,
        centre: WorldPosition,
        taken: impl Iterator<Item = WorldPosition> + Clone,
    ) -> Option<WorldPosition> {
        let tile = goal.tile_floor();
        (1..=BESIDE_RINGS)
            .flat_map(|ring| {
                (-ring..=ring).flat_map(move |dy| {
                    (-ring..=ring)
                        .filter(move |dx| dx.abs() == ring || dy.abs() == ring)
                        .map(move |dx| TileCoord::new(tile.x + dx, tile.y + dy))
                })
            })
            .filter_map(|at| WorldPosition::from_tile_center(at).ok())
            .find(|&to| {
                !self.near_deck(to)
                    && self.body_position_clear(kind, to)
                    && self.building_step_clear(to.tile_floor(), to.tile_floor())
                    && self.ride_segment_clear(kind, centre, to)
                    && apart(to, taken.clone())
            })
    }

    /// Whether nothing but open ground lies between `from` and `to`: each
    /// neighbouring pair of tiles the segment crosses is a clear step. A
    /// step test alone judges neighbouring tiles only: it refused every
    /// landing two tiles or more from a member (`segment`, 160 groups a
    /// tick on the asia14 replay), on open ground as in a wood.
    pub(super) fn ride_segment_clear(
        &self,
        kind: crate::UnitKind,
        from: WorldPosition,
        to: WorldPosition,
    ) -> bool {
        let (a, b) = (from.tile_floor(), to.tile_floor());
        let span = (b.x - a.x).abs().max((b.y - a.y).abs());
        if span <= 1 {
            return matches!(self.unit_position_step_clear(kind, from, to), Ok(true));
        }
        // One more step than tiles spanned: no step crosses two tiles.
        let steps = i64::from(span) + 1;
        let (dx, dy) = (i64::from(to.x - from.x), i64::from(to.y - from.y));
        let mut previous = a;
        (1..=steps).all(|k| {
            let at = WorldPosition::new(
                from.x + (dx * k / steps) as i32,
                from.y + (dy * k / steps) as i32,
            )
            .tile_floor();
            let clear =
                at == previous || matches!(self.unit_step_clear(kind, previous, at), Ok(true));
            previous = at;
            clear
        })
    }
}

fn apart(to: WorldPosition, mut taken: impl Iterator<Item = WorldPosition>) -> bool {
    taken.all(|other| path::squared(other, to) >= APART * APART)
}
