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
