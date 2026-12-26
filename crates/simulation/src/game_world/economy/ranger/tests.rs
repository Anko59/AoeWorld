//! The Ranger (#1972): its crew of scouts, sweeping and watching, its sightings, the King's
//! orders, training, saves and determinism.
use super::*;
use crate::{Age, BuildingKind, EconomyError, GameWorld, Stockpile, TileVisibility, UnitKind};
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

fn tile_of(w: &GameWorld, id: EntityId) -> TileCoord {
    w.unit(id).unwrap().position.tile_floor()
}

#[test]
fn idle_scouts_near_a_ranger_join_its_crew_up_to_eight() {
    let mut w = world();
    let ranger = w.spawn_kind(P0, UnitKind::Ranger, at(50, 50)).unwrap();
    let near = scouts(&mut w, 10, 52, 50);
    let far = w.spawn_kind(P0, UnitKind::Scout, at(120, 120)).unwrap();
    let foreign = w.spawn_kind(P1, UnitKind::Scout, at(44, 44)).unwrap();
    let wanderer = w.spawn_kind(P0, UnitKind::Scout, at(45, 45)).unwrap();
    w.issue_auto_scout(P0, wanderer, true).unwrap();
    advance(&mut w, 3);
    assert_eq!(
        usize::from(w.ranger_status(ranger).unwrap().crew),
        RANGER_CREW
    );
    assert_eq!(w.ranger_of(far), None);
    assert_eq!(w.ranger_of(foreign), None);
    assert_eq!(w.ranger_of(wanderer), None);
    assert_eq!(
        near.iter()
            .filter(|&&s| w.ranger_of(s) == Some(ranger))
            .count(),
        RANGER_CREW
    );
    // A second Ranger takes the two left over, never a scout already led.
    let second = w.spawn_kind(P0, UnitKind::Ranger, at(53, 52)).unwrap();
    advance(&mut w, 3);
    assert_eq!(w.ranger_status(second).unwrap().crew, 2);
}

#[test]
fn a_watch_posts_the_crew_around_the_place() {
    let mut w = world();
    let ranger = w.spawn_kind(P0, UnitKind::Ranger, at(40, 40)).unwrap();
    let crew = scouts(&mut w, 4, 41, 41);
    advance(&mut w, 3);
    let place = TileCoord::new(60, 60);
    w.issue_ranger_order(P0, ranger, RangerOrder::Watch(place))
        .unwrap();
    advance(&mut w, 40);
    assert!(distance(tile_of(&w, ranger), place) <= KEEP_TILES);
    for scout in crew {
        let d = distance(tile_of(&w, scout), place);
        assert!(
            (WATCH_TILES - 2..=WATCH_TILES + 2).contains(&d),
            "scout {scout:?} stands {d} tiles from the place"
        );
    }
}

