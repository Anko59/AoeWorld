//! A camera never holds up the tick: it waits for the sessions with nothing in
//! its hands, and what it cannot be shown at once the tick shows it (#2436).
use super::*;
use std::time::Duration;
use tokio::time::timeout;

/// Far longer than anything here takes: only a deadlock reaches it.
const PATIENCE: Duration = Duration::from_secs(20);

/// A match a few ticks old, and what its first client holds.
async fn playing() -> (Fixture, Client) {
    let mut fixture = start_with(true).await;
    for _ in 0..3 {
        fixture.service.tick().await;
    }
    let mut client = Client::default();
    drain(&mut fixture, &mut client);
    (fixture, client)
}

/// The first client's view, `steps` steps of a pan away from its home.
fn aside(fixture: &Fixture, steps: i32) -> TileRect {
    let home = fixture.placed[0];
    view_region(TileCoord::new(home.x + 6 * steps, home.y))
}

#[tokio::test]
async fn a_camera_waiting_for_the_sessions_leaves_the_world_to_the_tick() {
    let (mut fixture, mut client) = playing().await;
    let (service, id) = (fixture.service.clone(), fixture.ids[0]);
    let (revision, next) = (client.revision + 1, aside(&fixture, 1));
    // As a delivery holds them.
    let delivery = fixture.service.sessions.clone().lock_owned().await;
    let camera = tokio::spawn(async move {
        service.subscribe(id, revision, next, true).await;
    });
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
    assert!(!camera.is_finished(), "the camera did not wait");
    let world = timeout(PATIENCE, fixture.service.world.write()).await;
    assert!(world.is_ok(), "the camera held the world while it waited");
    drop(world);
    drop(delivery);
    timeout(PATIENCE, camera).await.unwrap().unwrap();
    drain(&mut fixture, &mut client);
    assert_eq!((client.revision, client.moves), (revision, 1));
    assert_current(&fixture, &client, 3).await;
}

#[tokio::test]
async fn a_camera_asked_for_while_a_tick_has_the_world_is_shown_by_that_tick() {
    let (mut fixture, mut client) = playing().await;
    let (id, held, snapshots) = (fixture.ids[0], client.revision, client.snapshots);
    let next = aside(&fixture, 1);
    {
        // As a tick holds it while it advances.
        let _world = fixture.service.world.write().await;
        let camera = fixture.service.subscribe(id, held + 1, next, true);
        timeout(PATIENCE, camera).await.unwrap();
    }
    drain(&mut fixture, &mut client);
    assert_eq!(client.revision, held, "nothing could be shown yet");
    fixture.service.tick().await;
    drain(&mut fixture, &mut client);
    assert_eq!((client.revision, client.moves), (held + 1, 1));
    assert_eq!(client.snapshots, snapshots, "it keeps what it holds");
    assert_eq!(client.fog.as_ref().unwrap().region, next);
    assert_current(&fixture, &client, 4).await;

    // A client that lost its place still gets all of it.
    {
        let _world = fixture.service.world.write().await;
        let lost = fixture.service.resync(id, held + 2);
        timeout(PATIENCE, lost).await.unwrap();
    }
    fixture.service.tick().await;
    drain(&mut fixture, &mut client);
    assert_eq!(client.revision, held + 2);
    assert_eq!(client.snapshots, snapshots + 1);
    assert_current(&fixture, &client, 5).await;
}

#[tokio::test]
async fn an_ai_seat_that_asks_while_a_tick_has_the_world_gets_a_whole_view() {
    let mut fixture = start_with(false).await;
    fixture.service.tick().await;
    while fixture.receivers[1].try_recv().is_ok() {}
    let (id, region) = (fixture.ids[1], view_region(fixture.placed[2]));
    {
        let _world = fixture.service.world.write().await;
        let camera = fixture.service.subscribe(id, 2, region, true);
        timeout(PATIENCE, camera).await.unwrap();
    }
    fixture.service.tick().await;
    let mut snapshots = Vec::new();
    while let Ok(message) = fixture.receivers[1].try_recv() {
        if let GameplayServerMessage::Snapshot { revision, .. } = message {
            snapshots.push(revision);
        }
    }
    assert_eq!(snapshots, [2]);
}

#[tokio::test]
async fn a_camera_that_moves_during_a_broadcast_is_answered_at_its_end() {
    let (mut fixture, mut client) = playing().await;
    let (id, held, snapshots) = (fixture.ids[0], client.revision, client.snapshots);
    let next = aside(&fixture, 1);
    // A broadcast has the frame until its tick is delivered.
    let (frame, _) = fixture.service.fanout_probe.take_last_frame();
    fixture.service.subscribe(id, held + 1, next, true).await;
    drain(&mut fixture, &mut client);
    assert_eq!(client.revision, held, "without the frame all would be sent");
    fixture.service.fanout_probe.keep_frame(frame.unwrap());
    fixture.service.publish_resources().await;
    drain(&mut fixture, &mut client);
    assert_eq!((client.revision, client.moves), (held + 1, 1));
    assert_eq!(client.snapshots, snapshots);
    assert_current(&fixture, &client, 3).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pan_over_ticks_that_run_back_to_back_ends_where_it_was_pointed() {
    let (mut fixture, mut client) = playing().await;
    let id = fixture.ids[0];
    // The limit of ten views a second counts wall time otherwise.
    fixture.service.start_command_clock(id).await;
    let service = fixture.service.clone();
    // Forty ticks, and on a busy machine as many more as two steps of the pan need.
    let (stepped, two_steps) = tokio::sync::watch::channel(false);
    let ticks = tokio::spawn(async move {
        let mut played = 0;
        while played < 40 || !*two_steps.borrow() {
            service.tick_overlapped(true, None).await;
            played += 1;
        }
        played
    });
    let (mut revision, snapshots) = (client.revision, client.snapshots);
    let pan = async {
        while !ticks.is_finished() {
            revision += 1;
            let next = aside(&fixture, (revision % 9) as i32);
            fixture.service.subscribe(id, revision, next, true).await;
            tokio::time::sleep(Duration::from_millis(3)).await;
            // Views nobody reads become one: the client reads while it pans.
            drain(&mut fixture, &mut client);
            stepped.send_replace(client.moves > 1);
        }
    };
    let ended = timeout(6 * PATIENCE, pan).await;
    assert!(ended.is_ok(), "a camera and a tick wait for each other");
    let played = ticks.await.unwrap();
    for _ in 0..2 {
        fixture.service.tick().await;
    }
    drain(&mut fixture, &mut client);
    assert_eq!(client.revision, revision);
    assert!(client.moves > 1, "{} moves", client.moves);
    assert_eq!(client.snapshots, snapshots, "no step sent all again");
    assert_current(&fixture, &client, played + 5).await;
}
