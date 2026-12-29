use super::super::Recorder;
use super::super::arrival::{Point, Seen};
use super::super::turns::{Giver, Step, TurnBacks, Turned, Turns, hard_ground};
use aoe_core::{Formation, PlayerId, Seed, WorldConfig, WorldPosition};
use aoe_simulation::{GameWorld, OrderIssuer, UnitKind};
use std::time::Duration;

const TILE: i32 = 1024;
/// Eight ticks a tile, about the pace of a man on foot.
const STEP: i32 = 128;

fn tiles(x: i32, y: i32) -> Point {
    (x * TILE, y * TILE)
}

/// One soldier led by hand.
struct Man {
    turns: Turns,
    counts: TurnBacks,
    tick: u64,
    at: Point,
    goal: Option<Point>,
    order: Option<(u64, Giver)>,
    began: bool,
    fighting: bool,
    watched: bool,
    hard: bool,
}

impl Man {
    fn at(x: i32, y: i32) -> Self {
        Self {
            turns: Turns::default(),
            counts: TurnBacks::default(),
            tick: 0,
            at: tiles(x, y),
            goal: None,
            order: None,
            began: false,
            fighting: false,
            watched: false,
            hard: false,
        }
    }

    fn order(&mut self, x: i32, y: i32, giver: Giver) {
        self.goal = Some(tiles(x, y));
        self.order = Some((self.tick, giver));
        self.began = true;
    }

    fn stand(&mut self, ticks: u64) {
        for _ in 0..ticks {
            self.tick += 1;
            let seen = Seen {
                id: 7,
                position: self.at,
                stepped: true,
                goal: self.goal,
                in_group: true,
                ordered: self.order.map(|(tick, _)| tick),
                moving: true,
                fighting: self.fighting,
            };
            let step = Step {
                seen: &seen,
                began: std::mem::take(&mut self.began),
                giver: self.order.map(|(_, giver)| giver),
                watched: self.watched,
            };
            let hard = self.hard;
            self.turns
                .watch(self.tick, &step, || hard, &mut self.counts);
            self.turns.finish(self.tick);
        }
    }

    /// Walks in a straight line along one axis.
    fn walk(&mut self, x: i32, y: i32) {
        let to = tiles(x, y);
        while self.at != to {
            self.at.0 += (to.0 - self.at.0).clamp(-STEP, STEP);
            self.at.1 += (to.1 - self.at.1).clamp(-STEP, STEP);
            self.stand(1);
        }
    }
}

fn sent_back_by_ai(times: u64) -> Turned {
    Turned {
        sent_back: times,
        sent_back_by_ai: times,
        ..Turned::default()
    }
}

#[test]
fn an_order_to_a_goal_behind_him_sends_a_soldier_back_once_however_far_he_goes() {
    let mut man = Man::at(20, 0);
    man.order(60, 0, Giver::Person);
    man.walk(40, 0);
    man.order(0, 0, Giver::Ai);
    man.walk(37, 0);
    assert_eq!(man.counts.unwatched, Turned::default(), "three tiles back");
    man.walk(5, 0);
    assert_eq!(man.counts.unwatched, sent_back_by_ai(1));
    assert_eq!(man.counts.marches, 2);
    // Sent forward and back again: each new order that turns him counts.
    man.order(60, 0, Giver::Captain);
    man.walk(20, 0);
    man.order(0, 0, Giver::Other);
    man.walk(10, 0);
    let expected = Turned {
        sent_back: 3,
        sent_back_by_ai: 1,
        sent_back_by_captain: 1,
        sent_back_by_other: 1,
        ..Turned::default()
    };
    assert_eq!(man.counts.unwatched, expected);
}

#[test]
fn an_order_back_that_he_obeys_late_still_sent_him_back() {
    let mut man = Man::at(20, 0);
    man.order(60, 0, Giver::Person);
    man.walk(30, 0);
    man.order(0, 0, Giver::Ai);
    man.walk(37, 0);
    man.walk(20, 0);
    let expected = Turned {
        sent_back_late: 1,
        ..sent_back_by_ai(1)
    };
    assert_eq!(man.counts.unwatched, expected, "seven tiles too far");
}

