mod begun;
mod turns;

use super::arrival::{Orders, Point, Seen};
use super::income::Income;
use super::row::{Delay, Events, OrderCounts, TickRow};
use std::collections::BTreeMap;

const TILE: i32 = 1024;

fn tiles(x: i32) -> Point {
    (x * TILE, 0)
}

fn unit(id: u32, x: Point, stepped: bool, goal: Option<i32>) -> Seen {
    Seen {
        id,
        position: x,
        stepped,
        goal: goal.map(tiles),
        in_group: false,
        ordered: goal.map(|_| 1),
        moving: goal.is_some(),
        fighting: false,
    }
}

/// The same unit with a target to attack.
fn fighter(id: u32, x: Point, goal: Option<i32>) -> Seen {
    Seen {
        fighting: true,
        ..unit(id, x, true, goal)
    }
}

/// A soldier of a group whose place in it is at `place`.
fn soldier(id: u32, x: i32, place: i32, moving: bool) -> Seen {
    Seen {
        in_group: true,
        moving,
        ..unit(id, tiles(x), moving, Some(place))
    }
}

/// An observer fed by hand, one tick at a time.
#[derive(Default)]
struct Watch {
    orders: Orders,
    events: Events,
    total: TickRow,
}

impl Watch {
    fn tick(&mut self, tick: u64, units: &[Seen]) {
        let mut row = TickRow::default();
        for seen in units {
            self.orders.watch(tick, *seen, &mut row, &mut self.events);
        }
        self.orders.finish(tick, &mut row, &mut self.events);
        self.total.marches += &row.marches;
        self.total.short_orders += &row.short_orders;
        self.total.chases += &row.chases;
    }

    /// Marches given, arrived and ended without arriving.
    fn counts(&self) -> (u64, u64, u64) {
        let marches = &self.total.marches;
        (
            marches.given,
            marches.arrived,
            marches.ended() - marches.arrived,
        )
    }
}

fn delays(list: &[(u64, u64)]) -> Vec<Delay> {
    list.iter()
        .map(|&(tick, ticks)| Delay { tick, ticks })
        .collect()
}

#[test]
fn an_order_is_counted_once_and_arrives_within_two_tiles_of_its_goal() {
    let mut watch = Watch::default();
    watch.tick(1, &[unit(7, tiles(0), false, Some(10))]);
    watch.tick(2, &[unit(7, tiles(0), false, Some(10))]);
    watch.tick(3, &[unit(7, tiles(1), true, Some(10))]);
    watch.tick(4, &[unit(7, tiles(5), true, Some(10))]);
    assert_eq!(watch.counts(), (1, 0, 0), "not there yet");
    watch.tick(9, &[unit(7, tiles(8), true, Some(10))]);
    assert_eq!(watch.counts(), (1, 1, 0), "two tiles away is there");
    watch.tick(10, &[unit(7, tiles(10), false, None)]);
    assert_eq!(
        watch.counts(),
        (1, 1, 0),
        "an order that ended is not counted again"
    );
    assert_eq!(watch.events.first_steps, delays(&[(3, 2)]));
    assert_eq!(watch.events.arrivals, delays(&[(9, 8)]));
    assert_eq!(watch.orders.open(), 0);
}

#[test]
fn a_unit_that_stepped_in_the_tick_its_order_shows_has_a_delay_of_zero() {
    let mut watch = Watch::default();
    watch.tick(5, &[unit(1, tiles(0), true, Some(30))]);
    assert_eq!(watch.events.first_steps, delays(&[(5, 0)]));
    watch.tick(6, &[unit(1, tiles(1), true, Some(30))]);
    assert_eq!(
        watch.events.first_steps.len(),
        1,
        "one first step per order"
    );
}

#[test]
fn an_order_that_begins_within_eight_tiles_of_its_goal_is_a_short_one() {
    let mut watch = Watch::default();
    watch.tick(
        5,
        &[
            unit(1, tiles(29), false, Some(30)),
            unit(2, tiles(23), false, Some(30)),
            unit(3, tiles(22), false, Some(30)),
        ],
    );
    let short = OrderCounts {
        given: 2,
        arrived: 1,
        ..OrderCounts::default()
    };
    assert_eq!(watch.total.short_orders, short, "unit 1 is there at once");
    assert_eq!(watch.counts(), (1, 0, 0), "eight tiles away is a march");
    assert!(
        watch.events.arrivals.is_empty(),
        "it says nothing of a march"
    );
}

