use super::*;
use crate::gameplay_match::ai_test_state;
use aoe_protocol::CommandResult;
use std::time::Duration;

#[tokio::test]
async fn a_blocked_brain_does_not_hold_the_tick_and_its_late_order_is_applied() {
    let state = ai_test_state(7).await;
    let game = state.gameplay.read().await.clone();
    let ai = PlayerId(1);
    let town_center = game
        .inspect_scale_world(|world| world.buildings().find(|b| b.player == ai).unwrap().id)
        .await;
    let (started, ready) = tokio::sync::oneshot::channel();
    let (observed, next_view) = tokio::sync::oneshot::channel();
    let (resume, blocked) = std::sync::mpsc::channel();
    let mut channels = Some((Some(started), Some(observed), blocked));
    let seated = game
        .seat_ai_with(&state, |player| {
            let mut channels = (player == ai).then(|| channels.take().unwrap());
            move |seat: &mut Seat, _stats: &Stats| {
                let Some((started, observed, blocked)) = &mut channels else {
                    return Vec::new();
                };
                let Some(started) = started.take() else {
                    if let Some(observed) = observed.take() {
                        let _ = observed.send(seat.mirror.world().tick());
                    }
                    return Vec::new();
                };
                let _ = started.send(seat.mirror.world().tick());
                if blocked.recv_timeout(Duration::from_secs(30)).is_err() {
                    return Vec::new();
                }
                vec![GameplayClientMessage::TrainOrder {
                    sequence: 1,
                    building_id: town_center,
                    kind: aoe_protocol::UnitKind::Villager,
                }]
            }
        })
        .await;
    assert_eq!(seated, 2);
    // The seat's first observation is built at its first decision tick.
    let mut ready = ready;
    let view_tick = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            game.tick().await;
            if let Ok(tick) = ready.try_recv() {
                break tick;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the brain starts");
    let started_at = game.inspect_scale_world(|world| world.tick().0).await;

    tokio::time::timeout(Duration::from_secs(10), async {
        // Even a seat with an unchanged view gets a heartbeat by tick 10.
        for index in 0..10 {
            game.tick_overlapped((2..9).contains(&index), None).await;
        }
    })
    .await
    .expect("the ticks finish while the brain is blocked");
    let later_tick = game.inspect_scale_world(|world| world.tick().0).await;
    assert_eq!(later_tick, started_at + 10);
    assert!(started_at >= view_tick);
    assert!(game.ai_order_log().is_empty());
    resume.send(()).unwrap();

    let applied = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            game.tick().await;
            if let Some(first) = game.ai_order_log().first() {
                break first.clone();
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the delayed order reaches ordinary tick intake");
    assert_eq!(applied.player, ai);
    assert_eq!(applied.sequence, 1);
    assert_eq!(applied.result, CommandResult::Accepted);
    assert!(applied.tick >= later_tick);
    let next_view = tokio::time::timeout(Duration::from_secs(10), next_view)
        .await
        .expect("the brain can decide again")
        .unwrap();
    assert!(
        next_view > view_tick,
        "the next job reads a newer view than the blocked one"
    );
}

#[tokio::test]
async fn a_live_realm_goes_on_after_a_decision_over_the_query_limit() {
    let state = ai_test_state(7).await;
    let game = state.gameplay.read().await.clone();
    let ai = PlayerId(1);
    let (decided, next_decision) = tokio::sync::oneshot::channel();
    let mut decided = Some(decided);
    game.seat_ai_with(&state, |player| {
        let mut decided = (player == ai).then(|| decided.take()).flatten();
        let mut first = true;
        move |_: &mut Seat, _: &Stats| {
            if decided.is_some() && std::mem::take(&mut first) {
                std::panic::resume_unwind(Box::new(aoe_ai::sdk_view::QueryLimitExceeded));
            }
            if let Some(decided) = decided.take() {
                let _ = decided.send(());
            }
            Vec::new()
        }
    })
    .await;

    let mut next_decision = next_decision;
    tokio::time::timeout(Duration::from_secs(20), async {
        while next_decision.try_recv().is_err() {
            game.tick().await;
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the realm decides again after the dropped decision");
}

mod fog;
mod pacts;

#[tokio::test]
async fn the_merged_winner_plays_its_seat_and_todays_ai_the_other() {
    use aoe_ai::levels::{LEVELS, Level};

    let state = ai_test_state(7).await;
    let game = state.gameplay.read().await.clone();
    let winner = LEVELS.iter().find(|entry| entry.level == Level::Middle);
    assert!(winner.is_some());
    game.choose_ai(&[winner, None]).await;
    assert_eq!(game.seat_ai(&state).await, 2);
    let played = |player| {
        let log = game.ai_order_log();
        log.iter()
            .any(|order| order.player == player && order.result == CommandResult::Accepted)
    };
    tokio::time::timeout(Duration::from_secs(60), async {
        while !played(PlayerId(1)) || !played(PlayerId(2)) {
            game.tick().await;
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("both realms give orders the game accepts");
}

mod optional;

/// A confined program cannot read its own clock, so the game reads it from outside.
#[cfg(target_os = "linux")]
#[test]
fn the_time_of_another_program_is_read_from_outside() {
    use super::program::thread_micros;
    let mut busy = std::process::Command::new("sh")
        .args(["-c", "while :; do :; done"])
        .spawn()
        .expect("a shell");
    let end = std::time::Instant::now() + Duration::from_secs(20);
    while thread_micros(busy.id()) < 1_000 && std::time::Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
    }
    let spent = thread_micros(busy.id());
    busy.kill().expect("it still runs");
    busy.wait().expect("it ends");
    assert!(spent >= 1_000, "{spent} microseconds");
    assert_eq!(
        thread_micros(busy.id()),
        0,
        "nothing is known of one that is gone"
    );
}
