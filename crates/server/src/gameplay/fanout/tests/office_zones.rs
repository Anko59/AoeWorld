use super::*;
use aoe_protocol::GameplayServerMessage as M;
use aoe_simulation::{BuildingKind, UnitKind};

/// A seated Steward and a Vassal of player 0, watched by nobody yet.
struct Realms {
    service: crate::GameplayService,
    town: aoe_core::EntityId,
    steward: aoe_core::EntityId,
    vassal: aoe_core::EntityId,
    foreign: aoe_core::EntityId,
}

fn realms() -> Realms {
    let (player, other) = (PlayerId(0), PlayerId(1));
    let (mut world, primary) = GameWorld::vassal_defense_demo(Seed(7)).unwrap();
    let town = world
        .buildings()
        .find(|b| b.kind == BuildingKind::TownCenter)
        .unwrap()
        .into_owned();
    let vassal = world
        .units()
        .find(|u| u.kind == UnitKind::Vassal)
        .unwrap()
        .id;
    let foreign = world.units().find(|u| u.player == other).unwrap().id;
    let at = WorldPosition::from_tile_center(TileCoord::new(
        town.footprint.min.x - 1,
        town.footprint.min.y,
    ))
    .unwrap();
    let steward = world.spawn_kind(player, UnitKind::Steward, at).unwrap();
    world.issue_garrison(player, steward, town.id).unwrap();
    world.advance();
    world
        .issue_vassal_settings(
            player,
            vassal,
            aoe_simulation::VassalSettings::new(50, 50, 0),
        )
        .unwrap();
    let service = crate::GameplayService::from_scale_world_slots(
        world,
        [(player, primary, true), (other, foreign, true)],
    );
    Realms {
        service,
        town: town.id,
        steward,
        vassal,
        foreign,
    }
}

#[tokio::test]
async fn office_shapes_are_private_and_camera_changes_do_not_resend_them() {
    let (player, other) = (PlayerId(0), PlayerId(1));
    let Realms {
        service,
        town,
        steward,
        vassal,
        foreign,
    } = realms();
    let (tx, mut rx) = tokio::sync::mpsc::channel(64);
    let (id, _) = service.register(None, tx).await;
    let (tx, mut foreign_rx) = tokio::sync::mpsc::channel(64);
    let (foreign_id, _) = service.register(None, tx).await;
    let view = TileRect::from_xywh(0, 0, 64, 64);
    service.subscribe(id, 1, view, true).await;
    service.subscribe(foreign_id, 1, view, true).await;
    for phase in 0..4 {
        if phase == 1 {
            service
                .subscribe(id, 2, TileRect::from_xywh(64, 64, 64, 64), false)
                .await;
        }
        if phase == 2 {
            service
                .world
                .write()
                .await
                .issue_ungarrison(player, town, Some(steward))
                .unwrap();
        }
        if phase == 3 {
            // A spectator turns to another player.
            let mut sessions = service.sessions.lock().await;
            sessions.get_mut(&id).unwrap().watch(other, foreign);
            drop(sessions);
            service.subscribe(id, 3, view, true).await;
        }
        let mut batches = Vec::new();
        for _ in 0..25 {
            service.tick().await;
            while let Ok(m) = rx.try_recv() {
                if let M::OfficeZone {
                    office,
                    vassal,
                    start,
                    complete,
                    chunks,
                } = m
                {
                    assert!(start && complete);
                    batches.push((office, vassal, chunks.is_empty()));
                }
            }
            while let Ok(m) = foreign_rx.try_recv() {
                assert!(
                    !matches!(m, M::OfficeZone { .. }),
                    "another seat received an office zone"
                );
            }
        }
        batches.sort_unstable();
        match phase {
            0 => assert_eq!(batches, [(vassal, true, false), (steward, false, false)]),
            1 => assert!(batches.is_empty()),
            2 => assert_eq!(batches, [(steward, false, true)]),
            _ => assert_eq!(batches, [(vassal, false, true)]),
        }
    }
}

#[tokio::test]
async fn a_view_that_replaces_a_players_change_still_takes_back_the_zones() {
    // Paused, the last whole view can replace the one waiting behind the
    // worker. A running game defers the change until a tick finds room.
    for paused in [true, false] {
        replaces_view(paused).await;
    }
}

async fn replaces_view(paused: bool) {
    let Realms {
        service,
        steward,
        vassal,
        foreign,
        ..
    } = realms();
    for _ in 0..25 {
        service.world.write().await.advance();
    }
    service.set_paused(paused);
    // More room than one view needs, filled up: the client is slow.
    let (tx, mut rx) = tokio::sync::mpsc::channel(64);
    let (id, _) = service.register(None, tx.clone()).await;
    let pressure = || {
        while tx
            .try_send(M::Error {
                code: 429,
                message: "pressure fixture".to_owned(),
            })
            .is_ok()
        {}
    };
    let view = TileRect::from_xywh(0, 0, 64, 64);
    pressure();
    service.subscribe(id, 1, view, true).await;
    assert_eq!(
        zones(&mut rx).await,
        BTreeMap::from([(steward, false), (vassal, false)])
    );

    pressure();
    // The first change fills the worker's hands, the switch waits behind it
    // and the camera moves before it is sent.
    service.subscribe(id, 2, view, true).await;
    tokio::task::yield_now().await;
    service
        .sessions
        .lock()
        .await
        .get_mut(&id)
        .unwrap()
        .watch(PlayerId(1), foreign);
    service.subscribe(id, 3, view, true).await;
    service
        .subscribe(id, 4, TileRect::from_xywh(64, 64, 64, 64), true)
        .await;
    if !paused {
        assert!(zones(&mut rx).await.is_empty());
        service.tick().await;
    }
    assert_eq!(
        zones(&mut rx).await,
        BTreeMap::from([(steward, true), (vassal, true)])
    );
}

/// The last word on each office until the queue rests: whether it was taken
/// back.
async fn zones(rx: &mut tokio::sync::mpsc::Receiver<M>) -> BTreeMap<aoe_core::EntityId, bool> {
    let mut last = BTreeMap::new();
    while let Ok(Some(message)) =
        tokio::time::timeout(std::time::Duration::from_millis(200), rx.recv()).await
    {
        if let M::OfficeZone { office, chunks, .. } = message {
            last.insert(office, chunks.is_empty());
        }
    }
    last
}
