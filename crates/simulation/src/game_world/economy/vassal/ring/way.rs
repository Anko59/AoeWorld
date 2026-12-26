//! A ring must leave a way. A side whose openings are all narrower than a
//! gate would be walled with none, and a gate may open onto a dead end
//! (#1063). After planning, the ground the ring separates is flooded and,
//! where the gates do not join it, a stretch of wall is left out.
use super::*;
use crate::game_world::economy::placement::perimeter;
use crate::game_world::economy::vassal::roads::footprint_of;

/// Tiles flooded round the ring. Ground that leads this far away counts as
/// the world outside; a pocket that ends sooner does not.
const MARGIN: i32 = 16;
const NONE: usize = usize::MAX;
const STEPS: [(i32, i32); 4] = [(0, -1), (-1, 0), (1, 0), (0, 1)];

/// The connected ground of the box round the ring.
struct Ground {
    area: TileRect,
    /// The piece of each tile, row by row.
    label: Vec<usize>,
    /// Tiles in each piece.
    size: Vec<usize>,
}

impl Ground {
    fn index(area: TileRect, t: TileCoord) -> usize {
        ((t.y - area.min.y + 1) * (area.width() + 2) + t.x - area.min.x + 1) as usize
    }

    fn at(&self, t: TileCoord) -> usize {
        if self.area.contains(t) {
            self.label[Self::index(self.area, t)]
        } else {
            NONE
        }
    }

    fn flood(area: TileRect, mut walkable: impl FnMut(TileCoord) -> bool) -> Self {
        // Read each tile once, including a blocked tile beside several
        // open ones. Leave a closed border for the four neighbour reads.
        const OPEN: usize = NONE - 1;
        let stride = area.width() as usize + 2;
        let mut label = vec![NONE; stride * (area.height() as usize + 2)];
        for y in area.min.y..area.max.y {
            for x in area.min.x..area.max.x {
                let t = TileCoord::new(x, y);
                if walkable(t) {
                    label[Self::index(area, t)] = OPEN;
                }
            }
        }
        let mut size = Vec::new();
        let mut stack = Vec::new();
        // Piece numbers break ties at doors. Keep row-major seed order.
        for start in 0..label.len() {
            if label[start] != OPEN {
                continue;
            }
            let piece = size.len();
            let mut count = 0;
            label[start] = piece;
            stack.push(start);
            while let Some(i) = stack.pop() {
                count += 1;
                for next in [i - stride, i - 1, i + 1, i + stride] {
                    if label[next] == OPEN {
                        label[next] = piece;
                        stack.push(next);
                    }
                }
            }
            size.push(count);
        }
        Self { area, label, size }
    }

    /// The pieces beside `tiles`.
    fn beside(&self, tiles: &[TileCoord]) -> BTreeSet<usize> {
        tiles
            .iter()
            .flat_map(|t| STEPS.map(|(dx, dy)| self.at(TileCoord::new(t.x + dx, t.y + dy))))
            .filter(|&piece| piece != NONE)
            .collect()
    }
}

fn root(joined: &[usize], mut piece: usize) -> usize {
    while joined[piece] != piece {
        piece = joined[piece];
    }
    piece
}

fn join(joined: &mut [usize], pieces: &BTreeSet<usize>) {
    let Some(&first) = pieces.first() else {
        return;
    };
    for &piece in pieces {
        let (a, b) = (root(joined, first), root(joined, piece));
        joined[a.max(b)] = a.min(b);
    }
}

/// How many separate grounds the `anchors` lie in once `holes` are open.
fn apart(pieces: usize, anchors: &BTreeSet<usize>, holes: &[&BTreeSet<usize>]) -> usize {
    let mut joined: Vec<usize> = (0..pieces).collect();
    for hole in holes {
        join(&mut joined, hole);
    }
    anchors
        .iter()
        .map(|&a| root(&joined, a))
        .collect::<BTreeSet<_>>()
        .len()
}

/// The narrowest stretch of `run`, up to a gate's width and nearest its
/// middle, that joins grounds not yet joined; wider only if no such one does.
fn opening(
    ground: &Ground,
    joined: &[usize],
    run: &[TileCoord],
) -> Option<(std::ops::Range<usize>, BTreeSet<usize>)> {
    let whole = ground.beside(run);
    let roots: BTreeSet<usize> = whole.iter().map(|&p| root(joined, p)).collect();
    if roots.len() < 2 {
        return None;
    }
    let len = run.len();
    let gate = BuildingKind::PalisadeGate.rules().side as usize;
    (gate.min(len)..=len).find_map(|width| {
        let mut starts: Vec<usize> = (0..=len - width).collect();
        starts.sort_by_key(|&s| ((2 * s + width).abs_diff(len), s));
        starts.into_iter().find_map(|s| {
            let pieces = ground.beside(&run[s..s + width]);
            let roots: BTreeSet<usize> = pieces.iter().map(|&p| root(joined, p)).collect();
            (roots.len() > 1).then_some((s..s + width, pieces))
        })
    })
}

/// Buildings served by the wall openings. A footprint can straddle the
/// edge of the survey. Confirm at least one tile in it still names the
/// building, including for angled bridges and private foundations.
fn served_buildings(
    w: &GameWorld,
    player: PlayerId,
    area: TileRect,
) -> impl Iterator<Item = &crate::GameBuilding> {
    w.economy
        .dropoffs
        .range((player, BuildingKind::TownCenter)..)
        .take_while(move |((owner, _), _)| *owner == player)
        .filter(|((_, kind), _)| kind.rules().blocks && !kind.is_barrier())
        .flat_map(|(_, ids)| ids)
        .filter_map(move |id| w.economy.buildings.get(id))
        .filter(move |b| {
            let r = b.footprint;
            let xs = r.min.x.max(area.min.x)..r.max.x.min(area.max.x);
            let mut ys = r.min.y.max(area.min.y)..r.max.y.min(area.max.y);
            !xs.is_empty()
                && ys.any(|y| {
                    xs.clone()
                        .any(|x| w.building_at_for(player, TileCoord::new(x, y)) == Some(b.id))
                })
        })
}

