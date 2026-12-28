use super::*;
use crate::gameplay::economy::wire_building_state;

pub(super) async fn capture_buildings(service: &crate::GameplayService, id: u64) -> Built {
    let mut world = service.world.write().await;
    let changes = Changed {
        known: world.take_remembered_building_changes(),
        all: world.take_all_building_changes(),
    };
    let sessions = service.sessions.lock().await;
    let session = &sessions[&id];
    let views = [View {
        session_id: id,
        subscription: session.subscription.unwrap(),
        vision: session.vision_revision,
        met_count: 0,
        fog_disabled: session.resident_fog.as_ref().map(|fog| fog.disabled),
        everything: session.everything,
        viewer: session.viewer,
        primary: session.primary_unit_id,
        ai: session.ai,
        watch_towns: session.rust_ai,
        rebuild: session.rebuild_buildings,
    }];
    build(&world, &service.slots, &views, &changes, (None, 1)).unwrap()
}

#[tokio::test]
async fn a_new_camera_snapshot_covers_obsolete_building_deliveries() {
    use aoe_protocol::GameplayServerMessage as M;
    for later_ticks in [0, 1] {
        let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
        world
            .place_town_center(PlayerId(0), TileCoord::new(20, 20))
            .unwrap();
        let primary = world
            .spawn_unit(
                PlayerId(0),
                WorldPosition::from_tile_center(TileCoord::new(24, 24)).unwrap(),
            )
            .unwrap();
        let service = crate::GameplayService::from_scale_world(world, primary);
        let (sender, mut receiver) = tokio::sync::mpsc::channel(64);
        let (id, _) = service.register(None, sender).await;
        let region = TileRect::from_xywh(0, 0, 96, 96);
        service.subscribe(id, 1, region, true).await;
        while receiver.try_recv().is_ok() {}
        let added = {
            let mut world = service.world.write().await;
            let added = world
                .place_town_center(PlayerId(0), TileCoord::new(60, 60))
                .unwrap();
            world.advance();
            added
        };
        let built = capture_buildings(&service, id).await;
        for _ in 0..later_ticks {
            service.world.write().await.advance();
        }
        service
            .subscribe(id, 2, TileRect::from_xywh(8, 8, 96, 96), true)
            .await;
        let mut snapshot = None;
        while let Ok(message) = receiver.try_recv() {
            if let M::Snapshot {
                revision: 2,
                tick,
                buildings,
                ..
            } = message
            {
                assert!(buildings.iter().any(|building| building.id == added));
                snapshot = Some(tick);
            }
        }
        assert_eq!(snapshot.unwrap().0, built.tick.0 + later_ticks);
        let mut sessions = service.sessions.lock().await;
        let baseline = sessions[&id].resident_buildings.clone();
        assert!(!sessions[&id].rebuild_buildings);
        assert!(
            crate::gameplay::deliver::deliver(&mut sessions, &built, BTreeMap::new()).is_empty()
        );
        assert_eq!(sessions[&id].resident_buildings, baseline);
        assert!(
            !sessions[&id].rebuild_buildings,
            "the newer snapshot already covers the skipped building changes ({later_ticks} ticks later)"
        );
        assert!(
            receiver.is_empty(),
            "obsolete revision must not reach the client"
        );
    }
}

