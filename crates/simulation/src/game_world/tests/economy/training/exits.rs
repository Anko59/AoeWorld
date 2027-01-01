//! A building between two areas lets people out on the side they are wanted
//! (#3170): at the gather point, else at the realm's nearest Town Center.
use super::*;

const PLAYER: PlayerId = PlayerId(0);

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn put(w: &mut GameWorld, kind: BuildingKind, x: i32, y: i32, side: i32) -> EntityId {
    let rect = TileRect::from_xywh(x, y, side, side);
    w.insert_building(PLAYER, kind, rect, true).unwrap()
}

/// A rich village whose first Town Center stands far off.
fn village() -> GameWorld {
    let mut w =
        GameWorld::new(aoe_core::WorldConfig::new(1024, 1024, aoe_core::Seed(7)).unwrap()).unwrap();
    w.place_town_center(PLAYER, TileCoord::new(10, 10)).unwrap();
    let state = w.economy.players.get_mut(&PLAYER).unwrap();
    state.age = Age::Feudal;
    state.stockpile.food = 100_000;
    state.stockpile.gold = 100_000;
    state.population_cap = 100;
    w
}

/// A walled yard from (30, 40) to (50, 60), open only where `side` tiles of
/// the east wall from `gap` are left for a building.
fn yard(w: &mut GameWorld, gap: i32, side: i32) {
    let walls = (30..=50)
        .flat_map(|x| [(x, 40), (x, 60)])
        .chain((41..60).map(|y| (30, y)))
        .chain(
            (41..60)
                .filter(|y| !(gap..gap + side).contains(y))
                .map(|y| (50, y)),
        );
    for (x, y) in walls {
        put(w, BuildingKind::PalisadeWall, x, y, 1);
    }
}

/// The tile a Militia appears on, trained by a Barracks that plugs the gap of
/// a yard with a Town Center inside.
fn recruit_from_the_gap(rally: Option<(i32, i32)>) -> TileCoord {
    let mut w = village();
    yard(&mut w, 49, 3);
    put(&mut w, BuildingKind::TownCenter, 35, 47, 4);
    let barracks = put(&mut w, BuildingKind::Barracks, 49, 49, 3);
    if let Some((x, y)) = rally {
        w.issue_set_rally(PLAYER, barracks, crate::RallyTarget::Ground(at(x, y)))
            .unwrap();
    }
    w.issue_train(PLAYER, barracks, UnitKind::Militia).unwrap();
    for _ in 0..2_000 {
        w.advance();
        if let Some(man) = w.units().find(|u| u.kind == UnitKind::Militia) {
            return man.position.tile_floor();
        }
    }
    panic!("no recruit");
}

#[test]
fn a_barracks_in_a_wall_gap_sends_its_recruit_inside() {
    let tile = recruit_from_the_gap(None);
    assert!(tile.x < 50, "{tile:?}");
}

#[test]
fn a_gather_point_outside_takes_the_recruit_outside() {
    let tile = recruit_from_the_gap(Some((70, 50)));
    assert!(tile.x > 50, "{tile:?}");
}

#[test]
fn an_ejected_occupant_leaves_toward_the_gather_point() {
    let mut w = village();
    yard(&mut w, 48, 4);
    // A Castle, not a Town Center: units walk through part of a Town Center.
    let castle = put(&mut w, BuildingKind::Castle, 48, 48, 4);
    let worker = w.spawn_villager(PLAYER, at(47, 50)).unwrap();
    w.issue_garrison(PLAYER, worker, castle).unwrap();
    advance(&mut w, 100);
    assert_eq!(w.building(castle).unwrap().garrison.len(), 1);
    w.issue_set_rally(PLAYER, castle, crate::RallyTarget::Ground(at(70, 50)))
        .unwrap();
    w.issue_ungarrison(PLAYER, castle, Some(worker)).unwrap();
    let tile = w.unit(worker).unwrap().position.tile_floor();
    assert!(tile.x > 50, "{tile:?}");
}

