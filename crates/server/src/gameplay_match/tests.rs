use super::*;
use aoe_core::PlayerId;
use aoe_simulation::GameWorld;

#[test]
fn a_seeded_flat_match_scout_clears_the_starting_traffic() {
    let (package, pages) = flat::package(flat::FlatMap {
        tiles_per_side: 500,
        seed: 3,
    })
    .unwrap();
    let mut world = GameWorld::from_prepared_map(package, pages, vec![], vec![], vec![]).unwrap();
    world.prepare_navigation(&|| false).unwrap();
    let placed = std::sync::atomic::AtomicUsize::new(0);
    let plan = super::seats::Plan::new(&world, 2, Some(3), &|| false).unwrap();
    let scouts = place_villages(
        &mut world,
        &plan,
        &placed,
        &|| false,
        &mut super::seats::default_rules,
    )
    .unwrap();
    let id = scouts[0];
    let rect = world
        .buildings()
        .find(|b| b.player == PlayerId(0) && b.kind == aoe_simulation::BuildingKind::TownCenter)
        .unwrap()
        .footprint;
    let goal = aoe_core::WorldPosition::from_tile_center(TileCoord::new(
        (rect.min.x + rect.max.x) / 2 + 10,
        (rect.min.y + rect.max.y) / 2,
    ))
    .unwrap();
    world.issue_move(id, goal).unwrap();
    let destination = world.movement_order(id).unwrap().destination;
    for _ in 0..1500 {
        world.advance();
    }
    assert_eq!(
        world.unit(id).unwrap().position,
        destination,
        "unit={:?}, order={:?}, obstruction={:?}, rect={rect:?}, resources={:?}, units={:?}",
        world.unit(id),
        world.movement_order(id),
        world.movement_obstruction_ticks(id),
        world
            .starting_resources()
            .iter()
            .filter(|n| {
                (n.tile.x - rect.min.x)
                    .abs()
                    .max((n.tile.y - rect.min.y).abs())
                    <= 5
            })
            .collect::<Vec<_>>(),
        world
            .units()
            .filter(|u| {
                let tile = u.position.tile_floor();
                (tile.x - rect.min.x).abs().max((tile.y - rect.min.y).abs()) <= 5
            })
            .collect::<Vec<_>>()
    );
}

#[test]
fn ideal_starts_spread_over_the_whole_map() {
    let two = ideal_starts(400, 2);
    let gap = (two[0].x - two[1].x).abs().max((two[0].y - two[1].y).abs());
    assert!(gap > 150, "two players start on opposite sides: {gap}");
    let many = ideal_starts(800, 100);
    assert_eq!(many.len(), 100);
    let distinct: std::collections::BTreeSet<_> = many.iter().map(|t| (t.x, t.y)).collect();
    assert_eq!(distinct.len(), 100);
    assert!(
        many.iter()
            .all(|t| t.x > 0 && t.x < 800 && t.y > 0 && t.y < 800)
    );
    let (min_x, max_x) = (
        many.iter().map(|t| t.x).min().unwrap(),
        many.iter().map(|t| t.x).max().unwrap(),
    );
    assert!(max_x - min_x > 500, "grid spans the map");
}

#[path = "tests/ai_seats.rs"]
pub(crate) mod ai_seats;
#[path = "tests/headless.rs"]
mod headless;
#[path = "tests/homeland_report.rs"]
mod homeland_report;
#[path = "tests/real_package.rs"]
mod real_package;
#[path = "tests/route_quality.rs"]
mod route_quality;
#[path = "tests/seats.rs"]
mod seats;

#[test]
fn explicit_benchmark_starts_remain_local_and_never_fall_back_to_mainland() {
    let (package, pages) = flat::package(flat::FlatMap {
        tiles_per_side: 300,
        seed: 3,
    })
    .unwrap();
    let mut world = GameWorld::from_prepared_map(package, pages, vec![], vec![], vec![]).unwrap();
    let starts = [TileCoord::new(60, 60), TileCoord::new(200, 200)];
    let units = super::seats::place_explicit(
        &mut world,
        2,
        &starts,
        &AtomicUsize::new(0),
        &|| false,
        &mut super::seats::default_rules,
    )
    .unwrap();
    assert_eq!(units.len(), 2);
    for (i, at) in starts.iter().enumerate() {
        assert!(world.buildings().any(|b| {
            b.player == PlayerId(i as u16)
                && b.kind == aoe_simulation::BuildingKind::TownCenter
                && (b.footprint.min.x - at.x)
                    .abs()
                    .max((b.footprint.min.y - at.y).abs())
                    <= 32
        }));
    }
}

#[test]
fn explicit_benchmark_starts_reject_count_bounds_and_overlap() {
    let (package, pages) = flat::package(flat::FlatMap {
        tiles_per_side: 300,
        seed: 3,
    })
    .unwrap();
    for starts in [
        vec![],
        vec![TileCoord::new(-1, 50), TileCoord::new(200, 200)],
        vec![TileCoord::new(60, 60), TileCoord::new(61, 61)],
    ] {
        let mut world =
            GameWorld::from_prepared_map(package.clone(), pages.clone(), vec![], vec![], vec![])
                .unwrap();
        assert!(
            super::seats::place_explicit(
                &mut world,
                2,
                &starts,
                &AtomicUsize::new(0),
                &|| false,
                &mut super::seats::default_rules
            )
            .is_err()
        );
    }
}
