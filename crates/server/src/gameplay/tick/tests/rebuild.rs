//! A session whose delivery misses a tick's building changes must still end
//! up with the buildings its viewer knows: nothing may leave it stale.
use super::scenario::{Fixture, start_with, view_region};

/// The scenario with every seat a person's: each session here is a browser, and an AI
/// realm's start-kit Steward (#1976) would change its Town Center on ticks an AI seat is not
/// shown.
async fn start_people() -> Fixture {
    start_with(true).await
}
use crate::gameplay::economy;

use aoe_core::{PlayerId, TileCoord};
use aoe_protocol::GameplayServerMessage;

async fn fill_over_limit_region(fixture: &Fixture, home: TileCoord) {
    let crowd = {
        let mut world = fixture.service.world.write().await;
        let mut crowd = Vec::new();
        let mut n = 0;
        while crowd.len() <= aoe_protocol::MAX_SUBSCRIBED_UNITS {
            // Visitors standing in plain sight of the village.
            let at = TileCoord::new(home.x + 1 + n % 5, home.y + 1 + (n / 5) % 5);
            n += 1;
            let position = aoe_core::WorldPosition::from_tile_center(at).unwrap();
            if let Ok(id) = world.spawn_unit(PlayerId(9), position) {
                crowd.push(id);
            }
            if n > 400_000 {
                break;
            }
        }
        crowd
    };
    assert!(
        crowd.len() > aoe_protocol::MAX_SUBSCRIBED_UNITS,
        "the world refuses a crowd this size: {}",
        crowd.len()
    );
}

#[tokio::test]
async fn rejected_admin_views_never_watch_an_over_limit_region() {
    use crate::gameplay::Access;
    use aoe_protocol::GameplayServerMessage::{Snapshot, SubscriptionRejected};
    let fixture = start_people().await;
    let service = &fixture.service;
    let home = fixture.placed[3];
    fill_over_limit_region(&fixture, home).await;
    let region = view_region(home);
    let (sender, mut told) = tokio::sync::mpsc::channel(512);
    let (id, _) = service
        .register_access(Access::AdminMap, sender)
        .await
        .unwrap();
    let watching = || service.human_views.lock().unwrap().contains_key(&id);
    for revision in [1, 2] {
        if revision == 1 {
            // The first request waits for the tick to release the world.
            let held = service.world.write().await;
            service.subscribe(id, revision, region, true).await;
            drop(held);
        } else {
            // Player zero cannot see the crowd. Its view fits until fog lifts.
            service.subscribe(id, revision, region, true).await;
            let mut messages = std::iter::from_fn(|| told.try_recv().ok());
            assert!(messages.any(|m| matches!(m, Snapshot { .. })));
            while told.try_recv().is_ok() {}
            service.see_everything(id, true).await;
        }
        assert!(!watching());
        service.tick().await;
        let mut messages = std::iter::from_fn(|| told.try_recv().ok());
        assert!(messages.any(|m| matches!(m, SubscriptionRejected { code: 413, .. })));
        assert!(!watching());
        service.see_everything(id, false).await;
        assert!(!watching());
    }
}

#[tokio::test]
async fn a_guarded_subscription_can_exceed_the_limit_while_the_visible_region_fits() {
    use aoe_core::{TileRect, WorldPosition};

    let mut fixture = start_people().await;
    let service = &fixture.service;
    let viewer = fixture.viewers[0];
    let home = fixture.placed[0];
    let camera = TileCoord::new(home.x + 34, home.y);
    let visible = TileRect::from_xywh(camera.x - 5, camera.y - 5, 10, 10);
    let guarded = TileRect::from_xywh(camera.x - 69, camera.y - 69, 138, 138);
    let session = fixture.ids[0];
    let receiver = &mut fixture.receivers[0];
    while receiver.try_recv().is_ok() {}

    let primary = service.sessions.lock().await[&session].primary_unit_id;
    service.world.write().await.set_fog_disabled(true);
    {
        let mut world = service.world.write().await;
        let own = world.units().filter(|unit| unit.player == viewer).count();
        let position = world.unit(primary).unwrap().position;
        assert!(!visible.contains(position.tile_floor()));
        for _ in own..65_000 {
            world.spawn_villager(viewer, position).unwrap();
        }

        // Use actual passable tiles in each rectangle. Existing enemy
        // villagers also count against the viewer's subscription limit.
        let enemies = |world: &aoe_simulation::GameWorld, region| {
            world
                .query(region)
                .0
                .iter()
                .filter(|unit| unit.player != viewer)
                .count()
        };
        let band_count = enemies(&world, guarded) - enemies(&world, visible);
        for (region, inner, missing) in [
            (visible, None, 100 - enemies(&world, visible)),
            (guarded, Some(visible), 500 - band_count),
        ] {
            if missing == 0 {
                continue;
            }
            let position = (region.min.y..region.max.y)
                .flat_map(|y| (region.min.x..region.max.x).map(move |x| TileCoord::new(x, y)))
                .filter(|tile| inner.is_none_or(|inner| !inner.contains(*tile)))
                .filter_map(|tile| WorldPosition::from_tile_center(tile).ok())
                .find(|position| world.spawn_unit(PlayerId(9), *position).is_ok())
                .expect("passable enemy spawn tile");
            for _ in 1..missing {
                world.spawn_unit(PlayerId(9), position).unwrap();
            }
        }
        assert_eq!(
            economy::query_units(&world, guarded, primary, viewer).len(),
            65_600
        );
    }

    service.subscribe(session, 2, guarded, true).await;
    assert_eq!(
        receiver.try_recv().unwrap(),
        GameplayServerMessage::SubscriptionRejected {
            revision: 2,
            code: 413
        }
    );
    assert_eq!(
        service.sessions.lock().await[&session]
            .subscription
            .unwrap()
            .revision,
        1
    );

    service.subscribe(session, 3, visible, true).await;
    let GameplayServerMessage::Snapshot {
        revision, units, ..
    } = receiver.try_recv().unwrap()
    else {
        panic!("plain view did not produce a snapshot");
    };
    assert_eq!(revision, 3);
    assert_eq!(units.len(), 65_100);
    assert_eq!(
        units.iter().filter(|unit| unit.player == viewer).count(),
        65_000
    );
}
