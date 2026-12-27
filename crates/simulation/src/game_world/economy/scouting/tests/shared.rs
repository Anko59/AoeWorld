//! Many scouts at once: who has its turn, who waits, and for how long.
use super::super::{REGIONS_PER_TURN, REST_TICKS, START_TICKS};
use super::at;
use super::stops::{next_goal, reveal};
use crate::{GameWorld, UnitTask};
use aoe_core::{EntityId, PlayerId, Seed, WorldConfig};

fn land(side: i32) -> GameWorld {
    GameWorld::new(WorldConfig::new(side, side, Seed(7)).unwrap()).unwrap()
}

fn scout(w: &mut GameWorld, player: u16, x: i32, y: i32) -> EntityId {
    let id = w.spawn_unit(PlayerId(player), at(x, y)).unwrap();
    w.issue_auto_scout(PlayerId(player), id, true).unwrap();
    id
}

/// Every scout looks over all its land and nothing is left.
#[test]
fn the_wait_with_nothing_left_grows_neither_with_the_players_nor_with_their_scouts() {
    const PLAYERS: u16 = 12;
    const EACH: u16 = 4;
    let mut w = land(1024);
    let mut scouts = Vec::new();
    for player in 0..PLAYERS {
        for step in 0..EACH {
            let (x, y) = (100 + 60 * i32::from(player), 100 + 200 * i32::from(step));
            scouts.push(scout(&mut w, player, x, y));
        }
        reveal(&mut w, PlayerId(player), 0..1024, &[]);
    }
    let regions = 1_024;
    let own_tick = w.config().ticks(START_TICKS);
    let turn = u64::from(REGIONS_PER_TURN);
    let mut ticks = 0;
    while scouts.iter().any(|id| w.economy.scouts[id].rests == 0) {
        w.advance();
        ticks += 1;
        let work = w.scout_work();
        if ticks == 2 * own_tick {
            // One with dark ground beside it, in the middle of all that.
            let newcomer = scout(&mut w, PLAYERS, 512, 512);
            next_goal(&mut w, newcomer);
            ticks += own_tick;
        }
        let longest = regions / turn + 2 * own_tick + 2;
        assert!(ticks <= longest, "{work:?} in tick {ticks}");
    }
    let waits = |id| w.unit(id).unwrap().task == UnitTask::Moving;
    assert!(scouts.iter().all(|&id| waits(id)), "one look is not enough");
}

/// The ticks until `count` scouts of one player ride out of a large known land,
/// and what they read.
fn ride_out_of_known_land(count: i32) -> (u64, u64) {
    let mut w = land(1024);
    reveal(&mut w, PlayerId(0), 0..700, &[]);
    let scouts: Vec<_> = (0..count)
        .map(|step| scout(&mut w, 0, 100 + 4 * step, 100))
        .collect();
    let mut ticks = 0;
    while scouts.iter().any(|&id| w.movement_order(id).is_none()) {
        w.advance();
        ticks += 1;
        assert!(ticks < 1_000, "{:?}", w.scout_work());
    }
    (ticks, w.route_metrics.scout_regions)
}

#[test]
fn ten_scouts_in_a_large_known_land_ride_about_as_soon_as_one() {
    let (alone, read) = ride_out_of_known_land(1);
    assert!(read > 8 * u64::from(REGIONS_PER_TURN), "{read} regions");
    let (ten, _) = ride_out_of_known_land(10);
    assert!(ten <= 2 * alone, "{ten} ticks, one alone {alone}");
}

#[test]
fn what_one_scout_found_finished_answers_the_next_on_the_same_land_only() {
    let mut w = land(256);
    let own_tick = w.config().ticks(START_TICKS);
    let first = scout(&mut w, 0, 60, 60);
    reveal(&mut w, PlayerId(0), 0..256, &[]);
    while w.economy.scouts[&first].rests == 0 {
        w.advance();
    }
    let read = w.route_metrics.scout_regions;
    assert_eq!(read, 64);
    let second = scout(&mut w, 0, 200, 200);
    for _ in 0..own_tick {
        w.advance();
    }
    assert_eq!(w.economy.scouts[&second].rests, 1);
    assert_eq!(
        w.route_metrics.scout_regions, read,
        "it read the land again"
    );
    // Another player's scout knows nothing of that.
    let other = scout(&mut w, 1, 100, 100);
    next_goal(&mut w, other);
    // After its rest the first looks itself.
    let read = w.route_metrics.scout_regions;
    w.issue_stop(PlayerId(1), other).unwrap();
    for _ in 0..w.config().ticks(REST_TICKS) + 2 * own_tick {
        w.advance();
    }
    assert!(w.route_metrics.scout_regions >= read + 64);
}

#[test]
fn many_scouts_beside_the_dark_all_ride_in_a_quarter_second_but_not_from_one_tick() {
    let mut w = land(1024);
    let mut scouts = Vec::new();
    for place in 0..400 {
        let (x, y) = (30 + place % 20 * 48, 30 + place / 20 * 48);
        scouts.push(scout(&mut w, (place / 4) as u16, x, y));
    }
    let mut read = Vec::new();
    for _ in 0..w.config().ticks(START_TICKS) {
        w.advance();
        read.push(w.scout_work().regions);
    }
    let rode = scouts
        .iter()
        .filter(|id| w.economy.scouts[id].goal.is_some());
    assert_eq!(rode.count(), scouts.len(), "{read:?}");
    let (most, all) = (read.iter().max().unwrap(), read.iter().sum::<u64>());
    assert!(most * 3 < all, "{read:?}");
}

/// A save says of a scout only that it explores; the rest starts anew.
#[test]
fn a_save_made_during_the_searches_loads_with_no_queue_and_no_answer() {
    let mut w = land(512);
    reveal(&mut w, PlayerId(0), 0..512, &[]);
    let first = scout(&mut w, 0, 60, 60);
    while w.economy.scouts[&first].rests == 0 {
        w.advance();
    }
    assert_eq!(w.economy.scouted_out.len(), 1);
    reveal(&mut w, PlayerId(1), 0..512, &[]);
    let second = scout(&mut w, 1, 300, 300);
    while w.economy.scouts[&second].search.is_none() {
        w.advance();
    }

    let saved = postcard::to_allocvec(&w.snapshot([0; 32]).unwrap()).unwrap();
    let saved = postcard::from_bytes(&saved).unwrap();
    let mut loaded = land(512);
    let report = loaded.restore_snapshot(&saved, [0; 32], &|| false).unwrap();
    assert_eq!(report.units_lost, 0);
    assert!(loaded.economy.scouted_out.is_empty());
    assert!(loaded.economy.scout_searches.is_empty());
    for id in [first, second] {
        assert!(loaded.unit(id).unwrap().auto_scout);
        assert!(loaded.economy.scouts[&id].search.is_none());
    }
    for _ in 0..20 {
        loaded.advance();
    }
    for id in [first, second] {
        assert_eq!(loaded.economy.scouts[&id].rests, 1, "it looked anew");
    }
}
