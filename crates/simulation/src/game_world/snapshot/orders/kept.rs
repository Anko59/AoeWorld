//! What a save keeps of who works for whom, beside the jobs themselves.
use super::GameWorld;
use crate::game_world::economy::WorkTarget;
use aoe_core::EntityId;
use serde::{Deserialize, Serialize};

/// The workers and scouts no office may take, and where the builders that the
/// economy moved to a site go afterwards.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedLabour {
    /// Villagers and boats their owner took from a Steward for another job.
    by_hand: Vec<EntityId>,
    /// Scouts their owner took from a Ranger.
    scouts: Vec<EntityId>,
    patrols: Vec<(EntityId, crate::game_world::economy::ranger::Patrol)>,
    /// A person's gatherers lent to a site, with the job each returns to.
    lent: Vec<(EntityId, aoe_map::ResourceKind, WorkTarget)>,
    /// Villagers a Vassal's works hired.
    hired: Vec<EntityId>,
    /// A Steward's builders outside its domain, and that Steward.
    loaned: Vec<(EntityId, EntityId)>,
}

impl SavedLabour {
    pub(crate) fn retime(&mut self, at: impl Fn(u64) -> u64 + Copy) {
        for (_, patrol) in &mut self.patrols {
            patrol.retime(at);
        }
    }
    /// Forgets everybody who is not `here`.
    pub(in crate::game_world::snapshot) fn cut(&mut self, here: impl Fn(&EntityId) -> bool) {
        self.by_hand.retain(&here);
        self.scouts.retain(&here);
        self.patrols.retain(|(id, _)| here(id));
        self.lent.retain(|(id, ..)| here(id));
        self.hired.retain(&here);
        self.loaned.retain(|(id, _)| here(id));
    }
}

impl GameWorld {
    pub(in crate::game_world::snapshot) fn saved_labour(&self) -> SavedLabour {
        let dispatch = &self.economy.dispatch;
        SavedLabour {
            by_hand: self.workers_by_hand(),
            scouts: self.economy.rangers.released.iter().copied().collect(),
            patrols: self
                .economy
                .rangers
                .records
                .iter()
                .filter(|(_, r)| r.patrol != Default::default())
                .map(|(&id, r)| (id, r.patrol))
                .collect(),
            lent: dispatch
                .lent
                .iter()
                .map(|(&id, &(kind, target))| (id, kind, target))
                .collect(),
            hired: dispatch.hired.iter().copied().collect(),
            loaned: dispatch.loaned.iter().map(|(&id, &s)| (id, s)).collect(),
        }
    }

    /// After the jobs: giving those out again can clear or claim any of this.
    pub(in crate::game_world::snapshot) fn restore_labour(&mut self, mut saved: SavedLabour) {
        // A scout may be inside a building; a worker there is no longer on any list.
        self.economy.rangers.released.extend(saved.scouts.drain(..));
        saved.cut(|id| self.lookup.contains_key(id));
        for (ranger, patrol) in saved.patrols {
            self.restore_patrol(ranger, patrol);
        }
        self.restore_workers_by_hand(&saved.by_hand);
        let dispatch = &mut self.economy.dispatch;
        for (id, kind, target) in saved.lent {
            dispatch.lent.insert(id, (kind, target));
        }
        for id in saved.hired {
            dispatch.hired.insert(id);
        }
        for (id, steward) in saved.loaned {
            dispatch.loaned.insert(id, steward);
        }
    }
}
