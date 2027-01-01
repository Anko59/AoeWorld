use super::*;
use aoe_core::WorldConfig;

#[test]
fn builder_finds_tied_sites_once_each_then_the_one_at_exact_reach() {
    let world = GameWorld::new(WorldConfig::default()).unwrap();
    let tile = TileCoord::new;
    let contacts = BTreeMap::from([
        (tile(56, 49), vec![EntityId(9)]),
        (tile(56, 51), vec![EntityId(7), EntityId(3)]),
        (tile(58, 50), vec![EntityId(7)]),
        (tile(60, 50), vec![EntityId(5)]),
        (tile(60, 51), vec![EntityId(2)]),
    ]);
    let mut walk = WalkOut::new(PlayerId(0), tile(50, 50), 10, contacts, 5).unwrap();
    let found = std::iter::from_fn(|| walk.next(&world)).collect::<Vec<_>>();
    assert_eq!(found, [EntityId(3), EntityId(7), EntityId(9), EntityId(5)]);
    // No westward detour can meet even the near edge of the box in time
    // from three tiles behind the builder.
    assert_eq!(walk.best[walk.index(tile(47, 50))], u32::MAX);
}

#[test]
fn a_builder_takes_an_open_site_before_a_closer_one_behind_a_wall() {
    let mut world = GameWorld::new(WorldConfig::default()).unwrap();
    let tile = TileCoord::new;
    for y in 48..=52 {
        world.economy.blocked_tiles.insert(tile(51, y));
    }
    let contacts = BTreeMap::from([
        (tile(52, 50), vec![EntityId(1)]),
        (tile(50, 54), vec![EntityId(2)]),
    ]);
    let mut walk = WalkOut::new(PlayerId(0), tile(50, 50), 10, contacts, 2).unwrap();
    assert_eq!(walk.next(&world), Some(EntityId(2)));
    assert_eq!(walk.next(&world), Some(EntityId(1)));
    assert_eq!(walk.next(&world), None);
}

#[test]
fn bounded_search_matches_walk_cost_order_with_and_without_detours() {
    let mut world = GameWorld::new(WorldConfig::default()).unwrap();
    let from = TileCoord::new(50, 50);
    for gap in 46..=54 {
        for y in 40..=60 {
            let at = TileCoord::new(53, y);
            if y == gap {
                world.economy.blocked_tiles.remove(&at);
            } else {
                world.economy.blocked_tiles.insert(at);
            }
        }
        let contacts = (0..15)
            .map(|i| (TileCoord::new(54 + i % 3, 43 + i), vec![EntityId(i as u32)]))
            .collect::<BTreeMap<_, _>>();
        let order = |guided: bool| {
            let mut walk =
                WalkOut::new(PlayerId(0), from, 10, contacts.clone(), contacts.len()).unwrap();
            if !guided {
                // With zero distance remaining everywhere the queue is
                // ordered only by walking cost, as in the original search.
                walk.low = TileCoord::new(40, 40);
                walk.high = TileCoord::new(60, 60);
            }
            std::iter::from_fn(|| walk.next(&world)).collect::<Vec<_>>()
        };
        assert_eq!(order(true), order(false), "gap at {gap}");
    }
}
