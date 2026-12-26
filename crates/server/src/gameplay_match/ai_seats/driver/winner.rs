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
        Some(Play::Player { decision_hz, make }) => (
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
        let (config, winner) = mind(game.chosen_ai(slot.player));
        let mut seat = Self::connect(game, slot, stepped, config, record).await?;
        seat.winner = winner;
        Some(seat)
    }

    pub(super) fn decide_winner(&mut self) -> Messages {
        let events = std::mem::take(&mut self.events);
        let mut orders = Orders::starting(self.next_sequence);
        if let Some(player) = &mut self.winner {
            player.decide(self.mirror.world(), &events, &mut orders);
        }
        let sent = orders.finish();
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
