//! Every way a scout used to stop or to ride to and fro (#2847).

use super::super::{
    DANGER_TICKS, REFUSED_TICKS, REFUSED_TILES, REST_TICKS, START_TICKS, goal::DANGER_ROUND, near,
};
use super::at;
use crate::{BuildingKind, GameWorld, TileVisibility, UnitKind, UnitTask};
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, TileRect, WorldConfig};
use std::ops::Range;

const ME: PlayerId = PlayerId(0);
const HOME: TileCoord = TileCoord::new(128, 128);

/// A scout in the middle of a known square of 48 tiles, its border 24 away.
fn known_square(except: &[TileCoord]) -> (GameWorld, EntityId) {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let id = w.spawn_unit(ME, at(HOME.x, HOME.y)).unwrap();
    reveal(&mut w, ME, 104..152, except);
    (w, id)
}

pub(super) fn reveal(w: &mut GameWorld, player: PlayerId, side: Range<i32>, except: &[TileCoord]) {
    let observer = w.allocate_entity_id().unwrap();
    for y in side.clone() {
        for x in side.clone() {
            let tile = TileCoord::new(x, y);
            if !except.contains(&tile) {
                w.update_observer(observer, Some((player, tile, 0)));
            }
        }
    }
    w.update_observer(observer, None);
}

fn goal(w: &GameWorld, id: EntityId) -> TileCoord {
    w.movement_order(id).expect("it rides").target_tile
}

/// Until its own tick has come and it rides, at most a quarter of a second.
pub(super) fn next_goal(w: &mut GameWorld, id: EntityId) -> TileCoord {
    for _ in 0..w.config().ticks(START_TICKS) {
        w.advance();
        if w.movement_order(id).is_some() {
            break;
        }
    }
    goal(w, id)
}

#[test]
fn a_ride_that_ended_early_is_not_asked_for_again() {
    let (mut w, id) = known_square(&[]);
    w.issue_auto_scout(ME, id, true).unwrap();
    let first = next_goal(&mut w, id);
    // The ride ends far from its goal, and a tree falling somewhere clears
    // the error it left.
    let index = w.lookup[&id];
    w.stop_movement(index);
    w.set_movement_error(index, None);
    let second = next_goal(&mut w, id);
    assert!(
        near(first, second) > REFUSED_TILES,
        "{first:?}, then {second:?}"
    );
    assert_eq!(w.route_metrics.scout_failures, 1);
}

#[test]
fn a_hit_scout_leaves_the_danger_and_goes_on_scouting() {
    let (mut w, id) = known_square(&[]);
    w.issue_auto_scout(ME, id, true).unwrap();
    // Hit before it rides, when it used to turn and fight for good.
    let enemy = w
        .spawn_kind(PlayerId(1), UnitKind::Archer, at(HOME.x + 5, HOME.y))
        .unwrap();
    let index = w.lookup[&id];
    w.retaliate(index, enemy, &mut Vec::new());
    assert!(w.unit(id).unwrap().auto_scout);
    assert!(w.unit(id).unwrap().attack_target.is_none());
    for _ in 0..20 {
        w.advance();
    }
    let goal = goal(&w, id);
    assert!(near(goal, TileCoord::new(HOME.x + 5, HOME.y)) > DANGER_ROUND);
    assert!(goal.x <= HOME.x, "it rides past the archer to {goal:?}");
    assert!(w.unit(id).unwrap().auto_scout);
    assert!(w.route_metrics.scout_escapes >= 1);
}

#[test]
fn scouts_of_one_player_divide_the_ground() {
    let (mut w, first) = known_square(&[]);
    let mut scouts = vec![first];
    for step in 1..4 {
        scouts.push(w.spawn_unit(ME, at(HOME.x + step, HOME.y)).unwrap());
    }
    for &scout in &scouts {
        w.issue_auto_scout(ME, scout, true).unwrap();
    }
    for _ in 0..w.config().ticks(START_TICKS) {
        w.advance();
    }
    let goals: Vec<_> = scouts.iter().map(|&scout| goal(&w, scout)).collect();
    for (index, &one) in goals.iter().enumerate() {
        for &other in &goals[index + 1..] {
            assert!(near(one, other) >= 16, "{goals:?}");
        }
    }
}

#[test]
fn a_way_that_opens_behind_a_search_is_found_by_the_next_one() {
    const WALL: i32 = 200;
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let id = w.spawn_unit(ME, at(WALL - 10, 128)).unwrap();
    let mut wall = Vec::new();
    for y in 0..256 {
        let tile = TileRect::from_xywh(WALL, y, 1, 1);
        let built = w.insert_building(PlayerId(1), BuildingKind::StoneWall, tile, true);
        wall.push(built.unwrap());
    }
    // All on this side of the wall is known, and a strip behind it.
    let observer = w.allocate_entity_id().unwrap();
    for (x, y) in (0..256).flat_map(|y| (0..WALL + 4).map(move |x| (x, y))) {
        w.update_observer(observer, Some((ME, TileCoord::new(x, y), 0)));
    }
    w.update_observer(observer, None);
    w.issue_auto_scout(ME, id, true).unwrap();
    while w.route_metrics.scout_regions == 0 {
        w.advance();
    }
    assert_eq!(w.route_metrics.scout_regions, 32, "it still searches");
    // The nearest regions, those at this piece of the wall, were read.
    w.remove_building(wall[128]);
    let rest = w.config().ticks(REST_TICKS);
    let mut waited = 0;
    while w.movement_order(id).is_none() {
        assert!(waits(&w, id), "idle after {waited} ticks");
        assert!(waited <= rest + 10, "it did not look again");
        w.advance();
        waited += 1;
    }
    assert!(
        waited >= rest,
        "found after {waited} ticks, by the same search"
    );
    assert!(goal(&w, id).x > WALL, "{:?}", goal(&w, id));
}

