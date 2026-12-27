//! Group orders observed on world10 (#2363).
use super::*;
use aoe_core::TileRect;

const OWNER: PlayerId = PlayerId(0);

fn town(watched: bool) -> GameWorld {
    let (mut w, _, _) = village();
    fixture::survey(&mut w, OWNER, at(100, 100), 18);
    w.set_human_seats(&[OWNER]);
    if watched {
        w.set_human_views(&[crate::HumanView {
            player: OWNER,
            region: TileRect::from_xywh(80, 80, 40, 40),
            unit_zoom: true,
        }]);
    }
    w
}

fn wall(w: &mut GameWorld, crew: &[EntityId], end: i32) -> Vec<EntityId> {
    w.issue_build_wall(
        OWNER,
        crew,
        BuildingKind::PalisadeWall,
        at(100, 100),
        at(end, 100),
        false,
    )
    .unwrap()
}

#[test]
fn the_whole_wall_crew_joins_a_staffed_nearby_house() {
    for watched in [false, true] {
        let mut w = town(watched);
        let crew = [
            villager_at(&mut w, 99, 100),
            villager_at(&mut w, 100, 99),
            villager_at(&mut w, 101, 100),
        ];
        let last = wall(&mut w, &crew, 100)[0];
        let worker = villager_at(&mut w, 104, 100);
        let house = w
            .issue_build(OWNER, &[worker], BuildingKind::House, at(105, 100), false)
            .unwrap();
        finish(&mut w, last, 300);
        for id in crew {
            assert_eq!(
                w.economy.builders.get(&id).map(|job| job.building),
                Some(house)
            );
        }
        finish(&mut w, house, 800);
    }
}

#[test]
fn a_wall_drag_precedes_the_next_shift_click() {
    for watched in [false, true] {
        let mut w = town(watched);
        let crew = [villager_at(&mut w, 99, 100), villager_at(&mut w, 100, 99)];
        let line = wall(&mut w, &crew, 102);
        let house = w
            .issue_build(OWNER, &crew, BuildingKind::House, at(96, 100), true)
            .unwrap();
        finish(&mut w, line[0], 300);
        for id in crew {
            assert_eq!(w.economy.builders[&id].building, line[1]);
        }
        finish(&mut w, line[2], 800);
        assert!(w.building(line[1]).unwrap().is_complete());
        finish(&mut w, house, 1200);
    }
}

#[test]
fn right_click_accepts_friendly_managers_and_traffic_on_a_plan() {
    for watched in [false, true] {
        for kind in [
            UnitKind::Steward,
            UnitKind::Vassal,
            UnitKind::Governor,
            UnitKind::General,
        ] {
            let mut w = town(watched);
            let worker = villager_at(&mut w, 99, 100);
            let plan = w
                .issue_build(OWNER, &[], BuildingKind::House, at(100, 100), false)
                .unwrap();
            let center = |x| WorldPosition::from_tile_center(at(x, 100)).unwrap();
            let manager = w.spawn_kind(OWNER, kind, center(100)).unwrap();
            let walker = villager_at(&mut w, 101, 100);
            w.issue_move(walker, center(96)).unwrap();
            w.issue_construct(OWNER, &[worker], plan).unwrap();
            finish(&mut w, plan, 900);
            let area = w.building(plan).unwrap().footprint;
            for id in [manager, walker] {
                assert!(!area.contains(w.unit(id).unwrap().position.tile_floor()));
            }
        }
    }
}

#[test]
fn clearance_across_a_chunk_edge_keeps_the_governor_queryable() {
    for watched in [false, true] {
        let mut w = town(watched);
        let worker = villager_at(&mut w, 99, 95);
        let mut point = WorldPosition::from_tile_center(at(100, 95)).unwrap();
        point.y += 400;
        let manager = w.spawn_kind(OWNER, UnitKind::Governor, point).unwrap();
        let site = w
            .issue_build(
                OWNER,
                &[worker],
                BuildingKind::PalisadeWall,
                at(100, 95),
                false,
            )
            .unwrap();
        finish(&mut w, site, 500);
        let t = w.unit(manager).unwrap().position.tile_floor();
        assert_eq!(t.y, 96);
        assert!(
            w.query(TileRect::from_xywh(t.x, t.y, 1, 1))
                .0
                .iter()
                .any(|u| u.id == manager)
        );
    }
}