#[test]
fn an_order_said_again_on_the_way_does_not_send_him_back() {
    let mut man = Man::at(20, 0);
    man.order(60, 0, Giver::Ai);
    man.walk(15, 0);
    man.order(61, 0, Giver::Ai);
    man.walk(10, 0);
    man.walk(40, 0);
    let expected = Turned {
        went_back_first: 1,
        ..Turned::default()
    };
    assert_eq!(man.counts.unwatched, expected, "he set off the wrong way");
}

#[test]
fn an_order_on_that_came_a_while_before_does_not_explain_a_turn() {
    let mut man = Man::at(0, 0);
    man.order(60, 0, Giver::Ai);
    man.walk(20, 0);
    man.order(60, 5, Giver::Ai);
    man.walk(25, 0);
    man.walk(18, 0);
    let expected = Turned {
        without_order: 1,
        without_order_soon_after_one: 1,
        ..Turned::default()
    };
    assert_eq!(man.counts.unwatched, expected);
}

#[test]
fn a_soldier_ordered_on_who_first_goes_back_to_his_army_went_back_first() {
    let mut man = Man::at(0, 0);
    man.order(60, 0, Giver::Person);
    man.walk(20, 0);
    man.order(60, 20, Giver::Person);
    man.walk(10, 0);
    man.walk(40, 0);
    let expected = Turned {
        went_back_first: 1,
        ..Turned::default()
    };
    assert_eq!(man.counts.unwatched, expected, "going on again is no turn");
}

#[test]
fn an_army_that_gathers_at_its_middle_before_it_sets_off_went_back_first() {
    let mut man = Man::at(20, 0);
    man.order(60, 0, Giver::Captain);
    man.stand(5);
    man.walk(10, 0);
    man.walk(40, 0);
    let expected = Turned {
        went_back_first: 1,
        ..Turned::default()
    };
    assert_eq!(man.counts.unwatched, expected);
}

#[test]
fn a_turn_that_no_order_explains_is_counted_apart() {
    let mut man = Man::at(0, 0);
    man.order(60, 0, Giver::Ai);
    man.walk(20, 0);
    man.walk(12, 0);
    man.walk(30, 0);
    man.walk(24, 0);
    let expected = Turned {
        without_order: 2,
        ..Turned::default()
    };
    assert_eq!(man.counts.unwatched, expected);
}

#[test]
fn a_soldier_who_fought_on_his_march_is_watched_on_the_rest_of_it() {
    let mut man = Man::at(0, 0);
    man.watched = true;
    man.order(60, 0, Giver::Ai);
    man.walk(10, 0);
    man.fighting = true;
    man.stand(5);
    man.fighting = false;
    man.walk(20, 0);
    man.walk(12, 0);
    let expected = TurnBacks {
        marches: 1,
        watched_marches: 1,
        watched: Turned {
            without_order: 1,
            ..Turned::default()
        },
        ..TurnBacks::default()
    };
    assert_eq!(man.counts, expected, "still one march");
}

#[test]
fn a_soldier_who_went_on_beside_his_old_way_can_turn_back_again() {
    let mut man = Man::at(0, 0);
    man.order(60, 0, Giver::Ai);
    for (x, y) in [(20, 0), (12, 0), (12, 6), (50, 6), (50, 14), (50, 6)] {
        man.walk(x, y);
    }
    let expected = Turned {
        without_order: 2,
        ..Turned::default()
    };
    assert_eq!(man.counts.unwatched, expected);
}

#[test]
fn the_way_round_a_wood_is_no_turn_back() {
    let mut man = Man::at(0, 0);
    man.order(60, 12, Giver::Person);
    for (x, y) in [(20, 0), (20, 6), (10, 6), (10, 12), (57, 12)] {
        man.walk(x, y);
    }
    assert_eq!(man.counts.unwatched, Turned::default());
}

