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
async fn an_order_to_raze_shows_only_to_the_realm_that_gave_it() {
    use crate::gameplay::economy::mark_razing;
    let world = aoe_simulation::GameWorld::new(
        aoe_core::WorldConfig::new(64, 64, aoe_core::Seed(1)).unwrap(),
    )
    .unwrap();
    let mut world = world;
    world
        .place_town_center(PlayerId(0), aoe_core::TileCoord::new(20, 20))
        .unwrap();
    let mut town = world.buildings().next().unwrap().into_owned();
    town.seat.razers = vec![PlayerId(1)];
    assert!(!wire_building_state(&town, None).flags.razing());
    assert!(!wire_building_state(&town, Some(PlayerId(2))).flags.razing());
    assert!(wire_building_state(&town, Some(PlayerId(1))).flags.razing());
    let shared = wire_building_state(&town, None);
    assert!(
        !mark_razing(shared.clone(), &town, PlayerId(2))
            .flags
            .razing()
    );
    assert!(mark_razing(shared, &town, PlayerId(1)).flags.razing());
}

#[test]
fn a_full_view_marks_a_raze_in_place_and_only_for_its_realm() {
    let mut world = aoe_simulation::GameWorld::new(
        aoe_core::WorldConfig::new(64, 64, aoe_core::Seed(1)).unwrap(),
    )
    .unwrap();
    let town = world
        .place_town_center(PlayerId(0), aoe_core::TileCoord::new(20, 20))
        .unwrap();
    world
        .place_town_center(PlayerId(1), aoe_core::TileCoord::new(40, 40))
        .unwrap();
    world.set_fog_disabled(true);
    world.issue_raze(PlayerId(1), town, true).unwrap();
    let public = Arc::new(
        world
            .buildings()
            .map(|b| (b.id, wire_building_state(&b, None)))
            .collect::<BuildingMap>(),
    );
    let own = super::super::viewers::with_own_razes(&world, &public, PlayerId(1));
    assert_eq!(own.len(), public.len());
    assert!(own[&town].flags.razing());
    assert!(!public[&town].flags.razing());
    let other = super::super::viewers::with_own_razes(&world, &public, PlayerId(0));
    assert!(Arc::ptr_eq(&other, &public));
}