#[test]
fn the_fifth_builder_can_help_from_a_wall_corner() {
    for watched in [false, true] {
        let mut w = town(watched);
        let mut crew = vec![];
        for (x, y) in [(99, 99), (99, 100), (99, 101), (100, 99), (100, 101)] {
            crew.push(villager_at(&mut w, x, y));
        }
        let line = w
            .issue_build_wall(
                OWNER,
                &crew[..4],
                BuildingKind::PalisadeWall,
                at(100, 100),
                at(101, 100),
                true,
            )
            .unwrap();
        w.issue_construct(OWNER, &crew[4..], line[0]).unwrap();
        finish(&mut w, line[0], 300);
        assert_eq!(
            w.economy.builders.get(&crew[4]).map(|job| job.building),
            Some(line[1])
        );
        finish(&mut w, line[1], 500);
    }
}

#[test]
fn a_builder_can_work_beside_a_steward_sharing_its_tile() {
    for watched in [false, true] {
        let mut w = town(watched);
        let mut pos = WorldPosition::from_tile_center(at(99, 100)).unwrap();
        pos.y -= 340;
        w.spawn_kind(OWNER, UnitKind::Steward, pos).unwrap();
        // The worker touches the wall; the Steward stands in the middle.
        pos.x = 100 * 1024 - UnitKind::Villager.collision_radius() - 8;
        pos.y += 680;
        let worker = w.spawn_villager(OWNER, pos).unwrap();
        let site = wall(&mut w, &[worker], 100)[0];
        w.advance();
        assert!(w.building(site).unwrap().work_done > 0);
    }
}

#[test]
fn losing_one_route_to_a_crowded_segment_keeps_other_approaches() {
    for watched in [false, true] {
        let mut w = town(watched);
        let worker = villager_at(&mut w, 95, 100);
        let helper = villager_at(&mut w, 101, 100);
        let site = wall(&mut w, &[worker, helper], 100)[0];
        let goal = w.movement_order(worker).unwrap().destination;
        w.spawn_kind(OWNER, UnitKind::Steward, goal).unwrap();
        // A terminal movement error concerns this contact. Other points
        // around the same segment still have open routes.
        let index = w.lookup[&worker];
        w.stop_movement(index);
        w.set_movement_error(index, Some(crate::GameWorldError::Unreachable));
        w.advance();
        assert_eq!(
            w.economy.builders.get(&worker).map(|job| job.building),
            Some(site)
        );
        assert_ne!(w.movement_order(worker).unwrap().destination, goal);
        finish(&mut w, site, 500);
    }
}

#[test]
fn builders_ordered_together_to_one_foundation_all_end_up_building() {
    for watched in [false, true] {
        let mut w = town(watched);
        // Neighbours on one side with a walker among them: their ordered
        // contacts collide on arrival and each must still find a spot.
        let crew = [
            villager_at(&mut w, 98, 100),
            villager_at(&mut w, 98, 101),
            villager_at(&mut w, 98, 99),
        ];
        let point = w.unit(crew[0]).unwrap().position;
        w.spawn_kind(OWNER, UnitKind::Governor, point).unwrap();
        let site = w
            .issue_build(OWNER, &crew, BuildingKind::House, at(101, 100), false)
            .unwrap();
        let mut waited = [0u32; 3];
        for _ in 0..200 {
            w.advance();
            for (n, id) in crew.iter().enumerate() {
                if w.unit(*id).unwrap().task != UnitTask::Building {
                    waited[n] += 1;
                }
            }
        }
        for (n, id) in crew.iter().enumerate() {
            assert_eq!(w.unit(*id).unwrap().task, UnitTask::Building, "builder {n}");
            assert!(waited[n] < 120, "builder {n} waited {} ticks", waited[n]);
        }
        assert!(w.building(site).unwrap().work_done > 0);
    }
}
