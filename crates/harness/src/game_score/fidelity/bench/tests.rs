use super::outcome::{Outcome, Side, winner};
use super::score::{Strength, chance, errors};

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
