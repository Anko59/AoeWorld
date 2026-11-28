use super::{GameplayService, PendingAction};
use aoe_core::EntityId;
use aoe_protocol::GameplayClientMessage;

pub(super) async fn dispatch(
    service: &GameplayService,
    session_id: u64,
    message: GameplayClientMessage,
) {
    match message {
        GameplayClientMessage::TrainBatchOrder {
            sequence,
            kind,
            building_ids,
        } => {
            service
                .queue_train_batch(session_id, sequence, building_ids, kind)
                .await
        }
        GameplayClientMessage::TrainOrder {
            sequence,
            building_id,
            kind,
        } => {
            service
                .queue_train(session_id, sequence, building_id, kind)
                .await
        }
        GameplayClientMessage::ResearchOrder {
            sequence,
            building_id,
            tech,
        } => {
            service
                .queue_research(session_id, sequence, building_id, tech)
                .await
        }
        GameplayClientMessage::CancelProductionOrder {
            sequence,
            building_id,
            entry_id,
        }
        | GameplayClientMessage::CancelProductionBatchOrder {
            sequence,
            building_id,
            entry_id,
        } => {
            let batch = matches!(
                message,
                GameplayClientMessage::CancelProductionBatchOrder { .. }
            );
            service
                .queue_cancel_production(session_id, sequence, building_id, entry_id, batch)
                .await
        }
        _ => unreachable!("production message"),
    }
}

impl GameplayService {
    pub async fn queue_train(
        &self,
        session_id: u64,
        sequence: u64,
        building_id: EntityId,
        kind: aoe_protocol::UnitKind,
    ) {
        self.queue_command(
            session_id,
            sequence,
            PendingAction::Train { building_id, kind },
        )
        .await;
    }
    pub async fn queue_cancel_production(
        &self,
        session_id: u64,
        sequence: u64,
        building_id: EntityId,
        entry_id: u64,
        batch: bool,
    ) {
        let action = PendingAction::CancelProduction {
            building_id,
            entry_id,
            batch,
        };
        self.queue_command(session_id, sequence, action).await;
    }
    pub async fn queue_research(
        &self,
        session_id: u64,
        sequence: u64,
        building_id: EntityId,
        tech: aoe_protocol::Tech,
    ) {
        let action = PendingAction::Research { building_id, tech };
        self.queue_command(session_id, sequence, action).await;
    }
}
