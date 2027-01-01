//! The Ranger (#1972): its crew of scouts, sweeping and watching, its sightings, the King's
//! orders, training, saves and determinism.

use crate::{Age, BuildingKind, GameWorld, Stockpile, TileVisibility, UnitKind};
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn world() -> GameWorld {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(58)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    w
}

fn advance(w: &mut GameWorld, seconds: u64) {
    for _ in 0..seconds * u64::from(w.config().tick_hz) {
        w.advance();
    }
}

fn scouts(w: &mut GameWorld, count: i32, x: i32, y: i32) -> Vec<EntityId> {
    (0..count)
        .map(|n| {
            w.spawn_kind(P0, UnitKind::Scout, at(x + 2 * (n % 4), y + 2 * (n / 4)))
                .unwrap()
        })
        .collect()
}

#[test]
fn the_card_counts_the_enemies_the_crew_sees_and_remembers_the_last() {
    let mut w = world();
    let ranger = w.spawn_kind(P0, UnitKind::Ranger, at(50, 50)).unwrap();
    scouts(&mut w, 2, 51, 51);
    let enemy = w.spawn_villager(P1, at(56, 50)).unwrap();
    w.spawn_villager(P1, at(58, 52)).unwrap();
    w.spawn_villager(P1, at(100, 100)).unwrap();
    advance(&mut w, 3);
    let card = w.ranger_status(ranger).unwrap();
    assert_eq!(card.sighted, 2);
    assert_eq!(card.last_sighting, Some(TileCoord::new(56, 50)));
    w.issue_delete(P1, &[enemy]).unwrap();
    advance(&mut w, 3);
    let card = w.ranger_status(ranger).unwrap();
    assert_eq!(card.sighted, 1);
    assert_eq!(card.last_sighting, Some(TileCoord::new(58, 52)));
}

#[test]
fn after_a_load_a_released_scout_inside_a_castle_stays_the_players() {
    let mut w = world();
    let castle = TileRect::from_xywh(44, 40, 4, 4);
    let castle = w.insert_building(P0, BuildingKind::Castle, castle, true);
    let castle = castle.unwrap();
    let ranger = w.spawn_kind(P0, UnitKind::Ranger, at(40, 40)).unwrap();
    let scout = scouts(&mut w, 1, 42, 41)[0];
    advance(&mut w, 5);
    assert_eq!(w.ranger_of(scout), Some(ranger));
    w.release_ranger_scouts(P0, &[scout]);
    w.issue_garrison(P0, scout, castle).unwrap();
    advance(&mut w, 10);
    assert!(w.unit(scout).is_none(), "it is not inside");
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut loaded = world();
    loaded
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    loaded.issue_ungarrison(P0, castle, Some(scout)).unwrap();
    advance(&mut loaded, 10);
    assert!(loaded.unit(scout).is_some());
    assert_eq!(loaded.ranger_of(scout), None);
}

#[test]
fn upgraded_scouts_stay_in_the_crew_and_new_ones_join() {
    let mut w = world();
    let ranger = w.spawn_kind(P0, UnitKind::Ranger, at(50, 50)).unwrap();
    let light = w
        .spawn_kind(P0, UnitKind::LightCavalry, at(51, 51))
        .unwrap();
    let hussar = w.spawn_kind(P0, UnitKind::Hussar, at(53, 51)).unwrap();
    let knight = w.spawn_kind(P0, UnitKind::Knight, at(55, 51)).unwrap();
    advance(&mut w, 3);
    assert_eq!(w.ranger_of(light), Some(ranger));
    assert_eq!(w.ranger_of(hussar), Some(ranger));
    assert_eq!(w.ranger_of(knight), None);
}

fn stable_world() -> GameWorld {
    let mut w = world();
    for (kind, x) in [(BuildingKind::Stable, 56), (BuildingKind::TownCenter, 20)] {
        w.insert_building(P0, kind, TileRect::from_xywh(x, 56, 4, 4), true)
            .unwrap();
    }
    let player = w.economy.players.get_mut(&P0).unwrap();
    player.age = Age::Feudal;
    player.stockpile = Stockpile {
        food: 2000,
        wood: 0,
        gold: 0,
        stone: 0,
    };
    w
}

