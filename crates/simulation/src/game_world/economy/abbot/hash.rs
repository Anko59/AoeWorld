use super::{AbbotGoal, Manager};
use crate::game_world::economy::Economy;

impl Economy {
    pub(crate) fn hash_abbots(&self, h: &mut blake3::Hasher) {
        let m: &Manager = &self.abbots;
        if m.records.is_empty() {
            return;
        }
        h.update(b"abbots");
        h.update(&(m.records.len() as u64).to_le_bytes());
        for (id, abbot) in &m.records {
            h.update(&id.0.to_le_bytes());
            h.update(&abbot.player.0.to_le_bytes());
            h.update(&[u8::from(abbot.held_by_king)]);
            match abbot.goal {
                None => h.update(&[0]),
                Some(AbbotGoal::Relics) => h.update(&[1]),
                Some(AbbotGoal::General(general)) => {
                    h.update(&[2]);
                    h.update(&general.0.to_le_bytes())
                }
                Some(AbbotGoal::Town(at)) => {
                    h.update(&[3]);
                    h.update(&at.x.to_le_bytes());
                    h.update(&at.y.to_le_bytes())
                }
            };
            h.update(&(abbot.crew.len() as u64).to_le_bytes());
            for monk in &abbot.crew {
                h.update(&monk.0.to_le_bytes());
            }
        }
    }
}
