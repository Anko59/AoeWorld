use super::*;
use aoe_map::*;

#[path = "bridge_fixture.rs"]
pub(super) mod river_fixture;
use river_fixture::{clear_nodes, river_lane, river_width, rivers_sized};

#[path = "bridges/angles.rs"]
mod angles;
#[path = "bridges/army.rs"]
mod army;
#[path = "bridges/bridge_queue_tests.rs"]
mod bridge_queue_tests;
#[path = "bridges/head_on.rs"]
mod head_on;
#[path = "bridges/occupancy.rs"]
mod occupancy;
#[path = "bridges/off_lane.rs"]
mod off_lane;
#[path = "bridges/snapshot.rs"]
mod snapshot;

fn setup_axis(horizontal: bool) -> (GameWorld, EntityId) {
    setup_world(river_width(horizontal, 30..34), horizontal)
}

fn setup_world(mut world: GameWorld, horizontal: bool) -> (GameWorld, EntityId) {
    world
        .place_town_center(PlayerId(0), TileCoord::new(10, 10))
        .unwrap();
    let player = world.economy.players.get_mut(&PlayerId(0)).unwrap();
    player.age = crate::Age::Feudal;
    player.stockpile = Stockpile {
        wood: 2_000,
        stone: 2_000,
        ..Default::default()
    };
    fixture::survey(
        &mut world,
        PlayerId(0),
        if horizontal {
            TileCoord::new(32, 20)
        } else {
            TileCoord::new(20, 32)
        },
        10,
    );
    let worker = world
        .spawn_villager(
            PlayerId(0),
            WorldPosition::from_tile_center(if horizontal {
                TileCoord::new(28, 20)
            } else {
                TileCoord::new(20, 28)
            })
            .unwrap(),
        )
        .unwrap();
    world.prepare_navigation(&|| false).unwrap();
    (world, worker)
}

fn setup() -> (GameWorld, EntityId) {
    setup_axis(true)
}

#[test]
fn army_attack_orders_use_live_bridge_components_instead_of_static_island_proofs() {
    let (mut world, worker) = setup();
    world
        .issue_build_bridge(
            PlayerId(0),
            &[worker],
            TileCoord::new(29, 20),
            TileCoord::new(34, 20),
            false,
        )
        .unwrap();
    advance(&mut world, 20 * 100);
    let attacker = world
        .spawn_kind(
            PlayerId(0),
            UnitKind::Militia,
            WorldPosition::from_tile_center(TileCoord::new(28, 21)).unwrap(),
        )
        .unwrap();
    let victim = world
        .spawn_villager(
            PlayerId(1),
            WorldPosition::from_tile_center(TileCoord::new(36, 20)).unwrap(),
        )
        .unwrap();
    world.issue_attack(PlayerId(0), attacker, victim).unwrap();
    advance(&mut world, 20 * 25);
    assert!(world.unit(attacker).unwrap().position.tile_floor().x >= 34);
    let victim = world.unit(victim).unwrap();
    assert!(victim.hp < victim.max_hp);
}

#[test]
fn vertical_bridge_crosses_only_its_axis() {
    let (mut world, worker) = setup_axis(false);
    let bridge = world
        .issue_build_bridge(
            PlayerId(0),
            &[worker],
            TileCoord::new(20, 34),
            TileCoord::new(20, 29),
            false,
        )
        .unwrap();
    advance(&mut world, 20 * 100);
    assert!(world.building(bridge).unwrap().is_complete());
    let deck = TileCoord::new(20, 31);
    assert!(
        world
            .unit_step_clear(UnitKind::Villager, TileCoord::new(20, 30), deck)
            .unwrap()
    );
    assert!(
        !world
            .unit_step_clear(UnitKind::Villager, TileCoord::new(19, 31), deck)
            .unwrap()
    );
    world
        .issue_move(
            worker,
            WorldPosition::from_tile_center(TileCoord::new(20, 36)).unwrap(),
        )
        .unwrap();
    advance(&mut world, 20 * 25);
    assert_eq!(
        world.unit(worker).unwrap().position.tile_floor(),
        TileCoord::new(20, 36)
    );
}