#[test]
fn a_recruit_does_not_appear_in_a_closed_pocket() {
    let mut w = village();
    let barracks = put(&mut w, BuildingKind::Barracks, 40, 50, 3);
    // The usual exit (43, 51) is free but sealed against the Barracks.
    for (x, y) in [(43, 50), (43, 52), (44, 50), (44, 51), (44, 52)] {
        put(&mut w, BuildingKind::PalisadeWall, x, y, 1);
    }
    w.issue_set_rally(PLAYER, barracks, crate::RallyTarget::Ground(at(60, 51)))
        .unwrap();
    w.issue_train(PLAYER, barracks, UnitKind::Militia).unwrap();
    advance(&mut w, 1_500);
    let man = w.units().find(|u| u.kind == UnitKind::Militia).unwrap();
    assert_eq!(man.position.tile_floor(), TileCoord::new(60, 51));
}

#[test]
fn a_paid_recruit_leaves_on_the_captains_side_of_the_wall() {
    paid_recruit(false, None);
}

#[test]
fn a_paid_recruit_leaves_on_the_sheltered_captains_side_of_the_wall() {
    paid_recruit(true, None);
}

#[test]
fn a_paid_recruit_waits_for_an_exit_on_the_captains_side() {
    paid_recruit(false, Some(Release::Blockers));
}

#[test]
fn the_sheltered_captains_recruit_waits_when_only_outside_exits_are_free() {
    paid_recruit(true, Some(Release::Blockers));
}

#[test]
fn opening_a_distant_wall_releases_a_waiting_recruit() {
    paid_recruit(false, Some(Release::Wall));
}

#[test]
fn losing_the_captain_releases_a_waiting_recruit_to_the_flag() {
    paid_recruit(false, Some(Release::Captain));
}

#[derive(Clone, Copy)]
enum Release {
    Blockers,
    Wall,
    Captain,
}

fn paid_recruit(shelter: bool, occupied: Option<Release>) {
    let mut w = village();
    w.set_human_seats(&[PLAYER]);
    w.economy.players.get_mut(&PLAYER).unwrap().age = Age::Castle;
    yard(&mut w, 49, 3);
    let barracks = put(&mut w, BuildingKind::Barracks, 49, 49, 3);
    w.issue_set_rally(PLAYER, barracks, crate::RallyTarget::Ground(at(70, 50)))
        .unwrap();
    let captain = w.spawn_kind(PLAYER, UnitKind::Captain, at(42, 50)).unwrap();
    w.issue_captain_mix(PLAYER, captain, [100, 0, 0, 0, 0])
        .unwrap();
    w.issue_captain_training(PLAYER, captain, true).unwrap();
    if shelter {
        for _ in 0..500 {
            w.advance();
            if !w.building(barracks).unwrap().production_queue.is_empty() {
                break;
            }
        }
        assert!(!w.building(barracks).unwrap().production_queue.is_empty());
        // The outside exits are within the search radius for a covered
        // ground flag, but none can reach this Castle's perimeter.
        let castle = put(&mut w, BuildingKind::Castle, 44, 48, 4);
        w.issue_garrison(PLAYER, captain, castle).unwrap();
    }
    if let Some(release) = occupied {
        let mut blockers = Vec::new();
        for (x, y) in (48..=52).map(|y| (48, y)).chain([(49, 48), (49, 52)]) {
            blockers.push(w.spawn_villager(PLAYER, at(x, y)).unwrap());
        }
        advance(&mut w, 1500);
        assert!(w.units().all(|u| u.kind != UnitKind::Militia));
        let building = w.building(barracks).unwrap();
        let entry = building.production_queue.front().unwrap();
        assert_eq!(entry.progress_ticks, entry.total_ticks);
        let clear = match release {
            Release::Blockers => blockers,
            Release::Wall => (43..=45)
                .map(|y| w.building_at(TileCoord::new(50, y)).unwrap())
                .collect(),
            Release::Captain => vec![captain],
        };
        w.issue_delete(PLAYER, &clear).unwrap();
    }
    for _ in 0..2000 {
        w.advance();
        if let Some(man) = w.units().find(|u| u.kind == UnitKind::Militia) {
            if matches!(occupied, Some(Release::Captain)) {
                assert_eq!(w.captain_controller(man.id), None);
                assert!(man.position.tile_floor().x > 50);
                return;
            }
            if matches!(occupied, Some(Release::Wall)) {
                assert_eq!(w.captain_controller(man.id), Some(captain));
                assert!(man.position.tile_floor().x > 50);
                return;
            }
            assert_eq!(w.unit(captain).is_none(), shelter);
            assert_eq!(w.captain_controller(man.id), Some(captain));
            assert!(man.position.tile_floor().x < 50, "{man:?}");
            return;
        }
    }
    panic!("the Captain received no recruit");
}

