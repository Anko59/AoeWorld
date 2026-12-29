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
