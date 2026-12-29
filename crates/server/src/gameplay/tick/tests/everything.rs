//! One person sees the whole live world; no other seat learns of it (#2433),
//! and the game goes on as if the person's own units saw what the camera
//! shows (#2529).
use super::scenario::start_with;
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};
use aoe_protocol::{GameplayServerMessage as M, MAX_ECONOMY_BUILDINGS};
use aoe_simulation::{BuildingKind, GameWorld, LateGameSeat, WorldLimits};
use std::collections::BTreeSet;

/// The simulation learns of the switch at once, also while the camera stands
/// still: it decides whether the place is played in full detail (#2529).
#[tokio::test]
async fn the_simulation_is_told_whether_the_camera_sees_through_the_fog() {
    use aoe_simulation::HumanView;
    let fixture = start_with(false).await;
    let id = fixture.ids[0];
    let enemy = fixture.placed[1];
    let region = TileRect::from_xywh(enemy.x - 20, enemy.y - 20, 40, 40);
    fixture.service.subscribe(id, 2, region, true).await;
    for (everything, player) in [
        (false, PlayerId(0)),
        (true, HumanView::SEES_ALL),
        (false, PlayerId(0)),
    ] {
        fixture.service.set_sight(id, everything).await;
        fixture.service.tick().await;
        let world = fixture.service.world.read().await;
        let mut views = world.human_views().iter();
        assert!(
            views.any(|view| view.player == player && view.region == region),
            "everything {everything}: {:?}",
            world.human_views()
        );
    }
}

#[tokio::test]
async fn a_paused_match_still_sends_every_building_of_the_whole_map() {
    let mut world = GameWorld::new(WorldConfig::new(1024, 1024, Seed(7)).unwrap()).unwrap();
    world.set_limits(WorldLimits::for_match(100));
    let count = MAX_ECONOMY_BUILDINGS + 100;
    let town = LateGameSeat {
        buildings: vec![(BuildingKind::House, count as u32)],
        radius: 480,
        ..LateGameSeat::default()
    };
    let enemy = world
        .seed_late_game(PlayerId(1), TileCoord::new(512, 512), &town)
        .unwrap();
    assert!(enemy.buildings > MAX_ECONOMY_BUILDINGS as u64);
    let at = WorldPosition::from_tile_center(TileCoord::new(2, 2)).unwrap();
    let primary = world.spawn_unit(PlayerId(0), at).unwrap();
    let service = crate::GameplayService::from_scale_world(world, primary);
    let (sender, mut receiver) = tokio::sync::mpsc::channel(64);
    let (id, _) = service.register(None, sender).await;
    let region = TileRect::from_xywh(256, 256, 512, 512);
    service.tick().await;
    service.set_paused(true);
    service.set_sight(id, true).await;
    service.subscribe(id, 1, region, false).await;
    let tick = service.world.read().await.tick();
    let mut held = BTreeSet::<EntityId>::new();
    for _ in 0..4 {
        service.settle_paused().await;
        tokio::task::yield_now().await;
        while let Ok(message) = receiver.try_recv() {
            match message {
                M::Snapshot { buildings, .. } => held.extend(buildings.iter().map(|b| b.id)),
                M::Tick {
                    changed_buildings, ..
                } => {
                    held.extend(changed_buildings.iter().map(|b| b.id));
                }
                _ => {}
            }
        }
    }
    assert_eq!(held.len() as u64, enemy.buildings, "a house is missing");
    assert_eq!(
        service.world.read().await.tick(),
        tick,
        "the match stayed paused"
    );
    // Nothing is left to send, so a paused match is quiet.
    service.settle_paused().await;
    assert!(receiver.try_recv().is_err());
}
