use super::manager::pass;
use super::*;

fn second_town_center(w: &mut GameWorld) -> EntityId {
    w.insert_building(
        PlayerId(0),
        BuildingKind::TownCenter,
        aoe_core::TileRect::from_xywh(150, 90, 4, 4),
        true,
    )
    .unwrap()
}
fn two_stewards() -> (GameWorld, EntityId, EntityId, EntityId, EntityId) {
    let (mut w, a_town_center) = setup();
    let b_town_center = second_town_center(&mut w);
    let a = trained(&mut w, a_town_center);
    w.issue_garrison(PlayerId(0), a, a_town_center).unwrap();
    advance(&mut w, 2);
    let b = trained(&mut w, b_town_center);
    w.issue_garrison(PlayerId(0), b, b_town_center).unwrap();
    advance(&mut w, 2);
    (w, a_town_center, b_town_center, a, b)
}
fn at(w: &mut GameWorld, x: i32, y: i32) -> EntityId {
    w.spawn_villager(
        PlayerId(0),
        WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap(),
    )
    .unwrap()
}

#[test]
fn crossing_workers_keep_their_foreign_farm_or_build_job_until_they_reach_its_domain() {
    for building in [false, true] {
        let (mut w, _, _, a, b) = two_stewards();
        let kind = if building {
            BuildingKind::House
        } else {
            BuildingKind::Farm
        };
        let site = w
            .insert_building(
                PlayerId(0),
                kind,
                TileRect::from_xywh(110, 108, kind.rules().side, kind.rules().depth),
                !building,
            )
            .unwrap();
        let worker = at(&mut w, 130, 110);
        if building {
            w.issue_construct(PlayerId(0), &[worker], site).unwrap();
        } else {
            w.issue_farm(PlayerId(0), worker, site).unwrap();
        }
        pass(&mut w);
        assert!(w.economy.steward_homes[&b].owns(w.unit(worker).unwrap().position));
        assert_eq!(
            w.steward_controller(worker),
            None,
            "{b:?} must not take a worker serving a site in {a:?}'s domain"
        );
        // Check every step of the ordinary trip, then adoption at actual
        // arrival. A six-second window alone does not guarantee entry.
        for _ in 0..1_200 {
            if w.economy.steward_homes[&a].owns(w.unit(worker).unwrap().position) {
                break;
            }
            assert_eq!(w.steward_controller(worker), None);
            if building {
                assert_eq!(w.economy.builders[&worker].building, site);
            } else {
                assert!(
                    w.building(site)
                        .unwrap()
                        .footprint
                        .contains(w.gather_tile(worker).unwrap())
                );
            }
            w.advance();
        }
        assert!(w.economy.steward_homes[&a].owns(w.unit(worker).unwrap().position));
        pass(&mut w);
        assert_eq!(w.steward_controller(worker), Some(a));
    }
}

#[test]
fn an_exact_tie_goes_to_the_lower_id_and_a_lone_town_center_keeps_its_whole_circle() {
    let (w, _, _, a, b) = two_stewards();
    let tie = WorldPosition::new(
        122 * aoe_core::FIXED_SUBUNITS_PER_TILE,
        92 * aoe_core::FIXED_SUBUNITS_PER_TILE,
    );
    let (low, high) = if a < b { (a, b) } else { (b, a) };
    assert!(w.economy.steward_homes[&low].owns(tie));
    assert!(!w.economy.steward_homes[&high].owns(tie));
    let (mut solo, town_center) = setup();
    let id = trained(&mut solo, town_center);
    solo.issue_garrison(PlayerId(0), id, town_center).unwrap();
    advance(&mut solo, 2);
    let far = WorldPosition::from_tile_center(TileCoord::new(180, 92)).unwrap();
    assert!(solo.economy.steward_homes[&id].owns(far));
}