#[tokio::test]
async fn owned_buildings_stream_past_one_message_and_reconnect_without_oversized_frames() {
    use aoe_protocol::{GameplayServerMessage as M, MAX_ECONOMY_BUILDINGS, encode_gameplay_server};
    use aoe_simulation::{BuildingKind, LateGameSeat, WorldLimits};
    let mut world = GameWorld::new(WorldConfig::new(1024, 1024, Seed(0)).unwrap()).unwrap();
    let largest = WorldLimits::for_match(crate::MAX_MATCH_SLOTS);
    assert!(largest.buildings <= aoe_protocol::MAX_RETAINED_BUILDINGS);
    assert!(largest.animals <= aoe_protocol::MAX_ANIMALS);
    assert!(largest.buildings as u64 * 16 <= aoe_map::MAX_OBSTACLE_TILES);
    assert!(largest.players * 33 <= aoe_map::MAX_STARTING_NODES);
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
            let obsolete = if revision == 2 {
                Some(capture_buildings(&service, id).await)
            } else {
                None
            };
            service.subscribe(id, revision, region, true).await;
            if let Some(obsolete) = obsolete {
                let mut sessions = service.sessions.lock().await;
                assert!(
                    sessions[&id].rebuild_buildings,
                    "snapshot omitted the final building"
                );
                crate::gameplay::deliver::deliver(&mut sessions, &obsolete, BTreeMap::new());
                assert!(
                    sessions[&id].rebuild_buildings,
                    "an obsolete delivery must not erase overflow recovery"
                );
            }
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

#[test]
fn public_buildings_match_camera_scans_across_bucket_edges_and_keep_plans_private() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world
        .place_town_center(PlayerId(0), TileCoord::new(64, 64))
        .unwrap();
    world.set_fog_disabled(true);
    let mut views = benchmark::views(2);
    let mut seats = BTreeMap::new();
    let region = TileRect::from_xywh(32, 32, 8, 8);
    for view in &mut views {
        view.subscription.region = region;
        view.ai = true;
        view.watch_towns = true;
        seats.insert(
            view.session_id,
            observation::Seat {
                region,
                resources: None,
                resident: Default::default(),
            },
        );
    }
    let mut built = build(&world, &[], &views, &Changed::default(), (None, 1)).unwrap();
    let template = wire_building_state(&world.buildings().next().unwrap(), None);
    let building = |id, owner, x, y| {
        let mut b = template.clone();
        b.player = PlayerId(owner);
        b.id = EntityId(id);
        b.footprint = TileRect::from_xywh(x, y, 4, 4);
        (b.id, b)
    };
    let public = Arc::new(BuildingMap::from([
        building(1, 0, 120, 120), // owned, off screen
        building(3, 1, 29, 29),   // one tile inside from a different bucket
        building(4, 2, 28, 30),   // edge contact only
        building(5, 2, 40, 40),   // excluded upper corner
        building(6, 1, 34, 35),   // owned and visible
        building(7, 2, 32, 32),
        building(8, 2, 100, 100),
    ]));
    let private = BuildingMap::from([building(2, 0, 33, 33)]);
    for (sight, viewer) in &mut built.viewers {
        let plans = if sight.player == PlayerId(0) {
            private.clone()
        } else {
            BuildingMap::new()
        };
        viewer.buildings = Buildings::Full(public.clone(), plans);
    }
    let taken = observation::take_observations(&world, &[], &mut built, &seats);
    assert_eq!(taken.len(), 2);
    for seat in taken {
        let ids = seat
            .observation
            .buildings
            .iter()
            .map(|b| b.id.0)
            .collect::<Vec<_>>();
        assert_eq!(
            ids,
            if seat.session == 0 {
                vec![1, 2, 3, 6, 7]
            } else {
                vec![3, 6, 7]
            }
        );
    }
}

#[tokio::test]
async fn minimap_populates_on_paused_join_and_reconnect() {
    use aoe_protocol::GameplayServerMessage as M;
    let service = crate::GameplayService::new(Seed(7));
    service
        .paused
        .store(true, std::sync::atomic::Ordering::Release);
    for _ in 0..2 {
        let (sender, mut rx) = tokio::sync::mpsc::channel(64);
        let (id, _) = service.register(None, sender).await;
        service
            .subscribe(id, 1, TileRect::from_xywh(0, 0, 96, 96), true)
            .await;
        let mut initial = std::iter::from_fn(|| rx.try_recv().ok());
        assert!(matches!(
            initial.find(|m| matches!(m, M::Diplomacy(_) | M::Minimap { .. })),
            Some(M::Diplomacy(_))
        ));
        assert!(initial.any(|message| {
            matches!(message, M::Minimap { units, buildings, .. } if !units.is_empty() && !buildings.is_empty())
        }));
        service.disconnect(id).await;
    }
}

