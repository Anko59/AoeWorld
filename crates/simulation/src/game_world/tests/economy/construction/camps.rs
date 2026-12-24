//! The war camps a player laid out (#1642).
use super::*;
use aoe_core::{Camp, CampSite};
use std::sync::Arc;

const OWNER: PlayerId = PlayerId(0);

fn camp(name: &str, sites: &[(BuildingKind, i32, i32)]) -> Camp {
    Camp {
        name: name.into(),
        sites: sites
            .iter()
            .map(|&(kind, x, y)| CampSite {
                kind: kind as u8,
                at: at(x, y),
                turned: false,
            })
            .collect(),
    }
}

#[test]
fn a_camp_is_kept_with_the_match_and_survives_its_save() {
    let (mut w, _, _) = village();
    assert_eq!(w.camps(OWNER), None);
    // Buildings of a later age may be planned: they are left out when placed.
    let front = camp(
        "Front",
        &[(BuildingKind::Castle, -2, -2), (BuildingKind::House, 2, 0)],
    );
    let yard = camp("Yard", &[(BuildingKind::Stable, 0, 0)]);
    w.set_camp(OWNER, 0, Some(front.clone())).unwrap();
    let held = w.camps(OWNER).unwrap();
    w.set_camp(OWNER, 1, Some(yard.clone())).unwrap();
    let now = w.camps(OWNER).unwrap();
    assert!(!Arc::ptr_eq(&held, &now), "the screen hears of the change");
    assert_eq!(now.0, [front, yard.clone()]);

    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut loaded = GameWorld::new(w.config()).unwrap();
    loaded
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(loaded.camps(OWNER), w.camps(OWNER));

    w.set_camp(OWNER, 0, None).unwrap();
    assert_eq!(w.camps(OWNER).unwrap().0, [yard]);
}

#[test]
fn a_camp_that_could_not_stand_is_refused_and_changes_nothing() {
    let (mut w, _, _) = village();
    let good = camp("Yard", &[(BuildingKind::Stable, 0, 0)]);
    w.set_camp(OWNER, 0, Some(good.clone())).unwrap();
    for bad in [
        camp("Dock", &[(BuildingKind::Dock, 0, 0)]),
        camp("", &[(BuildingKind::House, 0, 0)]),
        camp(
            "Crowded",
            &[(BuildingKind::Stable, 0, 0), (BuildingKind::House, 2, 2)],
        ),
    ] {
        let name = bad.name.clone();
        let refused = w.set_camp(OWNER, 0, Some(bad));
        assert_eq!(refused, Err(EconomyError::InvalidFootprint), "{name}");
    }
    let beyond = w.set_camp(OWNER, 2, Some(good.clone()));
    assert_eq!(beyond, Err(EconomyError::InvalidTarget));
    assert_eq!(w.camps(OWNER).unwrap().0, [good]);
    assert!(w.set_camp(PlayerId(77), 0, None).is_err());
}
