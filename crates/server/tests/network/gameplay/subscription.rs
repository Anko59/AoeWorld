//! This stationary fixture keeps its accepted revision-1 subscription after errors.
//! Idle ticks, the black fog view, changes that leave it black and owned sheep
//! can precede an error response.
use super::{GameplayServerMessage, Socket, receive};
use aoe_protocol::{FogDelta, FogState};
use std::time::Duration;
use tokio::time::{Instant, timeout_at};

// The server's outgoing session queue holds 64 messages. This is an additional
// finite work bound, not permission to extend the original two-second deadline.
const FRAME_BUDGET: usize = 64;

/// The fog view this fixture holds: revision 1, the one tile at the origin, black.
fn black_view(state: &FogState) -> bool {
    state.revision == 1
        && state.region == aoe_core::TileRect::from_xywh(0, 0, 1, 1)
        && state.tiles == [0]
}

/// The view the fixture holds once `delta` is laid over it is still that black
/// view: the strategic overview may change (an owned sheep wanders), the tile
/// may not, and changes for another revision or window are refused.
fn stays_black(delta: &FogDelta) -> bool {
    let mut held = FogState {
        revision: 1,
        tick: aoe_core::Tick(0),
        region: aoe_core::TileRect::from_xywh(0, 0, 1, 1),
        disabled: false,
        tiles: vec![0],
        overview: Vec::new(),
    };
    held.apply(delta).is_ok() && black_view(&held)
}

fn classify(message: &GameplayServerMessage, expected_code: u16) -> Result<bool, String> {
    match message {
        GameplayServerMessage::Error { code, .. } if *code == expected_code => Ok(true),
        GameplayServerMessage::FogState(state) if black_view(state) => Ok(false),
        GameplayServerMessage::FogDelta(delta) if stays_black(delta) => Ok(false),
        GameplayServerMessage::WildlifeState {
            revision: 1,
            animals,
            ..
        } if animals
            .iter()
            .all(|a| a.owner == Some(aoe_core::PlayerId(0))) =>
        {
            Ok(false)
        }
        GameplayServerMessage::Projectiles {
            revision: 1,
            projectiles,
            ..
        } if projectiles.is_empty() => Ok(false),
        GameplayServerMessage::Holdings { revision: 1, .. } => Ok(false),
        GameplayServerMessage::Minimap { .. } => Ok(false),
        GameplayServerMessage::Diplomacy(view) if view.revision == 1 => Ok(false),
        GameplayServerMessage::Tick {
            revision: 1,
            changed_units,
            removals,
            ..
        } if changed_units.is_empty() && removals.is_empty() => Ok(false),
        _ => Err(format!(
            "expected subscription Error {expected_code} or an empty revision-1 Tick, received {message:?}"
        )),
    }
}

pub(super) async fn receive_error(socket: &mut Socket, expected_code: u16) {
    let deadline = Instant::now() + Duration::from_secs(2);
    for _ in 0..FRAME_BUDGET {
        let message = timeout_at(deadline, receive(socket))
            .await
            .unwrap_or_else(|_| {
                panic!("subscription Error {expected_code} missing at total deadline")
            });
        match classify(&message, expected_code) {
            Ok(true) => return,
            Ok(false) => {}
            Err(error) => panic!("{error}"),
        }
    }
    panic!("subscription Error {expected_code} missing after {FRAME_BUDGET} frames");
}
