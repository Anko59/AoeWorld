//! Soldiers stood shut in between the houses of their own town (#2436).
use super::*;
use aoe_core::TileRect;

const OWNER: PlayerId = PlayerId(0);

fn town() -> GameWorld {
    let (mut w, _, _) = village();
    fixture::survey(&mut w, OWNER, at(100, 100), 18);
    for (kind, x) in [(BuildingKind::House, 100), (BuildingKind::Farm, 110)] {
        let side = kind.rules().side;
        w.insert_building(OWNER, kind, TileRect::from_xywh(x, 100, side, side), true)
            .unwrap();
    }
    w
}

#[test]
fn only_buildings_that_block_the_way_close_a_street() {
    let w = town();
    let closes = |kind: BuildingKind, x, y| {
        let rules = kind.rules();
        w.closes_street(
            OWNER,
            kind,
            TileRect::from_xywh(x, y, rules.side, rules.depth),
        )
    };
    for (x, y) in [(102, 100), (98, 100), (100, 98), (102, 102)] {
        assert!(closes(BuildingKind::House, x, y), "{x},{y}");
    }
    for (x, y) in [(103, 100), (97, 100), (100, 97), (103, 103)] {
        assert!(!closes(BuildingKind::House, x, y), "{x},{y}");
    }
    assert!(!closes(BuildingKind::Farm, 102, 100));
    assert!(!closes(BuildingKind::PalisadeWall, 102, 100));
    // Beside the farm at (110, 100).
    assert!(!closes(BuildingKind::House, 114, 100));
}

#[test]
fn a_person_may_still_build_wall_to_wall_and_it_is_counted() {
    let mut w = town();
    let worker = villager_at(&mut w, 104, 104);
    let count = |w: &GameWorld| w.counters()["sites_without_street"];
    w.issue_build(OWNER, &[worker], BuildingKind::House, at(105, 100), false)
        .unwrap();
    assert_eq!(count(&w), 0);
    w.issue_build(OWNER, &[worker], BuildingKind::House, at(102, 100), false)
        .unwrap();
    assert_eq!(count(&w), 1);
}
