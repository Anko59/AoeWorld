//! Orders to raise an army (#2585).
use super::*;
use aoe_core::ArmyMix;

const PLAYER: PlayerId = PlayerId(0);
const MILITIA: u16 = UnitKind::Militia as u16;
const ARCHER: u16 = UnitKind::Archer as u16;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn build(world: &mut GameWorld, kind: BuildingKind, x: i32, y: i32) -> EntityId {
    let side = if kind == BuildingKind::House { 2 } else { 3 };
    let rect = TileRect::from_xywh(x, y, side, side);
    world.insert_building(PLAYER, kind, rect, true).unwrap()
}

/// A rich village in the Feudal Age with `houses`, a near and a far Barracks.
fn town(houses: i32) -> (GameWorld, TileCoord, [EntityId; 2]) {
    let (mut world, start) = crate::game_world::tests::snapshot_roundtrip::flat();
    world.initialize_village(PLAYER, start).unwrap();
    for house in 0..houses {
        build(
            &mut world,
            BuildingKind::House,
            start.x - 20 + 3 * house,
            start.y - 14,
        );
    }
    let near = build(&mut world, BuildingKind::Barracks, start.x + 10, start.y);
    let far = build(&mut world, BuildingKind::Barracks, start.x - 14, start.y);
    let state = world.economy.players.get_mut(&PLAYER).unwrap();
    state.age = Age::Feudal;
    state.stockpile = crate::Stockpile {
        food: 100_000,
        wood: 100_000,
        gold: 100_000,
        stone: 0,
    };
    (world, start, [near, far])
}

fn soldiers(world: &GameWorld, kind: UnitKind) -> Vec<crate::GameUnit> {
    let own = world
        .units()
        .filter(|u| u.player == PLAYER && u.kind == kind);
    own.map(|unit| unit.to_owned()).collect()
}

/// Runs until the orders are done, and long enough for the last men to arrive.
fn finish(world: &mut GameWorld) {
    for _ in 0..200 {
        advance(world, 100);
        if world.army_orders(PLAYER).0.is_empty() {
            advance(world, 1_000);
            return;
        }
    }
    panic!("unfinished: {:?}", world.army_orders(PLAYER));
}

#[test]
fn a_mix_grows_evenly_and_costs_what_its_men_cost() {
    let (mut world, start, _) = town(8);
    build(
        &mut world,
        BuildingKind::ArcheryRange,
        start.x + 10,
        start.y + 6,
    );
    let before = world.player_economy(PLAYER).unwrap().stockpile;
    let mix = ArmyMix::split(12, &[(MILITIA, 2), (ARCHER, 1)]);
    assert_eq!(mix.0, [(MILITIA, 8), (ARCHER, 4)]);
    world
        .issue_raise_army(PLAYER, at(start.x + 14, start.y + 14), &mix)
        .unwrap();
    let lines = world.army_orders(PLAYER).0.remove(0).lines;
    assert_eq!((lines[0].queued, lines[1].queued), (8, 4));
    let after = world.player_economy(PLAYER).unwrap().stockpile;
    let cost = |kind| world.player_unit_training(PLAYER, kind).unwrap().cost;
    let (militia, archer) = (cost(UnitKind::Militia), cost(UnitKind::Archer));
    assert_eq!(before.gold - after.gold, 8 * militia.gold + 4 * archer.gold);
    assert_eq!(before.food - after.food, 8 * militia.food + 4 * archer.food);
    assert_eq!(before.wood - after.wood, 8 * militia.wood + 4 * archer.wood);
}

#[test]
fn cancelling_pays_back_the_queues_and_keeps_the_men() {
    let (mut world, start, [barracks, _]) = town(10);
    world
        .issue_train(PLAYER, barracks, UnitKind::Militia)
        .unwrap();
    let gold = world.player_economy(PLAYER).unwrap().stockpile.gold;
    let place = at(start.x + 14, start.y + 14);
    let mix = ArmyMix(vec![(MILITIA, 30)]);
    let id = world.issue_raise_army(PLAYER, place, &mix).unwrap();
    assert_eq!(
        world.issue_cancel_army(PlayerId(1), id),
        Err(EconomyError::NotOwner)
    );
    advance(&mut world, 1_300);
    let trained = world.army_orders(PLAYER).0[0].lines[0].trained;
    assert!(trained > 0);
    world.issue_cancel_army(PLAYER, id).unwrap();
    assert!(world.army_orders(PLAYER).0.is_empty());
    let price = world.player_unit_training(PLAYER, UnitKind::Militia);
    let paid = gold - world.player_economy(PLAYER).unwrap().stockpile.gold;
    assert_eq!(paid, trained * price.unwrap().cost.gold);
    // The player's own man was trained first and nothing else is left.
    assert!(world.buildings().all(|b| b.production_queue.is_empty()));
    assert_eq!(
        soldiers(&world, UnitKind::Militia).len() as u32,
        trained + 1
    );
    assert!(world.issue_cancel_army(PLAYER, id).is_err());
}

