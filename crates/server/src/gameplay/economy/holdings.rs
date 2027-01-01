use aoe_core::{PlayerId, Tick};
use aoe_protocol::{GameplayServerMessage, HoldingSpan, MAX_HOLDING_SPANS};
use aoe_simulation::{HoldingSpan as Held, LandControl};

pub(crate) fn message(land: &LandControl, revision: u64, tick: Tick) -> GameplayServerMessage {
    let (cell, shapes) = grid(&land.shapes);
    GameplayServerMessage::Holdings {
        revision,
        tick,
        shapes,
        cell,
    }
}

/// Land that fits the wire bound goes out exact. Anything wider is drawn on the
/// finest power-of-two grid that fits, so every realm stays visible everywhere
/// and detail only falls with the amount of land, never by skipping rows.
/// Cells go up to 128 tiles a side (the `u8` of the wire), which fits the
/// bound on any map a match can start on.
fn grid(shapes: &[Held]) -> (u8, Vec<HoldingSpan>) {
    let bound = MAX_HOLDING_SPANS;
    if shapes.len() <= bound {
        let exact = shapes.iter().map(|s| HoldingSpan {
            player: s.player,
            y: s.y,
            x0: s.x0,
            x1: s.x1,
        });
        return (1, exact.collect());
    }
    // Adjacent cells can coalesce even when the input has many gaps.
    // Span count alone cannot rule out any finer grid.
    let mut sorted;
    let shapes = if shapes.is_sorted_by_key(|s| s.y) {
        shapes
    } else {
        sorted = shapes.to_vec();
        sorted.sort_unstable_by_key(|s| s.y);
        &sorted
    };
    let mut coarse = Vec::new();
    for shift in 1..=7 {
        coarse = coarsen(shapes, 1 << shift, bound);
        if coarse.len() <= bound {
            return (1 << shift, coarse);
        }
    }
    (128, coarse)
}

/// One owner per `cell` x `cell` tiles: the one holding most of them, the
/// lower id on a tie, and only where it holds a quarter of the cell, so a
/// border moves by less than a cell and a lone tile never paints one.
fn coarsen(shapes: &[Held], cell: i32, bound: usize) -> Vec<HoldingSpan> {
    use rayon::prelude::*;
    if shapes.len() <= 65536 {
        return coarse_rows(shapes, cell, bound);
    }
    // On the observer's whole map, the coarser levels still need almost
    // every input span. Cut only between complete rows of this output
    // grid. The ordered join cannot split a tie or a contiguous run.
    let mut rest = shapes;
    let mut result = Vec::new();
    while !rest.is_empty() {
        let mut blocks = Vec::new();
        // Most maps that need coarsening fail the finer levels quickly.
        // Bound speculative work before the first check against the wire limit.
        let batch = if result.is_empty() { 4 } else { 12 };
        let size = if cell <= 8 { 4096 } else { 8192 };
        while !rest.is_empty() && blocks.len() < batch {
            let end = if rest.len() > size {
                let band = rest[size - 1].y.div_euclid(cell);
                size + rest[size..].partition_point(|s| s.y.div_euclid(cell) == band)
            } else {
                rest.len()
            };
            blocks.push(&rest[..end]);
            rest = &rest[end..];
        }
        let pieces = aoe_simulation::workers::collect(
            blocks
                .into_par_iter()
                .map(|block| coarse_rows(block, cell, bound)),
            1,
        );
        for rows in pieces {
            result.extend(rows);
            if result.len() > bound && cell < 128 {
                result.truncate(bound + 1);
                return result;
            }
        }
    }
    result
}

fn coarse_rows(shapes: &[Held], cell: i32, bound: usize) -> Vec<HoldingSpan> {
    // Make each coarse row definitive before reading the next. As soon
    // as one more span than the wire limit is known the scale cannot fit.
    let mut out: Vec<HoldingSpan> = Vec::new();
    let needed = ((cell * cell) as u32 / 4).max(1);
    // Most cells are wholly inside a kingdom. Only a border needs a list.
    struct Column {
        first: PlayerId,
        count: u32,
        others: Vec<(PlayerId, u32)>,
    }
    let mut columns = Vec::<Column>::new();
    let mut touched = Vec::new();
    let shift = cell.trailing_zeros();
    let base = shapes
        .iter()
        .map(|s| s.x0)
        .min()
        .unwrap_or(0)
        .div_euclid(cell);
    for band in shapes.chunk_by(|a, b| a.y >> shift == b.y >> shift) {
        let y = (band[0].y >> shift) * cell;
        for span in band {
            for col in (span.x0 >> shift)..=((span.x1 - 1) >> shift) {
                let x = col * cell;
                let n = (span.x1.min(x + cell) - span.x0.max(x)) as u32;
                let at = (col - base) as usize;
                if at >= columns.len() {
                    columns.resize_with(at + 1, || Column {
                        first: span.player,
                        count: 0,
                        others: Vec::new(),
                    });
                }
                let bucket = &mut columns[at];
                if bucket.count == 0 {
                    touched.push(at);
                    bucket.first = span.player;
                }
                if bucket.first == span.player {
                    bucket.count += n;
                } else if let Some((_, held)) = bucket
                    .others
                    .iter_mut()
                    .find(|(owner, _)| *owner == span.player)
                {
                    *held += n;
                } else {
                    bucket.others.push((span.player, n));
                }
            }
        }
        touched.sort_unstable();
        for at in touched.drain(..) {
            let bucket = &mut columns[at];
            let (mut player, mut held) = (bucket.first, std::mem::take(&mut bucket.count));
            for (p, n) in bucket.others.drain(..) {
                if n > held || (n == held && p < player) {
                    (player, held) = (p, n);
                }
            }
            if held < needed {
                continue;
            }
            let x0 = (at as i32 + base) * cell;
            let x1 = x0 + cell;
            match out.last_mut() {
                Some(last) if last.y == y && last.player == player && last.x1 == x0 => last.x1 = x1,
                _ => out.push(HoldingSpan { player, y, x0, x1 }),
            }
            if out.len() > bound && cell < 128 {
                return out;
            }
        }
    }
    out
}

#[path = "holdings/tests.rs"]
#[cfg(test)]
mod tests;
