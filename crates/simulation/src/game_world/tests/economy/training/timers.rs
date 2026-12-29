//! Completion timers preserve queue observations and every external wake.
use super::super::buildings::set_stock;
use super::*;

fn setup(sleep: bool) -> (GameWorld, EntityId, EntityId) {
    let (mut w, _, center) = village();
    w.set_work_sleep(sleep);
    set_stock(&mut w, 10_000, 10_000, 10_000, 10_000);
    let house = w
        .insert_building(
            PlayerId(0),
            BuildingKind::House,
            TileRect::from_xywh(20, 20, 2, 2),
            true,
        )
        .unwrap();
    (w, center, house)
}

fn same(on: &GameWorld, off: &GameWorld, tick: usize) {
    assert_eq!(
        on.canonical_hash_hex(),
        off.canonical_hash_hex(),
        "queue hash at {tick}"
    );
    assert_eq!(
        on.known_buildings(PlayerId(0)),
        off.known_buildings(PlayerId(0)),
        "queue memory at {tick}"
    );
    if tick.is_multiple_of(41) {
        assert_eq!(
            on.snapshot([0; 32]).unwrap().buildings,
            off.snapshot([0; 32]).unwrap().buildings,
            "saved queues at {tick}"
        );
    }
}

#[test]
fn a_higher_id_completion_preserves_the_lower_ids_credit_before_population_fills() {
    let setup_two = |sleep| {
        let (mut w, first, _) = setup(sleep);
        let second = w
            .insert_building(
                PlayerId(0),
                BuildingKind::TownCenter,
                TileRect::from_xywh(100, 130, 4, 4),
                true,
            )
            .unwrap();
        let workers = (0..10)
            .map(|n| {
                w.spawn_villager(
                    PlayerId(0),
                    WorldPosition::from_tile_center(TileCoord::new(30 + n, 35)).unwrap(),
                )
                .unwrap()
            })
            .collect::<Vec<_>>();
        w.issue_train(PlayerId(0), second, UnitKind::Villager)
            .unwrap();
        (w, first, workers[0])
    };
    let (mut on, first, worker) = setup_two(true);
    let (mut off, _, _) = setup_two(false);
    for tick in 0..850 {
        for w in [&mut on, &mut off] {
            if tick == 100 {
                w.issue_train(PlayerId(0), first, UnitKind::Villager)
                    .unwrap();
            }
            if tick == 650 {
                w.kill_unit(w.lookup[&worker]);
            }
            w.advance();
        }
        same(&on, &off, tick);
        if tick == 500 {
            assert_eq!(
                on.building(first).unwrap().production_queue[0].progress_ticks,
                400
            );
        }
    }
    assert!(on.building(first).unwrap().production_queue.is_empty());
}
