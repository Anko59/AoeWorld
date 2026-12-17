use super::*;

impl GameplayService {
    pub async fn queue_garrison(
        &self,
        session_id: u64,
        sequence: u64,
        entity_id: EntityId,
        building_id: EntityId,
    ) {
        self.queue_command(
            session_id,
            sequence,
            PendingAction::Garrison {
                entity_id,
                building_id,
            },
        )
        .await;
    }
    pub async fn queue_trade(
        &self,
        session_id: u64,
        sequence: u64,
        entity_id: EntityId,
        building_id: EntityId,
    ) {
        self.queue_command(
            session_id,
            sequence,
            PendingAction::Trade(entity_id, building_id),
        )
        .await;
    }
    pub async fn queue_allied_trade(
        &self,
        session_id: u64,
        sequence: u64,
        entity_id: EntityId,
        tile: aoe_core::TileCoord,
    ) {
        self.queue_command(
            session_id,
            sequence,
            PendingAction::AlliedTrade(entity_id, tile),
        )
        .await;
    }
    pub async fn queue_ungarrison(
        &self,
        session_id: u64,
        sequence: u64,
        building_id: EntityId,
        entity_id: Option<EntityId>,
    ) {
        self.queue_command(
            session_id,
            sequence,
            PendingAction::Ungarrison {
                building_id,
                entity_id,
            },
        )
        .await;
    }
    pub async fn queue_garrison_control(
        &self,
        session_id: u64,
        sequence: u64,
        building_id: EntityId,
        bell: bool,
    ) {
        let action = if bell {
            PendingAction::TownBell(building_id)
        } else {
            PendingAction::BackToWork(building_id)
        };
        self.queue_command(session_id, sequence, action).await;
    }
}
