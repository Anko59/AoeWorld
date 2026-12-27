//! AI realms' Stewards (#1976): the match start kit seats one in each starting Town Center; every
//! later Town Center waits for a trained, paid Steward like a person's. A realm's office has no
//! villager cap.
use super::*;
use crate::Age;

fn dark_age_town() -> (GameWorld, EntityId) {
    let (mut w, town_center) = setup();
    let p = w.economy.players.get_mut(&PlayerId(0)).unwrap();
    p.age = Age::Dark;
    (w, town_center)
}

fn seated(w: &GameWorld, town_center: EntityId) -> Option<EntityId> {
    w.building(town_center)?
        .garrison
        .iter()
        .find(|g| g.unit.kind == UnitKind::Steward)
        .map(|g| g.unit.id)
}

#[test]
fn an_ai_start_town_center_holds_a_steward_for_the_start_kit() {
    let (mut w, town_center) = dark_age_town();
    w.set_diplomacy_ai_seats(&[PlayerId(0)]);
    w.seat_start_stewards();
    let hz = w.config().tick_hz;
    advance(&mut w, 30 * hz);
    let steward = seated(&w, town_center).expect("the office is seated");
    assert_eq!(w.steward_town_center(steward), Some(town_center));
    // One office per Town Center, nothing more is granted later.
    advance(&mut w, 120 * hz);
    let stewards = w.units().filter(|u| u.kind == UnitKind::Steward).count()
        + w.building(town_center)
            .unwrap()
            .garrison
            .iter()
            .filter(|g| g.unit.kind == UnitKind::Steward)
            .count();
    assert_eq!(stewards, 1);
}

#[test]
fn an_ai_town_center_founded_later_is_not_given_a_steward() {
    let (mut w, first) = dark_age_town();
    w.set_diplomacy_ai_seats(&[PlayerId(0)]);
    w.seat_start_stewards();
    let second = w
        .insert_building(
            PlayerId(0),
            BuildingKind::TownCenter,
            aoe_core::TileRect::from_xywh(140, 90, 4, 4),
            true,
        )
        .unwrap();
    let before = w.player_economy(PlayerId(0)).unwrap().stockpile;
    let hz = w.config().tick_hz;
    advance(&mut w, 300 * hz);
    assert!(seated(&w, first).is_some());
    assert_eq!(seated(&w, second), None);
    assert!(w.player_economy(PlayerId(0)).unwrap().stockpile.gold >= before.gold);
}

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

#[test]
fn a_persons_town_center_gets_no_start_steward() {
    let (mut w, town_center) = dark_age_town();
    w.set_diplomacy_ai_seats(&[]);
    w.seat_start_stewards();
    let hz = w.config().tick_hz;
    advance(&mut w, 30 * hz);
    assert_eq!(seated(&w, town_center), None);
    assert!(w.units().all(|u| u.kind != UnitKind::Steward));
}

#[test]
fn an_ai_realms_office_has_no_villager_cap() {
    let (mut w, town_center) = dark_age_town();
    w.set_diplomacy_ai_seats(&[PlayerId(0)]);
    w.seat_start_stewards();
    let hz = w.config().tick_hz;
    advance(&mut w, 30 * hz);
    let steward = seated(&w, town_center).expect("the office is seated");
    let home = &w.economy.steward_homes[&steward];
    assert!(home.realm_office);
    assert!(home.cap() > crate::STEWARD_RULES.max_villagers);
}

#[test]
fn an_ai_realms_domain_ignores_fog_and_a_persons_does_not() {
    let (mut w, _) = dark_age_town();
    w.set_diplomacy_ai_seats(&[PlayerId(0)]);
    assert!(w.realm_knows_map(PlayerId(0)));
    assert!(!w.realm_knows_map(PlayerId(1)));
    w.set_diplomacy_ai_seats(&[]);
    assert!(!w.realm_knows_map(PlayerId(0)));
}
