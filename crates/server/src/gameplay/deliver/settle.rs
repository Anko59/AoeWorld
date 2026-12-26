//! Finishing a view while the match is paused. A tick sends what one message
//! could not hold (the buildings past the first batch) and every resource
//! amount; a paused match has no tick, so the clock calls this instead.
use super::super::GameplayService;
use super::super::fanout::viewers_of;
use super::{building_diff, send};
use aoe_protocol::GameplayServerMessage;
use aoe_simulation::GameWorld;
use std::collections::{BTreeMap, BTreeSet};

impl GameplayService {
    /// Sends each session what its last subscription still lacks. The world
    /// is only read and does not advance.
    pub(crate) async fn settle_paused(&self) {
        let world = self.world.read().await;
        let mut sessions = self.sessions.lock().await;
        // Pages that hold a note take nothing of this world but its wood, stone and gold.
        let mut failed = if self.tape.noted().is_some() {
            BTreeSet::new()
        } else {
            self.finish_views(&world, &mut sessions)
        };
        failed.extend(self.publish_resources_to(&world, &mut sessions));
        drop(sessions);
        drop(world);
        for id in failed {
            self.disconnect(id).await;
        }
    }

    /// Returns the sessions whose queue closed.
    fn finish_views(
        &self,
        world: &GameWorld,
        sessions: &mut BTreeMap<u64, super::Session>,
    ) -> BTreeSet<u64> {
        // A camera that moved while its client was behind is answered by the
        // next tick, which does not come.
        for (id, session) in sessions.iter_mut().filter(|(_, s)| s.asked.is_some()) {
            self.catch_up(world, *id, session, false);
        }
        let waiting = |session: &super::Session| {
            !session.ai && session.rebuild_buildings && !session.behind()
        };
        let views: Vec<_> = sessions
            .iter()
            .filter(|(_, session)| waiting(session))
            .filter_map(|(id, session)| super::super::tick::view(*id, session))
            .collect();
        let mut failed = BTreeSet::new();
        if !views.is_empty() {
            let viewers = viewers_of(world, &views);
            for view in &views {
                let (Some(session), Some(viewer)) = (
                    sessions.get_mut(&view.session_id),
                    viewers.get(&view.sight(world)),
                ) else {
                    continue;
                };
                let sight = view.sight(world);
                let diff = building_diff(session, view.subscription, &viewer.buildings, sight);
                let message = GameplayServerMessage::Tick {
                    revision: view.subscription.revision,
                    tick: world.tick(),
                    changed_units: Vec::new(),
                    removals: Vec::new(),
                    changed_players: Vec::new(),
                    changed_buildings: diff.changed.clone(),
                    building_removals: diff.removals.clone(),
                };
                if send(session, message, &mut failed, view.session_id) {
                    diff.settle(session);
                }
            }
        }
        failed
    }
}