#[test]
fn a_captured_barracks_trains_for_whoever_took_it() {
    let (mut world, start, [barracks, _]) = town(10);
    world
        .place_town_center(PlayerId(1), TileCoord::new(start.x + 40, start.y + 40))
        .unwrap();
    let place = at(start.x + 14, start.y + 14);
    let mix = ArmyMix(vec![(MILITIA, 5)]);
    world.issue_raise_army(PLAYER, place, &mix).unwrap();
    let head = &mut world.building_mut(barracks).unwrap().production_queue[0];
    head.progress_ticks = head.total_ticks - 1;
    assert!(world.convert_building(barracks, PlayerId(1)));
    finish(&mut world);
    assert_eq!(soldiers(&world, UnitKind::Militia).len(), 5);
}

#[test]
fn an_order_goes_on_after_a_load_exactly_as_without_one() {
    let (mut world, start, _) = town(10);
    let place = at(start.x + 14, start.y + 14);
    let mix = ArmyMix(vec![(MILITIA, 30)]);
    world.issue_raise_army(PLAYER, place, &mix).unwrap();
    advance(&mut world, 700);
    let snapshot = world.snapshot([0; 32]).unwrap();
    let bytes = postcard::to_allocvec(&snapshot).unwrap();
    let snapshot = postcard::from_bytes(&bytes).unwrap();
    let (mut loaded, _) = crate::game_world::tests::snapshot_roundtrip::flat();
    loaded
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(loaded.army_orders(PLAYER), world.army_orders(PLAYER));
    finish(&mut loaded);
    assert_eq!(soldiers(&loaded, UnitKind::Militia).len(), 30);
}

#[test]
fn impossible_orders_are_refused_and_change_nothing() {
    let (mut world, start, _) = town(2);
    let place = at(start.x + 14, start.y + 14);
    let before = world.canonical_hash();
    let refused = [
        ArmyMix(vec![]),
        ArmyMix(vec![(MILITIA, 0)]),
        ArmyMix(vec![(MILITIA, 1), (MILITIA, 2)]),
        ArmyMix(vec![(u16::MAX, 1)]),
        ArmyMix(vec![(MILITIA, 5), (ARCHER, 5)]),
    ];
    for mix in refused {
        assert!(world.issue_raise_army(PLAYER, place, &mix).is_err());
        assert_eq!(world.canonical_hash(), before, "{mix:?}");
    }
    let mix = ArmyMix(vec![(MILITIA, 1)]);
    assert!(world.issue_raise_army(PlayerId(9), place, &mix).is_err());
    assert!(world.army_orders(PLAYER).0.is_empty());
}

fn rich(world: &mut GameWorld, player: PlayerId, x: i32, y: i32) {
    world
        .place_town_center(player, TileCoord::new(x, y))
        .unwrap();
    let state = world.economy.players.get_mut(&player).unwrap();
    state.age = Age::Feudal;
    state.stockpile.food = 100_000;
    state.stockpile.gold = 100_000;
    state.population_cap = 100;
}

fn plain() -> GameWorld {
    let mut world =
        GameWorld::new(aoe_core::WorldConfig::new(1024, 1024, aoe_core::Seed(7)).unwrap()).unwrap();
    rich(&mut world, PLAYER, 10, 10);
    world
}

fn queued(world: &GameWorld, id: EntityId) -> usize {
    world.building(id).unwrap().production_queue.len()
}

