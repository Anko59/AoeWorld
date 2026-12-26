use super::*;
use aoe_core::{Seed, WorldConfig};

#[test]
fn a_new_price_moves_the_same_tile_forward_without_reopening_a_worse_offer() {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    let nets = Nets::default();
    let refused = BTreeSet::new();
    let mut search = Search::new(&w, &refused, PlayerId(0), &nets, 0, (vec![], vec![]));
    search.boxes.push(TileRect::from_xywh(50, 60, 2, 2));
    search.boxes.push(TileRect::from_xywh(70, 60, 2, 2));
    let tile = TileCoord::new(48, 59);
    let from = Some(TileCoord::new(47, 59));
    search.reach(&w, &refused, None, tile, 23);
    search.reach(&w, &refused, from, tile, 23);
    assert!(search.ground.is_empty());
    search.reach(&w, &refused, from, tile, 15);
    assert_eq!(search.ground.len(), 1);
    assert_eq!(search.best.len(), 1);
    assert_eq!(search.best[&tile].cost, 15);
    assert_eq!(search.best[&tile].ahead, DIAGONAL + STRAIGHT);
    assert_eq!(search.queue.pop(), Some(Reverse((27, 15, tile))));
    assert_eq!(search.queue.pop(), Some(Reverse((35, 23, tile))));
    assert!(search.queue.is_empty());
}
