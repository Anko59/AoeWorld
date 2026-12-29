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

/// Council purchases of troops come last. This also handles spectator playback.
pub(super) fn take_recruits(pending: &mut Vec<IntakeOrder>) -> Vec<IntakeOrder> {
    let n = pending
        .iter()
        .rev()
        .take_while(|order| order.command.action.after_town())
        .count();
    pending.split_off(pending.len() - n)
}

pub(super) fn train(
    world: &mut aoe_simulation::GameWorld,
    orders: Vec<IntakeOrder>,
    council: &super::super::council::Council,
) {
    for order in orders {
        let result = world.with_order_issuer(order.issuer, |w| {
            w.record_order_decisions(order.command.action.decision_count());
            super::super::commands::apply_prepared(w, order.player, order.command.action, None)
        });
        if order.session_id == u64::MAX - 1 {
            council.verdict(order.command.sequence, result);
        }
    }
}