#[test]
fn twelve_men_wait_nearby_instead_of_crossing_the_realm() {
    let mut world = plain();
    let near = [40, 60].map(|y| build(&mut world, BuildingKind::Barracks, 800, y));
    let far = [40, 60].map(|y| build(&mut world, BuildingKind::Barracks, 20, y));
    world
        .issue_raise_army(PLAYER, at(810, 51), &ArmyMix(vec![(MILITIA, 12)]))
        .unwrap();
    assert_eq!(near.map(|id| queued(&world, id)), [5, 5]);
    assert_eq!(far.map(|id| queued(&world, id)), [0, 0]);
    assert_eq!(world.route_metrics.army_route_queries, 2);
    assert_eq!(world.army_orders(PLAYER).0[0].lines[0].left(), 2);
    let ticks = world.building(near[0]).unwrap().production_queue[0].total_ticks;
    let second = world.config().tick_hz;
    advance(&mut world, ticks as u32 + second);
    assert_eq!(
        near.map(|id| world.building(id).unwrap().last_production_id),
        [6, 6]
    );
    assert_eq!(
        far.map(|id| world.building(id).unwrap().last_production_id),
        [0, 0]
    );
    assert_eq!(world.army_orders(PLAYER).0[0].lines[0].left(), 0);
    let [first, last] = world.army_orders(PLAYER).0[0].arrival_seconds.unwrap();
    assert!(first > 0 && last > first);
}

#[test]
fn new_barracks_takes_waiters_without_changing_the_payment_or_the_head() {
    let mut world = plain();
    let old = build(&mut world, BuildingKind::Barracks, 20, 40);
    world.issue_train(PLAYER, old, UnitKind::Militia).unwrap();
    let head = world.building(old).unwrap().production_queue[0];
    let stock = world.player_economy(PLAYER).unwrap().stockpile;
    let id = world
        .issue_raise_army(PLAYER, at(810, 51), &ArmyMix(vec![(MILITIA, 6)]))
        .unwrap();
    let paid = world.player_economy(PLAYER).unwrap().stockpile;
    let new = build(&mut world, BuildingKind::Barracks, 800, 40);
    let second = world.config().tick_hz;
    advance(&mut world, second - 1);
    assert_eq!(queued(&world, new), 0);
    advance(&mut world, 1);
    assert_eq!((queued(&world, old), queued(&world, new)), (1, 5));
    assert_eq!(world.army_orders(PLAYER).0[0].lines[0].left(), 1);
    // A personal order can still join the new queue.
    world.issue_train(PLAYER, new, UnitKind::Militia).unwrap();
    assert_eq!(queued(&world, new), 6);
    let personal = world.building(new).unwrap().production_queue[5].id;
    world
        .issue_cancel_production(PLAYER, new, personal, false)
        .unwrap();
    assert_eq!(world.army_orders(PLAYER).0[0].lines[0].wanted, 6);
    let current = world.building(old).unwrap().production_queue[0];
    assert_eq!(head.id, current.id);
    assert!(current.progress_ticks > 0);
    assert_eq!(world.player_economy(PLAYER).unwrap().stockpile, paid);
    world.issue_cancel_army(PLAYER, id).unwrap();
    assert_eq!(world.player_economy(PLAYER).unwrap().stockpile, stock);
}

#[test]
fn a_river_rules_out_the_closest_barracks_until_a_way_opens() {
    let mut world = super::super::bridges::river_fixture::river_width(true, 30..34);
    rich(&mut world, PLAYER, 10, 10);
    let across = build(&mut world, BuildingKind::Barracks, 26, 20);
    let stock = world.player_economy(PLAYER).unwrap().stockpile;
    world
        .issue_raise_army(PLAYER, at(36, 20), &ArmyMix(vec![(MILITIA, 2)]))
        .unwrap();
    assert_eq!(
        world.army_orders(PLAYER).0[0].waits,
        aoe_core::ArmyWait::NoRoute
    );
    assert_eq!(world.player_economy(PLAYER).unwrap().stockpile, stock);
    let same = build(&mut world, BuildingKind::Barracks, 52, 20);
    let second = world.config().tick_hz;
    advance(&mut world, second - 1);
    assert_eq!(queued(&world, same), 0);
    advance(&mut world, 1);
    assert_eq!((queued(&world, across), queued(&world, same)), (0, 2));
    assert_eq!(
        world.army_orders(PLAYER).0[0].waits,
        aoe_core::ArmyWait::Nothing
    );
}

#[test]
fn road_pace_can_beat_the_shorter_walk() {
    let mut world = plain();
    let road = build(&mut world, BuildingKind::Barracks, 10, 49);
    let field = build(&mut world, BuildingKind::Barracks, 80, 49);
    for x in 13..50 {
        world.road_finished(TileCoord::new(x, 50));
    }
    world
        .issue_raise_army(PLAYER, at(50, 50), &ArmyMix(vec![(MILITIA, 1)]))
        .unwrap();
    assert_eq!((queued(&world, road), queued(&world, field)), (1, 0));
}

