//! Every way a scout used to stop or to ride to and fro (#2847).
use super::super::goals::{APART_TILES, Goals};
use super::super::{
    DANGER_TICKS, REFUSED_TICKS, REFUSED_TILES, REST_TICKS, goal::DANGER_ROUND, near,
};
use super::{at, world};
use crate::{GameWorld, TileVisibility, UnitKind, UnitTask};
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, WorldConfig, WorldPosition};
use std::ops::Range;

const ME: PlayerId = PlayerId(0);
const HOME: TileCoord = TileCoord::new(128, 128);

/// A scout in the middle of a known square of 48 tiles, its border 24 away.
fn known_square(except: &[TileCoord]) -> (GameWorld, EntityId) {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let id = w.spawn_unit(ME, at(HOME.x, HOME.y)).unwrap();
    reveal(&mut w, 104..152, except);
    (w, id)
}

fn reveal(w: &mut GameWorld, side: Range<i32>, except: &[TileCoord]) {
    let observer = w.allocate_entity_id().unwrap();
    for y in side.clone() {
        for x in side.clone() {
            let tile = TileCoord::new(x, y);
            if !except.contains(&tile) {
                w.update_observer(observer, Some((ME, tile, 0)));
            }
        }
    }
    w.update_observer(observer, None);
}

fn goal(w: &GameWorld, id: EntityId) -> TileCoord {
    w.movement_order(id).expect("it rides").target_tile
}

/// Ticks of `ticks` in which the scout has no ride.
fn standing(w: &mut GameWorld, id: EntityId, ticks: u32) -> u32 {
    let mut stood = 0;
    for _ in 0..ticks {
        w.advance();
        stood += u32::from(w.movement_order(id).is_none());
    }
    stood
}

#[test]
fn a_scout_does_not_stop_between_its_rides() {
    let (mut w, id) = world();
    w.issue_auto_scout(ME, id, true).unwrap();
    let stood = standing(&mut w, id, 2_000);
    assert!(stood <= 20, "stood {stood} of 2,000 ticks");
    assert!(w.route_metrics.scout_rides > 10);
}

#[test]
fn hundreds_of_other_scouts_do_not_hold_one_up() {
    let mut w = GameWorld::new(WorldConfig::new(1024, 1024, Seed(7)).unwrap()).unwrap();
    let mine = w.spawn_unit(ME, at(64, 64)).unwrap();
    w.issue_auto_scout(ME, mine, true).unwrap();
    for row in 0..20 {
        for column in 0..20 {
            let place = at(200 + column * 40, 200 + row * 40);
            let other = w.spawn_unit(PlayerId(1), place).unwrap();
            w.issue_auto_scout(PlayerId(1), other, true).unwrap();
        }
    }
    let stood = standing(&mut w, mine, 600);
    assert!(stood <= 30, "stood {stood} of 600 ticks");
}

#[test]
fn a_ride_that_ended_early_is_not_asked_for_again() {
    let (mut w, id) = known_square(&[]);
    w.issue_auto_scout(ME, id, true).unwrap();
    w.advance();
    let first = goal(&w, id);
    // The ride ends far from its goal, and a tree falling somewhere clears
    // the error it left.
    let index = w.lookup[&id];
    w.stop_movement(index);
    w.set_movement_error(index, None);
    w.advance();
    let second = goal(&w, id);
    assert!(
        near(first, second) > REFUSED_TILES,
        "{first:?}, then {second:?}"
    );
    assert_eq!(w.route_metrics.scout_failures, 1);
}

