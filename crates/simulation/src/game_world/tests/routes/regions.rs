//! Transient terrain failures must never become permanent region closures.
use super::*;
use crate::MAX_ROUTE_WORK_PER_ORDER;

mod guidance;
mod long_way;

#[test]
fn region_gate_queries_visit_only_the_gate_index() {
    use std::sync::atomic::AtomicUsize;
    #[derive(Debug, Default)]
    struct Census(AtomicUsize);
    impl PlanningProbe for Census {
        fn begin(&self) {}
        fn end(&self) {}
        fn movement_count(&self, name: &'static str, count: usize) {
            if name == "region_gate_candidates" {
                self.0.fetch_add(count, Ordering::Relaxed);
            }
        }
    }
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    for (x, complete) in [(40, true), (60, false)] {
        world
            .insert_building(
                PlayerId(0),
                BuildingKind::StoneGate,
                TileRect::from_xywh(x, 110, 4, 1),
                complete,
            )
            .unwrap();
    }
    for n in 0..1000 {
        world
            .insert_building(
                PlayerId(0),
                BuildingKind::House,
                TileRect::from_xywh((n % 32) * 3, 10 + (n / 32) * 3, 1, 1),
                true,
            )
            .unwrap();
    }
    let census = Arc::new(Census::default());
    world.set_planning_probe(census.clone());
    let before = world.canonical_hash();
    assert!(
        world
            .land_reachable(
                PlayerId(0),
                aoe_map::LandBucket::Small,
                TileCoord::new(1, 1),
                TileCoord::new(10, 1)
            )
            .unwrap()
    );
    assert_eq!(world.canonical_hash(), before);
    // Only gates near the chunks read are visited, never the houses.
    assert!(
        census.0.load(Ordering::Relaxed) <= 2,
        "region gate metadata must not project unrelated buildings"
    );
}

#[test]
fn sealed_near_searches_are_answered_by_regions_even_with_one_work_per_tick() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(0)).unwrap()).unwrap();
    for n in 88..=168 {
        for tile in [
            TileCoord::new(n, 88),
            TileCoord::new(n, 168),
            TileCoord::new(88, n),
            TileCoord::new(168, n),
        ] {
            world.economy.blocked_tiles.insert(tile);
        }
    }
    world.fast_route_budget = Some(0);
    let target = WorldPosition::from_tile_center(TileCoord::new(128, 128)).unwrap();
    let ids: Vec<_> = (0..6)
        .map(|n| {
            let id = world
                .spawn_unit(
                    PlayerId(0),
                    WorldPosition::from_tile_center(TileCoord::new(84, 124 + n)).unwrap(),
                )
                .unwrap();
            // Refused when issued: the region layer proves it disconnected.
            assert_eq!(
                world.issue_task_move(id, target),
                Err(GameWorldError::Unreachable)
            );
            id
        })
        .collect();
    for _ in 0..10 {
        world.planning_budget = Some(1);
        world.fast_route_budget = Some(0);
        world.advance();
    }
    for id in ids {
        assert!(
            world.movement_order(id).is_none(),
            "{id:?} still searches sealed ground"
        );
    }
}
