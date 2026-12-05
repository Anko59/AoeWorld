use super::*;
use crate::{Tech, TileVisibility, UnitKind};
mod foundations;
mod placement;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

#[test]
fn los_reveals_a_circle_and_exploration_persists_after_moving() {
    let mut w = world();
    let id = w.spawn_villager(PlayerId(0), at(20, 20)).unwrap();
    assert_eq!(
        w.visibility(PlayerId(0), TileCoord::new(24, 20)),
        TileVisibility::Visible
    );
    assert_eq!(
        w.visibility(PlayerId(0), TileCoord::new(24, 24)),
        TileVisibility::Unexplored
    );
    w.issue_move(id, at(40, 20)).unwrap();
    for _ in 0..700 {
        w.advance();
    }
    assert_eq!(
        w.visibility(PlayerId(0), TileCoord::new(20, 20)),
        TileVisibility::Explored
    );
    assert_eq!(
        w.visibility(PlayerId(1), TileCoord::new(20, 20)),
        TileVisibility::Unexplored
    );
}

#[test]
fn enemies_hide_in_fog_but_owned_units_remain_visible() {
    let mut w = world();
    let own = w.spawn_villager(PlayerId(0), at(20, 20)).unwrap();
    let enemy = w.spawn_unit(PlayerId(1), at(22, 20)).unwrap();
    assert!(w.unit_visible_to(PlayerId(0), enemy));
    w.issue_move(own, at(40, 20)).unwrap();
    for _ in 0..700 {
        w.advance();
    }
    assert!(!w.unit_visible_to(PlayerId(0), enemy));
    assert!(w.unit_visible_to(PlayerId(0), own));
}

#[test]
fn remembered_building_keeps_last_seen_state_until_revisited() {
    let mut w = world();
    let scout = w.spawn_unit(PlayerId(0), at(64, 64)).unwrap();
    w.place_town_center(PlayerId(1), TileCoord::new(65, 65))
        .unwrap();
    w.advance();
    let remembered = w.known_buildings(PlayerId(0));
    assert_eq!(remembered.len(), 1);
    w.issue_move(scout, at(20, 20)).unwrap();
    for _ in 0..700 {
        w.advance();
    }
    assert_eq!(
        w.visibility(PlayerId(0), remembered[0].footprint.min),
        TileVisibility::Explored
    );
    let id = remembered[0].id;
    w.building_mut(id).unwrap().hp -= 100;
    w.building_mut(id).unwrap().age = crate::Age::Feudal;
    let owner = w.economy.players.get_mut(&PlayerId(1)).unwrap();
    owner.age = crate::Age::Feudal;
    owner.researched |= Tech::FeudalAge.bit();
    w.advance();
    assert_eq!(w.known_buildings(PlayerId(0))[0].hp, remembered[0].hp);
    assert_eq!(w.known_buildings(PlayerId(0))[0].age, crate::Age::Dark);
    w.issue_move(scout, at(64, 64)).unwrap();
    for _ in 0..700 {
        w.advance();
    }
    assert_eq!(w.known_buildings(PlayerId(0))[0].age, crate::Age::Feudal);
}

#[test]
fn fog_replay_is_deterministic_and_history_affects_hash() {
    let run = || {
        let mut w = world();
        let id = w.spawn_unit(PlayerId(0), at(20, 20)).unwrap();
        w.issue_move(id, at(40, 30)).unwrap();
        for _ in 0..250 {
            w.advance();
        }
        w
    };
    let a = run();
    let b = run();
    assert_eq!(a.canonical_hash(), b.canonical_hash());
    assert_eq!(a.vision_storage(PlayerId(0)), b.vision_storage(PlayerId(0)));
    let mut cleared = run();
    let original = cleared.canonical_hash();
    cleared.vision = Default::default();
    assert_ne!(cleared.canonical_hash(), original);
}

#[test]
fn overlapping_observers_and_death_preserve_only_living_sight() {
    let mut w = world();
    let a = w.spawn_villager(PlayerId(0), at(20, 20)).unwrap();
    let b = w.spawn_villager(PlayerId(0), at(21, 20)).unwrap();
    let tile = TileCoord::new(20, 20);
    w.kill_unit(w.lookup[&a]);
    assert_eq!(w.visibility(PlayerId(0), tile), TileVisibility::Visible);
    w.kill_unit(w.lookup[&b]);
    assert_eq!(w.visibility(PlayerId(0), tile), TileVisibility::Explored);
}

#[test]
fn a_moved_observer_bumps_its_owner_revision_through_the_edge_path() {
    let mut w = world();
    let id = w.spawn_villager(PlayerId(0), at(20, 20)).unwrap();
    let before = w.player_vision_revision(PlayerId(0));
    // Same owner and LOS: the update takes the disc-edge path.
    w.update_observer(id, Some((PlayerId(0), TileCoord::new(21, 20), 3)));
    assert_ne!(w.player_vision_revision(PlayerId(0)), before);
    assert_eq!(
        w.visibility(PlayerId(0), TileCoord::new(24, 20)),
        TileVisibility::Visible
    );
    // An unchanged observer is a no-op and keeps the revision.
    let moved = w.player_vision_revision(PlayerId(0));
    assert!(!w.update_observer(id, Some((PlayerId(0), TileCoord::new(21, 20), 3))));
    assert_eq!(w.player_vision_revision(PlayerId(0)), moved);
}

#[test]
fn re_enabling_fog_bumps_the_revision_of_a_player_whose_observer_vanished() {
    let mut w = world();
    let id = w.spawn_villager(PlayerId(0), at(20, 20)).unwrap();
    let enabled = w.player_vision_revision(PlayerId(0));
    w.set_fog_disabled(true);
    // The observer disappears while fog is off, so no update reaches vision.
    w.remove_unit(id);
    w.set_fog_disabled(false);
    assert_ne!(
        w.player_vision_revision(PlayerId(0)),
        enabled,
        "re-enabling fog cleared this player's sight and must bump it"
    );
}

#[test]
fn known_buildings_are_own_seen_and_remembered_buildings() {
    let mut w = world();
    let viewer = PlayerId(0);
    w.spawn_unit(viewer, at(64, 64)).unwrap();
    w.place_town_center(viewer, TileCoord::new(20, 20)).unwrap();
    // Others' buildings inside, across and beyond the scout's sight.
    for (x, done) in [(61, true), (63, false), (65, true), (70, true), (100, true)] {
        let rect = TileRect::from_xywh(x, 64, 2, 2);
        w.insert_building(PlayerId(1), crate::BuildingKind::House, rect, done)
            .unwrap();
    }
    w.advance();
    let expected: Vec<_> = w
        .buildings()
        .filter(|b| {
            b.player == viewer
                || (!b.is_unstarted() && w.building_visible_to(viewer, b.footprint))
                || w.remembered_building(viewer, b.id).is_some()
        })
        .map(|b| b.id)
        .collect();
    let known: Vec<_> = w.known_buildings(viewer).iter().map(|b| b.id).collect();
    assert_eq!(known, expected);
    assert!(known.len() >= 3, "{known:?}");
}
