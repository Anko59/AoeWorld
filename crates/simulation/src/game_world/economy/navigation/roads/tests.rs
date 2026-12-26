use super::*;

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord::new(x, y)
}

fn line(roads: &mut Roads, from: TileCoord, to: TileCoord) {
    let (dx, dy) = ((to.x - from.x).signum(), (to.y - from.y).signum());
    let mut tile = from;
    roads.insert(tile);
    while tile != to {
        tile = at(tile.x + dx, tile.y + dy);
        roads.insert(tile);
    }
}

fn way(
    roads: &Roads,
    from: TileCoord,
    to: TileCoord,
    clear: &dyn Fn(TileCoord, TileCoord) -> bool,
) -> Option<RoadWay> {
    RoadSearch {
        roads,
        from,
        to,
        clear,
    }
    .way(straight_cost(from, to))
    .0
}

#[test]
fn a_slanting_road_is_found_at_the_first_attempt() {
    // It clips the corner of a cell every eight tiles.
    let mut roads = Roads::default();
    line(&mut roads, at(3, 0), at(200, 197));
    let search = RoadSearch {
        roads: &roads,
        from: at(3, 0),
        to: at(200, 197),
        clear: &|_, _| true,
    };
    let walk = straight_cost(search.from, search.to);
    let chain = search.chain(walk, &BTreeSet::new(), &mut 0).unwrap();
    assert!(search.tiles(&chain, &mut 0).is_ok());
    let (way, work) = search.way(walk);
    assert_eq!(way.unwrap().turns, [at(3, 0), at(200, 197)]);
    // Each patch and each tile once.
    assert!(work < 300, "{work}");
}

#[test]
fn a_road_beside_the_way_is_taken_and_one_too_far_aside_is_not() {
    let mut roads = Roads::default();
    line(&mut roads, at(10, 20), at(110, 20));
    let near = way(&roads, at(10, 26), at(110, 26), &|_, _| true).unwrap();
    let (first, last) = (near.turns[0], near.turns[near.turns.len() - 1]);
    assert_eq!((first.y, last.y), (20, 20));
    // It is joined and left on the slant, not square to the way.
    assert!((14..=18).contains(&first.x), "{near:?}");
    assert!((102..=106).contains(&last.x), "{near:?}");
    assert_eq!(near.cost, road_cost(straight_cost(first, last)));
    assert!(way(&roads, at(10, 90), at(110, 90), &|_, _| true).is_none());
}

#[test]
fn a_bent_road_is_followed_through_every_turn() {
    let mut roads = Roads::default();
    line(&mut roads, at(10, 20), at(50, 20));
    line(&mut roads, at(50, 20), at(70, 40));
    line(&mut roads, at(70, 40), at(120, 40));
    let way = way(&roads, at(10, 20), at(120, 40), &|_, _| true).unwrap();
    assert_eq!(way.turns, [at(10, 20), at(50, 20), at(70, 40), at(120, 40)]);
}

#[test]
fn a_closed_road_sends_the_march_by_the_other_one() {
    let mut roads = Roads::default();
    line(&mut roads, at(10, 20), at(110, 20));
    line(&mut roads, at(10, 32), at(110, 32));
    let (from, to) = (at(10, 24), at(110, 24));
    assert_eq!(way(&roads, from, to, &|_, _| true).unwrap().turns[0].y, 20);
    let wall = |a: TileCoord, b: TileCoord| !(a.y < 26 && a.x.max(b.x) == 60);
    assert_eq!(way(&roads, from, to, &wall).unwrap().turns[0].y, 32);
}

#[test]
fn a_removed_tile_opens_a_gap_and_a_new_one_closes_it() {
    let mut roads = Roads::default();
    line(&mut roads, at(10, 20), at(110, 20));
    let (from, to) = (at(10, 20), at(110, 20));
    let whole = way(&roads, from, to, &|_, _| true).unwrap();
    assert_eq!(whole.turns, [from, to]);
    roads.remove(&at(60, 20));
    assert_ne!(way(&roads, from, to, &|_, _| true), Some(whole.clone()));
    roads.insert(at(60, 20));
    assert_eq!(way(&roads, from, to, &|_, _| true), Some(whole));
}

#[test]
fn the_road_index_lists_only_populated_cells_and_forgets_the_last_tile() {
    let mut roads = Roads::default();
    let cells = |roads: &Roads| {
        roads
            .cells(at(31, 31), 10 * 1024, |_, _| true)
            .collect::<Vec<_>>()
    };
    assert!(roads.insert(at(31, 31)));
    assert!(!roads.insert(at(30, 30)));
    assert!(!roads.insert(at(8, 24)));
    assert!(roads.insert(at(32, 32)));
    assert!(roads.insert(at(4096, 32)));
    assert!(roads.insert(at(32, 4096)));
    assert_eq!(cells(&roads), [at(1, 3), at(3, 3), at(4, 4)]);
    assert_eq!(roads.patches(at(3, 3))[0].links.len(), 1);
    roads.remove(&at(32, 32));
    assert!(roads.patches(at(3, 3))[0].links.is_empty());
    roads.remove(&at(31, 31));
    assert_eq!(cells(&roads), [at(1, 3), at(3, 3)]);
    roads.remove(&at(30, 30));
    assert_eq!(cells(&roads), [at(1, 3)]);
    roads.remove(&at(8, 24));
    assert!(cells(&roads).is_empty());
    assert!(roads.insert(at(31, 31)));
    assert!(roads.insert(at(32, 32)));
    assert_eq!(roads.patches(at(3, 3))[0].links.len(), 1);
}
