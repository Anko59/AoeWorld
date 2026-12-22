use super::*;
#[test]
fn discs_union_clip_and_resolve_overlaps_without_double_counting() {
    let sources = [
        (PlayerId(1), TileCoord::new(0, 0), 2),
        (PlayerId(0), TileCoord::new(2, 0), 1),
    ];
    let a = raster(&sources, 4, 4);
    let b = raster(&[sources[1], sources[0], sources[0]], 4, 4);
    assert_eq!(a, b);
    let tiles: i32 = a.values().flatten().map(|s| s.x1 - s.x0).sum();
    assert_eq!(tiles, 8);
    assert_eq!(
        a[&0],
        vec![
            HoldingSpan {
                player: PlayerId(1),
                y: 0,
                x0: 0,
                x1: 1
            },
            HoldingSpan {
                player: PlayerId(0),
                y: 0,
                x0: 1,
                x1: 4
            }
        ]
    );
}

#[test]
fn nearest_source_keeps_a_high_id_town_center_inside_a_low_id_domain() {
    let rows = raster(
        &[
            (PlayerId(0), TileCoord::new(50, 50), 100),
            (PlayerId(1), TileCoord::new(90, 50), 12),
        ],
        256,
        256,
    );
    assert_eq!(
        rows[&50]
            .iter()
            .find(|s| s.x0 <= 90 && 90 < s.x1)
            .unwrap()
            .player,
        PlayerId(1)
    );
    assert_eq!(
        rows[&50]
            .iter()
            .find(|s| s.x0 <= 50 && 50 < s.x1)
            .unwrap()
            .player,
        PlayerId(0)
    );
}

/// Places, removes and hands over buildings in a fixed random order, and
/// compares what was repainted with a painting from nothing.
#[test]
fn repainting_the_changes_equals_a_fresh_painting() {
    let config = aoe_core::WorldConfig::new(192, 192, aoe_core::Seed(7)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    for (player, at) in [(0, 30), (1, 60), (2, 90)] {
        world
            .place_town_center(PlayerId(player), TileCoord::new(at, at))
            .unwrap();
    }
    let mut state = 11u64;
    let mut random = |below: u64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (state >> 33) % below
    };
    let kinds = [
        BuildingKind::House,
        BuildingKind::Outpost,
        BuildingKind::WatchTower,
    ];
    let mut placed = Vec::new();
    for second in 1..80 {
        for _ in 0..random(3) {
            let at = TileCoord::new(10 + random(130) as i32, 10 + random(130) as i32);
            let kind = kinds[random(3) as usize];
            let owner = PlayerId(random(3) as u16);
            let [width, height] = world.building_footprint(owner, kind);
            let site = aoe_core::TileRect::from_xywh(at.x, at.y, width, height);
            placed.extend(world.insert_building(owner, kind, site, random(4) > 0));
        }
        if !placed.is_empty() && random(3) == 0 {
            world.remove_building(placed.swap_remove(random(placed.len() as u64) as usize));
        }
        if second == 40 {
            world.transfer_conquered_buildings(PlayerId(2), PlayerId(1));
        }
        world.tick = aoe_core::Tick(second * 20);
        for player in 0..3 {
            world.land_control(PlayerId(player));
        }
        let mut fresh = Cache::default();
        fresh.revise(&world);
        let held = world.economy.land.lock().unwrap();
        assert_eq!(held.rows, fresh.rows, "second {second}");
        for player in 0..3 {
            let total = |cache: &Cache| cache.totals.get(&PlayerId(player)).copied().unwrap_or(0);
            assert_eq!(total(&held), total(&fresh), "second {second}");
        }
        for known in held.known.values() {
            assert_eq!(
                *known.rows,
                raster(&known.sources, 192, 192),
                "second {second}"
            );
        }
    }
    assert!(placed.len() > 20, "the map fills up: {}", placed.len());
}