/// Player zero's first periodic report is offset from the holdings update.
pub(super) fn first_map_turn(world: &mut GameWorld) {
    for tick in 0..7 {
        assert_eq!(world.tick().0, tick);
        assert!(!crate::gameplay::minimap::map_due(
            world.tick(),
            PlayerId(0)
        ));
        world.advance();
    }
    assert!(crate::gameplay::minimap::map_due(world.tick(), PlayerId(0)));
}

#[tokio::test]
async fn minimap_survives_a_superseded_camera_revision() {
    let service = crate::GameplayService::new(Seed(7));
    first_map_turn(&mut *service.world.write().await);
    let (sender, mut rx) = tokio::sync::mpsc::channel(64);
    let (id, _) = service.register(None, sender).await;
    service
        .subscribe(id, 1, TileRect::from_xywh(0, 0, 96, 96), true)
        .await;
    for _ in 0..20 {
        service.world.write().await.advance();
    }
    let built = capture_buildings(&service, id).await;
    let expected = built.viewers[&sight(0)].minimap.clone().unwrap();
    service
        .subscribe(id, 2, TileRect::from_xywh(8, 8, 96, 96), true)
        .await;
    while rx.try_recv().is_ok() {}
    let mut sessions = service.sessions.lock().await;
    crate::gameplay::deliver::deliver(&mut sessions, &built, BTreeMap::new());
    assert_eq!(rx.try_recv().unwrap(), expected);
    assert!(rx.is_empty());
}

#[tokio::test]
async fn returning_to_fog_discards_both_pending_and_in_flight_whole_maps() {
    let service = crate::GameplayService::new(Seed(7));
    first_map_turn(&mut *service.world.write().await);
    let (sender, mut rx) = tokio::sync::mpsc::channel(64);
    let (id, _) = service.register(None, sender.clone()).await;
    service.set_sight(id, true).await;
    service
        .subscribe(id, 1, TileRect::from_xywh(0, 0, 96, 96), true)
        .await;
    while rx.try_recv().is_ok() {}
    let full = sender.try_reserve_many(64).unwrap();
    let built = capture_buildings(&service, id).await;
    {
        let mut sessions = service.sessions.lock().await;
        crate::gameplay::deliver::deliver(&mut sessions, &built, BTreeMap::new());
        assert!(sessions[&id].pending_minimap.is_some());
    }
    drop(full);
    let in_flight = capture_buildings(&service, id).await;
    assert!(in_flight.sessions[0].sight.all);
    service.set_sight(id, false).await;
    let mut sessions = service.sessions.lock().await;
    assert!(sessions[&id].pending_minimap.is_none());
    crate::gameplay::deliver::deliver(&mut sessions, &in_flight, BTreeMap::new());
    assert!(rx.is_empty());
    assert!(sessions[&id].pending_minimap.is_none());
    assert!(sessions[&id].rebuild_buildings);
}

#[tokio::test]
async fn minimap_survives_pending_snapshot_with_queue_space() {
    let service = crate::GameplayService::new(Seed(7));
    first_map_turn(&mut *service.world.write().await);
    let (sender, mut rx) = tokio::sync::mpsc::channel(1);
    let (id, _) = service.register(None, sender).await;
    service
        .subscribe(id, 1, TileRect::from_xywh(0, 0, 96, 96), true)
        .await;
    // The current-thread worker cannot drain the remaining frames until we yield.
    let built = capture_buildings(&service, id).await;
    let mut sessions = service.sessions.lock().await;
    assert!(
        sessions[&id]
            .subscription_delivery
            .as_ref()
            .unwrap()
            .pending()
    );
    rx.try_recv().unwrap();
    crate::gameplay::deliver::deliver(&mut sessions, &built, BTreeMap::new());
    assert_eq!(
        rx.try_recv().unwrap(),
        built.viewers[&sight(0)].minimap.clone().unwrap()
    );
}

