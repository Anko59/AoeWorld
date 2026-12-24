use super::*;

fn at(x: i32) -> TileCoord {
    TileCoord::new(x, 8)
}

fn seat(rank: OfficeRank, key: u32) -> OfficeId {
    OfficeId::new(EntityId(key), rank)
}

#[test]
fn returning_prefect_avoids_a_phase_filled_during_its_vacancy() {
    let mut offices = Offices::default();
    let player = PlayerId(0);
    let original = seat(OfficeRank::Prefect, 2);
    let newcomer = seat(OfficeRank::Prefect, 4);
    offices.found(
        original,
        player,
        Territory::site(at(2)),
        Some(EntityId(2)),
        2,
    );
    offices.vacate(original);
    offices.found(
        newcomer,
        player,
        Territory::site(at(4)),
        Some(EntityId(4)),
        2,
    );
    offices.spread_vacant(original);
    offices.appoint(original, EntityId(5));

    assert_eq!(offices.due(OfficeRank::Prefect, 2), [newcomer]);
    assert_eq!(offices.due(OfficeRank::Prefect, 3), [original]);
}

#[test]
fn office_phases_visit_only_due_holders_in_id_order() {
    let mut offices = Offices::default();
    let ids = [8, 3, 5, 1].map(|key| seat(OfficeRank::General, key));
    for id in ids {
        offices.found(id, PlayerId(0), Territory::site(at(2)), Some(id.anchor), 2);
    }
    assert_eq!(offices.due(OfficeRank::General, 0), [ids[0]]);
    assert_eq!(
        offices.due(OfficeRank::General, 1),
        [ids[3], ids[1], ids[2]]
    );
    offices.vacate(ids[1]);
    assert_eq!(offices.due(OfficeRank::General, 3), [ids[3], ids[2]]);
    offices.appoint(ids[1], EntityId(21));
    assert_eq!(
        offices.due(OfficeRank::General, 5),
        [ids[3], ids[1], ids[2]]
    );
    assert_eq!(offices.get(ids[1]).unwrap().holder, Some(EntityId(21)));
}

#[test]
fn direct_player_intent_wins_and_the_branch_keeps_its_last_order() {
    let mut offices = Offices::default();
    let general = seat(OfficeRank::General, 1);
    let lieutenant = seat(OfficeRank::Lieutenant, 2);
    let sergeant = seat(OfficeRank::Sergeant, 3);
    for id in [general, lieutenant, sergeant] {
        offices.found(id, PlayerId(0), Territory::site(at(4)), Some(id.anchor), 10);
    }
    assert!(offices.link(general, lieutenant));
    assert!(!offices.link(lieutenant, sergeant));
    let order = |x, priority, deadline| Intent {
        goal: Goal::Army(ArmyGoal::Hold),
        at: at(x),
        priority,
        deadline,
    };
    assert!(offices.send(general, lieutenant, order(6, 255, None)));
    assert!(offices.direct(PlayerId(0), lieutenant, order(7, 0, Some(12))));
    assert!(!offices.direct(PlayerId(1), lieutenant, order(8, 255, None)));
    assert_eq!(
        offices.get(lieutenant).unwrap().intent(11).unwrap().at,
        at(7)
    );
    offices.vacate(general);
    assert!(!offices.send(general, lieutenant, order(8, 255, None)));
    assert_eq!(
        offices.get(lieutenant).unwrap().intent(12).unwrap().at,
        at(6)
    );
}

