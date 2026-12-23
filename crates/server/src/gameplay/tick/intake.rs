//! One order as a tick applies it.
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

/// The orders of one tick, in the order they apply.
pub(in crate::gameplay) type Intake = Vec<IntakeOrder>;
