use super::*;

#[test]
fn an_army_can_stand_beside_a_flag_on_a_building() {
    let mut world = plain();
    build(&mut world, BuildingKind::Barracks, 40, 50);
    build(&mut world, BuildingKind::House, 60, 50);
    world
        .issue_raise_army(PLAYER, at(60, 50), &ArmyMix(vec![(MILITIA, 2)]))
        .unwrap();
    finish(&mut world);
    let men = soldiers(&world, UnitKind::Militia);
    assert_eq!(men.len(), 2);
    for man in men {
        let tile = man.position.tile_floor();
        assert!(!world.economy.blocked_tiles.contains(&tile));
        assert!(tile.x.abs_diff(60).max(tile.y.abs_diff(50)) <= 3);
    }
}

#[test]
fn a_cut_crossing_refunds_a_finished_head_and_frees_the_personal_queue() {
    let mut world = plain();
    let barracks = build(&mut world, BuildingKind::Barracks, 40, 50);
    let stock = world.player_economy(PLAYER).unwrap().stockpile;
    world
        .issue_raise_army(PLAYER, at(60, 51), &ArmyMix(vec![(MILITIA, 1)]))
        .unwrap();
    world
        .issue_train(PLAYER, barracks, UnitKind::Militia)
        .unwrap();
    let personal = world.building(barracks).unwrap().production_queue[1];
    let head = &mut world.building_mut(barracks).unwrap().production_queue[0];
    head.progress_ticks = head.total_ticks - 1;
    for x in 59..=61 {
        for y in 50..=52 {
            if (x, y) != (60, 51) {
                world
                    .insert_building(
                        PLAYER,
                        BuildingKind::PalisadeWall,
                        TileRect::from_xywh(x, y, 1, 1),
                        true,
                    )
                    .unwrap();
            }
        }
    }
    advance(&mut world, 2);
    let b = world.building(barracks).unwrap();
    assert_eq!(b.production_queue.len(), 1);
    assert_eq!(b.production_queue[0].id, personal.id);
    assert!(b.production_queue[0].progress_ticks > 0);
    let report = &world.army_orders(PLAYER).0[0];
    assert_eq!(report.lines[0].left(), 1);
    assert_eq!(report.waits, aoe_core::ArmyWait::NoRoute);
    assert_eq!(
        world.player_economy(PLAYER).unwrap().stockpile.gold,
        stock.gold - personal.paid.gold
    );
}

#[test]
fn a_long_order_uses_a_distant_site_when_it_beats_the_later_starts() {
    let mut world = plain();
    let near = build(&mut world, BuildingKind::Barracks, 800, 50);
    let far = build(&mut world, BuildingKind::Barracks, 500, 50);
    world
        .issue_raise_army(PLAYER, at(810, 51), &ArmyMix(vec![(MILITIA, 100)]))
        .unwrap();
    assert_eq!((queued(&world, near), queued(&world, far)), (5, 5));
    assert_eq!(world.army_orders(PLAYER).0[0].lines[0].left(), 90);
}

#[test]
fn a_full_near_queue_does_not_hide_an_open_site_from_a_paid_waiter() {
    let mut world = plain();
    // Below the store that spoils, so that only payments change it.
    world
        .economy
        .players
        .get_mut(&PLAYER)
        .unwrap()
        .stockpile
        .food = 14_000;
    let far = build(&mut world, BuildingKind::Barracks, 20, 50);
    world.issue_train(PLAYER, far, UnitKind::Militia).unwrap();
    world
        .issue_raise_army(PLAYER, at(810, 51), &ArmyMix(vec![(MILITIA, 3)]))
        .unwrap();
    assert_eq!(queued(&world, far), 4);
    let near = build(&mut world, BuildingKind::Barracks, 800, 50);
    for _ in 0..VILLAGE_RULES.production_queue_limit {
        world.issue_train(PLAYER, near, UnitKind::Militia).unwrap();
    }
    let middle = build(&mut world, BuildingKind::Barracks, 380, 50);
    let balance = world.player_economy(PLAYER).unwrap().stockpile;
    let second = world.config().tick_hz;
    advance(&mut world, second);
    assert_eq!(queued(&world, near), VILLAGE_RULES.production_queue_limit);
    assert_eq!((queued(&world, far), queued(&world, middle)), (1, 3));
    assert_eq!(world.player_economy(PLAYER).unwrap().stockpile, balance);
}

#[test]
fn eighty_tiles_east_beats_sixty_five_diagonals_on_open_ground() {
    let mut world = plain();
    let diagonal = build(&mut world, BuildingKind::Barracks, 132, 132);
    let west = build(&mut world, BuildingKind::Barracks, 117, 199);
    world
        .issue_raise_army(PLAYER, at(200, 200), &ArmyMix(vec![(MILITIA, 1)]))
        .unwrap();
    assert_eq!((queued(&world, west), queued(&world, diagonal)), (1, 0));
}

#[test]
fn one_house_does_not_make_a_short_march_longer_than_a_distant_clear_one() {
    let mut world = plain();
    let diagonal = build(&mut world, BuildingKind::Barracks, 132, 132);
    let west = build(&mut world, BuildingKind::Barracks, 117, 199);
    build(&mut world, BuildingKind::House, 150, 200);
    world
        .issue_raise_army(PLAYER, at(200, 200), &ArmyMix(vec![(MILITIA, 1)]))
        .unwrap();
    assert_eq!((queued(&world, west), queued(&world, diagonal)), (1, 0));
}

#[test]
fn one_large_realm_prices_each_barracks_once_even_after_queues_fill() {
    let mut world = plain();
    let sites: Vec<_> = (0..100)
        .map(|i| build(&mut world, BuildingKind::Barracks, 400, 100 + 6 * i))
        .collect();
    world
        .economy
        .players
        .get_mut(&PLAYER)
        .unwrap()
        .population_cap = 1000;
    world
        .issue_raise_army(PLAYER, at(500, 400), &ArmyMix(vec![(MILITIA, 1_000_000)]))
        .unwrap();
    assert!(sites.iter().all(|&id| queued(&world, id) == 5));
    assert_eq!(world.army_orders(PLAYER).0[0].lines[0].left(), 999_500);
    assert_eq!(world.route_metrics.army_route_queries, 100);
    let second = world.config().tick_hz;
    advance(&mut world, second);
    assert_eq!(world.route_metrics.army_route_queries, 100);
}
