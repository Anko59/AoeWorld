use super::*;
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
