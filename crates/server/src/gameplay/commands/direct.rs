//! Orders that are queued as they arrive.
use super::{GameplayService, PendingAction};
use aoe_protocol::GameplayClientMessage;

pub(super) async fn dispatch(
    service: &GameplayService,
    session: u64,
    message: GameplayClientMessage,
) {
    let (sequence, action) = match message {
        GameplayClientMessage::GeneralOrder {
            sequence,
            entity_id,
            order,
        } => (sequence, PendingAction::General { entity_id, order }),
        GameplayClientMessage::DealOrder {
            sequence,
            player,
            action,
        } => (sequence, PendingAction::Deal(player, action)),
        GameplayClientMessage::DiplomacyOrder {
            sequence,
            player,
            stance,
        } => (sequence, PendingAction::Diplomacy { player, stance }),
        GameplayClientMessage::DiplomacyMessageOrder {
            sequence,
            player,
            message,
        } => (
            sequence,
            PendingAction::DiplomacyMessage { player, message },
        ),
        GameplayClientMessage::AlliedFlareOrder { sequence, tile } => {
            (sequence, PendingAction::AlliedFlare(tile))
        }
        GameplayClientMessage::MatchChatOrder {
            sequence,
            audience,
            body,
        } => (sequence, PendingAction::MatchChat { audience, body }),
        GameplayClientMessage::AlliedVictoryOrder { sequence, enabled } => {
            (sequence, PendingAction::AlliedVictory(enabled))
        }
        GameplayClientMessage::TributeOrder {
            sequence,
            player,
            market,
            resource,
            amount,
        } => (
            sequence,
            PendingAction::Tribute {
                player,
                market,
                resource,
                amount,
            },
        ),
        GameplayClientMessage::RelicOrder { sequence, action } => {
            (sequence, PendingAction::Relic(action))
        }
        GameplayClientMessage::CampOrder {
            sequence,
            index,
            camp,
        } => (sequence, PendingAction::Camp { index, camp }),
        GameplayClientMessage::RaiseArmyOrder {
            sequence,
            place,
            mix,
        } => (sequence, PendingAction::RaiseArmy { place, mix }),
        GameplayClientMessage::CancelArmyOrder { sequence, order } => {
            (sequence, PendingAction::CancelArmy(order))
        }
        GameplayClientMessage::GarrisonSelectionOrder {
            sequence,
            entity_ids,
            building_id,
        } => {
            let each = entity_ids
                .into_iter()
                .map(|entity_id| PendingAction::Garrison {
                    entity_id,
                    building_id,
                });
            (sequence, PendingAction::Each(each.collect()))
        }
        GameplayClientMessage::DropOffSelectionOrder {
            sequence,
            entity_ids,
            building_id,
        } => {
            let each = entity_ids
                .into_iter()
                .map(|entity_id| PendingAction::DropOff {
                    entity_id,
                    building_id,
                });
            (sequence, PendingAction::Each(each.collect()))
        }
        GameplayClientMessage::BuildGateOrder {
            sequence,
            builder_ids,
            kind,
            origin,
            vertical,
            queued,
        } => (
            sequence,
            PendingAction::BuildGate {
                builder_ids,
                kind,
                origin,
                vertical,
                queued,
            },
        ),
        GameplayClientMessage::RazeOrder {
            sequence,
            building_id,
            raze,
        } => (sequence, PendingAction::Raze(building_id, raze)),
        GameplayClientMessage::ManagerReserveOrder { sequence, share } => {
            (sequence, PendingAction::ManagerReserve(share))
        }
        _ => return,
    };
    service.queue_command(session, sequence, action).await;
}