#[test]
fn a_ranger_leaves_a_flagged_stable_and_its_scout_to_the_player() {
    let mut w = stable_world();
    w.set_human_seats(&[P0]);
    let stable = w
        .player_buildings_of(P0, BuildingKind::Stable)
        .next()
        .unwrap()
        .id;
    let flag = at(53, 51);
    w.issue_set_rally(P0, stable, crate::RallyTarget::Ground(flag))
        .unwrap();
    w.issue_train(P0, stable, UnitKind::Scout).unwrap();
    let ranger = w.spawn_kind(P0, UnitKind::Ranger, at(50, 50)).unwrap();
    advance(&mut w, 240);
    let horses: Vec<_> = w.units().filter(|u| u.kind == UnitKind::Scout).collect();
    assert_eq!(horses.len(), 1);
    assert_eq!(horses[0].position.tile_floor(), flag.tile_floor());
    assert_eq!(w.ranger_of(horses[0].id), None);
    assert!(w.building(stable).unwrap().production_queue.is_empty());
    assert_eq!(w.ranger_status(ranger).unwrap().crew, 0);
    w.insert_building(
        P0,
        BuildingKind::Stable,
        TileRect::from_xywh(44, 56, 4, 4),
        true,
    )
    .unwrap();
    advance(&mut w, 240);
    assert!(w.ranger_status(ranger).unwrap().crew >= 2);
}

#[test]
fn a_ranger_trains_the_scouts_it_lacks_at_a_stable_nearby() {
    let mut w = stable_world();
    let ranger = w.spawn_kind(P0, UnitKind::Ranger, at(50, 50)).unwrap();
    advance(&mut w, 240);
    assert!(w.ranger_status(ranger).unwrap().crew >= 2);
    assert!(w.player_economy(P0).unwrap().stockpile.food < 2000);
}

#[test]
fn a_crew_finds_more_of_the_map_than_one_auto_scout() {
    fn explored(crew: i32, ranger: bool) -> usize {
        let mut w = GameWorld::new(WorldConfig::new(160, 160, Seed(58)).unwrap()).unwrap();
        if ranger {
            w.spawn_kind(P0, UnitKind::Ranger, at(80, 80)).unwrap();
        }
        let horses = scouts(&mut w, crew, 79, 81);
        if !ranger {
            w.issue_auto_scout(P0, horses[0], true).unwrap();
        }
        advance(&mut w, 45);
        (0..160)
            .flat_map(|x| (0..160).map(move |y| TileCoord::new(x, y)))
            .filter(|&tile| w.visibility(P0, tile) != TileVisibility::Unexplored)
            .count()
    }
    let (alone, led) = (explored(1, false), explored(8, true));
    assert!(led > alone * 2, "one scout {alone}, a crew {led}");
}

#[test]
fn a_branching_scout_in_training_reserves_the_other_stable() {
    let mut w = stable_world();
    let stable = w
        .player_buildings_of(P0, BuildingKind::Stable)
        .next()
        .unwrap()
        .id;
    let second = w
        .insert_building(
            P0,
            BuildingKind::Stable,
            TileRect::from_xywh(44, 56, 4, 4),
            true,
        )
        .unwrap();
    w.issue_train(P0, stable, UnitKind::Scout).unwrap();
    w.economy
        .buildings
        .get_mut(&stable)
        .unwrap()
        .production_queue[0]
        .kind = crate::ProductionKind::Upgraded {
        origin: UnitKind::Scout,
        current: UnitKind::LightCavalry,
    };
    w.spawn_kind(P0, UnitKind::Ranger, at(50, 50)).unwrap();
    advance(&mut w, 15);
    assert!(!w.building(stable).unwrap().production_queue.is_empty());
    assert!(w.building(second).unwrap().production_queue.is_empty());
}