/// Takes wall sites out of `out` until the village, its buildings and the
/// ground beyond the ring are joined as far as the ring had parted them.
pub(super) fn keep_a_way(
    w: &GameWorld,
    center: TileCoord,
    player: PlayerId,
    radius: i32,
    out: &mut Vec<Site>,
) {
    let province = w.economy.provinces.at(center);
    // A site outside the province is dropped from the plan: it parts nothing.
    let planned: BTreeSet<TileCoord> = out
        .iter()
        .filter(|s| {
            s.kind.is_wall()
                && w.works_footprint(province, TileRect::from_xywh(s.tile.x, s.tile.y, 1, 1))
        })
        .map(|s| s.tile)
        .collect();
    let own = |t: TileCoord| {
        w.building_at_for(player, t)
            .and_then(|id| w.economy.buildings.get(&id))
            .filter(|b| b.player == player)
    };
    // Stretches of wall still to be built: a standing or paid one stays.
    let mut runs: Vec<Vec<TileCoord>> = Vec::new();
    for site in out.iter() {
        let t = site.tile;
        if !planned.contains(&t) || own(t).is_some() {
            continue;
        }
        match runs.last_mut() {
            Some(run)
                if run
                    .last()
                    .is_some_and(|last| (t.x - last.x).abs() + (t.y - last.y).abs() == 1)
                    && (t.x == run[0].x || t.y == run[0].y) =>
            {
                run.push(t);
            }
            _ => runs.push(vec![t]),
        }
    }
    if runs.is_empty() {
        return;
    }
    runs.sort_by_key(|run| (std::cmp::Reverse(run.len()), run[0].y, run[0].x));

    let reach = radius + MARGIN;
    let area = TileRect::from_xywh(
        center.x - reach,
        center.y - reach,
        2 * reach + 1,
        2 * reach + 1,
    )
    .clamp(w.config.width_tiles, w.config.height_tiles);
    let gates: BTreeSet<TileCoord> = out
        .iter()
        .filter(|s| s.kind.is_gate() && w.works_footprint(province, footprint_of(s)))
        .flat_map(|s| {
            let r = footprint_of(s);
            (r.min.y..r.max.y)
                .flat_map(move |y| (r.min.x..r.max.x).map(move |x| TileCoord::new(x, y)))
        })
        .collect();
    let ground = Ground::flood(area, |t| {
        let line = (t.x - center.x).abs().max((t.y - center.y).abs()) == radius;
        if line && planned.contains(&t) {
            return false;
        }
        w.cached_tile_passable(t)
            || (line && gates.contains(&t))
            || (w.economy.gate_tiles.contains_key(&t) && own(t).is_some())
    });
    // The ground leading out of the box is one: it meets again further off.
    // Nothing leads on over the edge of the map.
    let mut outside = BTreeSet::new();
    let (low_x, high_x) = (center.x - reach, center.x + reach);
    let (low_y, high_y) = (center.y - reach, center.y + reach);
    for y in area.min.y..area.max.y {
        for x in [low_x, high_x] {
            outside.insert(ground.at(TileCoord::new(x, y)));
        }
    }
    for x in area.min.x..area.max.x {
        for y in [low_y, high_y] {
            outside.insert(ground.at(TileCoord::new(x, y)));
        }
    }
    outside.remove(&NONE);

    let mut joined: Vec<usize> = (0..ground.size.len()).collect();
    join(&mut joined, &outside);
    let mut holes = Vec::new();
    for run in &runs {
        while let Some((range, pieces)) = opening(&ground, &joined, run) {
            join(&mut joined, &pieces);
            holes.push((run[range].to_vec(), pieces));
        }
    }
    if holes.is_empty() {
        return;
    }

    // What has to stay joined: the world outside, and the largest ground
    // beside each of the realm's buildings in the box. A nook with neither
    // is walled as before.
    let mut anchors: BTreeSet<usize> = outside.first().copied().into_iter().collect();
    for b in served_buildings(w, player, area) {
        let largest = perimeter(b.footprint)
            .into_iter()
            .map(|t| ground.at(t))
            .filter(|&piece| piece != NONE)
            .max_by_key(|&piece| (ground.size[piece], std::cmp::Reverse(piece)));
        anchors.extend(largest);
    }

    // Drop every hole the anchors do without, the narrowest runs first.
    let mut kept = vec![true; holes.len()];
    let parts = |kept: &[bool]| {
        let used: Vec<&BTreeSet<usize>> = holes
            .iter()
            .zip(kept)
            .filter_map(|((_, pieces), &k)| k.then_some(pieces))
            .chain([&outside])
            .collect();
        apart(ground.size.len(), &anchors, &used)
    };
    let needed = parts(&kept);
    for i in (0..holes.len()).rev() {
        kept[i] = false;
        if parts(&kept) != needed {
            kept[i] = true;
        }
    }
    let free: BTreeSet<TileCoord> = holes
        .iter()
        .zip(&kept)
        .filter(|&(_, &k)| k)
        .flat_map(|((tiles, _), _)| tiles.iter().copied())
        .collect();
    out.retain(|s| !(s.kind.is_wall() && free.contains(&s.tile)));
}

#[cfg(test)]
#[path = "../../../tests/economy/vassal/planning/way.rs"]
mod tests;
