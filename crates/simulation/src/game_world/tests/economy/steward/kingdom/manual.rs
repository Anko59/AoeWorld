use super::*;

#[test]
fn accepted_manual_farm_stays_manual_after_initial_adoption_and_need_change() {
    let (mut w, steward, workers, _) = wood_realm(1);
    let worker = workers[0];
    let town_center = w.steward_town_center(steward).unwrap();
    w.issue_ungarrison(PlayerId(0), town_center, Some(steward))
        .unwrap();
    let mill = w
        .player_buildings_of(PlayerId(0), BuildingKind::Mill)
        .next()
        .unwrap()
        .footprint
        .min;
    reserves(&mut w, 0, 30_000, 30_000, 30_000);
    let first = place_near(&mut w, BuildingKind::Farm, mill);
    let first_rect = w.building(first).unwrap().footprint;
    let first_tile = TileCoord::new(
        first_rect.min.x + first_rect.width() / 2,
        first_rect.min.y + first_rect.height() / 2,
    );
    w.issue_farm(PlayerId(0), worker, first).unwrap();
    let mut initially_farmed = false;
    for _ in 0..2_000 {
        w.advance();
        initially_farmed |= w.unit(worker).unwrap().task == UnitTask::Farming;
        assert_eq!(w.steward_controller(worker), None);
    }
    assert!(
        initially_farmed,
        "preexisting ordinary Farm work must be real"
    );
    assert_eq!(w.gather_tile(worker), Some(first_tile));
    w.issue_garrison(PlayerId(0), steward, town_center).unwrap();
    for _ in 0..200 {
        w.advance();
        if w.steward_controller(worker) == Some(steward) {
            break;
        }
    }
    assert_eq!(w.steward_controller(worker), Some(steward));
    assert_eq!(w.gather_tile(worker), Some(first_tile));

    let manual = place_near(&mut w, BuildingKind::Farm, mill);
    assert_ne!(manual, first);
    let rect = w.building(manual).unwrap().footprint;
    let manual_tile = TileCoord::new(
        rect.min.x + rect.width() / 2,
        rect.min.y + rect.height() / 2,
    );
    w.issue_farm(PlayerId(0), worker, manual).unwrap();
    assert_eq!(w.steward_controller(worker), None);
    reserves(&mut w, 30_000, 0, 30_000, 30_000);
    let mut manually_farmed = false;
    for _ in 0..2_000 {
        w.advance();
        assert_eq!(
            w.steward_controller(worker),
            None,
            "an accepted manual job stays manual while it remains busy"
        );
        assert_eq!(w.gathering_kind(worker), Some(ResourceKind::Food));
        assert_eq!(w.gather_tile(worker), Some(manual_tile));
        manually_farmed |= w.unit(worker).unwrap().task == UnitTask::Farming;
    }
    assert!(
        manually_farmed,
        "the chosen manual Farm must keep producing"
    );
}

/// The gather point's tree is used up: the Steward alone employs the newcomer.
#[test]
fn a_new_villager_at_a_spent_gather_point_waits_for_the_steward() {
    let (mut w, steward, workers, tree) = wood_realm(1);
    reserves(&mut w, 30_000, 0, 30_000, 30_000);
    let town_center = w.steward_town_center(steward).unwrap();
    w.issue_set_rally(
        PlayerId(0),
        town_center,
        crate::RallyTarget::Resource(tree.id),
    )
    .unwrap();
    crate::game_world::tests::economy::training::spent_rally::spend_around(&mut w, tree);
    w.issue_train(PlayerId(0), town_center, UnitKind::Villager)
        .unwrap();
    let employed = (0..3_000).any(|_| {
        w.advance();
        w.units()
            .any(|u| !workers.contains(&u.id) && w.steward_controller(u.id) == Some(steward))
    });
    assert!(employed, "never employed");
    assert_eq!(w.gather_work().farther_trees, 0, "a second order");
}
