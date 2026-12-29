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
