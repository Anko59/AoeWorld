use aoe_core::{TileCoord, gate_follows_y};

#[test]
fn a_gate_follows_the_wall_under_or_beside_it() {
    let at = TileCoord::new;
    let down = |tile: TileCoord| tile.x == 10 && (0..20).contains(&tile.y);
    let across = |tile: TileCoord| tile.y == 10 && (0..20).contains(&tile.x);
    // On the wall, beside it, and running on from its end.
    for tile in [at(10, 5), at(9, 5), at(11, 5), at(10, 19), at(10, 20)] {
        assert!(gate_follows_y(tile, 4, down), "{tile:?}");
    }
    for tile in [at(5, 10), at(5, 9), at(5, 11), at(19, 10), at(20, 10)] {
        assert!(!gate_follows_y(tile, 4, across), "{tile:?}");
    }
    assert!(!gate_follows_y(at(5, 5), 4, |_| false));
    // One lone piece is run on from; at a corner both ways are the wall's.
    assert!(gate_follows_y(at(5, 5), 4, |tile| tile == at(5, 4)));
    assert!(!gate_follows_y(at(5, 5), 4, |tile| tile == at(4, 5)));
}

#[test]
fn a_gate_in_a_gap_beside_a_corner_closes_the_gap() {
    // A wall along y = 10 with a gap at x = 6..=9, and one from its corner up.
    for corner in [4, 5, 10, 11] {
        let wall = |tile: TileCoord| {
            (tile.y == 10 && (4..20).contains(&tile.x) && !(6..10).contains(&tile.x))
                || (tile.x == corner && (0..=10).contains(&tile.y))
        };
        assert!(!gate_follows_y(TileCoord::new(6, 10), 4, wall), "{corner}");
        let turned = |tile: TileCoord| wall(TileCoord::new(tile.y, tile.x));
        assert!(gate_follows_y(TileCoord::new(10, 6), 4, turned), "{corner}");
    }
}
