//! Timer work must preserve every intermediate observation, not just completion.
use super::*;

fn scenario(sleep: bool) -> (GameWorld, EntityId, [EntityId; 2]) {
    let (mut w, _, _) = village();
    w.set_work_sleep(sleep);
    set_stock(&mut w, 10_000, 10_000, 10_000, 10_000);
    let workers = [villager_at(&mut w, 99, 100), villager_at(&mut w, 102, 100)];
    let house = w
        .issue_build(
            PlayerId(0),
            &workers[..1],
            BuildingKind::House,
            at(100, 100),
            false,
        )
        .unwrap();
    (w, house, workers)
}

#[test]
fn construction_timers_preserve_join_leave_damage_cancel_and_observations() {
    let (mut on, house, workers) = scenario(true);
    let (mut off, _, _) = scenario(false);
    for tick in 0..650 {
        for w in [&mut on, &mut off] {
            match tick {
                80 => w
                    .issue_construct(PlayerId(0), &workers[1..], house)
                    .unwrap(),
                160 => w.issue_stop(PlayerId(0), workers[0]).unwrap(),
                220 => {
                    // A test mutation supplies the same wake as combat damage.
                    w.wake_construction(house);
                    w.economy.buildings.get_mut(&house).unwrap().hp -= 20;
                }
                280 => w
                    .issue_construct(PlayerId(0), &workers[..1], house)
                    .unwrap(),
                350 => w.issue_cancel_construction(PlayerId(0), house).unwrap(),
                _ => {}
            }
            w.advance();
        }
        assert_eq!(
            on.building(house),
            off.building(house),
            "building at {tick}"
        );
        assert_eq!(
            on.known_buildings(PlayerId(0)),
            off.known_buildings(PlayerId(0)),
            "memory at {tick}"
        );
        assert_eq!(
            on.canonical_hash_hex(),
            off.canonical_hash_hex(),
            "hash at {tick}"
        );
        if tick % 37 == 0 {
            let a = on.snapshot([0; 32]).unwrap();
            let b = off.snapshot([0; 32]).unwrap();
            assert_eq!(a.buildings, b.buildings, "saved progress at {tick}");
        }
    }
    assert!(on.economy.tick_work.builder_slept > 100);
    assert_eq!(off.economy.tick_work.builder_slept, 0);
}

#[test]
fn construction_sleep_preserves_allied_building_sight_during_work() {
    fn scenario(sleep: bool) -> (GameWorld, EntityId) {
        let (mut world, _, _) = village();
        let ally = PlayerId(1);
        let mut rules = crate::civilisation::CivilisationRules::new(8);
        rules.set_team_building_sight(BuildingKind::Outpost, 3);
        world.set_civilisation_rules(ally, rules).unwrap();
        world
            .insert_building(
                ally,
                BuildingKind::Outpost,
                TileRect::from_xywh(150, 100, 1, 1),
                true,
            )
            .unwrap();
        world.set_work_sleep(sleep);
        set_stock(&mut world, 10_000, 10_000, 10_000, 10_000);
        let worker = villager_at(&mut world, 99, 100);
        let site = world
            .issue_build(
                PlayerId(0),
                &[worker],
                BuildingKind::Outpost,
                at(100, 100),
                false,
            )
            .unwrap();
        (world, site)
    }
    let (mut on, site) = scenario(true);
    let (mut off, _) = scenario(false);
    for tick in 0..650 {
        if tick == 30 {
            let building = on.building(site).unwrap();
            assert!(
                building.work_done > 0 && !building.is_complete(),
                "{building:?}"
            );
        }
        for world in [&mut on, &mut off] {
            let stance = match tick {
                30 => Some(aoe_core::DiplomaticStance::Ally),
                80 => Some(aoe_core::DiplomaticStance::Neutral),
                _ => None,
            };
            if let Some(stance) = stance {
                world
                    .set_diplomatic_stance(PlayerId(0), PlayerId(1), stance)
                    .unwrap();
            }
            world.advance();
        }
        assert_eq!(on.building(site), off.building(site), "building at {tick}");
        assert_eq!(
            on.visible_tile_count(),
            off.visible_tile_count(),
            "sight at {tick}"
        );
    }
    let building = on.building(site).unwrap();
    assert!(building.is_complete(), "{building:?}");
    assert!(on.economy.tick_work.builder_slept > 0);
}

/// A worker pressed against the edge of the next foundation is no blocker while
/// it has a job. Stopped there, it is one without a step: the crew that sleeps
/// through its work must wake and see it off.
#[test]
fn a_worker_stopped_at_the_edge_of_a_foundation_wakes_its_sleeping_crew() {
    let (mut w, house, [_, neighbour]) = scenario(true);
    let next_door = w
        .issue_build(
            PlayerId(0),
            &[neighbour],
            BuildingKind::House,
            at(103, 100),
            false,
        )
        .unwrap();
    advance(&mut w, 80);
    let index = w.lookup[&neighbour];
    let from = w.units[index].state.position.tile_floor();
    w.units[index].state.position = WorldPosition {
        x: 102 * 1024 + 64,
        y: 100 * 1024 + 512,
    };
    let state = w.units[index].state;
    w.track_unit_step(neighbour, from, &state);
    advance(&mut w, 10);
    assert_eq!(
        w.economy.builders.get(&neighbour).unwrap().building,
        next_door
    );
    assert!(!w.foundation_has_blocker(house), "a worker is no blocker");
    let slept = w.construction_work().slept;
    advance(&mut w, 1);
    assert!(w.construction_work().slept >= slept + 2, "both crews sleep");

    w.issue_stop(PlayerId(0), neighbour).unwrap();
    assert!(w.foundation_has_blocker(house), "it stands in the way now");
    // Every tick of a test world checks that no sleeping builder misses a wake.
    advance(&mut w, 700);
    assert!(w.building(house).unwrap().is_complete());
}
