use super::*;

#[test]
fn border_and_perimeter_visit_each_tile_in_row_order_even_on_thin_sites() {
    for w in [1, 2, 3, 4, 42] {
        for h in [1, 2, 3, 4, 42] {
            let r = TileRect::from_xywh(-2, 3, w, h);
            let mut inside = Vec::new();
            let mut outside = Vec::new();
            for y in r.min.y - 1..=r.max.y {
                for x in r.min.x - 1..=r.max.x {
                    let tile = TileCoord::new(x, y);
                    if !r.contains(tile) {
                        outside.push(tile);
                    } else if x == r.min.x || y == r.min.y || x + 1 == r.max.x || y + 1 == r.max.y {
                        inside.push(tile);
                    }
                }
            }
            assert_eq!(perimeter(r), outside);
            assert_eq!(border_tiles(r).collect::<Vec<_>>(), inside);
        }
    }
}
