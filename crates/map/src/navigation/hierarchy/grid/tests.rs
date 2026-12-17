use super::*;

fn grid() -> Grid {
    Grid {
        outgoing: Box::new([0; CELLS]),
        incoming: Box::new([0; CELLS]),
        mud: Box::new([false; CELLS]),
        open: Box::new([false; CELLS]),
        flat: false,
        uniform_height: true,
    }
}

#[test]
fn reverse_steps_keep_the_forward_destination_cost_and_direction() {
    let key = (-3, 5);
    for (direction, (dx, dy)) in OFFSETS.into_iter().enumerate() {
        let mut g = grid();
        let from = CELLS / 2 + 5;
        let a = tile(key, from);
        let b = TileCoord::new(a.x + dx, a.y + dy);
        let to = index(b);
        g.open[from] = true;
        g.open[to] = true;
        g.outgoing[from] = 1 << direction;
        g.mud[to] = true;
        g.index_edges();
        let price = step_cost(a, b, true);
        assert_eq!(g.costs(a, &|| false).unwrap()[to], price);
        assert_eq!(g.costs_to(b, &|| false).unwrap()[from], price);
        assert_eq!(g.costs(b, &|| false).unwrap()[from], u32::MAX);
        assert_eq!(g.costs_to(a, &|| false).unwrap()[to], u32::MAX);
        let (labels, count, links) = g.components();
        assert_eq!(count, 2);
        assert_eq!((labels[from], labels[to]), (1, 2));
        assert_eq!(links, [(1, 2)]);
    }
}

#[test]
fn reciprocal_islands_get_reverse_seed_order_even_if_their_rows_overlap() {
    let mut g = grid();
    let side = CHUNK_TILES as usize;
    for start in [0, side - 1, CELLS - side - 1] {
        g.open[start] = true;
        g.open[start + side] = true;
        g.outgoing[start] = 1 << 6;
        g.outgoing[start + side] = 1 << 1;
    }
    g.index_edges();
    let (labels, count, links) = g.components();
    assert_eq!(count, 3);
    assert!(links.is_empty());
    assert_eq!(
        (labels[side], labels[side - 1], labels[CELLS - 1]),
        (3, 2, 1)
    );
    let mut reference = [0; CELLS];
    assert_eq!(
        g.label_from(g.finish_order().into_iter().rev(), &mut reference),
        count
    );
    assert!(labels.iter().eq(&reference));
}

#[test]
fn flat_costs_require_all_steps_and_no_mud() {
    let mut g = grid();
    g.open.fill(true);
    for at in 0..CELLS {
        let p = tile((0, 0), at);
        for (dir, (dx, dy)) in OFFSETS.into_iter().enumerate() {
            if inside((0, 0), TileCoord::new(p.x + dx, p.y + dy)) {
                g.outgoing[at] |= 1 << dir;
            }
        }
    }
    g.index_edges();
    assert!(g.flat);
    assert_eq!(g.outgoing, g.incoming);
    g.mud[0] = true;
    g.index_edges();
    assert!(!g.flat);
    g.mud[0] = false;
    g.outgoing[0] &= !(1 << 7);
    g.index_edges();
    assert!(!g.flat);
    assert_ne!(g.outgoing, g.incoming);
}
