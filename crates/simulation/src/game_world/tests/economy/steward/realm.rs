//! AI realms' free economic office (#1524 W3, rule of 2026-12-08): every finished Town Center
//! of an AI seat holds a Steward from the Dark Age on, at no cost and with no villager cap.
//! A person's Town Center keeps the Steward rules.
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
fn an_ai_town_center_holds_a_free_steward_from_the_dark_age() {
    let (mut w, town_center) = dark_age_town();
    w.set_diplomacy_ai_seats(&[PlayerId(0)]);
    let before = w.player_economy(PlayerId(0)).unwrap().stockpile;
    let hz = w.config().tick_hz;
    advance(&mut w, 30 * hz);
    let steward = seated(&w, town_center).expect("the office is seated");
    assert_eq!(
        w.player_economy(PlayerId(0)).unwrap().stockpile.gold,
        before.gold
    );
    assert_eq!(w.steward_town_center(steward), Some(town_center));
    // One office: later seatings add no second Steward.
    let hz = w.config().tick_hz;
    advance(&mut w, 20 * hz);
    let stewards = w.units().filter(|u| u.kind == UnitKind::Steward).count()
        + w.building(town_center).unwrap().garrison.len();
    assert_eq!(stewards, 1);
}

#[test]
fn a_persons_town_center_gets_no_free_steward() {
    let (mut w, town_center) = dark_age_town();
    w.set_diplomacy_ai_seats(&[]);
    let hz = w.config().tick_hz;
    advance(&mut w, 30 * hz);
    assert_eq!(seated(&w, town_center), None);
    assert!(w.units().all(|u| u.kind != UnitKind::Steward));
}

#[test]
fn an_ai_realms_office_has_no_villager_cap() {
    let (mut w, town_center) = dark_age_town();
    w.set_diplomacy_ai_seats(&[PlayerId(0)]);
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
