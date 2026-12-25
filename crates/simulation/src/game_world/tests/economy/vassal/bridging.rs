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

#[test]
fn a_vassal_plans_a_bridge_wider_than_fourteen_tiles() {
    let (mut w, v) = river_village_with_width(25..43);
    let bridges: Vec<_> = w
        .vassal_network(v)
        .into_iter()
        .filter(|(kind, _, _)| *kind == BuildingKind::Bridge)
        .collect();
    assert_eq!(bridges.len(), 1, "{bridges:?}");
    let (_, left, right) = bridges[0];
    let right = right.unwrap();
    assert!(left.x < 25 && right.x >= 43, "{left:?} -> {right:?}");
    assert!(left.x.abs_diff(right.x) > 14);
}

#[test]
fn an_ai_road_survey_reverts_to_bridge_search_across_water() {
    let (mut w, v) = river_village_with_width(25..43);
    w.set_human_seats(&[PlayerId(1)]);
    let network = w.vassal_network(v);
    assert!(
        network
            .iter()
            .any(|&(kind, from, to)| kind == BuildingKind::Bridge
                && from.x < 25
                && to.is_some_and(|t| t.x >= 43))
    );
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
fn a_bridge_laid_since_the_survey_is_used_instead_of_a_second_one() {
    let (mut w, v) = river_village();
    crew(&mut w);
    w.start_vassal_survey(v);
    let (_, from, to) = w
        .vassal_network(v)
        .into_iter()
        .find(|(kind, _, _)| *kind == BuildingKind::Bridge)
        .expect("the survey crosses the river");
    let to = to.unwrap();
    assert!(bridges(&w).is_empty());
    let beside = [2, -2, 3, -3]
        .into_iter()
        .filter_map(|row| {
            BridgeSpan::new(
                TileCoord::new(from.x, from.y + row),
                TileCoord::new(to.x, to.y + row),
            )
        })
        .find(|&span| w.place_finished_bridge(span).is_ok())
        .expect("another row takes a bridge");
    // Longer than the Vassal needs to found his own.
    advance(&mut w, 6_000);

    let standing: Vec<_> = bridges(&w).into_iter().map(|(_, span)| span).collect();
    assert_eq!(standing, [beside]);
    let roads: Vec<TileCoord> = w
        .vassal_network(v)
        .into_iter()
        .filter(|(kind, _, _)| *kind == BuildingKind::Road)
        .map(|(_, tile, _)| tile)
        .chain(
            w.buildings()
                .filter(|b| b.kind == BuildingKind::Road)
                .map(|b| b.footprint.min),
        )
        .collect();
    for bank in [beside.from, beside.to] {
        assert!(
            roads
                .iter()
                .any(|r| r.x.abs_diff(bank.x) + r.y.abs_diff(bank.y) == 1),
            "no road reaches {bank:?}: {roads:?}"
        );
    }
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