#[test]
fn a_chase_that_ends_in_reach_of_its_target_is_no_march_given_up() {
    let mut watch = Watch::default();
    // An archer stops five tiles from its target, a swordsman beside it, and
    // the target of the third unit walks on.
    watch.tick(1, &[1, 2, 3].map(|id| fighter(id, tiles(0), Some(20))));
    watch.tick(
        9,
        &[
            fighter(1, tiles(15), None),
            fighter(2, tiles(19), None),
            fighter(3, tiles(9), Some(22)),
        ],
    );
    let chases = OrderCounts {
        given: 4,
        arrived: 1,
        into_fight: 1,
        replaced: 1,
        ..OrderCounts::default()
    };
    assert_eq!(watch.total.chases, chases);
    assert_eq!(watch.counts(), (0, 0, 0));
    assert!(watch.events.arrivals.is_empty());
}

#[test]
fn a_march_says_how_it_ended() {
    let mut watch = Watch::default();
    watch.tick(
        1,
        &[1, 2, 3, 4, 5].map(|id| unit(id, tiles(0), true, Some(20))),
    );
    watch.tick(
        9,
        &[
            unit(1, tiles(9), true, Some(40)),
            fighter(2, tiles(9), Some(12)),
            fighter(3, tiles(9), None),
            unit(4, tiles(9), false, None),
        ],
    );
    let marches = OrderCounts {
        given: 6,
        arrived: 0,
        replaced: 1,
        into_fight: 2,
        stopped: 1,
        lost: 1,
        parked: 0,
    };
    assert_eq!(watch.total.marches, marches);
    assert_eq!(watch.total.chases.given, 1, "unit 2 turned to a target");
}

#[test]
fn a_new_goal_gives_the_old_order_up_unless_it_had_arrived() {
    let mut watch = Watch::default();
    watch.tick(
        1,
        &[
            unit(1, tiles(0), true, Some(10)),
            unit(2, tiles(0), true, Some(10)),
        ],
    );
    watch.tick(
        4,
        &[
            unit(1, tiles(3), true, Some(20)),
            unit(2, tiles(9), true, Some(10)),
        ],
    );
    assert_eq!(
        watch.counts(),
        (3, 1, 1),
        "unit 1 changed its mind far from 10, unit 2 arrived"
    );
    watch.tick(
        6,
        &[
            unit(1, tiles(5), true, Some(20)),
            unit(2, tiles(10), true, Some(25)),
        ],
    );
    assert_eq!(
        watch.counts(),
        (4, 1, 1),
        "an order that had arrived is not given up when replaced"
    );
}

#[test]
fn an_order_that_ends_far_from_its_goal_is_given_up_and_one_that_ends_near_it_arrived() {
    let mut watch = Watch::default();
    watch.tick(
        1,
        &[
            unit(1, tiles(0), true, Some(10)),
            unit(2, tiles(0), true, Some(10)),
        ],
    );
    watch.tick(
        5,
        &[
            unit(1, tiles(4), false, None),
            unit(2, tiles(9), false, None),
        ],
    );
    assert_eq!(watch.counts(), (2, 1, 1));
    assert_eq!(watch.events.arrivals, delays(&[(5, 4)]));
}

#[test]
fn a_unit_that_leaves_the_world_ends_its_order_where_it_was_last_seen() {
    let mut watch = Watch::default();
    watch.tick(
        1,
        &[
            unit(1, tiles(0), true, Some(10)),
            unit(2, tiles(0), true, Some(10)),
        ],
    );
    watch.tick(
        3,
        &[
            unit(1, tiles(9), true, Some(10)),
            unit(2, tiles(2), true, Some(10)),
        ],
    );
    assert_eq!(watch.counts(), (2, 1, 0), "unit 1 arrived at tick 3");
    // Both are gone after tick 4 (killed, or inside a building).
    watch.tick(4, &[]);
    assert_eq!(
        watch.counts(),
        (2, 1, 1),
        "unit 2 was far from its goal when it left"
    );
    assert_eq!(watch.orders.open(), 0);
}

#[test]
fn a_detour_of_a_soldier_in_a_group_is_no_order_of_its_own() {
    let (place, detour) = (Some(tiles(40)), Some(tiles(9)));
    assert_eq!(Seen::sent(place, None, false), (place, true));
    assert_eq!(Seen::sent(place, detour, false), (place, true));
    assert_eq!(Seen::sent(None, detour, false), (detour, false));
    assert_eq!(
        Seen::sent(place, detour, true),
        (detour, false),
        "with a target its own order is the chase"
    );
    assert_eq!(Seen::sent(place, None, true), (place, true));
}

