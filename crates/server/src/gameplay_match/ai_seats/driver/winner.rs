//! The AI chosen for a seat: today's `Brain`, or a tournament winner's own player,
//! which plays through the same mirror and dispatch, with the diplomacy of today's AI.
use super::{Messages, Seat};
use crate::{GameplayService, SlotInfo};
use aoe_ai::{
    Config as AiConfig,
    levels::{Entry, Play},
    program::Diplomat,
};
use aoe_sdk::{
    ViewPolicy,
    program::{Orders, Player},
};

pub(super) type Winner = Box<dyn Player + Send + Sync>;

/// The tunables a seat is connected with, and the player that replaces its brain.
/// Without a choice a seat plays today's AI.
fn mind(entry: Option<&Entry>) -> (AiConfig, Option<Winner>) {
    match entry.map(|entry| entry.play) {
        None => (AiConfig::default(), None),
        Some(Play::Brain(config)) => (config(), None),
        Some(Play::Player { decision_hz, make } | Play::Pool { decision_hz, make }) => (
            AiConfig {
                decision_hz,
                ..AiConfig::default()
            },
            Some(Box::new(Diplomat::new(make()))),
        ),
    }
}

impl Seat {
    /// `connect`, playing the AI the match chose for this seat.
    pub(in crate::gameplay_match::ai_seats) async fn chosen(
        game: &GameplayService,
        slot: SlotInfo,
        stepped: bool,
        record: bool,
    ) -> Option<Self> {
        let entry = game.chosen_ai(slot.player);
        let optional = entry.is_some_and(|e| matches!(e.play, Play::Pool { .. }));
        let (config, winner) = if optional {
            std::panic::catch_unwind(|| mind(entry)).unwrap_or_else(|_| {
                fallback(&game.ai_seats, slot.player);
                mind(None)
            })
        } else {
            mind(entry)
        };
        let mut seat = Self::connect(game, slot, stepped, config, record).await?;
        seat.optional = optional && winner.is_some();
        seat.winner = winner;
        Some(seat)
    }

    pub(super) fn decide_winner(&mut self) -> Messages {
        if self.optional {
            return std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.play_winner()))
                .unwrap_or_else(|_| {
                    self.winner = None;
                    Messages::new()
                });
        }
        self.play_winner()
    }

    /// On a failed decision the async driver also restores the observation schedule.
    pub(in crate::gameplay_match::ai_seats) async fn take_over(
        &mut self,
        game: &GameplayService,
        stepped: bool,
    ) -> bool {
        if !self.optional || self.winner.is_some() {
            return false;
        }
        self.optional = false;
        fallback(&game.ai_seats, self.player);
        self.brain = aoe_ai::Brain::new(AiConfig::default());
        self.period = game
            .mark_rust_ai(self.session, stepped, self.brain.config.decision_hz)
            .await;
        true
    }

    fn play_winner(&mut self) -> Messages {
        let events = std::mem::take(&mut self.events);
        let mut orders = Orders::starting(self.next_sequence);
        if let Some(player) = &mut self.winner {
            player.decide(self.mirror.world(), &events, &mut orders);
        }
        let mut sent = orders.finish();
        self.introductions.screen(self.mirror.world(), &mut sent);
        self.next_sequence = sent.next;
        self.events.extend(sent.refused);
        if let Some(tile) = sent.focus {
            self.mirror.focus_view(tile, ViewPolicy::default());
        }
        let mut messages: Vec<_> = self.mirror.take_subscribe().into_iter().collect();
        messages.extend(sent.messages);
        messages
    }
}

fn fallback(seats: &super::super::AiSeats, player: aoe_core::PlayerId) {
    let entry = seats
        .chosen
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&player);
    if let Some(entry) = entry {
        tracing::warn!(
            ai = entry.name,
            seat = player.0,
            "pool AI failed, today's AI takes the seat"
        );
    }
}

/// Some tournament players open by offering alliances to successive blocks
/// of seat numbers. Give each new contact the regular recipient interval
/// before unsolicited requests. Never delay the answer to a proposal.
#[derive(Default)]
pub(super) struct Introductions {
    ready: std::collections::BTreeMap<aoe_core::PlayerId, u64>,
}

impl Introductions {
    fn screen(&mut self, world: &aoe_sdk::World, sent: &mut aoe_sdk::program::Sent) {
        use aoe_protocol::{
            AllianceOffer, CommandResult, DiplomacyMessage, DiplomaticStance,
            GameplayClientMessage as M,
        };
        let now = world.tick();
        let met = world.met_realms();
        let gap =
            AiConfig::default().diplomacy_recipient_interval_seconds * u64::from(world.tick_hz());
        // A fogless roster is in seat order, so new contacts need not be
        // a suffix. Preserve existing deadlines when the roster expands.
        if self.ready.len() < met.len() {
            for &player in met {
                self.ready.entry(player).or_insert(now.saturating_add(gap));
            }
        }
        sent.messages.retain(|message| {
            let (player, sequence) = match *message {
                M::DiplomacyOrder {
                    player,
                    sequence,
                    stance: DiplomaticStance::Ally,
                } => {
                    if world.diplomacy().is_some_and(|view| {
                        view.seats
                            .iter()
                            .any(|s| s.player == player && s.offer == AllianceOffer::Received)
                    }) {
                        return true;
                    }
                    (player, sequence)
                }
                M::DiplomacyMessageOrder {
                    player,
                    sequence,
                    message: DiplomacyMessage::RequestStance(_),
                } => (player, sequence),
                M::DealOrder {
                    player,
                    sequence,
                    action: aoe_core::DealAction::Offer(ref terms),
                } if terms.stance.is_some() => {
                    if world.diplomacy().is_some_and(|view| {
                        view.offers
                            .iter()
                            .any(|offer| offer.from == player && offer.to == view.viewer)
                    }) {
                        return true;
                    }
                    (player, sequence)
                }
                _ => return true,
            };
            let result = match self.ready.get_mut(&player) {
                None => CommandResult::RejectedUnmetRealm,
                Some(tick) if now < *tick => CommandResult::RejectedRateLimited,
                Some(tick) => {
                    *tick = now.saturating_add(gap);
                    return true;
                }
            };
            sent.refused
                .push(aoe_sdk::Event::OrderResult { sequence, result });
            false
        });
    }
}
