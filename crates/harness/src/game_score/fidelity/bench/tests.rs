use super::find::{Fight, in_turn, mixed};
use super::grading::times_chance;
use super::outcome::{Outcome, Side, winner};
use super::record::kept;
use super::score::{Strength, chance, errors};
use aoe_core::{EntityId, TileRect};
use aoe_simulation::UnitKind;

fn play(foot: f64, seconds: f64, won: i8) -> Outcome {
    let side = Side {
        lost: [("foot".to_owned(), foot)].into(),
        curve: vec![foot],
        ..Side::default()
    };
    Outcome {
        sides: [side.clone(), side],
        seconds,
        winner: won,
    }
}

const START: Strength = Strength {
    men: [100, 100],
    buildings: 0,
};

#[test]
fn a_prediction_is_measured_against_the_mean_of_the_watched_plays() {
    let (a, b) = (play(10.0, 100.0, 0), play(30.0, 200.0, 1));
    let found = errors(&play(30.0, 120.0, 0), &[&a, &b], START);
    assert_eq!(found[0], Some(10.0));
    assert_eq!(found[1], Some(10.0));
    assert_eq!(found[3], None);
    assert_eq!(found[4], Some(30.0));
    assert_eq!(found[5], Some(50.0));
}

#[test]
fn chance_is_the_distance_of_a_watched_play_from_the_others() {
    let (a, b) = (play(10.0, 100.0, 0), play(30.0, 200.0, 0));
    let found = chance(&[&a, &b], START);
    assert_eq!(found[0], Some(20.0));
    assert_eq!(found[4], Some(100.0));
    assert_eq!(found[5], Some(0.0));
}

#[test]
fn a_side_wins_when_only_the_other_is_down_to_a_quarter() {
    assert_eq!(winner([60, 25], [100, 100]), 0);
    assert_eq!(winner([10, 90], [100, 100]), 1);
    assert_eq!(winner([60, 60], [100, 100]), -1);
    assert_eq!(winner([0, 0], [100, 100]), -1);
}

#[test]
fn a_wrong_prediction_counts_where_every_full_play_agrees() {
    assert_eq!(times_chance(100.0, 0.0), 100.0);
    assert_eq!(times_chance(0.0, 0.0), 1.0);
    assert_eq!(times_chance(30.0, 10.0), 3.0);
}

#[test]
fn ground_is_kept_or_open_as_a_whole_and_a_fight_on_both_is_left_out() {
    let fight = |x, y| kept(TileRect::from_xywh(x, y, 144, 144));
    // Two views of one battle, a snapshot apart: never one in each set.
    let mut found = [0; 3];
    for x in (0..20_000).step_by(48) {
        let pair = (fight(x, 96), fight(x + 48, 96));
        assert!(!matches!(pair, (Some(a), Some(b)) if a != b), "{x}");
        found[pair.0.map_or(2, usize::from)] += 1;
    }
    assert!(found.iter().all(|n| *n > 0), "{found:?}");
}

#[test]
fn a_mixed_army_has_two_arms_of_a_tenth() {
    let army = |foot: u32, archers: u32| -> Vec<(EntityId, UnitKind)> {
        let foot = (0..foot).map(|n| (EntityId(n), UnitKind::Militia));
        let archers = (0..archers).map(|n| (EntityId(1_000 + n), UnitKind::Archer));
        foot.chain(archers).collect()
    };
    assert!(mixed(&army(90, 10)));
    assert!(!mixed(&army(95, 5)));
    assert!(!mixed(&army(40, 0)));
}

#[test]
fn a_night_without_big_fights_is_an_error() {
    assert!(in_turn(vec![Vec::new(), Vec::new()], 4).is_err());
    assert_eq!(Fight::Assault.name(), "assault");
}