#[test]
fn a_ride_that_does_not_get_on_is_given_up() {
    let (mut w, id) = known_square(&[]);
    w.issue_auto_scout(ME, id, true).unwrap();
    w.advance();
    let first = goal(&w, id);
    let index = w.lookup[&id];
    // Held where it stands, as by a crowd.
    let held = w.units[index].state.position;
    for _ in 0..300 {
        w.advance();
        let left = w.units[index].state.position.tile_floor();
        w.units[index].state.position = held;
        let state = w.units[index].state;
        w.track_unit_step(id, left, &state);
        if w.movement_order(id).is_some_and(|o| o.target_tile != first) {
            return;
        }
    }
    panic!("still riding to {first:?}");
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
fn a_wide_border_comes_before_a_crumb_left_behind() {
    let crumb = [TileCoord::new(140, 128), TileCoord::new(140, 129)];
    let (mut w, id) = known_square(&crumb);
    w.issue_auto_scout(ME, id, true).unwrap();
    w.advance();
    let goal = goal(&w, id);
    assert!(near(goal, crumb[0]) > REFUSED_TILES, "rides to the crumb");
    assert!(near(goal, HOME) >= 23, "{goal:?}");
}

/// Total ground alone favours a scout that rides one narrow strip far away and
/// leaves the land round its own town dark. In a model of open ground that one
/// uncovers 900 of these tiles, one that winds near its start about 4,000.
#[test]
fn scouts_uncover_the_land_near_their_start_first() {
    const NEAR: i32 = 100;
    let mut w = GameWorld::new(WorldConfig::new(1536, 1536, Seed(7)).unwrap()).unwrap();
    let mut starts = Vec::new();
    for place in 0..16 {
        // Each has its own player, so none leaves ground to another.
        let start = TileCoord::new(240 + place % 4 * 350, 240 + place / 4 * 350);
        let player = PlayerId(place as u16);
        let id = w.spawn_unit(player, at(start.x, start.y)).unwrap();
        w.issue_auto_scout(player, id, true).unwrap();
        starts.push((player, start));
    }
    for _ in 0..w.config().tick_hz * 60 * 10 {
        w.advance();
    }
    let mut uncovered = 0;
    for &(player, start) in &starts {
        for (x, y) in (-NEAR..=NEAR).flat_map(|y| (-NEAR..=NEAR).map(move |x| (x, y))) {
            let tile = TileCoord::new(start.x + x, start.y + y);
            uncovered += u32::from(
                x * x + y * y <= NEAR * NEAR
                    && w.visibility(player, tile) != TileVisibility::Unexplored,
            );
        }
    }
    let each = uncovered / starts.len() as u32;
    assert!(each >= 2_500, "{each} tiles within {NEAR} of the start");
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
    w.advance();
    let goals: Vec<_> = scouts.iter().map(|&scout| goal(&w, scout)).collect();
    for (index, &one) in goals.iter().enumerate() {
        for &other in &goals[index + 1..] {
            assert!(near(one, other) >= 16, "{goals:?}");
        }
    }
}

#[test]
fn a_scout_with_nothing_left_says_so_and_reads_no_map() {
    let mut w = GameWorld::new(WorldConfig::new(64, 64, Seed(7)).unwrap()).unwrap();
    let id = w.spawn_unit(ME, at(32, 32)).unwrap();
    reveal(&mut w, 0..64, &[]);
    w.issue_auto_scout(ME, id, true).unwrap();
    w.advance();
    let unit = w.unit(id).unwrap();
    assert!(unit.auto_scout && unit.task == UnitTask::Idle && !unit.moving);
    let read = w.route_metrics.scout_regions;
    // Others of its player go about: their sight changes every tick.
    let walker = w.spawn_villager(ME, at(10, 10)).unwrap();
    w.issue_move(walker, at(50, 10)).unwrap();
    for _ in 0..100 {
        w.advance();
    }
    assert_eq!(w.route_metrics.scout_regions, read);
    assert_eq!(w.unit(id).unwrap().task, UnitTask::Idle);
}

#[test]
fn the_table_of_goals_finds_the_nearest_other_scout_of_the_player() {
    let mut goals = Goals::default();
    let mut all = Vec::new();
    for step in 0..300_u32 {
        let place = |by: u32| (step.wrapping_mul(by) % 400) as i32;
        let goal = TileCoord::new(place(7_919), place(104_729));
        let (player, id) = (PlayerId(step as u16 % 3), EntityId(step + 1));
        goals.add(player, id, goal);
        all.push((player, id, goal));
    }
    for (player, id, goal) in all.drain(..50).collect::<Vec<_>>() {
        goals.remove(player, id, goal);
    }
    for &(player, id, tile) in &all {
        let others = all.iter().filter(|o| o.0 == player && o.1 != id);
        let nearest = others.map(|o| near(o.2, tile)).min();
        let close = nearest.filter(|&away| away < APART_TILES);
        assert_eq!(goals.close(player, id, tile), close);
    }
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
}

/// A small land, all of it known but one tile, and a scout riding there.
fn last_dark_tile(dark: TileCoord) -> (GameWorld, EntityId) {
    let mut w = GameWorld::new(WorldConfig::new(64, 64, Seed(7)).unwrap()).unwrap();
    let id = w.spawn_unit(ME, at(20, 32)).unwrap();
    reveal(&mut w, 0..64, &[dark]);
    w.issue_auto_scout(ME, id, true).unwrap();
    w.advance();
    assert!(near(goal(&w, id), dark) <= 1);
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
    while waited <= minute + 2 {
        w.advance();
        if w.movement_order(id).is_some() {
            break;
        }
        assert!(waits(&w, id), "idle after {waited} ticks");
        waited += 1;
    }
    assert!(
        (minute - 2..=minute + 2).contains(&waited),
        "waited {waited} ticks, not {minute}"
    );
    assert!(near(goal(&w, id), dark) <= 1);
}

#[test]
fn a_scout_pushed_while_it_searches_does_not_start_again() {
    let mut w = GameWorld::new(WorldConfig::new(512, 512, Seed(7)).unwrap()).unwrap();
    let id = w.spawn_unit(ME, at(256, 256)).unwrap();
    reveal(&mut w, 64..448, &[]);
    w.issue_auto_scout(ME, id, true).unwrap();
    let index = w.lookup[&id];
    // Six ticks for the known land of twelve chunks a side, and some to spare.
    for tick in 0..10 {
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

#[test]
fn a_scout_hit_while_it_waits_still_waits_after_it_fled() {
    let (dark, danger) = (TileCoord::new(48, 32), TileCoord::new(40, 32));
    let (mut w, id) = last_dark_tile(dark);
    w.scout_hit(id, danger);
    let mut ticks = 0;
    while !waits(&w, id) {
        w.advance();
        ticks += 1;
        assert!(ticks < 600, "it never waited");
    }
    // The same enemy again: it flees, for it stands without a ride.
    assert!(!w.scout_hit(id, danger));
    let from = WorldPosition::from_tile_center(danger).unwrap();
    let away = |to: WorldPosition| {
        let (x, y) = (i64::from(to.x - from.x), i64::from(to.y - from.y));
        x * x + y * y
    };
    assert!(w.flee(id, away));
    for tick in 0..100 {
        w.advance();
        assert_ne!(w.unit(id).unwrap().task, UnitTask::Idle, "tick {tick}");
    }
    assert!(waits(&w, id));
}
