use super::*;

#[test]
fn a_sealed_far_answer_is_kept_until_its_ground_or_tile_changes() {
    use crate::UnitKind;
    use aoe_core::{PlayerId, WorldConfig};
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    w.set_fog_disabled(true);
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    // A closed ring 20 tiles round (100, 100): more ground inside than one
    // local search reaches, and no tile inside within an archer's range.
    for d in -20..=20 {
        for tile in [(d, -20), (d, 20), (-20, d), (20, d)] {
            w.economy
                .blocked_tiles
                .insert(TileCoord::new(100 + tile.0, 100 + tile.1));
        }
    }
    let archer = w
        .spawn_kind(PlayerId(0), UnitKind::Archer, at(118, 100))
        .unwrap();
    let target = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(127, 100))
        .unwrap();
    let goal = w.attack_goal(target, PlayerId(0)).unwrap();
    let search = w.attack_search(archer, &goal).unwrap();
    assert!(search.far);
    assert!(search.sealed.is_some(), "the search met no tile in range");
    assert!(w.sealed_answer(archer, &goal).is_some());
    // Another target tile is another question.
    let other = Goal::Unit(at(127, 101), 0);
    assert!(w.sealed_answer(archer, &other).is_none());
    // A change far off keeps the answer; a gap in the ring ends it.
    w.collision_opened(TileRect::new(
        TileCoord::new(300, 300),
        TileCoord::new(301, 301),
    ));
    assert!(w.sealed_answer(archer, &goal).is_some());
    w.economy.blocked_tiles.remove(&TileCoord::new(120, 100));
    w.collision_opened(TileRect::new(
        TileCoord::new(120, 100),
        TileCoord::new(121, 101),
    ));
    assert!(w.sealed_answer(archer, &goal).is_none());
    let open = w.attack_search(archer, &goal).unwrap();
    assert!(open.sealed.is_none() && !open.far && open.destination.is_some());
    assert!(
        w.combat.sealed.is_empty(),
        "an open answer ends the sealed one"
    );
}

#[test]
fn a_crowded_archer_rechecks_every_spot_and_searches_again_when_one_opens() {
    use crate::UnitKind;
    use aoe_core::{PlayerId, WorldConfig};
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    w.set_fog_disabled(true);
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let archer = w
        .spawn_kind(PlayerId(0), UnitKind::Archer, at(80, 100))
        .unwrap();
    let mut blockers = Vec::new();
    for y in 94..=106 {
        for x in 94..=106 {
            let id = w.spawn_villager(PlayerId(0), at(x, y)).unwrap();
            blockers.push((id, at(x, y)));
        }
    }
    let goal = Goal::Unit(at(100, 100), 0);
    let first = w.attack_search(archer, &goal).unwrap();
    assert!(first.far);
    let unit = w.unit(archer).unwrap();
    let ranges = w.native_attack_ranges(unit.player, &w.unit_state_stats(&unit));
    let full = |w: &GameWorld| {
        w.combat.crowds[&archer].still_full(w, &unit, &goal, ranges, w.firing_check(&unit, None))
    };
    assert!(full(&w));
    let moved = Goal::Unit(
        WorldPosition {
            x: at(100, 100).x + 1,
            ..at(100, 100)
        },
        0,
    );
    let crowd = &w.combat.crowds[&archer];
    assert!(!crowd.still_full(&w, &unit, &moved, ranges, |_| panic!()));
    assert!(!crowd.still_full(&w, &unit, &goal, (ranges.0 + 1, ranges.1), |_| panic!()));
    assert!(!crowd.still_full(
        &w,
        &GameUnit {
            position: at(81, 100),
            ..unit
        },
        &goal,
        ranges,
        |_| panic!()
    ));
    w.collision_opened(TileRect::new(
        TileCoord::new(300, 300),
        TileCoord::new(301, 301),
    ));
    assert!(full(&w));
    assert_eq!(
        w.attack_search(archer, &goal).unwrap().destination,
        first.destination
    );
    w.collision_opened(TileRect::new(
        TileCoord::new(92, 100),
        TileCoord::new(93, 101),
    ));
    assert!(!full(&w));
    assert!(w.attack_search(archer, &goal).unwrap().far);
    assert!(full(&w));
    let spot = at(100, 101);
    w.remove_unit(blockers.iter().find(|(_, p)| *p == spot).unwrap().0);
    assert!(!full(&w));
    let fresh = w.attack_search(archer, &goal).unwrap();
    assert!(!fresh.far);
    assert_eq!(fresh.destination, Some(spot));
    w.cancel_attack(archer);
    assert!(w.combat.crowds.is_empty());
}

#[test]
fn a_large_body_cannot_rule_out_a_smaller_archers_firing_tile() {
    use crate::UnitKind;
    use aoe_core::{PlayerId, WorldConfig};
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap();
    let large = w.spawn_kind(PlayerId(0), UnitKind::Scout, at(60)).unwrap();
    let small = w.spawn_kind(PlayerId(0), UnitKind::Archer, at(70)).unwrap();
    let point = at(80);
    w.spawn_villager(PlayerId(0), WorldPosition::new(point.x + 440, point.y))
        .unwrap();
    let mut batch = batch::Blocked::default();
    for id in [large, small, large] {
        let unit = w.unit(id).unwrap();
        assert_eq!(w.firing_check(&unit, Some(&mut batch))(point), id == small);
    }
}