#[test]
fn reports_travel_only_to_the_parent_and_alert_wakes_it_once() {
    let mut offices = Offices::default();
    let steward = seat(OfficeRank::Steward, 4);
    let prefect = seat(OfficeRank::Prefect, 2);
    for id in [steward, prefect] {
        offices.found(id, PlayerId(0), Territory::site(at(4)), Some(id.anchor), 10);
    }
    assert!(offices.link(steward, prefect));
    let mut report = OfficeReport {
        tick: 5,
        ..OfficeReport::default()
    };
    report.set_alert(Some(OfficeAlert::Attacked));
    offices.report(prefect, report.clone());
    assert_eq!(
        offices.reports(steward).collect::<Vec<_>>(),
        [(prefect, &report)]
    );
    assert_eq!(offices.due(OfficeRank::Steward, 5), []);
    assert_eq!(offices.due(OfficeRank::Steward, 6), [steward]);
    assert_eq!(offices.due(OfficeRank::Steward, 7), []);
    offices.vacate(prefect);
    assert_eq!(offices.get(prefect).unwrap().holder, None);
}

#[test]
fn province_binding_uses_exact_chunk_runs_and_retains_water_sites() {
    use aoe_map::{ChunkRun, Province, ProvinceAtlas};
    let mut world =
        GameWorld::new(aoe_core::WorldConfig::new(64, 64, aoe_core::Seed(1)).unwrap()).unwrap();
    world.install_provinces(ProvinceAtlas {
        side: 64,
        provinces: vec![Province {
            id: 3,
            area: 4,
            centre: TileCoord::new(2, 0),
            seat: TileCoord::new(2, 0),
            harbour: None,
            terrain: Default::default(),
            resources: Default::default(),
            runs: vec![ChunkRun {
                chunk: 0,
                start: 2,
                len: 4,
            }],
            neighbors: Vec::new(),
        }],
    });
    assert_eq!(
        world.office_territory(TileCoord::new(5, 0)).province,
        Some(3)
    );
    assert_eq!(world.office_territory(TileCoord::new(6, 0)).province, None);
}

#[test]
fn a_vacant_office_and_its_report_survive_restoration() {
    let mut original = Offices::default();
    let id = seat(OfficeRank::General, 2);
    original.found(id, PlayerId(0), Territory::site(at(2)), Some(id.anchor), 10);
    original.vacate(id);
    let mut report = OfficeReport {
        tick: 20,
        ..Default::default()
    };
    report.set_alert(Some(OfficeAlert::HolderLost));
    original.report(id, report);
    let restored = Offices::restore(original.snapshot()).unwrap();
    assert_eq!(restored.get(id), original.get(id));
}

#[test]
fn a_panel_march_reaches_the_army_office_and_returns_strength() {
    use crate::{GeneralState, UnitKind};
    use aoe_core::{Formation, Seed, WorldConfig};
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    world.set_tick_hz(10);
    let owner = PlayerId(0);
    let position = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let soldier = world
        .spawn_kind(owner, UnitKind::Militia, position(35, 40))
        .unwrap();
    let commander = world
        .spawn_kind(owner, UnitKind::General, position(40, 40))
        .unwrap();
    let goal = position(90, 45);
    world
        .issue_player_formation_move(owner, &[commander], Formation::Line, goal, false, false)
        .unwrap();
    let general = OfficeId::new(commander, OfficeRank::General);
    let tactics = OfficeId::new(commander, OfficeRank::Centurion);
    let mix = [100, 0, 0, 0, 0];
    world.issue_general_mix(owner, commander, mix).unwrap();
    world
        .issue_general_training(owner, commander, true)
        .unwrap();
    assert_eq!(
        world
            .office(tactics)
            .unwrap()
            .recruitment_intent(0)
            .unwrap()
            .goal,
        Goal::Army(ArmyGoal::Recruit { enabled: true, mix })
    );
    assert_eq!(
        world.office(general).unwrap().intent(0).unwrap().goal,
        Goal::Army(ArmyGoal::March {
            destination: goal,
            attack_move: false
        })
    );
    assert_eq!(
        world.office(tactics).unwrap().intent(0),
        world.office(general).unwrap().intent(0)
    );
    for _ in 0..320 {
        world.advance();
    }
    assert_eq!(world.general_controller(soldier), Some(commander));
    assert!(matches!(
        world.general_status(commander).unwrap().state,
        GeneralState::Idle | GeneralState::Marching
    ));
    assert_eq!(
        world
            .office(general)
            .unwrap()
            .last_report
            .as_ref()
            .unwrap()
            .strength,
        2
    );
}

