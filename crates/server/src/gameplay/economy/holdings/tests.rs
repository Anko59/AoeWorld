use super::*;
fn original(shapes: &[Held]) -> (u8, Vec<HoldingSpan>) {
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
    let mut coarse = Vec::new();
    for shift in 1..=7 {
        coarse = coarsen(shapes, 1 << shift);
        if coarse.len() <= bound {
            return (1 << shift, coarse);
        }
    }
    (128, coarse)
}

/// One owner per `cell` x `cell` tiles: the one holding most of them, the
/// lower id on a tie, and only where it holds a quarter of the cell, so a
/// border moves by less than a cell and a lone tile never paints one.
fn coarsen(shapes: &[Held], cell: i32) -> Vec<HoldingSpan> {
    // One flat list of (row, column, player, tiles), sorted once: no map or
    // per-cell allocation, linear in the pieces after the sort.
    let mut pieces = Vec::with_capacity(shapes.len() * 2);
    for span in shapes {
        let row = span.y.div_euclid(cell);
        for column in span.x0.div_euclid(cell)..=(span.x1 - 1).div_euclid(cell) {
            let tiles = span.x1.min((column + 1) * cell) - span.x0.max(column * cell);
            pieces.push((row, column, span.player, tiles as u32));
        }
    }
    pieces.sort_unstable_by_key(|&(row, column, player, _)| (row, column, player));
    let needed = ((cell * cell) as u32 / 4).max(1);
    let mut out: Vec<HoldingSpan> = Vec::new();
    let mut at = 0;
    while at < pieces.len() {
        let (row, column) = (pieces[at].0, pieces[at].1);
        let mut best: Option<(PlayerId, u32)> = None;
        while at < pieces.len() && (pieces[at].0, pieces[at].1) == (row, column) {
            let player = pieces[at].2;
            let mut held = 0;
            while at < pieces.len()
                && (pieces[at].0, pieces[at].1, pieces[at].2) == (row, column, player)
            {
                held += pieces[at].3;
                at += 1;
            }
            // Players come in ascending order, so a tie keeps the lower id.
            if best.is_none_or(|(_, most)| held > most) {
                best = Some((player, held));
            }
        }
        let Some((player, held)) = best else { continue };
        if held < needed {
            continue;
        }
        let (y, x0, x1) = (row * cell, column * cell, (column + 1) * cell);
        match out.last_mut() {
            Some(last) if last.y == y && last.player == player && last.x1 == x0 => last.x1 = x1,
            _ => out.push(HoldingSpan { player, y, x0, x1 }),
        }
    }
    out
}

#[test]
fn sparse_bands_match_sorted_votes_byte_for_byte() {
    let bytes = |(cell, shapes)| {
        aoe_protocol::encode_gameplay_server(&GameplayServerMessage::Holdings {
            revision: 1,
            tick: Tick(4),
            cell,
            shapes,
        })
        .unwrap()
    };
    // Two owners tie in each pair of rows. Gaps force several grid levels.
    let mut spans = Vec::new();
    for y in 0..1024 {
        for col in 0..73 {
            let x0 = col * 8;
            spans.push(Held {
                player: PlayerId(if y % 2 == 0 { 3 } else { 1 }),
                y,
                x0,
                x1: x0 + 4,
            });
        }
    }
    for n in [MAX_HOLDING_SPANS, MAX_HOLDING_SPANS + 1, spans.len()] {
        let expected = bytes(original(&spans[..n]));
        for workers in [1, 6] {
            let actual = rayon::ThreadPoolBuilder::new()
                .num_threads(workers)
                .build()
                .unwrap()
                .install(|| grid(&spans[..n]));
            assert!(actual.1.len() <= MAX_HOLDING_SPANS);
            assert_eq!(bytes(actual), expected);
        }
    }
    spans.reverse();
    assert_eq!(bytes(grid(&spans)), bytes(original(&spans)));
}
