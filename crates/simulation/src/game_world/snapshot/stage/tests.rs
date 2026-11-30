use super::*;
use crate::LateGameSeat;
use aoe_core::{Seed, TileCoord};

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
fn stage_list_skips_a_unit_where_the_ground_has_no_room() {
    let source = seeded();
    let mut list = source.stage_list();
    let building = list.buildings[0].footprint;
    let inside = WorldPosition::from_tile_center(TileCoord::new(building.min.x, building.min.y))
        .expect("a tile");
    let mut target = empty(&source);
    // A unit inside a listed building's footprint finds no room once the building stands.
    list.units.push(StageUnit {
        player: PlayerId(0),
        kind: UnitKind::Villager,
        position: inside,
    });
    let applied = target.apply_stage_list(&list);
    assert_eq!(applied.units_skipped, 1, "{applied:?}");
    assert_eq!(applied.units_placed, list.units.len() - 1);
}
