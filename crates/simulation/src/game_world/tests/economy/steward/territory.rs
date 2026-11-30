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
