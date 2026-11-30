use super::*;

#[tokio::test]
async fn owned_buildings_stream_past_one_message_and_reconnect_without_oversized_frames() {
    use aoe_protocol::{GameplayServerMessage as M, MAX_ECONOMY_BUILDINGS, encode_gameplay_server};
    use aoe_simulation::{BuildingKind, LateGameSeat, WorldLimits};
    let mut world = GameWorld::new(WorldConfig::new(1024, 1024, Seed(0)).unwrap()).unwrap();
    assert!(WorldLimits::for_match(128).buildings <= aoe_protocol::MAX_RETAINED_BUILDINGS);
    world.set_limits(WorldLimits::for_match(100));
    world.set_fog_disabled(true);
    // One seat must own more buildings than fit in a single frame. The bulk
    // scenario setup avoids recounting the seat's housing after each building.
    let count = MAX_ECONOMY_BUILDINGS + 1;
    let seeded = world
        .seed_late_game(
            PlayerId(0),
            TileCoord::new(512, 512),
            &LateGameSeat {
                buildings: vec![(BuildingKind::Barracks, count as u32)],
                radius: 360,
                ..LateGameSeat::default()
            },
        )
        .unwrap();
    assert_eq!(seeded.buildings, count as u64);
    let primary = world
        .spawn_unit(
            PlayerId(0),
            WorldPosition::from_tile_center(TileCoord::new(2, 2)).unwrap(),
        )
        .unwrap();
    let service = crate::GameplayService::from_scale_world(world, primary);
    let region = TileRect::from_xywh(0, 0, 32, 32);
    for _ in 0..2 {
        let (sender, mut rx) = tokio::sync::mpsc::channel(64);
        let (id, _) = service.register(None, sender).await;
        let mut held = BTreeMap::new();
        for revision in 1..=2 {
            service.subscribe(id, revision, region, true).await;
            for _ in 0..4 {
                while let Ok(message) = rx.try_recv() {
                    encode_gameplay_server(&message)
                        .expect("every frame remains within its wire bound");
                    match message {
                        M::Snapshot { buildings, .. } => {
                            held = buildings.into_iter().map(|b| (b.id, b)).collect()
                        }
                        M::Tick {
                            changed_buildings,
                            building_removals,
                            ..
                        } => {
                            for b in changed_buildings {
                                held.insert(b.id, b);
                            }
                            for id in building_removals {
                                held.remove(&id);
                            }
                        }
                        _ => {}
                    }
                }
                service.tick().await;
            }
            assert_eq!(held.len(), MAX_ECONOMY_BUILDINGS + 1);
        }
        service.disconnect(id).await;
    }
}
