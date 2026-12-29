use super::*;

fn at(x: i32) -> TileCoord {
    TileCoord::new(x, 8)
}

fn seat(rank: OfficeRank, key: u32) -> OfficeId {
    OfficeId::new(EntityId(key), rank)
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
fn a_vacant_office_and_its_report_survive_restoration() {
    let mut original = Offices::default();
    let id = seat(OfficeRank::Captain, 2);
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
                        .spawn_kind(owner, UnitKind::Captain, tile(x, 40))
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
