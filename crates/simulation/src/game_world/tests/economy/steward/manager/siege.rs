//! A few raiders that only stand near a Town Center do not lock its villagers
//! inside for good (#2456): a town that outnumbers them well drives them off.
use super::super::*;
use super::{
    active,
    safety::{raider, seconds, sheltered, working},
};
use aoe_core::CombatStance;

/// A town with `raiders` soldiers standing in the open, out of its arrows,
/// once its villagers have taken shelter; the soldiers strike back.
fn besieged(raiders: i32) -> (GameWorld, EntityId, EntityId, Vec<EntityId>) {
    let (mut w, town_center, steward) = active();
    w.set_fog_disabled(true); // the town sees the soldiers wherever they stand
    for i in 0..6 {
        let at = TileCoord::new(100 + i, 92);
        w.spawn_villager(PlayerId(0), WorldPosition::from_tile_center(at).unwrap())
            .unwrap();
    }
    let second = seconds(&w, 1);
    for _ in 0..180 {
        if working(&w, steward).len() >= 6 {
            break;
        }
        advance(&mut w, second);
    }
    let crew = working(&w, steward);
    assert!(crew.len() >= 6, "the town works: {}", crew.len());
    let band: Vec<_> = (0..raiders).map(|i| raider(&mut w, 107, 90 + i)).collect();
    w.issue_stance(PlayerId(1), &band, CombatStance::StandGround)
        .unwrap();
    (w, town_center, steward, band)
}

/// What a failed assertion needs to say: who is where, and what each does.
fn scene(w: &GameWorld, town_center: EntityId, band: &[EntityId]) -> String {
    let sorties = w.counters()["office_sorties"];
    let inside = sheltered(w, town_center);
    let units: Vec<_> = w
        .units()
        .filter(|u| u.kind == UnitKind::Villager || band.contains(&u.id))
        .map(|u| (u.kind, u.position.tile_floor(), u.hp, u.task, u.moving))
        .collect();
    format!("{sorties} sorties, {inside} inside, outside {units:?}")
}

#[test]
fn a_lone_raider_beside_the_town_is_driven_off_and_the_work_resumes() {
    let (mut w, town_center, steward, band) = besieged(1);
    let ticks = seconds(&w, 180);
    let mut hid = false;
    for _ in 0..ticks {
        w.advance();
        hid |= sheltered(&w, town_center) >= 4;
    }
    assert!(hid, "the villagers took shelter first");
    assert!(
        w.unit(band[0]).is_none_or(|u| u.hp == 0),
        "it lives: {}",
        scene(&w, town_center, &band)
    );
    assert_eq!(sheltered(&w, town_center), 0);
    assert!(working(&w, steward).len() >= 4, "the town works again");
}

#[test]
fn a_band_too_strong_for_the_town_keeps_its_villagers_inside() {
    let (mut w, town_center, _, band) = besieged(6);
    let ticks = seconds(&w, 60);
    advance(&mut w, ticks);
    let inside = sheltered(&w, town_center);
    assert!(
        inside >= 4,
        "not sheltered: {}",
        scene(&w, town_center, &band)
    );
    let ticks = seconds(&w, 60);
    advance(&mut w, ticks);
    assert!(sheltered(&w, town_center) >= inside, "none came out");
    assert!(band.iter().all(|&id| w.unit(id).is_some_and(|u| u.hp > 0)));
}
