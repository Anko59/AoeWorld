//! Fog reveals enemies without changing the session's economy/ownership lens.
use super::*;
use crate::gameplay::GameplayService;
use aoe_protocol::GameplayServerMessage as M;

async fn fixture(
    disabled: bool,
) -> (
    GameplayService,
    u64,
    tokio::sync::mpsc::Receiver<M>,
    EntityId,
    EntityId,
) {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let enemy_building = world
        .place_town_center(PlayerId(0), TileCoord::new(80, 80))
        .unwrap();
    world
        .place_town_center(PlayerId(1), TileCoord::new(20, 20))
        .unwrap();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let primary = world.spawn_unit(PlayerId(1), at(16, 16)).unwrap();
    let enemy = world.spawn_unit(PlayerId(0), at(88, 88)).unwrap();
    world.set_fog_disabled(disabled);
    let service = GameplayService::from_scale_world(world, primary);
    let (sender, receiver) = tokio::sync::mpsc::channel(64);
    let (id, _) = service.register(None, sender).await;
    (service, id, receiver, enemy, enemy_building)
}

#[tokio::test]
async fn fog_off_snapshot_keeps_only_the_viewers_economy_while_revealing_enemies() {
    let (service, id, mut receiver, enemy, enemy_building) = fixture(true).await;
    service
        .subscribe(id, 1, TileRect::from_xywh(0, 0, 128, 128), true)
        .await;
    let mut snapshot = false;
    while let Ok(message) = receiver.try_recv() {
        if let M::Snapshot {
            players,
            units,
            buildings,
            ..
        } = message
        {
            assert!(units.iter().any(|u| u.id == enemy));
            assert!(buildings.iter().any(|b| b.id == enemy_building));
            assert_eq!(
                players.iter().map(|p| p.player).collect::<Vec<_>>(),
                [PlayerId(1)],
                "the HUD/selection fallback must identify the authenticated viewer"
            );
            snapshot = true;
        }
    }
    assert!(snapshot);
}

#[tokio::test]
async fn seeing_everything_never_inserts_foreign_economies_into_tick_baselines() {
    let (service, id, mut receiver, enemy, enemy_building) = fixture(false).await;
    service
        .subscribe(id, 1, TileRect::from_xywh(0, 0, 128, 128), true)
        .await;
    while receiver.try_recv().is_ok() {}
    service.see_everything(id, true).await;
    let mut revealed_unit = false;
    let mut revealed_building = false;
    for _ in 0..3 {
        service.tick().await;
        while let Ok(message) = receiver.try_recv() {
            // The changed sight comes as a whole view, and ticks correct it.
            let (players, units, buildings) = match message {
                M::Snapshot {
                    players,
                    units,
                    buildings,
                    ..
                } => (players, units, buildings),
                M::Tick {
                    changed_players,
                    changed_units,
                    changed_buildings,
                    ..
                } => (changed_players, changed_units, changed_buildings),
                _ => continue,
            };
            revealed_unit |= units.iter().any(|u| u.id == enemy);
            revealed_building |= buildings.iter().any(|b| b.id == enemy_building);
            assert!(
                players.iter().all(|p| p.player == PlayerId(1)),
                "fog changes visibility, not the economy used to identify our units"
            );
        }
        let sessions = service.sessions.lock().await;
        assert_eq!(
            sessions[&id]
                .resident_players
                .keys()
                .copied()
                .collect::<Vec<_>>(),
            [PlayerId(1)]
        );
    }
    assert!(revealed_unit && revealed_building);
}

#[tokio::test]
async fn a_spectator_switch_drops_fog_built_for_the_previous_player() {
    use crate::gameplay::Access;

    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let mut seat = |n, x| {
        let player = PlayerId(n);
        let at = WorldPosition::from_tile_center(TileCoord::new(x, x)).unwrap();
        (player, world.spawn_unit(player, at).unwrap(), false)
    };
    let seats = [seat(0, 20), seat(1, 80)];
    let service = GameplayService::from_scale_world_slots(world, seats);
    let (sender, mut rx) = tokio::sync::mpsc::channel(64);
    let (id, _) = service
        .register_access(Access::Spectate, sender)
        .await
        .unwrap();
    service.see_everything(id, false).await;
    service
        .subscribe(id, 1, TileRect::from_xywh(0, 0, 128, 128), true)
        .await;
    while rx.try_recv().is_ok() {}
    // Force a refresh even if the previous player has not moved.
    service
        .sessions
        .lock()
        .await
        .get_mut(&id)
        .unwrap()
        .vision_revision = None;
    let built = super::buildings::capture_buildings(&service, id).await;
    assert_eq!(built.sessions[0].viewer, PlayerId(0));
    assert!(built.sessions[0].fog.is_some());

    // The camera revision and fog mode are unchanged. Only the player differs.
    service.watch(id, PlayerId(1)).await;
    let mut sessions = service.sessions.lock().await;
    assert_eq!(sessions[&id].viewer, PlayerId(1));
    crate::gameplay::deliver::deliver(&mut sessions, &built, BTreeMap::new());
    assert!(rx.is_empty());
    assert!(sessions[&id].vision_revision.is_none());
    assert!(sessions[&id].rebuild_buildings);
}
