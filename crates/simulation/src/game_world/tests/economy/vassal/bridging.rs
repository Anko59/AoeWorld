//! A river between the castle and a Town Center is crossed by a planned
//! bridge, and a Vassal builds it.
use super::*;
use aoe_core::BridgeSpan;

use super::super::bridges::river_fixture::river_width;

fn river_village() -> (GameWorld, EntityId) {
    river_village_with_width(30..34)
}

fn river_village_with_width(width: std::ops::Range<usize>) -> (GameWorld, EntityId) {
    let town_x = (width.end as i32 + 6).max(40);
    let mut w = river_width(true, width);
    w.place_town_center(PlayerId(0), TileCoord::new(town_x, 12))
        .unwrap();
    let p = w.economy.players.get_mut(&PlayerId(0)).unwrap();
    p.age = Age::Castle;
    p.stockpile = Stockpile {
        food: 10_000,
        wood: 10_000,
        gold: 10_000,
        stone: 10_000,
    };
    w.set_fog_disabled(true);
    let castle = w
        .insert_building(
            PlayerId(0),
            BuildingKind::Castle,
            TileRect::from_xywh(10, 14, 4, 4),
            true,
        )
        .unwrap();
    let v = w
        .spawn_kind(
            PlayerId(0),
            UnitKind::Vassal,
            WorldPosition::from_tile_center(TileCoord::new(9, 16)).unwrap(),
        )
        .unwrap();
    w.issue_garrison(PlayerId(0), v, castle).unwrap();
    w.prepare_navigation(&|| false).unwrap();
    advance(&mut w, 2);
    (w, v)
}

fn crew(w: &mut GameWorld) {
    for i in 0..6 {
        w.spawn_villager(
            PlayerId(0),
            WorldPosition::from_tile_center(TileCoord::new(14 + i, 20)).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn a_vassal_builds_the_bridge_and_its_road_across_the_river() {
    let (mut w, v) = river_village();
    crew(&mut w);
    let mut built = None;
    for t in 0..30_000 {
        w.advance();
        if built.is_none()
            && w.buildings()
                .any(|b| b.kind == BuildingKind::Bridge && b.is_complete())
        {
            built = Some(t);
        }
        if built.is_some() && t > built.unwrap() + 2_000 {
            break;
        }
    }
    eprintln!("bridge complete at {built:?}");
    assert!(built.is_some(), "{:?}", w.vassal_status(v));
}

fn bridges(w: &GameWorld) -> Vec<(EntityId, BridgeSpan)> {
    w.buildings()
        .filter(|b| b.kind == BuildingKind::Bridge)
        .filter_map(|b| b.bridge_span.map(|span| (b.id, span)))
        .collect()
}

/// Runs until the Vassal founded a bridge.
fn first_bridge(w: &mut GameWorld, v: EntityId) -> (EntityId, BridgeSpan) {
    for _ in 0..30_000 {
        w.advance();
        if let Some(&bridge) = bridges(w).first() {
            return bridge;
        }
    }
    panic!("no bridge: {:?}", w.vassal_status(v));
}

#[test]
fn a_vassal_lays_a_destroyed_bridge_again() {
    let (mut w, v) = river_village();
    crew(&mut w);
    let (first, _) = first_bridge(&mut w, v);
    w.destroy_building(first);
    assert!(bridges(&w).is_empty());
    w.start_vassal_survey(v);
    let (again, _) = first_bridge(&mut w, v);
    assert_ne!(again, first);
}
