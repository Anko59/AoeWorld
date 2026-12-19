use aoe_core::{PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};
use aoe_protocol::GameplayServerMessage;
use aoe_simulation::{GameWorld, UnitKind};

use crate::GameplayService;

async fn initial_view(
    service: &GameplayService,
    region: TileRect,
    rust_ai: bool,
) -> (u64, Vec<aoe_protocol::GameplayUnitState>) {
    let (sender, mut receiver) = tokio::sync::mpsc::channel(64);
    let (session, _) = service.register(None, sender).await;
    if rust_ai {
        service
            .mark_rust_ai(session, true, aoe_ai::Config::default().decision_hz)
            .await;
    }
    service.subscribe(session, 1, region, false).await;
    let units = if rust_ai {
        // A Rust seat reads an observation, not a frame.
        assert!(receiver.try_recv().is_err(), "no frame is queued");
        service.observe_seat(session).await.unwrap().units
    } else {
        std::iter::from_fn(|| receiver.try_recv().ok())
            .find_map(|message| match message {
                GameplayServerMessage::Snapshot { units, .. } => Some(units),
                _ => None,
            })
            .expect("client receives an initial view")
    };
    (session, units)
}

#[tokio::test]
async fn client_and_rust_ai_views_only_include_the_revealed_enemy_spy() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(2133)).unwrap()).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let viewer = PlayerId(0);
    let enemy = PlayerId(1);
    let witness = world
        .spawn_kind(viewer, UnitKind::Villager, at(70, 70))
        .unwrap();
    let disguised = world.spawn_kind(enemy, UnitKind::Spy, at(71, 70)).unwrap();
    world
        .spawn_kind(viewer, UnitKind::Scout, at(95, 70))
        .unwrap();
    let revealed = world.spawn_kind(enemy, UnitKind::Spy, at(96, 70)).unwrap();
    for _ in 0..world.config().tick_hz {
        world.advance();
    }
    assert!(world.unit_visible_to(enemy, disguised));
    assert!(!world.spy_revealed(disguised));
    assert!(world.spy_revealed(revealed));
    let service = GameplayService::from_scale_world(world, witness);
    let region = TileRect::from_xywh(64, 64, 40, 40);
    for rust_ai in [false, true] {
        let (session, units) = initial_view(&service, region, rust_ai).await;
        assert!(units.iter().all(|u| u.id != disguised));
        assert!(units.iter().any(|u| u.id == revealed));
        service.disconnect(session).await;
    }
}

#[tokio::test]
async fn rust_ai_observes_visible_contacts_at_home_while_its_camera_is_away() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let viewer = PlayerId(0);
    let enemy = PlayerId(1);
    world
        .place_town_center(viewer, TileCoord::new(64, 64))
        .unwrap();
    world
        .place_town_center(enemy, TileCoord::new(230, 220))
        .unwrap();
    let witness = world
        .spawn_kind(viewer, UnitKind::Villager, at(70, 70))
        .unwrap();
    world
        .spawn_kind(viewer, UnitKind::Villager, at(120, 120))
        .unwrap();
    let raider = world
        .spawn_kind(enemy, UnitKind::Scout, at(71, 70))
        .unwrap();
    let hidden = world
        .spawn_kind(enemy, UnitKind::Scout, at(86, 69))
        .unwrap();
    let distant = world
        .spawn_kind(enemy, UnitKind::Scout, at(121, 120))
        .unwrap();
    world.advance();
    assert!(world.unit_visible_to(viewer, raider));
    assert!(!world.unit_visible_to(viewer, hidden));
    assert!(world.unit_visible_to(viewer, distant));

    let service = GameplayService::from_scale_world(world, witness);
    let region = TileRect::from_xywh(164, 164, 36, 36);
    for rust_ai in [false, true] {
        let (session, units) = initial_view(&service, region, rust_ai).await;
        let snapshot = units;
        assert!(snapshot.iter().any(|unit| unit.id == witness));
        assert!(
            snapshot
                .iter()
                .all(|unit| unit.id != hidden && unit.id != distant)
        );
        assert_eq!(
            snapshot.iter().filter(|unit| unit.id == raider).count(),
            usize::from(rust_ai)
        );
        if !rust_ai {
            service.disconnect(session).await;
            continue;
        }

        let reinforcement = service
            .world
            .write()
            .await
            .spawn_kind(enemy, UnitKind::Militia, at(70, 71))
            .unwrap();
        let mut seen = false;
        for _ in 0..12 {
            service.tick().await;
            seen |= service.ai_seats.take(session).is_some_and(|observation| {
                observation
                    .units
                    .iter()
                    .any(|unit| unit.id == reinforcement)
            });
        }
        assert!(
            seen,
            "the away camera keeps observing newly visible town contacts"
        );
    }
}

#[tokio::test]
async fn a_rust_seat_holds_its_vision_revision_until_fog_is_sent() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let viewer = PlayerId(0);
    world
        .place_town_center(viewer, TileCoord::new(64, 64))
        .unwrap();
    let witness = world
        .spawn_kind(viewer, UnitKind::Villager, at(70, 70))
        .unwrap();
    world.advance();
    let service = GameplayService::from_scale_world(world, witness);
    let (sender, _receiver) = tokio::sync::mpsc::channel(64);
    let (session, _) = service.register(None, sender).await;
    service
        .mark_rust_ai(session, true, aoe_ai::Config::default().decision_hz)
        .await;
    service
        .subscribe(session, 1, TileRect::from_xywh(50, 50, 40, 40), false)
        .await;
    service.observe_seat(session).await.unwrap();
    let mut held = None;
    for _ in 0..30 {
        service.tick().await;
        service.ai_seats.take(session);
        held = service.sessions.lock().await[&session].vision_revision;
        if held.is_some() {
            break;
        }
    }
    assert!(held.is_some(), "the seat was observed once");

    // Vision moves inside the window since fog was last told.
    let scout = service
        .world
        .write()
        .await
        .spawn_kind(viewer, UnitKind::Scout, at(120, 70))
        .unwrap();
    service.tick().await;
    let moved = service.world.read().await.player_vision_revision(viewer);
    assert_ne!(Some(moved), held, "the scout {scout:?} changed vision");
    assert_eq!(
        service.sessions.lock().await[&session].vision_revision,
        held,
        "no fog was sent, so the held revision stays"
    );

    let mut told = false;
    for _ in 0..crate::gameplay::fanout::AI_FOG_TICKS {
        service.tick().await;
        told |= service
            .ai_seats
            .take(session)
            .is_some_and(|observation| observation.fog.is_some());
    }
    assert!(told, "fog arrives once a send is due");
}
