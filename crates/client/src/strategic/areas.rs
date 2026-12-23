//! One clean area per realm for the far view.
//!
//! What a realm holds arrives in pieces: the influence of each building, and
//! for the viewer the walking zone of every Steward and Vassal. Drawn as they
//! are, forests, ponds and the seams between two managers riddle the land with
//! holes. Here the pieces of one realm are joined, narrow gaps and enclosed
//! holes are filled, and stray scraps of a zone are left out. Another realm's
//! land is never covered.
use aoe_core::PlayerId;
use aoe_protocol::HoldingSpan;
use std::collections::BTreeMap;

/// Side in tiles of the grid the areas lie on.
pub(crate) const CELL: i32 = 2;
/// Gaps up to twice this many cells wide are closed.
const JOIN: i32 = 8;
/// The largest enclosed hole that is filled, in cells, measured once the gaps at
/// its shore are closed: 16,000 tiles, about half of one manager's domain. A
/// larger one is a sea or somebody's country.
const HOLE: i64 = 4_000;
/// A part of a zone with no building of the realm shows from this many cells.
const SCRAP: i64 = 150;

type Run = (i32, i32);
/// Sorted, disjoint, non-touching half-open runs per grid row.
type Rows = BTreeMap<i32, Vec<Run>>;

fn normalize(runs: &mut Vec<Run>) {
    runs.sort_unstable();
    let mut kept = 0;
    for at in 0..runs.len() {
        let run = runs[at];
        if kept > 0 && run.0 <= runs[kept - 1].1 {
            runs[kept - 1].1 = runs[kept - 1].1.max(run.1);
        } else {
            runs[kept] = run;
            kept += 1;
        }
    }
    runs.truncate(kept);
}

/// Adds a tile rectangle to the grid; a cell counts once any tile of it does.
pub(crate) fn add(rows: &mut Rows, x0: i32, y0: i32, x1: i32, y1: i32) {
    let run = (x0.div_euclid(CELL), (x1 - 1).div_euclid(CELL) + 1);
    for y in y0.div_euclid(CELL)..=(y1 - 1).div_euclid(CELL) {
        let row = rows.entry(y).or_default();
        match row.last_mut() {
            Some(last) if last.0 <= run.0 && run.0 <= last.1 => last.1 = last.1.max(run.1),
            _ => row.push(run),
        }
    }
}

fn subtract(from: &[Run], holes: &[Run]) -> Vec<Run> {
    let mut out = Vec::with_capacity(from.len());
    let mut at = 0;
    for &(mut x0, x1) in from {
        while holes.get(at).is_some_and(|hole| hole.1 <= x0) {
            at += 1;
        }
        for &(h0, h1) in holes[at..].iter().take_while(|hole| hole.0 < x1) {
            if x0 < h0 {
                out.push((x0, h0));
            }
            x0 = x0.max(h1);
        }
        if x0 < x1 {
            out.push((x0, x1));
        }
    }
    out
}

