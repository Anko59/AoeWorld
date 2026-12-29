//! The read-only half of a tick's orders, decided side by side on the workers
//! before the apply loop runs them in order.
use super::PendingAction;
use aoe_core::{DiplomacyMessage, PlayerId};
use aoe_simulation::{FormationMoveRequest, GameWorld, PreparedFormationMove};

/// These orders can change the ground, which units are available, or
/// whether a march can breach an obstruction.
fn invalidates_preparation(action: &PendingAction) -> bool {
    matches!(
        action,
        PendingAction::Build { .. }
            | PendingAction::BuildBridge { .. }
            | PendingAction::BuildWall { .. }
            | PendingAction::BuildGate { .. }
            | PendingAction::CancelConstruction { .. }
            | PendingAction::Delete { .. }
            | PendingAction::Load { .. }
            | PendingAction::Unload { .. }
            | PendingAction::Garrison { .. }
            | PendingAction::Ungarrison { .. }
            | PendingAction::BackToWork(_)
            | PendingAction::TownBell(_)
            | PendingAction::Stance { .. }
            | PendingAction::StewardDismiss { .. }
            | PendingAction::Deal(_, aoe_core::DealAction::Accept { .. })
            | PendingAction::Diplomacy { .. }
            | PendingAction::DiplomacyMessage {
                message: DiplomacyMessage::Reply { accepted: true, .. },
                ..
            }
            | PendingAction::Relic(_)
            | PendingAction::CouncilPurchase(_)
            | PendingAction::Each(_)
    )
}

/// One slot per order in the prefix that can be prepared from the pre-tick world.
pub(in crate::gameplay) fn prepare_batch<'a>(
    world: &GameWorld,
    orders: impl Iterator<Item = (PlayerId, &'a PendingAction)>,
) -> std::vec::IntoIter<Option<PreparedFormationMove>> {
    // Applying refuses these orders before it reads what was prepared.
    if world.relic_winner().is_some() {
        return Vec::new().into_iter();
    }
    let requests: Vec<_> = orders
        .take_while(|(_, action)| !invalidates_preparation(action))
        .map(|(player, action)| match action {
            PendingAction::Formation {
                unit_ids,
                formation,
                destination: Some(destination),
                queued,
                attack_move,
            } if !world.defeated(player) => Some(FormationMoveRequest {
                player,
                ids: unit_ids,
                form: *formation,
                destination: *destination,
                queued: *queued,
                attack_move: *attack_move,
            }),
            _ => None,
        })
        .collect();
    if requests.iter().all(Option::is_none) {
        return Vec::new().into_iter();
    }
    world.prepare_formation_moves(&requests).into_iter()
}
