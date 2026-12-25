use super::*;
use crate::{Age, Stockpile};
#[path = "vassal/bridging.rs"]
mod bridging;
#[path = "vassal/budget.rs"]
mod budget;
#[path = "vassal/help.rs"]
mod help;
#[path = "vassal/ownership.rs"]
mod ownership;
#[path = "vassal/ring.rs"]
mod ring;
#[path = "vassal/roads.rs"]
mod roads;
#[path = "vassal/safety.rs"]
mod safety;
#[path = "vassal/planning/settings.rs"]
mod settings;
#[path = "vassal/staffing.rs"]
mod staffing;
#[path = "vassal/towers.rs"]
mod towers;
#[path = "vassal/works.rs"]
mod works;

fn setup() -> (GameWorld, EntityId, EntityId) {
    let (mut w, _, _) = village();
    // A domain grows only over ground its owner has explored.
    fixture::survey(&mut w, PlayerId(0), TileCoord::new(90, 90), 40);
    let p = w.economy.players.get_mut(&PlayerId(0)).unwrap();
    p.age = Age::Castle;
    p.stockpile = Stockpile {
        food: 10_000,
        wood: 10_000,
        gold: 10_000,
        stone: 10_000,
    };
    let castle = w
        .insert_building(
            PlayerId(0),
            BuildingKind::Castle,
            TileRect::from_xywh(90, 90, 4, 4),
            true,
        )
        .unwrap();
    let v = w
        .spawn_kind(
            PlayerId(0),
            UnitKind::Vassal,
            WorldPosition::from_tile_center(TileCoord::new(89, 92)).unwrap(),
        )
        .unwrap();
    w.issue_garrison(PlayerId(0), v, castle).unwrap();
    // These tests measure the domain's building and defence; wolves on the
    // far wall line would kill the builders (the Vassal ignores animals).
    w.remove_animals(crate::AnimalKind::Wolf);
    advance(&mut w, 2);
    (w, v, castle)
}

#[test]
fn vassal_keeps_economy_reserve_and_releases_on_ungarrison() {
    let (mut w, v, castle) = setup();
    let worker = w
        .spawn_villager(
            PlayerId(0),
            WorldPosition::from_tile_center(TileCoord::new(87, 94)).unwrap(),
        )
        .unwrap();
    let reserve = Stockpile {
        food: 200,
        wood: 200,
        gold: 100,
        stone: 200,
    };
    w.economy.players.get_mut(&PlayerId(0)).unwrap().stockpile = reserve;
    advance(&mut w, 80);
    assert_eq!(w.player_economy(PlayerId(0)).unwrap().stockpile, reserve);
    assert_eq!(w.vassal_controller(worker), None);
    w.issue_ungarrison(PlayerId(0), castle, Some(v)).unwrap();
    assert_eq!(w.vassal_controller(worker), None);
    assert_eq!(w.vassal_status(v), None);
}

#[test]
fn vassal_fortification_replay_agrees_with_one_and_four_workers() {
    let run = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let (mut w, v, _) = setup();
                for i in 0..8 {
                    w.spawn_villager(
                        PlayerId(0),
                        WorldPosition::from_tile_center(TileCoord::new(88 + i, 96)).unwrap(),
                    )
                    .unwrap();
                }
                advance(&mut w, 18_000);
                assert!(w.vassal_status(v).unwrap().developed);
                assert!(
                    w.buildings()
                        .any(|b| b.kind == BuildingKind::Road && b.is_complete())
                );
                let before = w.canonical_hash();
                w.issue_vassal_settings(PlayerId(0), v, crate::VassalSettings::new(66, 84, 34))
                    .unwrap();
                advance(&mut w, 300);
                [before, w.canonical_hash()]
            })
    };
    assert_eq!(
        run(1),
        run(4),
        "vassal_roads_one_and_four_worker_replay_matches"
    );
}

#[test]
fn vassal_preserves_busy_general_members_and_explicit_owner_orders() {
    let (mut w, _, _) = setup();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let soldier = w
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(98, 92))
        .unwrap();
    let general = w
        .spawn_kind(PlayerId(0), UnitKind::General, at(100, 92))
        .unwrap();
    assert_eq!(w.general_controller(soldier), Some(general));
    w.issue_move(soldier, at(99, 95)).unwrap();
    w.tick.0 = 19;
    w.advance();
    assert_eq!(w.general_controller(soldier), Some(general));
    assert_eq!(w.vassal_controller(soldier), None);
    let worker = w.spawn_villager(PlayerId(0), at(97, 95)).unwrap();
    w.tick.0 = 39;
    w.advance();
    assert_eq!(w.vassal_controller(worker), None);
    w.issue_move(worker, at(120, 110)).unwrap();
    assert_eq!(
        w.vassal_controller(worker),
        None,
        "owner commands release automatic control"
    );
}

#[test]
fn vassal_skips_unreachable_tower_and_uses_an_accessible_alternative() {
    let (mut w, v, _) = setup();
    for y in 85..=87 {
        for x in 85..=87 {
            if x != 86 || y != 86 {
                w.insert_building(
                    PlayerId(0),
                    BuildingKind::PalisadeWall,
                    TileRect::from_xywh(x, y, 1, 1),
                    true,
                )
                .unwrap();
            }
        }
    }
    for i in 0..8 {
        w.spawn_villager(
            PlayerId(0),
            WorldPosition::from_tile_center(TileCoord::new(88 + i, 96)).unwrap(),
        )
        .unwrap();
    }
    advance(&mut w, 20_000);
    assert!(
        w.vassal_status(v).unwrap().developed,
        "unreachable sites must not hold the plan forever"
    );
    assert!(w.building_at(TileCoord::new(86, 86)).is_none());
}
