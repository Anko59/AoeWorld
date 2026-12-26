use super::*;

fn entry(level: Level, id: &'static str, rating: f64, uncertainty: f64) -> Entry {
    Entry {
        level,
        id,
        name: id,
        rating,
        uncertainty,
        play: Play::Brain(Config::default),
    }
}

fn ids(list: &[Entry]) -> Vec<&str> {
    offered(list).iter().map(|entry| entry.id).collect()
}

#[test]
fn levels_whose_ratings_are_clearly_apart_are_all_offered_lightest_first() {
    let list = [
        entry(Level::Heavy, "heavy", 1700.0, 20.0),
        entry(Level::Light, "light", 1500.0, 0.0),
        entry(Level::Middle, "middle", 1600.0, 20.0),
    ];
    assert_eq!(ids(&list), ["light", "middle", "heavy"]);
}

#[test]
fn a_level_within_the_uncertainty_of_a_lighter_one_is_left_out() {
    // 40 apart with deviations of 30 and 40: their combined uncertainty is 50.
    let list = [
        entry(Level::Light, "light", 1600.0, 30.0),
        entry(Level::Middle, "middle", 1640.0, 40.0),
        entry(Level::Heavy, "heavy", 1700.0, 10.0),
    ];
    assert_eq!(ids(&list), ["light", "heavy"]);
    assert!(!differ(&list[0], &list[1]));
    // Exactly at the uncertainty is not more than it; just beyond is.
    let edge = entry(Level::Middle, "edge", 1650.0, 40.0);
    assert!(!differ(&list[0], &edge));
    assert!(differ(
        &list[0],
        &entry(Level::Middle, "past", 1651.0, 40.0)
    ));
}

#[test]
fn a_heavier_level_is_compared_with_every_lighter_one_offered() {
    let list = [
        entry(Level::Light, "light", 1500.0, 0.0),
        entry(Level::Middle, "middle", 1600.0, 10.0),
        entry(Level::Heavy, "heavy", 1605.0, 10.0),
    ];
    assert_eq!(ids(&list), ["light", "middle"]);
}

#[test]
fn a_level_is_offered_once() {
    let list = [
        entry(Level::Light, "first", 1500.0, 0.0),
        entry(Level::Light, "second", 1900.0, 0.0),
    ];
    assert_eq!(ids(&list), ["first"]);
}

#[test]
fn an_unchosen_seat_plays_the_strongest_ai_that_is_not_heavy() {
    let better = entry(Level::Light, "better", 1700.0, 20.0);
    let weaker = entry(Level::Middle, "weaker", 1600.0, 20.0);
    let heavy = entry(Level::Heavy, "heavy", 1900.0, 20.0);
    let played = |list: &[Entry]| usual(list).map(|entry| entry.id);
    assert_eq!(played(LEVELS), Some("r2_024_a_better_harvest_guard_bad_s"));
    assert_eq!(played(&[heavy, better, weaker]), Some("better"));
    assert_eq!(played(&[heavy]), Some("heavy"));
    // Alone in the list there is nothing to choose, and it still plays.
    assert_eq!(played(&[better]), Some("better"));
}

#[test]
fn a_request_resolves_only_offered_levels_and_says_why_not() {
    let list = [
        entry(Level::Light, "light", 1500.0, 0.0),
        entry(Level::Middle, "middle", 1505.0, 20.0),
        entry(Level::Heavy, "heavy", 1700.0, 20.0),
    ];
    let named = |name| resolve(&list, name).map(|entry| entry.id);
    assert_eq!(named("heavy"), Ok("heavy"));
    assert_eq!(
        named("middle"),
        Err("the middle AI level is not available on this server (available: light, heavy)".into())
    );
    assert_eq!(
        named("../bot"),
        Err("unknown AI level \"../bot\": choose light, middle or heavy".into())
    );
}

#[test]
fn this_build_has_todays_ai_and_the_winner_and_unique_ids() {
    assert_eq!(ids(LEVELS), [TODAY, "r2_024_a_better_harvest_guard_bad_s"]);
    let mut all: Vec<_> = LEVELS.iter().map(|entry| entry.id).collect();
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), LEVELS.len());
}
