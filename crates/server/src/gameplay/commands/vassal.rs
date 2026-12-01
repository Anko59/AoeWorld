use super::*;

impl GameplayService {
    pub async fn queue_vassal_settings(
        &self,
        session_id: u64,
        sequence: u64,
        vassal_id: EntityId,
        settings: [u8; 3],
    ) {
        self.queue_command(
            session_id,
            sequence,
            PendingAction::VassalSettings {
                vassal_id,
                settings,
            },
        )
        .await;
    }
}