#[test]
fn bridge_combat_collapse_kills_deck_occupants_and_notifies_the_tick() {
    let (mut world, worker) = setup();
    let bridge = world
        .issue_build_bridge(
            PlayerId(0),
            &[worker],
            TileCoord::new(29, 20),
            TileCoord::new(34, 20),
            false,
        )
        .unwrap();
    advance(&mut world, 20 * 100);
    let victim = world
        .spawn_villager(
            PlayerId(0),
            WorldPosition::from_tile_center(TileCoord::new(31, 20)).unwrap(),
        )
        .unwrap();
    let bank = world
        .spawn_villager(
            PlayerId(0),
            WorldPosition::from_tile_center(TileCoord::new(34, 20)).unwrap(),
        )
        .unwrap();
    let attacker = world
        .spawn_kind(
            PlayerId(1),
            UnitKind::Militia,
            WorldPosition::from_tile_center(TileCoord::new(28, 20)).unwrap(),
        )
        .unwrap();
    world.building_mut(bridge).unwrap().hp = 1;
    world.issue_attack(PlayerId(1), attacker, bridge).unwrap();
    let mut notified = false;
    for _ in 0..80 {
        notified |= world.advance().iter().any(|u| u.id == victim && u.hp == 0);
        if world.building(bridge).is_none() {
            break;
        }
    }
    assert!(world.building(bridge).is_none());
    assert_eq!(world.unit(victim).unwrap().hp, 0);
    assert!(world.unit(bank).unwrap().hp > 0);
    assert!(
        notified,
        "collapsed occupants must be included in the death delta"
    );
    assert!(!world.tile_passable(TileCoord::new(31, 20)));
}

#[test]
fn bridge_crosses_shallow_coastal_water() {
    let mut world = river_lane(true, 30..34, 30, Some(20));
    clear_nodes(&mut world, TileRect::from_xywh(10, 10, 4, 4));
    clear_nodes(&mut world, TileRect::from_xywh(28, 19, 7, 2));
    world
        .place_town_center(PlayerId(0), TileCoord::new(10, 10))
        .unwrap();
    let player = world.economy.players.get_mut(&PlayerId(0)).unwrap();
    player.age = crate::Age::Feudal;
    player.stockpile.wood = 200;
    player.stockpile.stone = 50;
    fixture::survey(&mut world, PlayerId(0), TileCoord::new(32, 20), 10);
    let worker = world
        .spawn_villager(
            PlayerId(0),
            WorldPosition::from_tile_center(TileCoord::new(28, 20)).unwrap(),
        )
        .unwrap();
    if let Terrain::Map { generator, .. } = world.terrain() {
        assert_eq!(
            generator
                .tile_at_with_cancel(TileCoord::new(31, 20), &|| false)
                .unwrap()
                .unwrap()
                .water,
            WaterKind::Shallow
        );
    }
    let bridge = world
        .issue_build_bridge(
            PlayerId(0),
            &[worker],
            TileCoord::new(29, 20),
            TileCoord::new(34, 20),
            false,
        )
        .unwrap();
    advance(&mut world, 20 * 100);
    assert!(world.building(bridge).unwrap().is_complete());
    let deck = TileCoord::new(31, 20);
    let side = TileCoord::new(31, 19);
    assert!(world.tile_passable(deck));
    assert!(
        world.tile_passable(side),
        "the side is walkable land, not water"
    );
    assert!(
        !world
            .unit_step_clear(UnitKind::Villager, side, deck)
            .unwrap()
    );
    assert!(
        !world
            .unit_step_clear(UnitKind::Villager, deck, side)
            .unwrap()
    );
    let walker = world
        .spawn_villager(PlayerId(0), WorldPosition::from_tile_center(side).unwrap())
        .unwrap();
    world
        .issue_move(walker, WorldPosition::from_tile_center(deck).unwrap())
        .unwrap();
    let mut first_deck = None;
    for _ in 0..20 * 25 {
        world.advance();
        let tile = world.unit(walker).unwrap().position.tile_floor();
        if tile.y == 20 && (30..34).contains(&tile.x) {
            first_deck.get_or_insert(tile);
        }
    }
    assert!(
        matches!(first_deck, Some(TileCoord { x: 30 | 33, y: 20 })),
        "enter through a bank: {first_deck:?}"
    );
    assert_eq!(world.unit(walker).unwrap().position.tile_floor(), deck);
}

#[test]
fn road_line_cannot_replace_water_with_a_free_bridge() {
    let (mut w, worker) = setup_axis(true);
    let before = w.player_economy(PlayerId(0)).unwrap().stockpile;
    assert_eq!(
        w.issue_build_wall(
            PlayerId(0),
            &[worker],
            BuildingKind::Road,
            TileCoord::new(29, 20),
            TileCoord::new(34, 20),
            false
        ),
        Err(EconomyError::InvalidFootprint)
    );
    assert_eq!(w.player_economy(PlayerId(0)).unwrap().stockpile, before);
    assert!(!w.buildings().any(|b| b.kind == BuildingKind::Road));
}
