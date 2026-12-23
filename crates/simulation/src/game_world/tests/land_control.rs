use super::*;

#[test]
fn held_land_is_a_clipped_union_with_stable_contention_and_no_fog_leak() {
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    world
        .place_town_center(PlayerId(0), TileCoord::new(30, 30))
        .unwrap();
    world
        .place_town_center(PlayerId(1), TileCoord::new(40, 30))
        .unwrap();
    let first = world.land_control(PlayerId(0));
    assert!(first.tiles > 16);
    assert!(first.share_ppm > 0);
    assert!(first.shapes.iter().all(|s| (s.x0..s.x1).all(|x| {
        world.visibility(PlayerId(0), TileCoord::new(x, s.y)) != TileVisibility::Unexplored
    })));
    assert!(first.shapes.iter().any(|s| s.player == PlayerId(0)));
    assert_eq!(world.land_control_rebuilds(), 1);
    assert_eq!(world.land_control(PlayerId(0)), first);
    world.set_fog_disabled(true);
    let all = world.land_control(PlayerId(0));
    assert!(all.shapes.iter().any(|s| s.player == PlayerId(1)));
    let area: u64 = all
        .shapes
        .iter()
        .filter(|s| s.player == PlayerId(0))
        .map(|s| (s.x1 - s.x0) as u64)
        .sum();
    assert_eq!(area, all.tiles);
    let reports = [1, 4].map(|workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
                w.place_town_center(PlayerId(0), TileCoord::new(30, 30))
                    .unwrap();
                w.place_town_center(PlayerId(1), TileCoord::new(40, 30))
                    .unwrap();
                assert_eq!(w.movement_worker_count(), workers);
                for i in 0..512 {
                    let at = TileCoord::new(10 + i % 16, 10 + i / 16);
                    let id = w
                        .spawn_unit(
                            PlayerId((i % 2) as u16),
                            WorldPosition::from_tile_center(at).unwrap(),
                        )
                        .unwrap();
                    w.issue_move(
                        id,
                        WorldPosition::from_tile_center(TileCoord::new(at.x + 3, at.y + 2))
                            .unwrap(),
                    )
                    .unwrap();
                }
                for _ in 0..20 {
                    w.advance();
                }
                (
                    w.canonical_hash(),
                    w.land_control(PlayerId(0)),
                    w.land_control(PlayerId(1)),
                )
            })
    });
    assert_eq!(reports[0], reports[1]);
}

#[test]
fn destroyed_claims_expire_at_the_next_second_without_scanning_units() {
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    let tc = world
        .place_town_center(PlayerId(0), TileCoord::new(30, 30))
        .unwrap();
    let old = world.land_control(PlayerId(0));
    assert!(old.tiles > 0);
    // Let destruction retire the source in the spatial index as it does in play.
    world.remove_building(tc);
    assert!(world.building(tc).is_none());
    world.tick = aoe_core::Tick(19);
    assert_eq!(world.land_control(PlayerId(0)), old);
    world.tick = aoe_core::Tick(20);
    assert_eq!(world.land_control(PlayerId(0)).tiles, 0);
    assert_eq!(world.land_control_rebuilds(), 2);
}

#[test]
fn reading_the_land_panel_does_not_hide_a_loss_at_the_statistics_boundary() {
    let player = PlayerId(0);
    for watching in [false, true] {
        let mut config = WorldConfig::new(128, 128, Seed(7)).unwrap();
        config.tick_hz = 20;
        let mut world = GameWorld::new(config).unwrap();
        let at = TileCoord::new(30, 30);
        world
            .spawn_unit(
                player,
                WorldPosition::from_tile_center(TileCoord::new(8, 8)).unwrap(),
            )
            .unwrap();
        let tc = world.place_town_center(player, at).unwrap();
        world.start_match_statistics(None);
        world.tick = aoe_core::Tick(81);
        if watching {
            assert!(world.held_land(player).0 > 0);
        }
        world.tick = aoe_core::Tick(99);
        world.remove_building(tc);
        world.tick = aoe_core::Tick(100);
        let sample = world.take_match_statistics();
        let realm = sample.realms.iter().find(|r| r.player == player).unwrap();
        assert_eq!((realm.tiles, realm.share_ppm), (0, 0));
    }
}

#[test]
fn hidden_enemy_construction_destruction_and_domains_do_not_change_remembered_land() {
    let mut w = world();
    let at = WorldPosition::from_tile_center(TileCoord::new(64, 64)).unwrap();
    let scout = w.spawn_unit(PlayerId(0), at).unwrap();
    let enemy = w
        .place_town_center(PlayerId(1), TileCoord::new(65, 65))
        .unwrap();
    w.advance();
    w.remove_unit(scout);
    w.advance();
    let before = w.land_control(PlayerId(0)).shapes.clone();
    assert!(before.iter().any(|s| s.player == PlayerId(1)));
    w.remove_building(enemy);
    let tc = w
        .place_town_center(PlayerId(1), TileCoord::new(80, 65))
        .unwrap();
    let steward = w
        .spawn_kind(
            PlayerId(1),
            UnitKind::Steward,
            WorldPosition::from_tile_center(TileCoord::new(79, 65)).unwrap(),
        )
        .unwrap();
    w.issue_garrison(PlayerId(1), steward, tc).unwrap();
    for _ in 0..40 {
        w.advance();
    }
    assert_eq!(w.land_control(PlayerId(0)).shapes, before);
    w.spawn_unit(PlayerId(0), at).unwrap();
    for _ in 0..20 {
        w.advance();
    }
    assert_ne!(w.land_control(PlayerId(0)).shapes, before);
}

#[test]
fn a_seated_steward_adds_no_land_beyond_what_buildings_hold() {
    let mut w = world();
    // The Steward explores on his way in, which alone shows more of the land.
    w.set_fog_disabled(true);
    let tc = w
        .place_town_center(PlayerId(0), TileCoord::new(64, 64))
        .unwrap();
    w.advance();
    let before = w.land_control(PlayerId(0));
    let gate = WorldPosition::from_tile_center(TileCoord::new(62, 64)).unwrap();
    let steward = w.spawn_kind(PlayerId(0), UnitKind::Steward, gate).unwrap();
    w.issue_garrison(PlayerId(0), steward, tc).unwrap();
    for _ in 0..40 {
        w.advance();
    }
    let seats = &w.building(tc).unwrap().garrison;
    assert!(seats.iter().any(|seat| seat.unit.id == steward));
    assert_eq!(w.land_control(PlayerId(0)), before);
}