#[test]
fn town_center_panel_sets_the_prefects_intent_and_province_gets_its_report() {
    use crate::{BuildingKind, StewardSettings, UnitKind};
    use aoe_core::{Seed, TileRect, WorldConfig};
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let owner = PlayerId(0);
    let position = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let town = world
        .insert_building(
            owner,
            BuildingKind::TownCenter,
            TileRect::from_xywh(50, 50, 4, 4),
            true,
        )
        .unwrap();
    let holder = world
        .spawn_kind(owner, UnitKind::Steward, position(49, 51))
        .unwrap();
    let settings = StewardSettings {
        weights: [4, 80, 4, 4],
        cap: 37,
        training: false,
    };
    world
        .issue_steward_settings(owner, holder, settings)
        .unwrap();
    world.issue_garrison(owner, holder, town).unwrap();
    let worker = world
        .spawn_kind(owner, UnitKind::Villager, position(49, 53))
        .unwrap();
    world
        .economy
        .players
        .get_mut(&owner)
        .unwrap()
        .stockpile
        .wood = 100;
    world
        .issue_build(
            owner,
            &[worker],
            BuildingKind::House,
            TileCoord::new(72, 53),
            false,
        )
        .unwrap();
    for _ in 0..180 {
        world.advance();
    }
    let prefect = world.office(seat(OfficeRank::Prefect, town.0)).unwrap();
    assert_eq!(
        prefect.intent(world.tick.0).unwrap().goal,
        Goal::Economy(settings)
    );
    assert_eq!(prefect.last_report.as_ref().unwrap().strength, 1);
    let province = world.office(prefect.parent.unwrap()).unwrap();
    assert_eq!(province.id.rank, OfficeRank::Steward);
    assert_eq!(province.last_report.as_ref().unwrap().strength, 1);
}

