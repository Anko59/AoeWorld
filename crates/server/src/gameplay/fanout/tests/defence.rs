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
async fn a_computer_player_is_not_told_of_its_own_deserters() {
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let viewer = PlayerId(0);
    world
        .place_town_center(viewer, TileCoord::new(64, 64))
        .unwrap();
    let army: Vec<_> = (0..20)
        .map(|n| {
            let tile = at(72 + n % 5, 70 + n / 5);
            world.spawn_kind(viewer, UnitKind::Militia, tile).unwrap()
        })
        .collect();
    world.provision(viewer, 0);
    let deserter = (0..3_000).find_map(|_| {
        world.advance();
        army.iter().copied().find(|&id| world.is_deserter(id))
    });
    let deserter = deserter.expect("an unfed army loses a soldier");

    let service = GameplayService::from_scale_world(world, army[0]);
    let region = TileRect::from_xywh(52, 52, 36, 36);
    for rust_ai in [false, true] {
        let (session, units) = initial_view(&service, region, rust_ai).await;
        assert!(units.iter().any(|unit| unit.id == army[0]));
        assert_eq!(
            units.iter().any(|unit| unit.id == deserter),
            !rust_ai,
            "rust_ai {rust_ai}"
        );
        service.disconnect(session).await;
    }
}
