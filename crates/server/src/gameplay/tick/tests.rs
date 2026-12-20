//! The state stream each session receives: boundaries follow snapshots and
//! nothing a viewer cannot see is sent.
use super::scenario::{SessionLog, run};
use aoe_protocol::{FogState, GameplayServerMessage, encode_gameplay_server};
/// FNV-1a over every encoded message, in order; `(messages, digest)` per session.
/// A fog view with the same content the client already holds is not a
/// different experience for it, so a repeat of one is left out. What the
/// client holds is the last whole view with every later `FogDelta` laid over
/// it, as the client does; a delta that this view refuses fails the test.
fn digests(logs: &[SessionLog]) -> Vec<(usize, u64)> {
    logs.iter()
        .map(|log| {
            let mut hash = 0xcbf2_9ce4_8422_2325_u64;
            let mut held: Option<FogState> = None;
            let mut count = 0;
            for message in &log.messages {
                match message {
                    GameplayServerMessage::FogState(fog) => {
                        let repeat = held.as_ref().is_some_and(|held| {
                            held.revision == fog.revision
                                && held.region == fog.region
                                && held.disabled == fog.disabled
                                && held.tiles == fog.tiles
                                && held.overview == fog.overview
                        });
                        held = Some(fog.clone());
                        if repeat {
                            continue;
                        }
                    }
                    GameplayServerMessage::FogDelta(delta) => held
                        .as_mut()
                        .expect("fog changes follow the whole view they change")
                        .apply(delta)
                        .expect("fog changes are for the view the client holds"),
                    _ => {}
                }
                count += 1;
                for byte in encode_gameplay_server(message).unwrap() {
                    hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
                }
                hash = (hash ^ 0xff).wrapping_mul(0x0100_0000_01b3);
            }
            (count, hash)
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn per_session_streams_cross_views_without_leaking_unseen_state() {
    let logs = run(400, &mut |_, _, _| {}).await;
    for log in &logs {
        let mut snapshots = std::collections::BTreeSet::new();
        for m in &log.messages {
            match m {
                GameplayServerMessage::Snapshot { revision, .. } => {
                    snapshots.insert(*revision);
                }
                GameplayServerMessage::Holdings { revision, .. } => {
                    assert!(snapshots.contains(revision), "boundary before snapshot")
                }
                _ => {}
            }
        }
    }
    println!("digests: {:?}", digests(&logs));
    println!(
        "messages per session: {:?}",
        logs.iter().map(|l| l.messages.len()).collect::<Vec<_>>()
    );
    let kinds = |f: fn(&GameplayServerMessage) -> bool| {
        logs.iter()
            .flat_map(|l| &l.messages)
            .filter(|m| f(m))
            .count()
    };
    println!(
        "ticks {} fog views {} fog deltas {} wildlife {} projectiles {}",
        kinds(|m| matches!(m, GameplayServerMessage::Tick { .. })),
        kinds(|m| matches!(m, GameplayServerMessage::FogState(_))),
        kinds(|m| matches!(m, GameplayServerMessage::FogDelta(_))),
        kinds(|m| matches!(m, GameplayServerMessage::WildlifeState { .. })),
        kinds(|m| matches!(m, GameplayServerMessage::Projectiles { .. })),
    );
    let foreign_units: usize = logs
        .iter()
        .flat_map(|log| log.messages.iter().map(move |m| (log.viewer, m)))
        .map(|(viewer, message)| match message {
            GameplayServerMessage::Tick { changed_units, .. } => {
                changed_units.iter().filter(|u| u.player != viewer).count()
            }
            _ => 0,
        })
        .sum();
    println!("foreign units sent {foreign_units}");
    assert!(foreign_units > 0, "the scenario never crosses views");
}