#[tokio::test]
async fn minimap_retries_after_full_queue_on_next_tick() {
    use aoe_protocol::GameplayServerMessage as M;
    let service = crate::GameplayService::new(Seed(7));
    first_map_turn(&mut *service.world.write().await);
    let (sender, mut rx) = tokio::sync::mpsc::channel(64);
    let (id, _) = service.register(None, sender.clone()).await;
    service
        .subscribe(id, 1, TileRect::from_xywh(0, 0, 96, 96), true)
        .await;
    while rx.try_recv().is_ok() {}
    let mut reserved = Some(sender.try_reserve_many(64).unwrap());
    for tick in 0..3 {
        let built = capture_buildings(&service, id).await;
        assert_eq!(built.viewers[&sight(0)].minimap.is_some(), tick == 0);
        {
            let mut sessions = service.sessions.lock().await;
            crate::gameplay::deliver::deliver(&mut sessions, &built, BTreeMap::new());
        }
        let reports = std::iter::from_fn(|| rx.try_recv().ok())
            .filter(|m| matches!(m, M::Minimap { .. }))
            .count();
        assert_eq!(reports, usize::from(tick == 1));
        if tick == 0 {
            drop(reserved.take());
        }
        service.world.write().await.advance();
    }
}

#[tokio::test]
async fn a_full_queue_on_the_map_turn_keeps_the_report_for_the_next_tick() {
    use aoe_protocol::GameplayServerMessage as M;
    let service = crate::GameplayService::new(Seed(7));
    let (sender, mut rx) = tokio::sync::mpsc::channel(64);
    let (id, _) = service.register(None, sender.clone()).await;
    service
        .subscribe(id, 1, TileRect::from_xywh(0, 0, 96, 96), true)
        .await;
    while rx.try_recv().is_ok() {}
    for _ in 0..6 {
        service.tick().await;
        while let Ok(message) = rx.try_recv() {
            assert!(!matches!(message, M::Minimap { .. }));
        }
    }

    let full = sender.try_reserve_many(64).unwrap();
    service.tick().await;
    let expected = {
        let world = service.world.read().await;
        assert_eq!(world.tick().0, 7);
        crate::gameplay::minimap::overview(&world, PlayerId(0))
    };
    assert_eq!(
        service.sessions.lock().await[&id].pending_minimap.as_ref(),
        Some(&expected)
    );
    drop(full);
    service.tick().await;
    let maps: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok())
        .filter(|m| matches!(m, M::Minimap { .. }))
        .collect();
    assert_eq!(maps, [expected]);
    assert!(service.sessions.lock().await[&id].pending_minimap.is_none());
}

#[tokio::test]
async fn a_lost_building_out_of_the_camera_leaves_the_whole_map_view() {
    use aoe_protocol::GameplayServerMessage as M;
    let service = crate::GameplayService::new(Seed(7));
    let (sender, mut rx) = tokio::sync::mpsc::channel(64);
    let (id, _) = service.register(None, sender).await;
    service.set_sight(id, true).await;
    let region = TileRect::from_xywh(0, 0, 32, 32);
    service.subscribe(id, 1, region, true).await;
    service.tick().await;
    while rx.try_recv().is_ok() {}
    let mut built = capture_buildings(&service, id).await;
    let mut sessions = service.sessions.lock().await;
    let session = sessions.get_mut(&id).unwrap();
    let mut lost = session.resident_buildings.values().next().unwrap().clone();
    lost.id = EntityId(u32::MAX);
    lost.footprint = TileRect::from_xywh(200, 200, 4, 4);
    session.resident_buildings.insert(lost.id, lost.clone());
    lost.player = PlayerId(9);
    let lost_id = lost.id;
    for viewer in built.viewers.values_mut() {
        viewer.buildings = Buildings::Changes(vec![(lost_id, Some(lost.clone()))]);
    }
    crate::gameplay::deliver::deliver(&mut sessions, &built, BTreeMap::new());
    assert!(!sessions[&id].resident_buildings.contains_key(&lost_id));
    let told = std::iter::from_fn(|| rx.try_recv().ok()).any(|message| {
        matches!(message, M::Tick { building_removals, .. } if building_removals.contains(&lost_id))
    });
    assert!(told, "the player is told that it is gone");
}
