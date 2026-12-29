use crate::game_world::economy::Economy;

impl Economy {
    pub(crate) fn hash_spies(&self, h: &mut blake3::Hasher) {
        self.spies.intel.hash(h);
        if self.spies.records.is_empty() {
            return;
        }
        h.update(b"spies");
        h.update(&(self.spies.records.len() as u64).to_le_bytes());
        for (id, spy) in &self.spies.records {
            h.update(&id.0.to_le_bytes());
            h.update(&spy.player.0.to_le_bytes());
            h.update(&spy.revealed_until.to_le_bytes());
        }
    }
}
