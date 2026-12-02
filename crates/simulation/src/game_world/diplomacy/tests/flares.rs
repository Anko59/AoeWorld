use super::*;

#[test]
fn allied_flare_is_private_expires_and_does_not_follow_new_alliances() {
    let mut world = world();
    let third = PlayerId(2);
    world
        .insert_building(
            third,
            BuildingKind::TownCenter,
            TileRect::from_xywh(100, 30, 4, 4),
            true,
        )
        .unwrap();
    world
        .set_diplomatic_stance(FIRST, SECOND, DiplomaticStance::Ally)
        .unwrap();
    let tile = TileCoord::new(100, 105);
    assert!(
        world
            .signal_allies(FIRST, TileCoord::new(256, 105))
            .is_err()
    );
    assert!(world.signal_allies(PlayerId(3), tile).is_err());
    world.signal_allies(FIRST, tile).unwrap();
    assert_eq!(world.diplomacy_flares_sent(), 1);
    for viewer in [FIRST, SECOND] {
        let [(player, point, expiry)] = world.allied_flares(viewer).collect::<Vec<_>>()[..] else {
            panic!("expected exactly one flare");
        };
        assert_eq!((player, point), (FIRST, tile));
        assert_eq!(
            expiry,
            world.tick().0 + 3 * u64::from(world.config().tick_hz)
        );
    }
    assert_eq!(world.allied_flares(third).count(), 0);

    world
        .set_diplomatic_stance(FIRST, third, DiplomaticStance::Ally)
        .unwrap();
    assert_eq!(world.allied_flares(third).count(), 0);
    world
        .set_diplomatic_stance(FIRST, SECOND, DiplomaticStance::Neutral)
        .unwrap();
    assert_eq!(world.allied_flares(SECOND).count(), 0);

    for _ in 1..3 * world.config().tick_hz {
        world.advance();
    }
    assert_eq!(world.allied_flares(FIRST).count(), 1);
    world.advance();
    assert_eq!(world.allied_flares(FIRST).count(), 0);
}

#[test]
fn a_saved_flare_keeps_its_original_audience_and_remaining_game_time() {
    let mut world = world();
    world.set_tick_hz(10);
    let late_ally = PlayerId(2);
    world
        .insert_building(
            late_ally,
            BuildingKind::TownCenter,
            TileRect::from_xywh(100, 30, 4, 4),
            true,
        )
        .unwrap();
    world
        .set_diplomatic_stance(FIRST, SECOND, DiplomaticStance::Ally)
        .unwrap();
    let tile = TileCoord::new(105, 105);
    world.signal_allies(FIRST, tile).unwrap();
    for _ in 0..10 {
        world.advance();
    }
    world
        .set_diplomatic_stance(FIRST, late_ally, DiplomaticStance::Ally)
        .unwrap();
    let saved = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(world.config()).unwrap();
    restored.set_tick_hz(20);
    restored
        .restore_snapshot(&saved, [0; 32], &|| false)
        .unwrap();
    let expires_at = restored.tick().0 + 40;
    for viewer in [FIRST, SECOND] {
        assert_eq!(
            restored.allied_flares(viewer).collect::<Vec<_>>(),
            [(FIRST, tile, expires_at)]
        );
    }
    assert_eq!(restored.allied_flares(late_ally).count(), 0);
    for _ in 0..39 {
        restored.advance();
    }
    assert_eq!(restored.allied_flares(SECOND).count(), 1);
    restored.advance();
    assert_eq!(restored.allied_flares(SECOND).count(), 0);
}
