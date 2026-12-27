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

/// The Steward alone finds the next job of a villager in the domain (#2913).
#[test]
fn a_villager_back_from_shelter_without_a_job_waits_for_the_steward() {
    let (mut w, steward, workers, _) = wood_realm(1);
    let worker = workers[0];
    reserves(&mut w, 30_000, 0, 30_000, 30_000);
    let employed = |w: &GameWorld| {
        w.steward_controller(worker) == Some(steward) && w.economy.gatherers.contains_key(&worker)
    };
    let wait = |w: &mut GameWorld| {
        (0..2_000).any(|_| {
            w.advance();
            employed(w)
        })
    };
    assert!(wait(&mut w), "never employed");
    let jobs = w.economy.gatherers.assignments();
    let &(_, tree, _) = jobs.iter().find(|(id, ..)| *id == worker).unwrap();
    let near = w.unit(worker).unwrap().position.tile_floor();
    let tower = place_near(&mut w, BuildingKind::WatchTower, near);
    w.issue_garrison(PlayerId(0), worker, tower).unwrap();
    for _ in 0..400 {
        w.advance();
    }
    assert!(w.unit(worker).is_none(), "inside the tower");
    let left = w.resource_remaining(tree).unwrap();
    let Terrain::Map { generator, overlay } = &mut w.terrain else {
        unreachable!()
    };
    overlay.deplete(generator, tree, left).unwrap();
    w.issue_back_to_work(PlayerId(0), tower).unwrap();
    assert!(!w.economy.gatherers.contains_key(&worker), "a second order");
    assert!(wait(&mut w), "not employed again");
}

/// A Steward whose roster is full gives no job, so the villager finds one alone.
#[test]
fn a_villager_back_from_shelter_goes_on_when_the_steward_is_full() {
    let (mut w, steward, workers, tree) = wood_realm(1);
    let worker = workers[0];
    let mut settings = w.economy.steward_homes[&steward].settings;
    settings.cap = 0;
    w.issue_steward_settings(PlayerId(0), steward, settings)
        .unwrap();
    w.issue_gather(PlayerId(0), worker, tree.id).unwrap();
    let near = w.unit(worker).unwrap().position.tile_floor();
    let tower = place_near(&mut w, BuildingKind::WatchTower, near);
    w.issue_garrison(PlayerId(0), worker, tower).unwrap();
    for _ in 0..400 {
        w.advance();
    }
    assert!(w.unit(worker).is_none(), "inside the tower");
    let left = w.resource_remaining(tree.id).unwrap();
    let Terrain::Map { generator, overlay } = &mut w.terrain else {
        unreachable!()
    };
    overlay.deplete(generator, tree.id, left).unwrap();
    w.issue_back_to_work(PlayerId(0), tower).unwrap();
    let out = w.unit(worker).unwrap().position;
    assert!(w.steward_claims(PlayerId(0), worker, out), "in the domain");
    assert_eq!(w.steward_controller(worker), None);
    let next = w.gather_tile(worker);
    assert!(next.is_some_and(|tile| tile != tree.tile), "{next:?}");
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

/// The gather point is on a finished camp: the Steward alone employs the newcomer.
#[test]
fn a_new_villager_at_a_finished_camp_waits_for_the_steward() {
    let (mut w, steward, workers, _) = wood_realm(1);
    reserves(&mut w, 30_000, 0, 30_000, 30_000);
    let town_center = w.steward_town_center(steward).unwrap();
    let camp = w
        .player_buildings_of(PlayerId(0), BuildingKind::LumberCamp)
        .next()
        .unwrap()
        .id;
    w.issue_set_rally(PlayerId(0), town_center, crate::RallyTarget::Building(camp))
        .unwrap();
    w.issue_train(PlayerId(0), town_center, UnitKind::Villager)
        .unwrap();
    for _ in 0..3_000 {
        w.advance();
        let new = w
            .units()
            .find(|u| u.kind == UnitKind::Villager && !workers.contains(&u.id));
        let Some(new) = new.map(|u| u.id) else {
            continue;
        };
        if w.steward_controller(new) == Some(steward) {
            return;
        }
        assert!(!w.economy.gatherers.contains_key(&new), "a second order");
    }
    panic!("never employed");
}

/// The gather point is on a farm with its farmer: the Steward alone employs
/// the newcomer.
#[test]
fn a_new_villager_at_a_taken_farm_waits_for_the_steward() {
    let (mut w, steward, workers, _) = wood_realm(1);
    reserves(&mut w, 30_000, 0, 30_000, 30_000);
    let town_center = w.steward_town_center(steward).unwrap();
    let mill = w
        .player_buildings_of(PlayerId(0), BuildingKind::Mill)
        .next()
        .unwrap()
        .footprint
        .min;
    let [taken, free] = [0; 2].map(|_| place_near(&mut w, BuildingKind::Farm, mill));
    w.issue_farm(PlayerId(0), workers[0], taken).unwrap();
    w.issue_set_rally(
        PlayerId(0),
        town_center,
        crate::RallyTarget::Building(taken),
    )
    .unwrap();
    w.issue_train(PlayerId(0), town_center, UnitKind::Villager)
        .unwrap();
    for _ in 0..3_000 {
        w.advance();
        let new = w
            .units()
            .find(|u| u.kind == UnitKind::Villager && !workers.contains(&u.id));
        let Some(new) = new.map(|u| u.id) else {
            continue;
        };
        if w.steward_controller(new) == Some(steward) {
            return;
        }
        let farm = w.gather_tile(new).and_then(|t| w.building_at_tile(t));
        assert_eq!(farm, None, "a second order, {free:?} is free");
    }
    panic!("never employed");
}

/// The player gave the farm of a sheltered farmer away: their Steward alone
/// finds them the next job.
#[test]
fn a_sheltered_farmer_whose_farm_is_taken_waits_for_the_steward() {
    let (mut w, steward, workers, _) = wood_realm(2);
    let town_center = w.steward_town_center(steward).unwrap();
    let mill = w
        .player_buildings_of(PlayerId(0), BuildingKind::Mill)
        .next()
        .unwrap()
        .footprint
        .min;
    let [farm, free] = [0; 2].map(|_| place_near(&mut w, BuildingKind::Farm, mill));
    w.issue_farm(PlayerId(0), workers[0], farm).unwrap();
    w.issue_garrison(PlayerId(0), workers[0], town_center)
        .unwrap();
    let inside = (0..1_000).any(|_| {
        w.advance();
        w.unit(workers[0]).is_none()
    });
    assert!(inside, "fixture: the farmer never got inside");
    w.issue_farm(PlayerId(0), workers[1], farm).unwrap();
    w.issue_back_to_work(PlayerId(0), town_center).unwrap();
    assert!(w.steward_employs(PlayerId(0), workers[0]), "fixture");
    let next = w
        .gather_tile(workers[0])
        .and_then(|t| w.building_at_tile(t));
    assert_eq!(next, None, "a second order, {free:?} is free");
}
