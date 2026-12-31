//! Sparse row sweep with nearest-source Voronoi splits inside influence discs.
use super::*;
use std::collections::BTreeSet;

pub(super) fn coalesce(spans: &mut Vec<HoldingSpan>) {
    spans.sort_unstable_by_key(|s| (s.y, s.x0, s.player));
    let mut out: Vec<HoldingSpan> = Vec::new();
    for s in spans.drain(..) {
        if let Some(last) = out
            .last_mut()
            .filter(|p| p.y == s.y && p.player == s.player && p.x1 == s.x0)
        {
            last.x1 = s.x1;
        } else {
            out.push(s);
        }
    }
    *spans = out;
}

pub(super) fn raster(
    sources: &[(PlayerId, TileCoord, i32)],
    width: i32,
    height: i32,
) -> BTreeMap<i32, Vec<HoldingSpan>> {
    if scanlines_fit(sources, width, height)
        && i64::from(width) * i64::from(height) <= sources.len() as i64 * 4096
    {
        let windows = (0..height).map(|y| (y, vec![(0, width)])).collect();
        let mut rows = BTreeMap::new();
        repaint(
            &mut rows,
            &mut BTreeMap::new(),
            windows,
            sources,
            width,
            height,
        );
        return rows;
    }
    sweep(sources, width, height)
}

pub(super) fn sweep(
    sources: &SourcesSlice,
    width: i32,
    height: i32,
) -> BTreeMap<i32, Vec<HoldingSpan>> {
    let mut events = BTreeMap::<i32, Vec<(i32, usize, bool)>>::new();
    for (id, &(_, c, r)) in sources.iter().enumerate() {
        for y in (c.y - r).max(0)..=(c.y + r).min(height - 1) {
            let dy = y - c.y;
            // The widest dx with dx² + dy² ≤ r².
            let dx = (r * r - dy * dy).max(0).isqrt();
            let (x0, x1) = ((c.x - dx).max(0), (c.x + dx + 1).min(width));
            if x0 < x1 {
                events
                    .entry(y)
                    .or_default()
                    .extend([(x0, id, true), (x1, id, false)]);
            }
        }
    }
    events
        .into_iter()
        .map(|(y, events)| (y, sweep_row(sources, y, events)))
        .collect()
}

/// Paints again only the stretch of each row that a changed source covers, and
/// keeps `totals` in step. `new` must hold every source that reaches one of
/// these stretches. A tile's owner depends on the sources covering it, by
/// distance and player alone, so the result equals a fresh `raster`.
pub(super) fn raster_changed<'a>(
    rows: &mut BTreeMap<i32, Vec<HoldingSpan>>,
    totals: &mut BTreeMap<PlayerId, u64>,
    changes: impl Iterator<Item = &'a (PlayerId, TileCoord, i32)>,
    new: &[(PlayerId, TileCoord, i32)],
    width: i32,
    height: i32,
) {
    let mut dirty = BTreeMap::<i32, Vec<(i32, i32)>>::new();
    let mut mark = |&(_, c, r): &(PlayerId, TileCoord, i32)| {
        for y in (c.y - r).max(0)..=(c.y + r).min(height - 1) {
            if let Some(span) = span_of(c, r, y, width) {
                dirty.entry(y).or_default().push(span);
            }
        }
    };
    for source in changes {
        mark(source);
    }
    for windows in dirty.values_mut() {
        windows.sort_unstable();
        let mut merged: Vec<(i32, i32)> = Vec::with_capacity(windows.len());
        for &(x0, x1) in windows.iter() {
            match merged.last_mut() {
                Some(last) if x0 <= last.1 => last.1 = last.1.max(x1),
                _ => merged.push((x0, x1)),
            }
        }
        *windows = merged;
    }
    if scanlines_fit(new, width, height) {
        return repaint(rows, totals, dirty, new, width, height);
    }
    // Events of each window, clipped to it, from the sources that reach it.
    let mut events = BTreeMap::<(i32, usize), Vec<(i32, usize, bool)>>::new();
    for (id, &(_, c, r)) in new.iter().enumerate() {
        let (top, bottom) = ((c.y - r).max(0), (c.y + r).min(height - 1));
        if top > bottom {
            continue;
        }
        for (&y, windows) in dirty.range(top..=bottom) {
            let Some((x0, x1)) = span_of(c, r, y, width) else {
                continue;
            };
            for (at, &(w0, w1)) in windows.iter().enumerate() {
                let (lo, hi) = (x0.max(w0), x1.min(w1));
                if lo < hi {
                    events
                        .entry((y, at))
                        .or_default()
                        .extend([(lo, id, true), (hi, id, false)]);
                }
            }
        }
    }
    for (y, windows) in dirty {
        let mut row = Vec::new();
        // What lies outside every window is unchanged.
        for span in rows.remove(&y).into_iter().flatten() {
            *totals.entry(span.player).or_default() -= (span.x1 - span.x0) as u64;
            let mut from = span.x0;
            for &(w0, w1) in &windows {
                if w1 <= from || w0 >= span.x1 {
                    continue;
                }
                if from < w0 {
                    row.push(HoldingSpan {
                        x0: from,
                        x1: w0,
                        ..span
                    });
                }
                from = from.max(w1);
            }
            if from < span.x1 {
                row.push(HoldingSpan { x0: from, ..span });
            }
        }
        for at in 0..windows.len() {
            if let Some(events) = events.remove(&(y, at)) {
                row.extend(sweep_row(new, y, events));
            }
        }
        coalesce(&mut row);
        for span in &row {
            *totals.entry(span.player).or_default() += (span.x1 - span.x0) as u64;
        }
        if !row.is_empty() {
            rows.insert(y, row);
        }
    }
}