#[test]
fn a_sweep_walks_the_crew_out_to_the_ring_and_around_it() {
    let mut w = world();
    let ranger = w.spawn_kind(P0, UnitKind::Ranger, at(40, 40)).unwrap();
    let crew = scouts(&mut w, 3, 41, 41);
    advance(&mut w, 3);
    let place = TileCoord::new(64, 64);
    w.issue_ranger_order(P0, ranger, RangerOrder::Sweep(place))
        .unwrap();
    let mut visited = std::collections::BTreeSet::new();
    for _ in 0..40 {
        advance(&mut w, 2);
        let tile = tile_of(&w, crew[0]);
        visited.insert((tile.x / 8, tile.y / 8));
    }
    assert!(visited.len() >= 4, "the scout covered {visited:?}");
    for scout in crew {
        assert!(distance(tile_of(&w, scout), place) <= SWEEP_TILES + 6);
    }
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
fn only_the_owner_gives_orders_and_only_for_places_on_the_map() {
    let mut w = world();
    let ranger = w.spawn_kind(P0, UnitKind::Ranger, at(50, 50)).unwrap();
    let villager = w.spawn_villager(P0, at(51, 50)).unwrap();
    let place = TileCoord::new(70, 70);
    assert_eq!(
        w.issue_ranger_order(P1, ranger, RangerOrder::Sweep(place)),
        Err(EconomyError::NotOwner)
    );
    assert_eq!(
        w.issue_ranger_order(P0, villager, RangerOrder::Release),
        Err(EconomyError::UnknownEntity)
    );
    assert_eq!(
        w.issue_ranger_order(P0, ranger, RangerOrder::Watch(TileCoord::new(-1, 5))),
        Err(EconomyError::InvalidTarget)
    );
    assert_eq!(
        w.issue_ranger_order(P0, ranger, RangerOrder::Sweep(TileCoord::new(5, 500))),
        Err(EconomyError::InvalidTarget)
    );
    w.issue_ranger_order(P0, ranger, RangerOrder::Sweep(place))
        .unwrap();
    let card = w.ranger_status(ranger).unwrap();
    assert_eq!(card.goal, Some(RangerGoal::Sweep(place)));
    assert!(card.held_by_king);
    w.issue_ranger_order(P0, ranger, RangerOrder::Watch(place))
        .unwrap();
    assert_eq!(
        w.ranger_status(ranger).unwrap().goal,
        Some(RangerGoal::Watch(place))
    );
    w.issue_ranger_order(P0, ranger, RangerOrder::Release)
        .unwrap();
    let card = w.ranger_status(ranger).unwrap();
    assert_eq!((card.goal, card.held_by_king), (None, false));
}

#[test]
fn a_scout_the_player_sends_far_away_leaves_the_crew() {
    let mut w = world();
    let ranger = w.spawn_kind(P0, UnitKind::Ranger, at(20, 20)).unwrap();
    let crew = scouts(&mut w, 3, 21, 21);
    advance(&mut w, 3);
    assert_eq!(w.ranger_status(ranger).unwrap().crew, 3);
    w.issue_move(crew[0], at(110, 110)).unwrap();
    w.release_ranger_scouts(P0, &crew[..1]);
    advance(&mut w, 60);
    assert_eq!(w.ranger_of(crew[0]), None);
    assert_eq!(w.ranger_status(ranger).unwrap().crew, 2);
}

/// A Ranger at (20, 20) under fog, and three scouts that have explored far from it.
fn explored_far() -> (GameWorld, EntityId, Vec<EntityId>) {
    let mut w = world();
    w.set_fog_disabled(false);
    let ranger = w.spawn_kind(P0, UnitKind::Ranger, at(20, 20)).unwrap();
    let crew = scouts(&mut w, 3, 21, 21);
    advance(&mut w, 60);
    let far = |&id: &EntityId| {
        let tile = tile_of(&w, id);
        (tile.x - 20).abs().max((tile.y - 20).abs()) > 38
    };
    assert!(crew.iter().any(far), "no scout went far");
    (w, ranger, crew)
}

#[test]
fn an_order_brings_back_a_crew_that_explored_far() {
    let (mut w, ranger, _) = explored_far();
    for place in [TileCoord::new(30, 30), TileCoord::new(20, 30)] {
        w.issue_ranger_order(P0, ranger, RangerOrder::Watch(place))
            .unwrap();
        advance(&mut w, 4);
        assert_eq!(w.ranger_status(ranger).unwrap().crew, 3);
    }
}

#[test]
fn a_loaded_game_keeps_the_exploring_crew() {
    let (w, ranger, _) = explored_far();
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut restored = world();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    advance(&mut restored, 3);
    assert_eq!(restored.ranger_status(ranger).unwrap().crew, 3);
}

#[test]
fn a_released_scout_beside_its_ranger_stays_the_players() {
    let mut w = world();
    let ranger = w.spawn_kind(P0, UnitKind::Ranger, at(40, 40)).unwrap();
    let crew = scouts(&mut w, 2, 41, 41);
    advance(&mut w, 5);
    assert_eq!(w.ranger_of(crew[0]), Some(ranger));
    w.release_ranger_scouts(P0, &crew[..1]);
    advance(&mut w, 10);
    assert_eq!(w.ranger_of(crew[0]), None);
    assert_eq!(w.ranger_of(crew[1]), Some(ranger));
}

#[test]
fn after_a_load_a_released_scout_stays_the_players() {
    let mut w = world();
    let ranger = w.spawn_kind(P0, UnitKind::Ranger, at(40, 40)).unwrap();
    let crew = scouts(&mut w, 2, 41, 41);
    advance(&mut w, 5);
    w.release_ranger_scouts(P0, &crew[..1]);
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut loaded = world();
    loaded
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    advance(&mut loaded, 10);
    assert_eq!(loaded.ranger_of(crew[0]), None);
    assert_eq!(loaded.ranger_of(crew[1]), Some(ranger));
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
fn the_rangers_death_frees_its_scouts() {
    let mut w = world();
    let ranger = w.spawn_kind(P0, UnitKind::Ranger, at(50, 50)).unwrap();
    let crew = scouts(&mut w, 3, 51, 51);
    advance(&mut w, 3);
    assert!(crew.iter().all(|&s| w.ranger_of(s) == Some(ranger)));
    w.issue_delete(P0, &[ranger]).unwrap();
    assert!(w.ranger_status(ranger).is_none());
    assert!(crew.iter().all(|&s| w.ranger_of(s).is_none()));
    assert!(w.ranger_cards(P0).is_empty());
}

#[test]
fn a_stable_trains_a_ranger_in_the_feudal_age_for_200_food_and_200_gold() {
    let mut w = world();
    let stable = w
        .insert_building(
            P0,
            BuildingKind::Stable,
            TileRect::from_xywh(60, 60, 3, 3),
            true,
        )
        .unwrap();
    w.insert_building(
        P0,
        BuildingKind::TownCenter,
        TileRect::from_xywh(20, 20, 4, 4),
        true,
    )
    .unwrap();
    let player = w.economy.players.get_mut(&P0).unwrap();
    player.age = Age::Dark;
    player.stockpile = Stockpile {
        food: 500,
        wood: 0,
        gold: 500,
        stone: 0,
    };
    assert!(w.issue_train(P0, stable, UnitKind::Ranger).is_err());
    w.economy.players.get_mut(&P0).unwrap().age = Age::Feudal;
    w.issue_train(P0, stable, UnitKind::Ranger).unwrap();
    let stock = w.player_economy(P0).unwrap().stockpile;
    assert_eq!((stock.food, stock.gold), (300, 300));
    advance(&mut w, 60);
    assert_eq!(w.ranger_cards(P0).len(), 1);
}

#[test]
fn a_saved_order_comes_back_held() {
    let mut w = world();
    let ranger = w.spawn_kind(P0, UnitKind::Ranger, at(50, 50)).unwrap();
    let place = TileCoord::new(70, 60);
    w.issue_ranger_order(P0, ranger, RangerOrder::Watch(place))
        .unwrap();
    advance(&mut w, 2);
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut restored = world();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    let card = restored.ranger_status(ranger).unwrap();
    assert_eq!(card.goal, Some(RangerGoal::Watch(place)));
    assert!(card.held_by_king);
}

#[test]
fn decisions_replay_identically_on_one_and_four_workers() {
    fn run(threads: usize) -> Vec<[u8; 32]> {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let mut w = world();
                let ranger = w.spawn_kind(P0, UnitKind::Ranger, at(50, 50)).unwrap();
                scouts(&mut w, 6, 51, 52);
                w.spawn_kind(P1, UnitKind::Militia, at(66, 60)).unwrap();
                let hashes: Vec<_> = (0..900)
                    .map(|n| {
                        if n == 150 {
                            w.issue_ranger_order(
                                P0,
                                ranger,
                                RangerOrder::Sweep(TileCoord::new(70, 70)),
                            )
                            .unwrap();
                        }
                        if n == 600 {
                            w.issue_ranger_order(
                                P0,
                                ranger,
                                RangerOrder::Watch(TileCoord::new(30, 30)),
                            )
                            .unwrap();
                        }
                        w.advance();
                        w.canonical_hash()
                    })
                    .collect();
                assert!(w.ranger_work() > 0);
                hashes
            })
    }
    assert_eq!(run(1), run(4));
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

#[test]
fn a_ranger_trains_the_scouts_it_lacks_at_a_stable_nearby() {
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
