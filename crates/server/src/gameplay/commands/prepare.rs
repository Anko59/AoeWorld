//! The read-only half of a tick's orders, decided side by side on the workers
//! before the apply loop runs them in order.
use super::PendingAction;
use aoe_core::PlayerId;
use aoe_simulation::{FormationMoveRequest, GameWorld, PreparedFormationMove};

/// An order that can change what a group move reads: buildings and terrain,
/// who is embarked, diplomatic stances. Decisions made after it are not trusted.
fn changes_ground(action: &PendingAction) -> bool {
    matches!(
        action,
        PendingAction::Build { .. }
            | PendingAction::BuildBridge { .. }
            | PendingAction::BuildWall { .. }
            | PendingAction::CancelConstruction { .. }
            | PendingAction::Delete { .. }
            | PendingAction::Load { .. }
            | PendingAction::Unload { .. }
            | PendingAction::Garrison { .. }
            | PendingAction::Ungarrison { .. }
            | PendingAction::Diplomacy { .. }
            | PendingAction::Relic(_)
            | PendingAction::Each(_)
    )
}

/// One slot per order: the decision of each group move that no earlier order
/// of the batch could have changed the ground under.
pub(in crate::gameplay) fn prepare_batch<'a>(
    world: &GameWorld,
    orders: impl Iterator<Item = (PlayerId, &'a PendingAction)>,
) -> std::vec::IntoIter<Option<PreparedFormationMove>> {
    let orders: Vec<_> = orders.collect();
    let stable = orders
        .iter()
        .position(|(_, action)| changes_ground(action))
        .unwrap_or(orders.len());
    let requests: Vec<_> = orders
        .iter()
        .enumerate()
        .map(|(n, (player, action))| match action {
            PendingAction::Formation {
                unit_ids,
                formation,
                destination: Some(destination),
                queued,
                attack_move,
            } if n < stable => Some(FormationMoveRequest {
                player: *player,
                ids: unit_ids,
                form: *formation,
                destination: *destination,
                queued: *queued,
                attack_move: *attack_move,
            }),
            _ => None,
        })
        .collect();
    world.prepare_formation_moves(&requests).into_iter()
}
