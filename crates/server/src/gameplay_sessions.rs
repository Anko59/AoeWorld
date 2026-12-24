use crate::GameplayService;
use crate::gameplay_transport::same_token;
use aoe_protocol::{GameplayServerMessage, ResumeToken};

impl GameplayService {
    pub(crate) fn world_id(&self) -> u64 {
        self.world_id
    }

    /// Ends all sessions bound to this world before a replacement is activated.
    pub async fn retire(&self, replacement_world_id: u64) {
        self.cancel_preparation();
        self.history.observe(&mut *self.world.write().await, true);
        let mut sessions = self.sessions.lock().await;
        for session in sessions.values() {
            let _ = session.sender.try_send(GameplayServerMessage::WorldReset {
                world_id: replacement_world_id,
            });
        }
        sessions.clear();
        self.human_views
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clear();
    }

    pub(crate) async fn mark_rust_ai(&self, id: u64, stepped: bool, decision_hz: f64) -> u64 {
        let (tick, period) = {
            let world = self.world.read().await;
            (
                stepped.then(|| world.tick().0),
                crate::gameplay::observation_period(world.config().tick_hz, decision_hz),
            )
        };
        if let Some(session) = self.sessions.lock().await.get_mut(&id) {
            session.rust_ai = true;
            session.observation_period = period;
            session.command_tick = tick;
        }
        period
    }

    pub async fn disconnect(&self, session_id: u64) {
        self.sessions.lock().await.remove(&session_id);
        self.ai_seats.forget(session_id);
        self.human_views
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&session_id);
    }

    /// Shows one session the whole live world, or its player's view again.
    /// No other seat and no AI notices. What the camera shows runs in full
    /// detail from now on, as where the player's own units see. An AI seat
    /// never sees everything, nor a person in a match with others.
    pub async fn see_everything(&self, session_id: u64, on: bool) {
        let alone = self.people() == 1;
        let refused = {
            let mut sessions = self.sessions.lock().await;
            let Some(session) = sessions.get_mut(&session_id) else {
                return;
            };
            let refused = on && session.slot.is_some() && (session.ai || !alone);
            if !refused {
                session.see_everything(on);
                if let Some(seen) = session.asked.or(session.subscription) {
                    self.person_sees(session_id, session, seen);
                }
            }
            refused
        };
        if refused {
            let message = "only the one person of a match can see everything".to_owned();
            self.send_to(
                session_id,
                GameplayServerMessage::Error { code: 403, message },
            )
            .await;
        }
    }

    fn people(&self) -> usize {
        self.slots.iter().filter(|slot| slot.human).count()
    }

    pub(crate) fn seat_names(&self) -> std::collections::BTreeMap<aoe_core::PlayerId, String> {
        let named = self.slots.iter();
        named
            .filter_map(|slot| Some((slot.player, slot.name.clone()?)))
            .collect()
    }

    /// Whether anybody may watch this match without a seat: not while several
    /// people play it, since one of them could look at the others that way.
    pub(crate) fn may_spectate(&self) -> bool {
        self.playback().is_some() || self.people() <= 1
    }

    /// Shows a spectator the world of `player`; a seat keeps its own.
    pub async fn watch(&self, session_id: u64, player: aoe_core::PlayerId) {
        let Some(slot) = self.slots.iter().find(|slot| slot.player == player) else {
            return;
        };
        if let Some(session) = self.sessions.lock().await.get_mut(&session_id)
            && session.slot.is_none()
        {
            session.watch(player, slot.primary_unit_id);
        }
    }

    /// Slot occupancy for a match host: AI slots holding a live connection,
    /// AI slots in all, and whether any human slot holds one.
    pub(crate) async fn presence(&self) -> (usize, usize, bool) {
        let sessions = self.sessions.lock().await;
        let (mut live_ai, mut ai, mut human) = (0, 0, false);
        for (index, slot) in self.slots.iter().enumerate() {
            let live = sessions.values().any(|session| session.slot == Some(index));
            if slot.human {
                human |= live;
            } else {
                ai += 1;
                live_ai += usize::from(live);
            }
        }
        (live_ai, ai, human)
    }

    /// Whether this token seats a person: any page holding a human slot's
    /// token may administer the server. AI slots never authorize it.
    pub fn is_human_token(&self, token: ResumeToken) -> bool {
        self.slots
            .iter()
            .any(|slot| slot.human && same_token(slot.token, token))
    }

    pub(crate) async fn send_to(&self, session_id: u64, message: GameplayServerMessage) {
        let sender = self
            .sessions
            .lock()
            .await
            .get(&session_id)
            .map(|session| session.sender.clone());
        if let Some(sender) = sender {
            let _ = sender.try_send(message);
        }
    }
}

mod spectator;

#[path = "gameplay_sessions/tests.rs"]
#[cfg(test)]
mod tests;
