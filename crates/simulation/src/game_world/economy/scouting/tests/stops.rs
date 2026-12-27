//! Every way a scout used to stop or to ride to and fro (#2847).
use super::super::goals::{APART_TILES, Goals};
use super::super::{
    DANGER_TICKS, REFUSED_TICKS, REFUSED_TILES, REGIONS_PER_TURN, REST_TICKS, START_TICKS,
    goal::DANGER_ROUND, near,
};
use super::{at, world};
use crate::{BuildingKind, GameWorld, TileVisibility, UnitKind, UnitTask};
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};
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
fn a_ride_that_does_not_get_on_is_given_up() {
    let (mut w, id) = known_square(&[]);
    w.issue_auto_scout(ME, id, true).unwrap();
    let first = next_goal(&mut w, id);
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
    let goal = next_goal(&mut w, id);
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
fn a_scout_with_nothing_left_looks_twice_then_says_so_and_reads_no_map() {
    let mut w = GameWorld::new(WorldConfig::new(64, 64, Seed(7)).unwrap()).unwrap();
    let id = w.spawn_unit(ME, at(32, 32)).unwrap();
    reveal(&mut w, ME, 0..64, &[]);
    w.issue_auto_scout(ME, id, true).unwrap();
    let rest = w.config().ticks(REST_TICKS);
    for tick in 0..rest {
        w.advance();
        assert!(waits(&w, id), "tick {tick}");
    }
    // Both looks began on its own tick.
    for _ in 0..2 * w.config().ticks(START_TICKS) {
        w.advance();
    }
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
fn a_search_reads_no_more_a_tick_on_a_larger_known_land() {
    for side in [256, 1024] {
        let mut w = GameWorld::new(WorldConfig::new(side, side, Seed(7)).unwrap()).unwrap();
        let id = w.spawn_unit(ME, at(side / 2, side / 2)).unwrap();
        reveal(&mut w, ME, 0..side, &[]);
        w.issue_auto_scout(ME, id, true).unwrap();
        let (mut read, mut most, mut ticks, mut late) = (0, 0, 0, 0);
        while w.economy.scouts[&id].rests == 0 {
            w.advance();
            let now = w.route_metrics.scout_regions;
            ticks += 1;
            let work = w.scout_work();
            assert_eq!((work.searching, work.longest), (1, ticks), "side {side}");
            assert_eq!(work.regions, now - read);
            most = most.max(now - read);
            read = now;
            late += u64::from(read == 0);
            assert!(ticks < 100, "the search does not end");
        }
        // Every region once, one a chunk on open ground.
        assert_eq!(read, (side as u64 / 32).pow(2));
        assert_eq!(most, u64::from(REGIONS_PER_TURN), "side {side}");
        assert_eq!(ticks - late, read / most + 1);
        assert!(late < w.config().ticks(START_TICKS), "{late} ticks late");
    }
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