#[test]
fn every_soldier_of_a_group_is_one_march_to_its_own_place() {
    let mut watch = Watch::default();
    watch.tick(1, &[1, 2, 3].map(|id| soldier(id, 0, 40, true)));
    // Places move a little when the group takes another shape.
    watch.tick(50, &[1, 2, 3].map(|id| soldier(id, 20, 44, true)));
    assert_eq!(watch.counts(), (3, 0, 0));
    // One is there, one is stuck though the engine has it try on, one creeps on.
    let late = |tick: u64, x: i32| {
        [
            soldier(1, 43, 44, false),
            soldier(2, 30 + (tick % 2) as i32, 44, true),
            soldier(3, x, 44, true),
        ]
    };
    watch.tick(100, &late(100, 30));
    watch.tick(500, &late(500, 34));
    watch.tick(699, &late(699, 34));
    assert_eq!(watch.counts(), (3, 1, 0), "it may still get on");
    watch.tick(700, &late(700, 34));
    assert_eq!(watch.total.marches.stopped, 1, "a minute on one spot");
    // Its next try is no new march, and its group's end changes nothing.
    watch.tick(900, &[1, 2, 3].map(|id| soldier(id, 43, 44, true)));
    watch.tick(901, &[1, 2, 3].map(|id| unit(id, tiles(43), false, None)));
    assert_eq!(watch.counts(), (3, 2, 1));
    assert_eq!(watch.orders.open(), 0);
}

#[test]
fn a_soldier_the_engine_set_down_is_parked_and_one_it_has_try_is_stopped() {
    let mut watch = Watch::default();
    watch.tick(1, &[1, 2].map(|id| soldier(id, 0, 40, true)));
    // Both stand at 20. From tick 100 the engine leaves unit 1 alone, and has
    // unit 2 try again every 256 ticks.
    for tick in 50..=1_000 {
        let tries = tick < 100;
        watch.tick(
            tick,
            &[
                soldier(1, 20, 40, tries),
                soldier(2, 20, 40, tries || tick % 256 == 0),
            ],
        );
        if tick == 698 {
            assert_eq!(watch.total.marches.parked, 0, "set down less than a minute");
        }
    }
    let marches = &watch.total.marches;
    assert_eq!((marches.parked, marches.stopped), (1, 1));
    assert_eq!(marches.ended(), 1, "a parked soldier is not in the share");
}

#[test]
fn a_group_sent_again_close_by_marches_again_once_its_march_is_over() {
    let sent = |tick, seen: Seen| Seen {
        ordered: Some(tick),
        ..seen
    };
    let mut watch = Watch::default();
    // Unit 1 arrives, unit 2 stops at 10 and unit 3 at 36, four tiles from its place.
    watch.tick(1, &[1, 2, 3].map(|id| soldier(id, 0, 40, true)));
    let over = [(1, 40, 40), (2, 10, 40), (3, 36, 40)];
    watch.tick(100, &over.map(|(id, x, place)| soldier(id, x, place, true)));
    watch.tick(700, &over.map(|(id, x, place)| soldier(id, x, place, true)));
    assert_eq!(watch.counts(), (3, 1, 2));
    // The engine gives them other places: no new march.
    watch.tick(701, &over.map(|(id, x, _)| soldier(id, x, 42, true)));
    assert_eq!(watch.counts(), (3, 1, 2));
    // Their player sends them three tiles on: far for unit 2, close for the others.
    let again = over.map(|(id, x, _)| sent(702, soldier(id, x, 43, true)));
    watch.tick(702, &again);
    watch.tick(703, &again);
    assert_eq!(watch.counts(), (4, 1, 2), "unit 2 marches again, once");
    assert_eq!(watch.total.short_orders.given, 2);
    // On its way, an order to a place close by is still the same march.
    watch.tick(710, &[sent(710, soldier(2, 20, 46, true))]);
    watch.tick(800, &[sent(710, soldier(2, 46, 46, false))]);
    assert_eq!(watch.counts(), (4, 2, 2));
}