#[test]
fn a_fight_an_arrival_and_a_minute_end_the_walk_he_could_turn_back_on() {
    let mut fighter = Man::at(20, 0);
    fighter.order(60, 0, Giver::Ai);
    fighter.walk(30, 0);
    fighter.fighting = true;
    fighter.stand(1);
    fighter.fighting = false;
    fighter.order(0, 0, Giver::Ai);
    fighter.walk(10, 0);
    assert_eq!(fighter.counts.unwatched, Turned::default(), "a retreat");

    let mut arrived = Man::at(20, 0);
    arrived.order(30, 0, Giver::Ai);
    arrived.walk(30, 0);
    arrived.order(0, 0, Giver::Ai);
    arrived.walk(10, 0);
    assert_eq!(arrived.counts.unwatched, Turned::default(), "a new errand");

    let mut slow = Man::at(20, 0);
    slow.order(60, 0, Giver::Ai);
    slow.walk(30, 0);
    slow.stand(600);
    slow.order(0, 0, Giver::Ai);
    slow.walk(10, 0);
    assert_eq!(slow.counts.unwatched, Turned::default(), "a minute later");
}

#[test]
fn what_a_person_sees_is_counted_apart_and_a_march_over_hard_ground_once() {
    let mut man = Man::at(0, 0);
    man.order(90, 0, Giver::Ai);
    man.hard = true;
    man.walk(10, 0);
    let unseen = (man.counts.watched_marches, man.counts.watched_hard_marches);
    assert_eq!(unseen, (0, 0), "nobody looked at the hard ground");
    man.watched = true;
    man.walk(12, 0);
    let short = (man.counts.watched_marches, man.counts.watched_hard_marches);
    assert_eq!(short, (1, 0), "two tiles of it are no crossing");
    man.walk(30, 0);
    man.order(0, 0, Giver::Ai);
    man.walk(20, 0);
    let expected = TurnBacks {
        marches: 2,
        watched_marches: 2,
        watched_hard_marches: 2,
        watched: sent_back_by_ai(1),
        unwatched: Turned::default(),
    };
    assert_eq!(man.counts, expected);
}

#[test]
fn a_bank_an_edge_and_a_gap_are_hard_ground_and_a_single_tree_is_not() {
    let here = (10, 10);
    assert!(!hard_ground(here, |_| true), "a meadow");
    assert!(!hard_ground(here, |tile| tile != (11, 10)), "one tree");
    assert!(hard_ground(here, |(x, _)| x < 12), "two tiles from a river");
    assert!(!hard_ground(here, |(x, _)| x < 13), "three tiles from it");
    assert!(hard_ground(here, |(x, _)| (9..12).contains(&x)), "a gap");
}

/// The same count through the observer of a run: an army of a real world, called back by its AI.
#[test]
fn an_army_its_ai_calls_back_is_counted_man_by_man() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(0)).unwrap()).unwrap();
    let at = |x: i32, y: i32| WorldPosition::new(x * TILE + 512, y * TILE + 512);
    let men = [100, 101, 102].map(|y| {
        world
            .spawn_kind(PlayerId(0), UnitKind::Militia, at(60, y))
            .unwrap()
    });
    world
        .spawn_kind(PlayerId(0), UnitKind::Villager, at(60, 110))
        .unwrap();
    let send = |world: &mut GameWorld, x: i32| {
        world.with_order_issuer(OrderIssuer::RustAi, |world| {
            world
                .issue_formation_move(PlayerId(0), &men, Formation::Line, at(x, 101), false, false)
                .unwrap();
        });
    };
    let mut recorder = Recorder::new(1, world.config().tick_hz);
    recorder.start(&world);
    let mut play = |world: &mut GameWorld, until: &dyn Fn(i32) -> bool| {
        for _ in 0..2_000 {
            world.advance();
            recorder.tick(world, Duration::ZERO);
            if men
                .iter()
                .all(|&id| until(world.unit(id).unwrap().position.x / TILE))
            {
                return;
            }
        }
        panic!("the army never got there");
    };
    send(&mut world, 140);
    play(&mut world, &|x| x >= 80);
    send(&mut world, 40);
    play(&mut world, &|x| x <= 65);
    let mut total = TurnBacks::default();
    for row in &recorder.rows {
        total += &row.turn_backs;
    }
    assert_eq!(total.marches, 6, "two marches each, no villager's");
    assert_eq!(total.unwatched, sent_back_by_ai(3), "{total:?}");
    assert_eq!(total.watched, Turned::default());
}
