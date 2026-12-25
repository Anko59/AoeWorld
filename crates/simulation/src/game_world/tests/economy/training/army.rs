//! Orders to raise an army (#2585).
use super::*;
use aoe_core::{ArmyMix, ArmyWait};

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

fn near(unit: &crate::GameUnit, place: WorldPosition, tiles: i32) -> bool {
    let (a, b) = (unit.position.tile_floor(), place.tile_floor());
    (a.x - b.x).abs() <= tiles && (a.y - b.y).abs() <= tiles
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
fn an_army_larger_than_all_queues_gathers_and_leaves_the_rest_alone() {
    let (mut world, start, [barracks, far]) = town(10);
    let (place, rally) = (
        at(start.x + 14, start.y + 14),
        at(start.x + 18, start.y - 6),
    );
    let target = crate::RallyTarget::Ground(rally);
    world.issue_set_rally(PLAYER, barracks, target).unwrap();
    world
        .issue_train(PLAYER, barracks, UnitKind::Militia)
        .unwrap();
    let own = world.building(barracks).unwrap().production_queue[0];
    let rallied = world.building(barracks).unwrap().rally_point;

    let id = world
        .issue_raise_army(PLAYER, place, &ArmyMix(vec![(MILITIA, 40)]))
        .unwrap();
    let report = &world.army_orders(PLAYER).0[0];
    assert_eq!((report.id, report.lines[0].wanted), (id, 40));
    assert_eq!(report.lines[0].queued, 10, "five in each of two queues");
    let queue = &world.building(barracks).unwrap().production_queue;
    assert_eq!(
        (queue.len(), queue[0]),
        (6, own),
        "earlier entries come first"
    );

    finish(&mut world);
    let men = soldiers(&world, UnitKind::Militia);
    assert_eq!(men.len(), 41);
    assert_eq!(men.iter().filter(|m| near(m, place, 5)).count(), 40);
    assert_eq!(men.iter().filter(|m| near(m, rally, 2)).count(), 1);
    assert_eq!(world.building(barracks).unwrap().rally_point, rallied);
    assert_eq!(world.building(far).unwrap().rally_point, None);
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
fn an_order_waits_for_gold_and_houses_and_then_goes_on() {
    let (mut world, start, _) = town(0);
    world
        .economy
        .players
        .get_mut(&PLAYER)
        .unwrap()
        .stockpile
        .gold = 0;
    let place = at(start.x + 14, start.y + 14);
    let mix = ArmyMix(vec![(MILITIA, 12)]);
    world.issue_raise_army(PLAYER, place, &mix).unwrap();
    assert_eq!(world.army_orders(PLAYER).0[0].waits, ArmyWait::Gold);
    world
        .economy
        .players
        .get_mut(&PLAYER)
        .unwrap()
        .stockpile
        .gold = 10_000;
    advance(&mut world, 40);
    let report = world.army_orders(PLAYER).0.remove(0);
    assert_eq!(report.waits, ArmyWait::Houses, "one place is left");
    advance(&mut world, 2_000);
    assert_eq!(world.army_orders(PLAYER).0[0].waits, ArmyWait::Houses);
    for house in 0..4 {
        build(
            &mut world,
            BuildingKind::House,
            start.x + 3 * house,
            start.y - 14,
        );
    }
    finish(&mut world);
    assert_eq!(soldiers(&world, UnitKind::Militia).len(), 12);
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
fn a_man_taken_out_of_a_queue_is_wanted_no_more_and_a_fallen_barracks_is_replaced() {
    let (mut world, start, [barracks, far]) = town(10);
    let place = at(start.x + 14, start.y + 14);
    let mix = ArmyMix(vec![(MILITIA, 30)]);
    world.issue_raise_army(PLAYER, place, &mix).unwrap();
    let last = world.building(barracks).unwrap().production_queue[4].id;
    world
        .issue_cancel_production(PLAYER, barracks, last, false)
        .unwrap();
    assert_eq!(world.army_orders(PLAYER).0[0].lines[0].wanted, 29);
    world.destroy_building(barracks);
    advance(&mut world, 20);
    let line = world.army_orders(PLAYER).0[0].lines[0];
    assert_eq!((line.wanted, line.queued), (29, 5), "only {far:?} is left");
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
fn a_free_general_leads_the_army() {
    let (mut world, start, _) = town(10);
    let home = at(start.x + 4, start.y + 12);
    let general = world.spawn_kind(PLAYER, UnitKind::General, home).unwrap();
    let adopted = world.economy.generals.controlled.len();
    assert!(adopted <= 1, "the scout of the village at most");
    let place = at(start.x + 16, start.y + 16);
    let mix = ArmyMix(vec![(MILITIA, 12)]);
    world.issue_raise_army(PLAYER, place, &mix).unwrap();
    advance(&mut world, 1_300);
    assert_eq!(world.army_orders(PLAYER).0[0].generals, 1);
    finish(&mut world);
    let led = &world.economy.generals.controlled;
    for man in soldiers(&world, UnitKind::Militia) {
        assert_eq!(led.get(&man.id), Some(&general));
    }
    let leader = world.unit(general).unwrap();
    assert!(
        near(&leader, place, 8),
        "{:?}",
        leader.position.tile_floor()
    );
}

#[test]
fn an_order_goes_on_after_a_load_exactly_as_without_one() {
    let (mut world, start, _) = town(10);
    let place = at(start.x + 14, start.y + 14);
    let mix = ArmyMix(vec![(MILITIA, 30)]);
    world.issue_raise_army(PLAYER, place, &mix).unwrap();
    advance(&mut world, 700);
    let snapshot = world.snapshot([0; 32]).unwrap();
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

/// Every man stands in a queue already when raiders burn the houses.
#[test]
fn an_order_whose_last_men_lost_their_houses_says_so() {
    let (mut world, start, _) = town(2);
    let place = at(start.x + 14, start.y + 14);
    let mix = ArmyMix(vec![(MILITIA, 4)]);
    world.issue_raise_army(PLAYER, place, &mix).unwrap();
    let report = world.army_orders(PLAYER).0.remove(0);
    assert_eq!(
        (report.lines[0].queued, report.waits),
        (4, ArmyWait::Nothing)
    );
    let buildings = &world.economy.buildings;
    let houses: Vec<EntityId> = buildings
        .iter()
        .filter(|(_, b)| matches!(b.kind, BuildingKind::House | BuildingKind::TownCenter))
        .map(|(id, _)| *id)
        .collect();
    for id in houses {
        world.destroy_building(id);
    }
    advance(&mut world, 40);
    assert_eq!(world.army_orders(PLAYER).0[0].waits, ArmyWait::Houses);
    for house in 0..2 {
        let x = start.x + 3 * house;
        build(&mut world, BuildingKind::House, x, start.y - 14);
    }
    finish(&mut world);
    assert_eq!(soldiers(&world, UnitKind::Militia).len(), 4);
}

fn castle_age(world: &mut GameWorld) {
    for age in [crate::Tech::FeudalAge, crate::Tech::CastleAge] {
        world.complete_research(PLAYER, age, &mut Vec::new());
    }
}

/// A Town Center holds one Steward: the second waits until the first has left,
/// and the soldiers of the same army do not wait for either.
#[test]
fn a_manager_only_one_building_can_hold_does_not_stop_the_army() {
    let (mut world, start, _) = town(4);
    castle_age(&mut world);
    let place = at(start.x + 14, start.y + 14);
    let steward = UnitKind::Steward as u16;
    let alone = ArmyMix(vec![(steward, 3)]);
    let id = world.issue_raise_army(PLAYER, place, &alone).unwrap();
    let report = world.army_orders(PLAYER).0.remove(0);
    assert_eq!(
        (report.lines[0].queued, report.waits),
        (1, ArmyWait::Producer)
    );
    world.issue_cancel_army(PLAYER, id).unwrap();

    let mix = ArmyMix(vec![(steward, 3), (MILITIA, 4)]);
    world.issue_raise_army(PLAYER, place, &mix).unwrap();
    let report = world.army_orders(PLAYER).0.remove(0);
    let queued: Vec<_> = report.lines.iter().map(|line| line.queued).collect();
    assert_eq!(queued, [1, 4]);
    finish(&mut world);
    assert_eq!(soldiers(&world, UnitKind::Militia).len(), 4);
    assert_eq!(soldiers(&world, UnitKind::Steward).len(), 3);
}

/// A councillor sits down in the Palace at once: he counts, and the army
/// gathers without him.
#[test]
fn a_councillor_counts_and_keeps_his_seat() {
    let (mut world, start, _) = town(4);
    castle_age(&mut world);
    let rect = TileRect::from_xywh(start.x - 4, start.y + 12, 5, 5);
    let palace = world
        .insert_building(PLAYER, BuildingKind::Wonder, rect, true)
        .unwrap();
    let place = at(start.x + 14, start.y + 14);
    let chancellor = UnitKind::Chancellor;
    let mix = ArmyMix(vec![(chancellor as u16, 1), (MILITIA, 3)]);
    world.issue_raise_army(PLAYER, place, &mix).unwrap();
    finish(&mut world);
    let seats = &world.building(palace).unwrap().garrison;
    assert!(seats.iter().any(|seat| seat.unit.kind == chancellor));
    let men = soldiers(&world, UnitKind::Militia);
    assert_eq!(men.len(), 3);
    assert!(men.iter().all(|man| near(man, place, 3)));
}

/// A General whom the player sends somewhere is not free, however empty his
/// army is; the soldiers gather without him.
#[test]
fn a_general_under_orders_of_the_player_is_left_alone() {
    let (mut world, start, _) = town(10);
    let home = at(start.x + 4, start.y + 12);
    let general = world.spawn_kind(PLAYER, UnitKind::General, home).unwrap();
    let place = at(start.x + 16, start.y + 16);
    let mix = ArmyMix(vec![(MILITIA, 12)]);
    world.issue_raise_army(PLAYER, place, &mix).unwrap();
    let ends = [at(start.x - 16, start.y + 12), home];
    let (mut walks, mut target) = (0, home);
    while soldiers(&world, UnitKind::Militia).is_empty() {
        let leader = world.unit(general).unwrap();
        if !world.general_has_owner_order(leader) {
            target = ends[walks % 2];
            world.issue_general_move(PLAYER, general, target).unwrap();
            walks += 1;
        }
        world.advance();
        assert!(world.tick().0 < 5_000, "no soldier was trained");
    }
    let man = soldiers(&world, UnitKind::Militia).remove(0);
    assert!(!world.economy.generals.controlled.contains_key(&man.id));
    assert_eq!(world.army_orders(PLAYER).0[0].generals, 0);
    let leader = world.unit(general).unwrap();
    assert!(world.general_has_owner_order(leader), "he walks on");
    advance(&mut world, 60);
    let leader = world.unit(general).unwrap();
    assert!(!near(&leader, place, 8), "he goes to {target:?}");
}

#[test]
fn a_fallen_general_leads_nobody() {
    let (mut world, start, _) = town(10);
    let home = at(start.x + 4, start.y + 12);
    let general = world.spawn_kind(PLAYER, UnitKind::General, home).unwrap();
    let place = at(start.x + 16, start.y + 16);
    let mix = ArmyMix(vec![(MILITIA, 12)]);
    world.issue_raise_army(PLAYER, place, &mix).unwrap();
    advance(&mut world, 1_300);
    assert_eq!(world.army_orders(PLAYER).0[0].generals, 1);
    world.kill_unit(world.lookup[&general]);
    assert_eq!(world.army_orders(PLAYER).0[0].generals, 0);
}
