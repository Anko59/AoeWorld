use super::{Manager, RangerGoal};
use crate::game_world::economy::Economy;

impl Economy {
    pub(crate) fn hash_rangers(&self, h: &mut blake3::Hasher) {
        let m: &Manager = &self.rangers;
        if m.records.is_empty() {
            return;
        }
        h.update(b"rangers");
        h.update(&(m.records.len() as u64).to_le_bytes());
        for (id, ranger) in &m.records {
            h.update(&id.0.to_le_bytes());
            h.update(&ranger.player.0.to_le_bytes());
            h.update(&[u8::from(ranger.held_by_king)]);
            match ranger.goal {
                None => h.update(&[0]),
                Some(RangerGoal::Sweep(at)) => {
                    h.update(&[1]);
                    h.update(&at.x.to_le_bytes());
                    h.update(&at.y.to_le_bytes())
                }
                Some(RangerGoal::Watch(at)) => {
                    h.update(&[2]);
                    h.update(&at.x.to_le_bytes());
                    h.update(&at.y.to_le_bytes())
                }
            };
            h.update(&(ranger.crew.len() as u64).to_le_bytes());
            for scout in &ranger.crew {
                h.update(&scout.0.to_le_bytes());
            }
        }
    }
}
