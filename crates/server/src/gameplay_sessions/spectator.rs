//! A spectator's requests: it chooses what it sees and gives no orders.
use crate::GameplayService;
use aoe_protocol::{GameplayClientMessage, GameplayServerMessage};

impl GameplayService {
    /// Whether session `session_id` may not send `message`; it is told so.
    pub(crate) async fn refuses(&self, session_id: u64, message: &GameplayClientMessage) -> bool {
        if is_view(message) {
            return false;
        }
        let sessions = self.sessions.lock().await;
        let spectator = sessions
            .get(&session_id)
            .is_some_and(|session| session.slot.is_none());
        drop(sessions);
        if spectator {
            let message = "a spectator gives no orders".to_owned();
            self.send_to(
                session_id,
                GameplayServerMessage::Error { code: 403, message },
            )
            .await;
        }
        spectator
    }
}

/// A request that only chooses what its session is shown.
fn is_view(message: &GameplayClientMessage) -> bool {
    use GameplayClientMessage as M;
    matches!(
        message,
        M::Subscribe { .. }
            | M::Resync { .. }
            | M::SeeEverything { .. }
            | M::Watch { .. }
            | M::Hello { .. }
            | M::JoinSlot { .. }
            | M::Spectate { .. }
    )
}