#[test]
fn a_deactivated_neighbour_releases_its_half_to_the_other_town_center() {
    let (mut w, _, b_town_center, a, b) = two_stewards();
    let v = at(&mut w, 140, 110);
    pass(&mut w);
    pass(&mut w);
    assert_eq!(w.steward_controller(v), Some(b));
    w.issue_ungarrison(PlayerId(0), b_town_center, Some(b))
        .unwrap();
    assert_eq!(w.steward_controller(v), None);
    pass(&mut w);
    pass(&mut w);
    assert_eq!(
        w.steward_controller(v),
        Some(a),
        "inside A's radius, now A's"
    );
}

/// On its way to work a villager may cross the neighbour's ground. It stays
/// with its Steward there, and takes no place of the neighbour's (#2195).
#[test]
fn a_worker_crossing_the_neighbours_ground_keeps_its_steward() {
    let (mut w, _, _, a, b) = two_stewards();
    let farm = w
        .insert_building(
            PlayerId(0),
            BuildingKind::Farm,
            aoe_core::TileRect::from_xywh(112, 104, 3, 3),
            true,
        )
        .unwrap();
    let worker = at(&mut w, 111, 105);
    w.issue_farm(PlayerId(0), worker, farm).unwrap();
    pass(&mut w);
    pass(&mut w);
    assert_eq!(w.steward_controller(worker), Some(a));
    let beyond = WorldPosition::from_tile_center(TileCoord::new(130, 105)).unwrap();
    assert!(w.economy.steward_homes[&b].owns(beyond));
    // No place opens at home, where one more would be trained for it, and
    // none is taken next door.
    let places = (w.steward_places(a), w.steward_places(b));
    let index = w.lookup[&worker];
    w.units[index].state.position = beyond;
    w.economy.walking.moved.push(worker);
    w.steward_track_members();
    assert!(w.economy.steward_homes[&b].members.contains(&worker));
    assert_eq!(w.steward_controller(worker), Some(a));
    assert_eq!((w.steward_places(a), w.steward_places(b)), places);
    // Its Steward may have set it to build a mill for the field meanwhile.
    w.economy.gatherers.remove(&worker);
    w.economy.builders.remove(&worker);
    assert_eq!(w.steward_controller(worker), None);
}

/// The one beyond A's limit still works at a job of its own. It needs B's only
/// place the day that ends; with places to spare B grows.
#[test]
fn a_free_place_waits_for_a_villager_who_still_works_next_door() {
    use super::settings::{settings, transfer_fixture};
    let (mut w, a, b, before) = transfer_fixture();
    let limit = settings([45, 30, 15, 10], before as u8, false);
    w.issue_steward_settings(PlayerId(0), a, limit).unwrap();
    super::adoption::farmers(&mut w, 1);
    pass(&mut w);
    assert_eq!(w.steward_places(a), before + 1);
    for (places, waits) in [(1, true), (3, false)] {
        let limit = settings([45, 30, 15, 10], places, false);
        w.issue_steward_settings(PlayerId(0), b, limit).unwrap();
        let wanted = w.steward_place_wanted(PlayerId(0), b);
        assert_eq!(wanted, waits, "{places} places");
    }
}

#[test]
fn its_owner_sends_a_stewards_worker_to_a_building_outside_the_domain() {
    let (mut w, _, b_town_center, a, _) = two_stewards();
    let worker = at(&mut w, 110, 110);
    pass(&mut w);
    pass(&mut w);
    assert_eq!(w.steward_controller(worker), Some(a));
    w.issue_drop_off(PlayerId(0), worker, b_town_center)
        .unwrap();
    assert_eq!(w.steward_controller(worker), None);
    let goal = w.building(b_town_center).unwrap().footprint.min;
    let away = |w: &GameWorld| {
        let at = w.unit(worker).unwrap().position.tile_floor();
        (at.x - goal.x).abs().max((at.y - goal.y).abs())
    };
    let before = away(&w);
    advance(&mut w, 200);
    assert!(away(&w) < before, "it walks there");
}