fn intersect(a: &[Run], b: &[Run]) -> Vec<Run> {
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    while let (Some(&(a0, a1)), Some(&(b0, b1))) = (a.get(i), b.get(j)) {
        if a0.max(b0) < a1.min(b1) {
            out.push((a0.max(b0), a1.min(b1)));
        }
        if a1 < b1 {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// Half width of the round brush `dy` rows from its centre.
fn brush(dy: i32) -> i32 {
    (JOIN * JOIN - dy * dy + JOIN).max(0).isqrt()
}

/// Grow by the brush, then shrink by it: gaps narrower than the brush close,
/// everything else keeps its border. A bay whose mouth closed is a hole too,
/// so holes are filled before the shrinking would open the mouth again.
fn join(rows: &Rows) -> Rows {
    let mut grown = Rows::new();
    for (&y, runs) in rows {
        for dy in -JOIN..=JOIN {
            let w = brush(dy);
            grown
                .entry(y + dy)
                .or_default()
                .extend(runs.iter().map(|&(x0, x1)| (x0 - w, x1 + w)));
        }
    }
    grown.values_mut().for_each(normalize);
    fill_holes(&mut grown);
    let mut out = Rows::new();
    for &y in grown.keys() {
        let shrunk = |dy: i32| -> Option<Vec<Run>> {
            let w = brush(dy);
            Some(
                grown
                    .get(&(y + dy))?
                    .iter()
                    .filter(|run| run.1 - run.0 > 2 * w)
                    .map(|&(x0, x1)| (x0 + w, x1 - w))
                    .collect(),
            )
        };
        let mut left = shrunk(0);
        for dy in (1..=JOIN).flat_map(|dy| [dy, -dy]) {
            left = match (left, shrunk(dy)) {
                (Some(a), Some(b)) if !a.is_empty() => Some(intersect(&a, &b)),
                _ => None,
            };
        }
        if let Some(runs) = left.filter(|runs| !runs.is_empty()) {
            out.insert(y, runs);
        }
    }
    out
}

/// Connected groups of runs, over touching rows.
struct Groups {
    parent: Vec<usize>,
    size: Vec<i64>,
}

impl Groups {
    fn find(&mut self, mut at: usize) -> usize {
        while self.parent[at] != at {
            self.parent[at] = self.parent[self.parent[at]];
            at = self.parent[at];
        }
        at
    }

    /// Runs of `rows` in order; `open` runs belong to group 0, the outside.
    fn new(rows: &Rows, open: impl Fn(Run) -> bool) -> Self {
        let mut groups = Self {
            parent: vec![0],
            size: vec![0],
        };
        let mut above: (i32, &[Run], usize) = (i32::MIN, &[], 0);
        for (&y, runs) in rows {
            let first = groups.parent.len();
            for &run in runs {
                let id = groups.parent.len();
                groups.parent.push(if open(run) { 0 } else { id });
                groups.size.push(i64::from(run.1) - i64::from(run.0));
            }
            if above.0 + 1 == y {
                let (mut i, mut j) = (0, 0);
                while let (Some(a), Some(b)) = (above.1.get(i), runs.get(j)) {
                    if a.0.max(b.0) < a.1.min(b.1) {
                        let (a, b) = (groups.find(above.2 + i), groups.find(first + j));
                        let (low, high) = (a.min(b), a.max(b));
                        if low != high {
                            groups.parent[high] = low;
                            groups.size[low] += groups.size[high];
                        }
                    }
                    if a.1 < b.1 {
                        i += 1;
                    } else {
                        j += 1;
                    }
                }
            }
            above = (y, runs, first);
        }
        groups
    }
}

fn fill_holes(rows: &mut Rows) {
    let (Some((&top, _)), Some((&bottom, _))) = (rows.first_key_value(), rows.last_key_value())
    else {
        return;
    };
    const FAR: i32 = i32::MAX / 4;
    let mut gaps = Rows::new();
    for y in top - 1..=bottom + 1 {
        let runs = rows.get(&y).map_or(&[][..], Vec::as_slice);
        gaps.insert(y, subtract(&[(-FAR, FAR)], runs));
    }
    let mut groups = Groups::new(&gaps, |run| run.0 == -FAR || run.1 == FAR);
    let mut id = 0;
    for (y, runs) in gaps {
        for run in runs {
            id += 1;
            let group = groups.find(id);
            if group != 0 && groups.size[group] <= HOLE {
                rows.entry(y).or_default().push(run);
            }
        }
    }
    rows.values_mut().for_each(normalize);
}

/// Leaves out the small parts that hold no building.
fn drop_scraps(rows: &mut Rows, built: &Rows) {
    let mut groups = Groups::new(rows, |_| false);
    let mut settled = vec![false; groups.parent.len()];
    let mut id = 0;
    for (y, runs) in rows.iter() {
        let built = built.get(y).map_or(&[][..], Vec::as_slice);
        for &run in runs {
            id += 1;
            if !intersect(&[run], built).is_empty() {
                let group = groups.find(id);
                settled[group] = true;
            }
        }
    }
    let mut id = 0;
    for runs in rows.values_mut() {
        runs.retain(|_| {
            id += 1;
            let group = groups.find(id);
            settled[group] || groups.size[group] >= SCRAP
        });
    }
    rows.retain(|_, runs| !runs.is_empty());
}

fn clean(built: &Rows, zone: &Rows) -> Rows {
    let mut all = built.clone();
    for (&y, runs) in zone {
        all.entry(y).or_default().extend(runs);
    }
    all.values_mut().for_each(normalize);
    let mut area = join(&all);
    fill_holes(&mut area);
    drop_scraps(&mut area, built);
    area
}

#[derive(Default)]
struct Realm {
    built: Rows,
    zone: Rows,
    area: Rows,
}

/// Every realm's drawn area, kept until what it holds changes.
#[derive(Default)]
pub(crate) struct Areas {
    realms: BTreeMap<PlayerId, Realm>,
}

impl Areas {
    /// The areas as runs of `CELL` rows, from the land the server sent on its
    /// grid of `cell` tiles and the viewer's walking zones.
    pub(crate) fn refresh(
        &mut self,
        holdings: &[HoldingSpan],
        cell: i32,
        viewer: PlayerId,
        mut zone: Rows,
    ) -> Vec<HoldingSpan> {
        let mut built = BTreeMap::<PlayerId, Rows>::new();
        for s in holdings {
            add(
                built.entry(s.player).or_default(),
                s.x0,
                s.y,
                s.x1,
                s.y + cell,
            );
        }
        zone.values_mut().for_each(normalize);
        if !zone.is_empty() {
            built.entry(viewer).or_default();
        }
        // Everything built on, by row: no area covers another realm's.
        let mut taken = BTreeMap::<i32, Vec<(Run, PlayerId)>>::new();
        for (&player, rows) in &mut built {
            for (&y, runs) in rows {
                normalize(runs);
                let row = taken.entry(y).or_default();
                // A cell two realms share on their border goes to the first.
                let mut held: Vec<_> = row.iter().map(|&(run, _)| run).collect();
                normalize(&mut held);
                *runs = subtract(runs, &held);
                row.extend(runs.iter().map(|&run| (run, player)));
            }
        }
        // A manager's land is its realm's before any other realm joins over it.
        for (&y, runs) in &zone {
            let row = taken.entry(y).or_default();
            let mut held: Vec<_> = row.iter().map(|&(run, _)| run).collect();
            normalize(&mut held);
            row.extend(subtract(runs, &held).into_iter().map(|run| (run, viewer)));
        }
        self.realms.retain(|player, _| built.contains_key(player));
        let mut out = Vec::new();
        for (player, built) in built {
            let zone = if player == viewer {
                std::mem::take(&mut zone)
            } else {
                Rows::new()
            };
            let realm = self.realms.entry(player).or_default();
            if realm.built != built || realm.zone != zone {
                realm.area = clean(&built, &zone);
                (realm.built, realm.zone) = (built, zone);
            }
            for (&y, runs) in &realm.area {
                let row = taken.entry(y).or_default();
                let mut others: Vec<_> = row
                    .iter()
                    .filter(|&&(_, owner)| owner != player)
                    .map(|&(run, _)| run)
                    .collect();
                normalize(&mut others);
                for (x0, x1) in subtract(runs, &others) {
                    // Contested gaps stay with the first realm that joins them.
                    row.push(((x0, x1), player));
                    out.push(HoldingSpan {
                        player,
                        y: y * CELL,
                        x0: x0 * CELL,
                        x1: x1 * CELL,
                    });
                }
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "areas_tests.rs"]
mod tests;