#[test]
fn a_villager_that_commutes_unseen_is_walking_until_it_lands() {
    // It waits at its starting place for the time of the walk, then stands at its goal.
    let mut watch = Watch::default();
    for tick in 1..=900 {
        watch.tick(tick, &[unit(1, tiles(0), false, Some(60))]);
    }
    assert_eq!(watch.counts(), (1, 0, 0), "it has not given up");
    watch.tick(901, &[unit(1, tiles(60), true, None)]);
    assert_eq!(watch.counts(), (1, 1, 0));
    assert_eq!(watch.events.arrivals, delays(&[(901, 900)]));
}

#[test]
fn a_soldier_of_a_group_that_is_not_on_its_way_has_no_order() {
    let mut watch = Watch::default();
    let resting = [soldier(1, 40, 40, true), soldier(2, 0, 40, false)];
    watch.tick(1, &resting);
    watch.tick(200, &resting);
    assert_eq!(watch.counts(), (0, 0, 0));
    assert_eq!(watch.total.short_orders.given, 0);
    // Sent somewhere else, both march.
    watch.tick(201, &[1, 2].map(|id| soldier(id, 40, 90, true)));
    watch.tick(202, &[1, 2].map(|id| soldier(id, 41, 140, true)));
    assert_eq!(watch.counts(), (4, 0, 2));
    assert_eq!(watch.total.marches.replaced, 2, "a new leg far away");
}

/// The engine's rule for `recent_deliveries`: credits are labelled with the
/// tick that made them; the window read at tick `t` holds the five-second
/// buckets `t / 50 - 11` through `t / 50`.
fn recent(credits: &BTreeMap<u64, [u64; 4]>, tick: u64) -> [u64; 4] {
    let epoch = tick / 50;
    let mut total = [0; 4];
    for (&label, amounts) in credits {
        let bucket = label / 50;
        if label <= tick && bucket <= epoch && epoch - bucket < 12 {
            for (sum, amount) in total.iter_mut().zip(amounts) {
                *sum += amount;
            }
        }
    }
    total
}

/// Credits that look like play: most ticks nothing, some ticks a load.
fn credits(ticks: u64) -> BTreeMap<u64, [u64; 4]> {
    let mut state = 12_345_u64;
    let mut next = move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        state >> 33
    };
    let mut credits = BTreeMap::new();
    for tick in 1..=ticks {
        if next() % 3 == 0 {
            let kind = (next() % 4) as usize;
            let mut amounts = [0; 4];
            amounts[kind] = 10 + next() % 11;
            credits.insert(tick, amounts);
        }
    }
    credits
}

#[test]
fn every_ticks_credits_come_back_exactly_from_the_sliding_window() {
    let truth = credits(2_000);
    let mut income = Income::new(10);
    for tick in 1..=2_000 {
        let (found, fault) = income.credits(tick, recent(&truth, tick));
        assert_eq!(
            found,
            truth.get(&tick).copied().unwrap_or([0; 4]),
            "tick {tick}"
        );
        assert!(!fault, "tick {tick}");
    }
}

#[test]
fn a_window_read_every_six_hundred_ticks_is_not_a_clean_minute() {
    let every_tick: BTreeMap<u64, [u64; 4]> =
        (1..=1_300).map(|tick| (tick, [1, 0, 0, 0])).collect();
    assert_eq!(recent(&every_tick, 599)[0], 599, "ticks 1 to 599");
    assert_eq!(
        recent(&every_tick, 600)[0],
        551,
        "ticks 50 to 600: five seconds are lost"
    );
    assert_eq!(recent(&every_tick, 1_199)[0], 600);
}

#[test]
fn credits_summed_over_a_minute_equal_the_window_read_at_its_last_tick() {
    let truth = credits(1_800);
    let mut income = Income::new(10);
    let mut minute = [0_u64; 4];
    for tick in 1..=1_199 {
        let (found, _) = income.credits(tick, recent(&truth, tick));
        if tick >= 600 {
            for (sum, amount) in minute.iter_mut().zip(found) {
                *sum += amount;
            }
        }
    }
    assert_eq!(minute, recent(&truth, 1_199), "ticks 600 to 1,199");
}

#[test]
fn a_window_that_shrinks_without_a_bucket_leaving_is_reported_as_a_fault() {
    let mut income = Income::new(10);
    assert_eq!(income.credits(1, [30, 0, 0, 0]), ([30, 0, 0, 0], false));
    let (credits, fault) = income.credits(2, [10, 0, 0, 0]);
    assert!(fault, "30 became 10 inside one bucket");
    assert_eq!(credits, [0; 4], "a negative credit is not invented");
}
