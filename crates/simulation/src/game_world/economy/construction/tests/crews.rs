//! A player's repeated Shift placements with the same sixteen villagers.
use super::*;

fn finish(mixed: bool) -> (u32, Vec<usize>) {
    let mut w = GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap();
    let seat = PlayerId(0);
    w.set_human_seats(&[seat]);
    w.set_fog_disabled(true);
    w.initialize_village(seat, TileCoord::new(73, 73)).unwrap();
    let men: Vec<_> = (0..16)
        .map(|i| {
            let at = position(TileCoord::new(29 + (i % 8) * 3, 25 + i / 8)).unwrap();
            w.spawn_villager(seat, at).unwrap()
        })
        .collect();
    let state = w.economy.players.get_mut(&seat).unwrap();
    state.age = crate::Age::Castle;
    state.stockpile.wood = 2000;
    state.stockpile.stone = 2000;
    let sites: Vec<_> = (0..if mixed { 5 } else { 12 })
        .map(|i| {
            let (kind, at) = if mixed && i == 4 {
                (BuildingKind::Castle, TileCoord::new(37, 39))
            } else {
                (
                    BuildingKind::House,
                    TileCoord::new(30 + 6 * (i % 4), 30 + 6 * (i / 4)),
                )
            };
            w.issue_build(seat, &men, kind, at, i != 0).unwrap()
        })
        .collect();
    let initial = sites
        .iter()
        .map(|&id| w.economy.builders.assigned_count(id))
        .collect();
    for tick in 0..6000 {
        if sites
            .iter()
            .all(|&id| w.building(id).unwrap().is_complete())
        {
            return (tick, initial);
        }
        w.advance();
    }
    panic!("unfinished {initial:?}")
}

#[test]
fn crew_finishes_both_layouts() {
    let houses = finish(false);
    let mixed = finish(true);
    assert!(houses.1.iter().all(|&n| n > 0), "{houses:?} {mixed:?}");
    assert!(mixed.1[4] > mixed.1[0]);
    // The single-file crew took 3984 and 2122 ticks on these layouts.
    assert!(houses.0 < 3984, "{houses:?}");
    assert!(mixed.0 < 2122, "{mixed:?}");
}

#[test]
fn two_near_hands_split_then_take_the_closer_third_site() {
    let mut w = GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap();
    let seat = PlayerId(0);
    w.initialize_village(seat, TileCoord::new(73, 73)).unwrap();
    w.set_human_seats(&[seat]);
    w.set_fog_disabled(true);
    let mut hand = |x| {
        w.spawn_villager(seat, position(TileCoord::new(x, 29)).unwrap())
            .unwrap()
    };
    let east = hand(50);
    let west = hand(30);
    let mut house = |x, queued| {
        w.issue_build(
            seat,
            &[east, west],
            BuildingKind::House,
            TileCoord::new(x, 30),
            queued,
        )
        .unwrap()
    };
    let first = house(30, false);
    let second = house(50, true);
    let third = house(36, true);
    assert_eq!(w.economy.builders[&west].building, first);
    assert_eq!(w.economy.builders[&east].building, second);
    w.economy.buildings.get_mut(&first).unwrap().work_total = 3;
    for _ in 0..100 {
        w.advance();
        if w.building(first).unwrap().is_complete() {
            assert_eq!(w.economy.builders[&west].building, third);
            assert!(w.economy.builders[&west].queue.contains(&second));
            return;
        }
    }
    panic!("nearest house never finished");
}
