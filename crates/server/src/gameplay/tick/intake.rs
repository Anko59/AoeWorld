//! What a tick takes from the sessions before it steps.
use super::super::PendingCommand;
use aoe_core::PlayerId;
use aoe_simulation::OrderIssuer;

pub(in crate::gameplay) struct IntakeOrder {
    /// Who hears the verdict.
    pub(in crate::gameplay) session_id: u64,
    pub(in crate::gameplay) player: PlayerId,
    pub(in crate::gameplay) issuer: OrderIssuer,
    pub(in crate::gameplay) command: PendingCommand,
}

/// Taken in one look: a second would wait for a delivery that still holds the
/// sessions.
#[derive(Default)]
pub(in crate::gameplay) struct Intake {
    /// The orders of one tick, in the order they apply.
    pub(super) orders: Vec<IntakeOrder>,
    /// The Rust seats whose buildings the tick keeps changes for: session,
    /// viewer and observation period.
    pub(super) seats: Vec<(u64, PlayerId, u64)>,
    /// Whether anybody sees everything.
    pub(super) everything: bool,
}