#[test]
fn a_hundred_realms_price_one_walk_each_for_a_thousand_men() {
    let mut world = plain();
    for seat in 0..100 {
        let player = PlayerId(seat);
        let y = 10 + i32::from(seat) * 10;
        if seat > 0 {
            rich(&mut world, player, 10, y)
        }
        for x in [20, 900] {
            world
                .insert_building(
                    player,
                    BuildingKind::Barracks,
                    TileRect::from_xywh(x, y, 3, 3),
                    true,
                )
                .unwrap();
        }
        world
            .issue_raise_army(player, at(910, y), &ArmyMix(vec![(MILITIA, 10)]))
            .unwrap();
        let line = world.army_orders(player).0[0].lines[0];
        assert_eq!((line.queued, line.left()), (5, 5));
    }
    assert_eq!(world.route_metrics.army_route_queries, 100);
    let second = world.config().tick_hz;
    advance(&mut world, second);
    assert_eq!(world.route_metrics.army_route_queries, 200);
    for seat in 0..100 {
        let line = world.army_orders(PlayerId(seat)).0[0].lines[0];
        assert_eq!((line.queued, line.left()), (5, 5));
    }
}

#[test]
fn a_full_near_queue_is_worth_waiting_for_but_a_shorter_queue_can_win() {
    let mut world = plain();
    let near = build(&mut world, BuildingKind::Barracks, 800, 50);
    let far = build(&mut world, BuildingKind::Barracks, 20, 50);
    for _ in 0..VILLAGE_RULES.production_queue_limit {
        world.issue_train(PLAYER, near, UnitKind::Militia).unwrap();
    }
    world
        .issue_raise_army(PLAYER, at(810, 51), &ArmyMix(vec![(MILITIA, 1)]))
        .unwrap();
    assert_eq!(queued(&world, far), 0);
    assert_eq!(world.army_orders(PLAYER).0[0].lines[0].left(), 1);
    let middle = build(&mut world, BuildingKind::Barracks, 760, 50);
    let second = world.config().tick_hz;
    advance(&mut world, second - 1);
    assert_eq!(queued(&world, middle), 0);
    advance(&mut world, 1);
    assert_eq!(queued(&world, middle), 1);
    assert_eq!(queued(&world, near), VILLAGE_RULES.production_queue_limit);
}

#[test]
fn arrival_samples_include_the_wait_and_outlive_the_order() {
    let mut world = plain();
    let id = build(&mut world, BuildingKind::Barracks, 40, 50);
    world
        .issue_raise_army(PLAYER, at(60, 51), &ArmyMix(vec![(MILITIA, 1)]))
        .unwrap();
    let training = world.building(id).unwrap().production_queue[0].total_ticks;
    finish(&mut world);
    assert_eq!(world.route_metrics.army_arrivals, 1);
    assert!(world.route_metrics.army_arrival_ticks > training);
}

#[test]
fn the_exit_nearest_the_army_can_be_walled_off() {
    let mut world = plain();
    let barracks = build(&mut world, BuildingKind::Barracks, 40, 50);
    // The usual exit (43, 51) is open but sealed against the Barracks.
    for (x, y) in [(43, 50), (43, 52), (44, 50), (44, 51), (44, 52)] {
        world
            .insert_building(
                PLAYER,
                BuildingKind::PalisadeWall,
                TileRect::from_xywh(x, y, 1, 1),
                true,
            )
            .unwrap();
    }
    world
        .issue_raise_army(PLAYER, at(60, 51), &ArmyMix(vec![(MILITIA, 1)]))
        .unwrap();
    assert_eq!(queued(&world, barracks), 1);
    finish(&mut world);
    assert_eq!(world.route_metrics.army_arrivals, 1);
}

#[test]
fn a_new_barracks_beats_one_working_every_other_tick() {
    let mut world = plain();
    let slow = build(&mut world, BuildingKind::Barracks, 40, 50);
    let fast = build(&mut world, BuildingKind::Barracks, 53, 50);
    world.building_mut(slow).unwrap().upkeep_from = Some(0);
    world
        .economy
        .players
        .get_mut(&PLAYER)
        .unwrap()
        .wood_short_seconds = 1;
    world
        .issue_raise_army(PLAYER, at(47, 51), &ArmyMix(vec![(MILITIA, 1)]))
        .unwrap();
    assert_eq!((queued(&world, slow), queued(&world, fast)), (0, 1));
}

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
