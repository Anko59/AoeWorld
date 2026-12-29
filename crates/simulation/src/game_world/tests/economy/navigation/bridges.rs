use super::*;

#[path = "bridge_fixture.rs"]
pub(super) mod river_fixture;
use river_fixture::{clear_nodes, river_lane, river_width, rivers_sized};

#[path = "bridges/angles.rs"]
mod angles;
#[path = "bridges/army.rs"]
mod army;
#[path = "bridges/head_on.rs"]
mod head_on;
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

fn build_crossing(world: &mut GameWorld, worker: EntityId) -> EntityId {
    world
        .issue_build_bridge(
            PlayerId(0),
            &[worker],
            TileCoord::new(29, 20),
            TileCoord::new(34, 20),
            false,
        )
        .unwrap()
}

#[test]
fn army_attack_orders_use_live_bridge_components_instead_of_static_island_proofs() {
    let (mut world, worker) = setup();
    build_crossing(&mut world, worker);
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
fn bridge_combat_collapse_kills_deck_occupants_and_notifies_the_tick() {
    let (mut world, worker) = setup();
    let bridge = build_crossing(&mut world, worker);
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
fn tournament_bridge_builder_on_near_bank() {
    let (mut w, _) = setup();
    let bank = TileCoord::new(29, 20);
    let worker = w
        .spawn_villager(PlayerId(0), WorldPosition::from_tile_center(bank).unwrap())
        .unwrap();
    let bridge = build_crossing(&mut w, worker);
    advance(&mut w, 2000);
    assert!(w.building(bridge).unwrap().is_complete());
}

#[test]
fn tournament_hunt_across_unbridged_river() {
    let (mut w, worker) = setup();
    let sheep = w
        .spawn_animal(
            crate::AnimalKind::Sheep,
            WorldPosition::from_tile_center(TileCoord::new(36, 20)).unwrap(),
        )
        .unwrap();
    assert_eq!(
        w.issue_hunt(PlayerId(0), &[worker], sheep),
        Err(EconomyError::Movement(crate::GameWorldError::Unreachable))
    );
}

#[test]
fn tournament_bridge_stays_refused_for_a_stranger_on_the_bank() {
    let (mut w, worker) = setup();
    let bank = WorldPosition::from_tile_center(TileCoord::new(34, 20)).unwrap();
    w.spawn_villager(PlayerId(1), bank).unwrap();
    let refused = w.issue_build_bridge(
        PlayerId(0),
        &[worker],
        TileCoord::new(29, 20),
        TileCoord::new(34, 20),
        false,
    );
    assert!(refused.is_err());
}
