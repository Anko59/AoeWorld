use super::*;
use crate::GameWorld;
use aoe_core::{PlayerId, WorldPosition};
use aoe_map::MovementOutcome;

#[test]
fn composed_forest_start_has_bounded_exit_and_replayable_cavalry_route() {
    let generator = flat_temperate_generator();
    let config = crate::movement_speed::cavalry_config(
        WorldConfig::new(512, 512, Seed(600)).expect("config"),
    );
    let start = TileCoord::new(255, 255);
    let mut targets = Vec::new();
    for dy in -1..=1 {
        for dx in -1..=1 {
            let target = generator
                .forest_opening_center_at(TileCoord::new(start.x + dx * 192, start.y + dy * 192))
                .expect("opening");
            if target.x.abs_diff(start.x).max(target.y.abs_diff(start.y)) >= START_EXIT_DISTANCE {
                targets.push(target);
            }
        }
    }
    targets.sort_by_key(|target| {
        (
            target.x.abs_diff(start.x).pow(2) + target.y.abs_diff(start.y).pow(2),
            target.y,
            target.x,
        )
    });
    let mut world = GameWorld::new(config).expect("world");
    world.terrain = Terrain::Map {
        generator,
        overlay: ResourceOverlay::default(),
    };
    assert!(matches!(
        world.terrain.search_start_checked(config, 64, || false),
        Ok(StartSearchResult::Found(_))
    ));
    let mut cache = StartPassabilityCache::new(&world.terrain, config, &|| false);
    assert!(cache.reaches_exit(start).expect("exit certificate"));
    assert!(cache.exit_visits <= START_EXIT_VISITS);
    assert!(cache.exit_chunks.len() <= START_SEARCH_CHUNKS);
    let mut failures = Vec::new();
    let reached = targets.into_iter().find_map(|target| {
        match world.terrain.route_outcome_with_limit(start, target, 4_096) {
            Some(MovementOutcome::Path(path)) => Some((target, path.tiles)),
            outcome => {
                failures.push((target, outcome));
                None
            }
        }
    });
    let (target, route) =
        reached.unwrap_or_else(|| panic!("bounded route to another opening: {failures:?}"));
    for edge in route.windows(2) {
        assert!(world.terrain.crossable(edge[0], edge[1], config));
    }
    let position = WorldPosition::from_tile_center(start).expect("start position");
    let destination = WorldPosition::from_tile_center(target).expect("destination");
    let unit = world.spawn_unit(PlayerId(0), position).expect("cavalry");
    world.issue_move(unit, destination).expect("order");
    let mut replay = GameWorld::new(config).expect("replay");
    replay.terrain = Terrain::Map {
        generator: flat_temperate_generator(),
        overlay: ResourceOverlay::default(),
    };
    let repeated = replay
        .spawn_unit(PlayerId(0), position)
        .expect("replay cavalry");
    replay
        .issue_move(repeated, destination)
        .expect("replay order");
    for _ in 0..4_096 {
        world.advance();
        replay.advance();
        assert_eq!(world.canonical_hash(), replay.canonical_hash());
        if world.unit(unit).expect("unit").position == destination {
            break;
        }
    }
    assert_eq!(world.unit(unit).expect("unit").position, destination);
}
