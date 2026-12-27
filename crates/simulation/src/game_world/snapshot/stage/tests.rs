use super::*;
use crate::LateGameSeat;
use aoe_core::{Seed, TileCoord};
use aoe_map::{MapPackage, MapRequest, ObjectKind};

/// A village of player 0 with a late-game seat around it, and the scout's tile.
fn seeded() -> GameWorld {
    let (mut world, scout) = GameWorld::default_with_village(Seed(7));
    let center = world.unit(scout).expect("scout").position.tile_floor();
    let seat = LateGameSeat {
        age: Age::Castle,
        villagers: 6,
        army: vec![(UnitKind::Champion, 4)],
        buildings: vec![(BuildingKind::House, 3)],
        radius: 14,
        stockpile: 321,
        ..LateGameSeat::default()
    };
    world
        .seed_late_game(PlayerId(0), center, &seat)
        .expect("seeded");
    world
}

/// The same map with nothing on it.
fn empty(like: &GameWorld) -> GameWorld {
    GameWorld::new(like.config()).expect("an empty world of the same map")
}

#[test]
fn stage_list_round_trips_through_an_empty_world_of_the_same_map() {
    let source = seeded();
    let list = source.stage_list();
    assert!(!list.units.is_empty() && !list.buildings.is_empty());
    let mut target = empty(&source);
    let applied = target.apply_stage_list(&list);
    assert_eq!(applied.buildings_skipped, 0, "{applied:?}");
    assert_eq!(applied.units_skipped, 0, "{applied:?}");
    let again = target.stage_list();
    assert_eq!(
        StageList { tick: 0, ..again },
        StageList { tick: 0, ..list }
    );
}

#[test]
fn stage_list_is_the_same_list_twice_and_survives_serde() {
    let world = seeded();
    let (first, second) = (world.stage_list(), world.stage_list());
    assert_eq!(first, second);
    assert_eq!(first.version, STAGE_VERSION);
    assert_eq!(first.tick, world.tick().0);
    let bytes = postcard::to_allocvec(&first).expect("encoded");
    assert_eq!(postcard::to_allocvec(&second).expect("encoded"), bytes);
    let back: StageList = postcard::from_bytes(&bytes).expect("decoded");
    assert_eq!(back, first);
}

#[test]
fn stage_list_keeps_each_players_age_and_stockpile() {
    let source = seeded();
    let list = source.stage_list();
    let owner = list
        .players
        .iter()
        .find(|player| player.player == PlayerId(0))
        .expect("player 0");
    assert_eq!(owner.age, Age::Castle);
    assert_eq!(owner.stockpile.wood, 321);
    let mut target = empty(&source);
    target.apply_stage_list(&list);
    let economy = target.player_economy(PlayerId(0)).expect("player 0 laid");
    assert_eq!(
        (economy.age, economy.stockpile),
        (Age::Castle, owner.stockpile)
    );
}

#[test]
fn a_villager_in_a_clearing_does_not_come_back_among_trees() {
    let package = MapPackage::new(1, MapRequest::default(), Vec::new()).expect("a map");
    let generator = package.generator();
    let mut source = GameWorld::from_map(package.clone()).expect("a world");
    let tree = (0..16)
        .flat_map(|y| (0..16).map(move |x| (x, y)))
        .flat_map(|(x, y)| generator.chunk(x, y).expect("a chunk").resources)
        .filter(|node| node.object == ObjectKind::Tree)
        .find(|node| {
            source
                .prepare_resource_depletion(node.id, node.initial_amount)
                .expect("a tree to fell")
                .commit();
            source.tile_passable(node.tile)
        })
        .expect("a tree on ground");
    let clearing = WorldPosition::from_tile_center(tree.tile).expect("a tile");
    source
        .spawn_villager(PlayerId(0), clearing)
        .expect("room where the tree stood");
    let list = source.stage_list();

    let mut target = GameWorld::from_map(package).expect("the same map");
    assert!(!target.tile_passable(tree.tile));
    let applied = target.apply_stage_list(&list);
    assert!(applied.resources_placed > 0, "{applied:?}");
    assert_eq!(
        (applied.resources_skipped, applied.units_moved),
        (0, 0),
        "{applied:?}"
    );
    assert_eq!(target.resource_remaining(tree.id), Some(0));
    assert_eq!(
        StageList {
            tick: 0,
            ..target.stage_list()
        },
        StageList { tick: 0, ..list }
    );
}

#[test]
fn a_unit_where_the_ground_has_no_room_goes_to_the_nearest_free_tile() {
    let source = seeded();
    let mut list = source.stage_list();
    let building = list.buildings[0].footprint;
    let corner = TileCoord::new(building.min.x, building.min.y);
    let inside = WorldPosition::from_tile_center(corner).expect("a tile");
    let mut target = empty(&source);
    // A unit inside a listed building's footprint (sheltered there in the game that wrote the list)
    // finds no room once the building stands: it is placed beside it, not lost (#1268).
    list.units.push(StageUnit {
        player: PlayerId(0),
        kind: UnitKind::Villager,
        position: inside,
    });
    let applied = target.apply_stage_list(&list);
    assert_eq!(applied.units_skipped, 0, "{applied:?}");
    assert_eq!(applied.units_moved, 1, "{applied:?}");
    assert_eq!(applied.units_placed, list.units.len());
    let moved = target
        .units()
        .filter(|unit| unit.kind == UnitKind::Villager)
        .map(|unit| unit.position.tile_floor())
        .filter(|tile| !building.contains(*tile))
        .min_by_key(|tile| (tile.x - corner.x).abs().max((tile.y - corner.y).abs()))
        .expect("the moved villager");
    assert!((moved.x - corner.x).abs().max((moved.y - corner.y).abs()) <= 12);
}

#[test]
fn a_unit_with_no_free_tile_near_is_skipped() {
    let source = seeded();
    let mut list = source.stage_list();
    let side = source.config().width_tiles;
    // Far off the map: neither its tile nor any within reach is ground.
    let off = WorldPosition::from_tile_center(TileCoord::new(side + 100, side + 100))
        .expect("a position");
    list.units.push(StageUnit {
        player: PlayerId(0),
        kind: UnitKind::Villager,
        position: off,
    });
    let applied = empty(&source).apply_stage_list(&list);
    assert_eq!(applied.units_skipped, 1, "{applied:?}");
    assert_eq!(applied.units_placed, list.units.len() - 1);
}

#[test]
fn the_stage_keeps_the_chosen_capital_and_a_fleeing_king_stays_outside() {
    let mut source = seeded();
    let player = PlayerId(0);
    let (king, Some(home)) = source.king(player).unwrap() else {
        panic!("no capital")
    };
    let capital = source.building(home).unwrap().footprint;
    let mut seated = empty(&source);
    seated.apply_stage_list(&source.stage_list());
    let (_, Some(restored)) = seated.king(player).unwrap() else {
        panic!("no seated King")
    };
    assert_eq!(seated.building(restored).unwrap().footprint, capital);
    source.issue_ungarrison(player, home, Some(king)).unwrap();
    let mut away = empty(&source);
    away.apply_stage_list(&source.stage_list());
    let (id, capital) = away.king(player).unwrap();
    assert_eq!(capital, None);
    assert_eq!(
        away.unit(id).unwrap().position,
        source.unit(king).unwrap().position
    );
}