#[test]
fn scouts_of_many_players_enabled_together_all_ride_and_divide_the_ground() {
    let mut w = GameWorld::new(WorldConfig::new(1024, 1024, Seed(7)).unwrap()).unwrap();
    let mut scouts = Vec::new();
    for player in 0..20 {
        for step in 0..10 {
            let place = at(60 + player * 45 + step, 500);
            let id = w.spawn_unit(PlayerId(player as u16), place).unwrap();
            w.issue_auto_scout(PlayerId(player as u16), id, true)
                .unwrap();
            scouts.push(id);
        }
    }
    for _ in 0..5 {
        w.advance();
    }
    for realm in scouts.chunks(10) {
        let goals: std::collections::BTreeSet<_> = realm.iter().map(|&id| goal(&w, id)).collect();
        assert!(goals.len() >= 8, "ten scouts ride to {goals:?}");
    }
    // Nor does one stand where a ride ends, until its own tick comes.
    for tick in 5..15 {
        w.advance();
        let stands = |id: &&EntityId| w.movement_order(**id).is_none();
        let standing: Vec<_> = scouts.iter().filter(stands).collect();
        assert!(standing.is_empty(), "tick {tick}: {standing:?} stand");
    }
}

/// A small land, all of it known but one tile, and a scout riding there.
fn last_dark_tile(dark: TileCoord) -> (GameWorld, EntityId) {
    let mut w = GameWorld::new(WorldConfig::new(64, 64, Seed(7)).unwrap()).unwrap();
    let id = w.spawn_unit(ME, at(20, 32)).unwrap();
    reveal(&mut w, ME, 0..64, &[dark]);
    w.issue_auto_scout(ME, id, true).unwrap();
    assert!(near(next_goal(&mut w, id), dark) <= 1);
    (w, id)
}

/// It stands without a ride, but is not idle: that means nothing is left.
fn waits(w: &GameWorld, id: EntityId) -> bool {
    let unit = w.unit(id).unwrap();
    unit.auto_scout && unit.task == UnitTask::Moving && w.movement_order(id).is_none()
}

#[test]
fn a_scout_hit_before_the_last_dark_ground_leaves_waits_and_comes_back() {
    let (dark, danger) = (TileCoord::new(48, 32), TileCoord::new(40, 32));
    let (mut w, id) = last_dark_tile(dark);
    let place = |w: &GameWorld| w.unit(id).unwrap().position.tile_floor();
    while near(place(&w), danger) > DANGER_ROUND - 4 {
        w.advance();
    }
    assert!(w.scout_hit(id, danger), "it was riding");
    let calm = w.config().ticks(DANGER_TICKS);
    let mut waited = 0;
    for tick in 1..calm {
        w.advance();
        if let Some(order) = w.movement_order(id) {
            assert!(near(order.target_tile, dark) > 1, "back at tick {tick}");
        }
        assert_ne!(w.unit(id).unwrap().task, UnitTask::Idle, "tick {tick}");
        waited += u32::from(waits(&w, id));
    }
    assert!(near(place(&w), danger) > DANGER_ROUND, "{:?}", place(&w));
    assert!(u64::from(waited) > calm / 2, "waited {waited} of {calm}");
    for _ in 0..w.config().ticks(REST_TICKS) + 600 {
        w.advance();
        if w.visibility(ME, dark) != TileVisibility::Unexplored {
            return;
        }
    }
    panic!("the dark tile was left alone for good");
}

#[test]
fn a_goal_that_failed_is_tried_again_after_its_minute() {
    let dark = TileCoord::new(48, 32);
    let (mut w, id) = last_dark_tile(dark);
    let index = w.lookup[&id];
    w.stop_movement(index);
    w.set_movement_error(index, None);
    let minute = w.config().ticks(REFUSED_TICKS);
    let mut waited = 0;
    let late = w.config().ticks(START_TICKS);
    while waited <= minute + late {
        w.advance();
        if w.movement_order(id).is_some() {
            break;
        }
        assert!(waits(&w, id), "idle after {waited} ticks");
        waited += 1;
    }
    assert!(
        (minute - 2..=minute + late).contains(&waited),
        "waited {waited} ticks, not {minute}"
    );
    assert!(near(goal(&w, id), dark) <= 1);
}

#[test]
fn a_scout_pushed_while_it_searches_does_not_start_again() {
    let mut w = GameWorld::new(WorldConfig::new(512, 512, Seed(7)).unwrap()).unwrap();
    let id = w.spawn_unit(ME, at(256, 256)).unwrap();
    reveal(&mut w, ME, 64..448, &[]);
    w.issue_auto_scout(ME, id, true).unwrap();
    let index = w.lookup[&id];
    // Six ticks for the known land of twelve chunks a side, up to four before
    // it begins, and some to spare.
    for tick in 0..14 {
        w.advance();
        if w.movement_order(id).is_some() {
            assert!(tick > 1, "the search was over before the push");
            return;
        }
        let left = w.units[index].state.position.tile_floor();
        w.units[index].state.position = at(256 + tick % 2, 256);
        let state = w.units[index].state;
        w.track_unit_step(id, left, &state);
    }
    panic!("{} regions and no goal", w.route_metrics.scout_regions);
}