// Each tile carries (squared distance, player). Ties within one player's
// sources cannot affect the wire spans. Keep the sparse sweep for small
// reports and for maps where making scratch space by axis would be costly.
fn scanlines_fit(sources: &SourcesSlice, width: i32, height: i32) -> bool {
    sources.len() >= 512
        && u32::try_from(sources.len()).is_ok()
        && (1..=65_536).contains(&width)
        && (1..=65_536).contains(&height)
        && sources.iter().all(|&(_, _, r)| (0..=255).contains(&r))
}

type SourcesSlice = [(PlayerId, TileCoord, i32)];

fn repaint(
    rows: &mut BTreeMap<i32, Vec<HoldingSpan>>,
    totals: &mut BTreeMap<PlayerId, u64>,
    dirty: BTreeMap<i32, Vec<(i32, i32)>>,
    sources: &SourcesSlice,
    width: i32,
    height: i32,
) {
    if dirty.is_empty() {
        return;
    }
    let mut by_row: Vec<Option<Vec<u32>>> = vec![None; height as usize];
    for &y in dirty.keys() {
        by_row[y as usize] = Some(Vec::new());
    }
    for (i, &(_, c, r)) in sources.iter().enumerate() {
        for y in (c.y - r).max(0)..=(c.y + r).min(height - 1) {
            if let Some(ids) = &mut by_row[y as usize] {
                ids.push(i as u32);
            }
        }
    }
    let mut line = vec![u32::MAX; width as usize];
    for (y, windows) in dirty {
        // Only the changed intervals will be read back. Previously painted
        // tiles outside these intervals are immaterial.
        for &(lo, hi) in &windows {
            line[lo as usize..hi as usize].fill(u32::MAX);
        }
        for &id in by_row[y as usize].as_deref().unwrap_or_default() {
            let (player, c, r) = sources[id as usize];
            let Some((lo, hi)) = span_of(c, r, y, width) else {
                continue;
            };
            let dy = y - c.y;
            for (at, tile) in line[lo as usize..hi as usize].iter_mut().enumerate() {
                let dx = lo + at as i32 - c.x;
                let key = (((dx * dx + dy * dy) as u32) << 16) | u32::from(player.0);
                *tile = (*tile).min(key);
            }
        }
        let mut row = Vec::new();
        for span in rows.remove(&y).into_iter().flatten() {
            *totals.entry(span.player).or_default() -= (span.x1 - span.x0) as u64;
            let mut from = span.x0;
            let first = windows.partition_point(|&(_, hi)| hi <= from);
            for &(lo, hi) in &windows[first..] {
                if lo >= span.x1 {
                    break;
                }
                if from < lo {
                    row.push(HoldingSpan {
                        x0: from,
                        x1: lo,
                        ..span
                    });
                }
                from = from.max(hi);
            }
            if from < span.x1 {
                row.push(HoldingSpan { x0: from, ..span });
            }
        }
        for (mut x, hi) in windows {
            while x < hi {
                let key = line[x as usize];
                let x0 = x;
                x += 1;
                if key == u32::MAX {
                    continue;
                }
                let player = PlayerId(key as u16);
                while x < hi && line[x as usize] != u32::MAX && line[x as usize] as u16 == player.0
                {
                    x += 1;
                }
                row.push(HoldingSpan {
                    player,
                    y,
                    x0,
                    x1: x,
                });
            }
        }
        coalesce(&mut row);
        for span in &row {
            *totals.entry(span.player).or_default() += (span.x1 - span.x0) as u64;
        }
        if !row.is_empty() {
            rows.insert(y, row);
        }
    }
}