#[test]
fn castle_panel_intent_and_report_belong_to_the_castellan() {
    use crate::{BuildingKind, UnitKind, VassalSettings};
    use aoe_core::{Seed, TileRect, WorldConfig};
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    let owner = PlayerId(0);
    let position = WorldPosition::from_tile_center(TileCoord::new(49, 51)).unwrap();
    let castle = world
        .insert_building(
            owner,
            BuildingKind::Castle,
            TileRect::from_xywh(50, 50, 4, 4),
            true,
        )
        .unwrap();
    let holder = world.spawn_kind(owner, UnitKind::Vassal, position).unwrap();
    world.issue_garrison(owner, holder, castle).unwrap();
    for _ in 0..40 {
        world.advance();
    }
    let settings = VassalSettings::new(0, 0, 0);
    world
        .issue_vassal_settings(owner, holder, settings)
        .unwrap();
    for _ in 0..40 {
        world.advance();
    }
    let castellan = world.office(seat(OfficeRank::Castellan, castle.0)).unwrap();
    assert_eq!(
        castellan.intent(world.tick.0).unwrap().goal,
        Goal::Works(settings)
    );
    assert!(
        castellan
            .last_report
            .as_ref()
            .is_some_and(|report| report.tick > 40)
    );
    let steward = world
        .offices()
        .find(|office| office.id.rank == OfficeRank::Steward)
        .unwrap();
    assert_eq!(castellan.territory, steward.territory);
    assert_eq!(steward.holder, Some(holder));
    let office = castellan.id;
    world.issue_ungarrison(owner, castle, Some(holder)).unwrap();
    assert_eq!(world.office(office).unwrap().holder, None);
    let replacement = world.spawn_kind(owner, UnitKind::Vassal, position).unwrap();
    world.issue_garrison(owner, replacement, castle).unwrap();
    for _ in 0..40 {
        world.advance();
    }
    let after = world.office(office).unwrap();
    assert_eq!(after.holder, Some(replacement));
    assert_eq!(
        after.intent(world.tick.0).unwrap().goal,
        Goal::Works(settings)
    );
    assert_eq!(world.vassal_status(replacement).unwrap().settings, settings);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn competing_army_decisions_and_reports_agree_at_one_and_four_workers() {
    use crate::UnitKind;
    use aoe_core::{Seed, WorldConfig};
    fn run(threads: usize) -> [u8; 32] {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let mut world =
                    GameWorld::new(WorldConfig::new(128, 128, Seed(329)).unwrap()).unwrap();
                // Eleven commands share ten phases. Enemies in the same
                // phase plan from the same observation of the battlefield.
                world.set_fog_disabled(true);
                for p in 0..=10 {
                    let x = 20 + i32::from(p) * 7;
                    let tile =
                        |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
                    let owner = PlayerId(p);
                    world
                        .spawn_kind(owner, UnitKind::Militia, tile(x, 41))
                        .unwrap();
                    world
                        .spawn_kind(owner, UnitKind::General, tile(x, 40))
                        .unwrap();
                }
                for _ in 0..120 {
                    world.advance();
                }
                assert_eq!(
                    world.offices().filter(|o| o.last_report.is_some()).count(),
                    33
                );
                world.canonical_hash()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn a_general_replacement_takes_the_same_seat_and_intent() {
    use crate::{BuildingKind, UnitKind};
    use aoe_core::{Formation, Seed, TileRect, WorldConfig};
    let config = WorldConfig::new(128, 128, Seed(7)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    let owner = PlayerId(0);
    let position = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    world
        .insert_building(
            owner,
            BuildingKind::Castle,
            TileRect::from_xywh(50, 50, 4, 4),
            true,
        )
        .unwrap();
    let holder = world
        .spawn_kind(owner, UnitKind::General, position(48, 52))
        .unwrap();
    let goal = position(90, 90);
    world
        .issue_player_formation_move(owner, &[holder], Formation::Line, goal, false, false)
        .unwrap();
    let id = world
        .office_held_by(OfficeRank::General, holder)
        .unwrap()
        .id;
    world.kill_unit(world.lookup[&holder]);
    let office = world.office(id).unwrap();
    assert_eq!(office.holder, None);
    assert_eq!(
        office.last_report.as_ref().unwrap().alert(),
        Some(OfficeAlert::HolderLost)
    );
    let replacement = world
        .spawn_kind(owner, UnitKind::General, position(48, 53))
        .unwrap();
    assert_eq!(
        world
            .office_held_by(OfficeRank::General, replacement)
            .unwrap()
            .id,
        id
    );
    assert_eq!(world.move_destinations(replacement), [goal]);
    let checkpoint = world.snapshot([0; 32]).unwrap();
    let mut resumed = GameWorld::new(config).unwrap();
    resumed
        .restore_snapshot(&checkpoint, [0; 32], &|| false)
        .unwrap();
    assert_eq!(
        resumed.office_held_by(OfficeRank::General, replacement),
        world.office(id)
    );
    assert_eq!(resumed.move_destinations(replacement), [goal]);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_decision_applies_when_every_worker_is_busy() {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .unwrap();
    let barrier = std::sync::Barrier::new(2);
    let work = || {
        barrier.wait();
        let plan = super::worker::DecisionJob::start(8, |n| n * n, true);
        assert_eq!(plan.finish(), 64);
        barrier.wait();
    };
    pool.install(|| rayon::join(work, work));
}

#[test]
fn a_castellan_reports_a_raid_but_not_blocked_works() {
    let mut offices = Offices::default();
    let castellan = seat(OfficeRank::Castellan, 3);
    offices.found(
        castellan,
        PlayerId(0),
        Territory::site(at(4)),
        Some(castellan.anchor),
        10,
    );
    for (cause, raised) in [
        (OfficeAlert::IntentImpossible, 0),
        (OfficeAlert::Attacked, 1),
    ] {
        let mut report = OfficeReport::default();
        report.set_alert(Some(cause));
        offices.report(castellan, report);
        assert_eq!(offices.alerts.waiting(), raised);
    }
}
