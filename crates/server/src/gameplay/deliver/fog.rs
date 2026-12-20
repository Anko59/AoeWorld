//! The fog a session's client holds, and how it is brought up to date.
use super::super::Session;
use aoe_protocol::{FogState, GameplayServerMessage};
use std::collections::BTreeSet;
use tokio::sync::mpsc::error::TrySendError;

/// Brings the fog the client holds to `fresh` and returns whether it holds it
/// now. Only what changed is sent, and nothing when a rebuilt view is the one
/// held (the tick it was built at does not matter); the whole view goes out
/// when the held one is of another fog mode. The held view is patched with
/// the very changes sent, and only once the queue has taken them: after a
/// full queue the next tick's changes are again against what the client has.
pub(super) fn deliver_fog(
    session: &mut Session,
    fresh: &FogState,
    failed: &mut BTreeSet<u64>,
    id: u64,
) -> bool {
    let held = session.resident_fog.as_ref();
    let changes = held.and_then(|held| held.delta_to(fresh));
    if changes.as_ref().is_some_and(|changes| changes.is_empty()) {
        return true;
    }
    let room = match session.sender.try_reserve() {
        Ok(room) => room,
        Err(TrySendError::Full(())) => return false,
        Err(TrySendError::Closed(())) => {
            failed.insert(id);
            return false;
        }
    };
    let patched = match (&changes, session.resident_fog.as_mut()) {
        (Some(changes), Some(held)) => held.apply(changes).is_ok(),
        _ => false,
    };
    match changes {
        Some(changes) if patched => room.send(GameplayServerMessage::FogDelta(changes)),
        _ => {
            session.resident_fog = Some(fresh.clone());
            room.send(GameplayServerMessage::FogState(fresh.clone()));
        }
    }
    true
}
