//! The free ground between a building of a camp and what stands beside it.
use super::{CampPiece, CampShape, CampSite};
use crate::TileRect;

/// The free tiles from one side of a building to its nearest neighbours there.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CampGap {
    /// The two edges the ground lies between, in half tiles.
    pub from: [i32; 2],
    pub to: [i32; 2],
    pub tiles: i32,
    /// Whether units can walk between the two.
    pub passes: bool,
}

/// From the first tile to the one behind the last, along x (0) or y (1).
fn span(rect: TileRect, axis: usize) -> [i32; 2] {
    [[rect.min.x, rect.max.x], [rect.min.y, rect.max.y]][axis]
}

/// Tiles from `a` to `b` behind it (or before it), or fewer than none.
fn between(a: TileRect, b: TileRect, axis: usize, behind: bool) -> i32 {
    let ([a0, a1], [b0, b1]) = (span(a, axis), span(b, axis));
    if behind { b0 - a1 } else { a0 - b1 }
}

fn beside(a: TileRect, b: TileRect, axis: usize) -> bool {
    let ([a0, a1], [b0, b1]) = (span(a, axis), span(b, axis));
    a0 < b1 && b0 < a1
}

/// The gaps on each side of `placed` to the nearest of `sites`, one for each
/// stretch of equal width. Walls and gates are meant to close up, so none is
/// told between them nor through them; a road is open ground and has none. `solid` is the part of a building
/// no unit walks over: a single free tile lets every unit through.
pub fn camp_gaps(
    sites: &[CampSite],
    placed: CampSite,
    shape: impl Fn(u8) -> Option<CampShape>,
    solid: impl Fn(u8, TileRect) -> Option<TileRect>,
) -> Vec<CampGap> {
    let Some(own) = shape(placed.kind).filter(|own| own.piece != CampPiece::Road) else {
        return Vec::new();
    };
    let fence = |piece| matches!(piece, CampPiece::Wall(_) | CampPiece::Gate(_));
    let rect = placed.rect(own);
    let core = solid(placed.kind, rect);
    let others: Vec<_> = sites
        .iter()
        .filter_map(|site| {
            let old = shape(site.kind)?;
            let closes = fence(own.piece) && fence(old.piece);
            let standing = site.rect(old);
            (old.piece != CampPiece::Road).then(|| (standing, solid(site.kind, standing), closes))
        })
        .collect();
    let mut gaps = Vec::new();
    for (axis, behind) in [(0, false), (0, true), (1, false), (1, true)] {
        let across = 1 - axis;
        let [first, last] = span(rect, across);
        // For every tile along this side: how far the nearest neighbour is,
        // whether units pass before it, and whether it closes up with this one.
        let mut lanes: Vec<Option<(i32, bool, bool)>> = vec![None; (last - first) as usize];
        for &(other, block, closes) in &others {
            let tiles = between(rect, other, axis, behind);
            if tiles < 0 {
                continue;
            }
            let shut = core
                .zip(block)
                .is_some_and(|(a, b)| between(a, b, axis, behind) < 1 && beside(a, b, across));
            let [start, end] = span(other, across);
            for lane in start.max(first)..end.min(last) {
                let nearest = &mut lanes[(lane - first) as usize];
                let found = (tiles, !shut, closes);
                if nearest.is_none_or(|near| found < near) {
                    *nearest = Some(found);
                }
            }
        }
        let mut start = first;
        for run in lanes.chunk_by(|a, b| a == b) {
            let end = start + run.len() as i32;
            if let Some((tiles, passes, false)) = run[0] {
                let [low, high] = span(rect, axis);
                let edge = if behind { high } else { low };
                let far = if behind { edge + tiles } else { edge - tiles };
                let point = |along: i32| {
                    let (along, across) = (2 * along, start + end);
                    if axis == 0 {
                        [along, across]
                    } else {
                        [across, along]
                    }
                };
                gaps.push(CampGap {
                    from: point(edge),
                    to: point(far),
                    tiles,
                    passes,
                });
            }
            start = end;
        }
    }
    gaps
}