#[test]
fn a_steward_can_enter_home_when_the_flag_side_is_occupied() {
    let mut w = village();
    w.set_human_seats(&[PLAYER]);
    w.economy.players.get_mut(&PLAYER).unwrap().age = Age::Castle;
    yard(&mut w, 49, 4);
    let town = put(&mut w, BuildingKind::TownCenter, 49, 49, 4);
    w.issue_set_rally(PLAYER, town, crate::RallyTarget::Ground(at(40, 50)))
        .unwrap();
    for (x, y) in (48..=53).map(|y| (48, y)).chain([(49, 48), (49, 53)]) {
        w.spawn_villager(PLAYER, at(x, y)).unwrap();
    }
    w.issue_train(PLAYER, town, UnitKind::Steward).unwrap();
    let ticks = 60 * w.config().tick_hz + 20;
    advance(&mut w, ticks);
    assert!(
        w.building(town)
            .unwrap()
            .garrison
            .iter()
            .any(|g| g.unit.kind == UnitKind::Steward)
    );
}

#[test]
fn either_bank_of_a_barracks_in_a_wall_is_already_beside_its_own_flag() {
    for inside in [true, false] {
        let mut w = village();
        w.set_human_seats(&[PLAYER]);
        yard(&mut w, 49, 3);
        let barracks = put(&mut w, BuildingKind::Barracks, 49, 49, 3);
        w.issue_set_rally(PLAYER, barracks, crate::RallyTarget::Building(barracks))
            .unwrap();
        let (x, corner) = if inside { (48, 49) } else { (52, 51) };
        for (x, y) in (48..=52)
            .map(|y| (x, y))
            .chain([(corner, 48), (corner, 52)])
        {
            w.spawn_villager(PLAYER, at(x, y)).unwrap();
        }
        w.issue_train(PLAYER, barracks, UnitKind::Militia).unwrap();
        advance(&mut w, 1500);
        let man = w.units().find(|u| u.kind == UnitKind::Militia).unwrap();
        assert_eq!(man.position.tile_floor().x > 50, inside);
    }
}

#[test]
fn the_castle_across_a_split_exit_waits_in_both_work_modes() {
    fn run(no_sleep: bool, reload: bool) -> (u64, [u8; 32]) {
        let mut w = village();
        w.economy.no_sleep = no_sleep;
        w.set_human_seats(&[PLAYER]);
        yard(&mut w, 49, 3);
        let castle = put(&mut w, BuildingKind::Castle, 36, 48, 4);
        let barracks = put(&mut w, BuildingKind::Barracks, 49, 49, 3);
        w.issue_set_rally(PLAYER, barracks, crate::RallyTarget::Building(castle))
            .unwrap();
        let mut blockers = Vec::new();
        for (x, y) in (48..=52).map(|y| (48, y)).chain([(49, 48), (49, 52)]) {
            blockers.push(w.spawn_villager(PLAYER, at(x, y)).unwrap());
        }
        w.issue_train(PLAYER, barracks, UnitKind::Militia).unwrap();
        advance(&mut w, 1501);
        let hz = u64::from(w.config().tick_hz);
        while w.tick.0 % hz != (u64::from(barracks.0) + 2) % hz {
            w.advance();
        }
        let head = &w.building(barracks).unwrap().production_queue[0];
        assert_eq!(head.progress_ticks, head.total_ticks);
        if reload {
            let snapshot = w.snapshot([0; 32]).unwrap();
            w = GameWorld::new(w.config()).unwrap();
            w.set_human_seats(&[PLAYER]);
            w.restore_snapshot(&snapshot, [0; 32], &|| false).unwrap();
        }
        assert!(w.units().all(|u| u.kind != UnitKind::Militia));
        w.issue_delete(PLAYER, &blockers).unwrap();
        // Corpses remain in the exit buckets. Clear them at the same tick
        // in each run to measure only the wait for the next retry.
        for id in blockers {
            w.remove_unit(id);
        }
        for _ in 0..=w.config().tick_hz {
            w.advance();
            if let Some(man) = w.units().find(|u| u.kind == UnitKind::Militia) {
                assert!(man.position.tile_floor().x < 50);
                return (w.tick.0, w.canonical_hash());
            }
        }
        panic!("no recruit after the exit cleared (no_sleep={no_sleep}, reload={reload})");
    }
    let uninterrupted = run(false, false);
    assert_eq!(uninterrupted, run(true, false));
    assert_eq!(uninterrupted.0, run(false, true).0);
}

