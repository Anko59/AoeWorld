//! AI realms' Stewards (#1976): the match start kit seats one in each starting Town Center; every
//! later Town Center waits for a trained, paid Steward like a person's. A realm's office has no
//! villager cap.
use super::*;

#[test]
fn a_realm_trains_and_pays_for_a_steward_like_a_person() {
    let (mut w, town_center) = setup();
    w.set_diplomacy_ai_seats(&[PlayerId(0)]);
    let before = w.player_economy(PlayerId(0)).unwrap().stockpile;
    w.issue_train(PlayerId(0), town_center, UnitKind::Steward)
        .unwrap();
    let after = w.player_economy(PlayerId(0)).unwrap().stockpile;
    assert_eq!(
        (before.food - after.food, before.gold - after.gold),
        (1_000, 1_000)
    );
}