/// The tiles a disc at `c` of radius `r` covers on row `y`, if any.
fn span_of(c: TileCoord, r: i32, y: i32, width: i32) -> Option<(i32, i32)> {
    let dy = y - c.y;
    // The widest dx with dx² + dy² ≤ r².
    let dx = (r * r - dy * dy).max(0).isqrt();
    let (x0, x1) = ((c.x - dx).max(0), (c.x + dx + 1).min(width));
    (x0 < x1).then_some((x0, x1))
}

/// One row: spans of a single owner directly, nearest-source splits where
/// players' discs overlap. Active sources are counted per player, so a
/// one-owner span costs no scan of everything active.
fn sweep_row(
    sources: &[(PlayerId, TileCoord, i32)],
    y: i32,
    mut events: Vec<(i32, usize, bool)>,
) -> Vec<HoldingSpan> {
    events.sort_unstable();
    let mut active = BTreeSet::<usize>::new();
    let mut owners = BTreeMap::<PlayerId, usize>::new();
    let mut row = Vec::new();
    let mut previous = 0;
    let key = |id: usize, x: i32| {
        let (player, c, _) = sources[id];
        let (dx, dy) = (i64::from(x - c.x), i64::from(y - c.y));
        (dx * dx + dy * dy, player, id)
    };
    for (x, id, add) in events {
        if previous < x
            && let Some(&first) = active.first()
        {
            if owners.len() == 1 {
                row.push(HoldingSpan {
                    player: sources[first].0,
                    y,
                    x0: previous,
                    x1: x,
                });
            } else {
                let mut segments = vec![(previous, x, first)];
                for &candidate in &active {
                    let mut next = Vec::new();
                    for (lo, hi, owner) in segments {
                        let wins = |at| key(candidate, at) < key(owner, at);
                        let left = wins(lo);
                        let right = wins(hi - 1);
                        if left == right {
                            next.push((lo, hi, if left { candidate } else { owner }));
                        } else {
                            let (mut a, mut b) = (lo + 1, hi - 1);
                            while a < b {
                                let mid = a + (b - a) / 2;
                                if wins(mid) == left {
                                    a = mid + 1;
                                } else {
                                    b = mid;
                                }
                            }
                            next.extend([
                                (lo, a, if left { candidate } else { owner }),
                                (a, hi, if right { candidate } else { owner }),
                            ]);
                        }
                    }
                    segments = next;
                }
                for (lo, hi, owner) in segments {
                    row.push(HoldingSpan {
                        player: sources[owner].0,
                        y,
                        x0: lo,
                        x1: hi,
                    });
                }
            }
        }
        let player = sources[id].0;
        if add {
            active.insert(id);
            *owners.entry(player).or_default() += 1;
        } else {
            active.remove(&id);
            if let Some(count) = owners.get_mut(&player) {
                *count -= 1;
                if *count == 0 {
                    owners.remove(&player);
                }
            }
        }
        previous = x;
    }
    coalesce(&mut row);
    row
}