#[test]
fn a_sealed_yard_releases_the_recruit_after_a_gap_opens() {
    let mut w = village();
    w.set_human_seats(&[PLAYER]);
    yard(&mut w, 49, 0);
    let b = put(&mut w, BuildingKind::Barracks, 36, 49, 3);
    w.issue_set_rally(PLAYER, b, crate::RallyTarget::Ground(at(60, 50)))
        .unwrap();
    w.issue_train(PLAYER, b, UnitKind::Militia).unwrap();
    advance(&mut w, 1500);
    assert!(w.units().all(|u| u.kind != UnitKind::Militia));
    let gap: Vec<_> = (49..=51)
        .map(|y| w.building_at(TileCoord::new(50, y)).unwrap())
        .collect();
    w.issue_delete(PLAYER, &gap).unwrap();
    advance(&mut w, 1500);
    let man = w.units().find(|u| u.kind == UnitKind::Militia).unwrap();
    assert_eq!(man.position.tile_floor(), TileCoord::new(60, 50));
}

#[test]
fn a_house_covering_the_flag_still_gets_its_guard() {
    let mut w = village();
    w.set_human_seats(&[PLAYER]);
    let b = put(&mut w, BuildingKind::Barracks, 36, 49, 3);
    w.issue_set_rally(PLAYER, b, crate::RallyTarget::Ground(at(60, 50)))
        .unwrap();
    w.issue_train(PLAYER, b, UnitKind::Militia).unwrap();
    put(&mut w, BuildingKind::House, 60, 50, 2);
    advance(&mut w, 1500);
    let man = w.units().find(|u| u.kind == UnitKind::Militia).unwrap();
    let tile = man.position.tile_floor();
    assert!((59..=62).contains(&tile.x) && (49..=52).contains(&tile.y));
    assert!(w.building_at(tile).is_none());
}

#[test]
fn a_covered_flag_uses_the_closest_landing_across_all_free_exits() {
    let mut w = village();
    w.set_human_seats(&[PLAYER]);
    yard(&mut w, 49, 3);
    let b = put(&mut w, BuildingKind::Barracks, 49, 49, 3);
    w.issue_set_rally(PLAYER, b, crate::RallyTarget::Ground(at(49, 44)))
        .unwrap();
    w.issue_train(PLAYER, b, UnitKind::Militia).unwrap();
    put(&mut w, BuildingKind::House, 48, 44, 2);
    // The north-east exit is closest, but the wall separates it from
    // the tile directly north of the flag. Leave the south-west exit free.
    for (x, y) in (48..52).map(|y| (48, y)).chain([(49, 48)]) {
        w.spawn_villager(PLAYER, at(x, y)).unwrap();
    }
    advance(&mut w, 1500);
    let man = w.units().find(|u| u.kind == UnitKind::Militia).unwrap();
    assert_eq!(man.position.tile_floor(), TileCoord::new(49, 43));
}

#[test]
fn a_captain_skips_a_nearby_barracks_across_a_sealed_wall() {
    let mut w = village();
    w.set_human_seats(&[PLAYER]);
    w.economy.players.get_mut(&PLAYER).unwrap().age = Age::Castle;
    yard(&mut w, 49, 0);
    let sealed = put(&mut w, BuildingKind::Barracks, 52, 49, 3);
    let reachable = put(&mut w, BuildingKind::Barracks, 34, 49, 3);
    let captain = w.spawn_kind(PLAYER, UnitKind::Captain, at(46, 50)).unwrap();
    w.issue_captain_mix(PLAYER, captain, [100, 0, 0, 0, 0])
        .unwrap();
    w.issue_captain_training(PLAYER, captain, true).unwrap();
    for _ in 0..500 {
        w.advance();
        assert!(w.building(sealed).unwrap().production_queue.is_empty());
        if !w.building(reachable).unwrap().production_queue.is_empty() {
            return;
        }
    }
    panic!("no purchase at the reachable Barracks");
}
