use super::*;
use crate::game_world::IdMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct FleetCheckpoint {
    ferries: IdMap<Ferry>,
    orders: IdMap<Intent>,
    landed: u64,
}

impl FleetCheckpoint {
    pub(crate) fn retime(&mut self, at: impl Fn(u64) -> u64) {
        for job in self.ferries.values_mut() {
            job.retry_after = at(job.retry_after);
        }
        for intent in self.orders.values_mut() {
            intent.deadline = intent.deadline.map(&at);
        }
    }
}

impl FleetWork {
    pub(crate) fn hash(&self, hash: &mut blake3::Hasher) {
        if !self.ferries.is_empty() || !self.orders.is_empty() {
            hash.update(b"navy\0");
            for bytes in [
                postcard::to_allocvec(&self.ferries),
                postcard::to_allocvec(&self.orders),
            ]
            .into_iter()
            .flatten()
            {
                hash.update(&bytes);
            }
        }
        if self.landed > 0 {
            hash.update(b"navy-landed\0");
            hash.update(&self.landed.to_le_bytes());
        }
    }
}

impl GameWorld {
    pub(crate) fn fleet_checkpoint(&self) -> FleetCheckpoint {
        FleetCheckpoint {
            ferries: self.economy.navy.ferries.clone(),
            orders: self.economy.navy.orders.clone(),
            landed: self.economy.navy.landed,
        }
    }

    pub(crate) fn restore_fleet(&mut self, snapshot: &FleetCheckpoint) -> bool {
        if snapshot
            .ferries
            .iter()
            .any(|(&id, job)| !job.valid(self, id))
            || snapshot.orders.iter().any(|(&id, intent)| {
                !matches!(intent.goal, Goal::Navy(_))
                    || self.office_held_by(OfficeRank::Captain, id).is_none()
            })
        {
            return false;
        }
        self.economy.navy.held_armies = snapshot.ferries.values().map(|job| job.holder).collect();
        self.economy.navy.ferries.clone_from(&snapshot.ferries);
        self.economy.navy.orders.clone_from(&snapshot.orders);
        self.economy.navy.landed = snapshot.landed;
        true
    }
}
