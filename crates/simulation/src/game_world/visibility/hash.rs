use super::Vision;

impl Vision {
    pub(crate) fn update_hash(&self, hash: &mut blake3::Hasher) {
        let hash = &mut crate::game_world::hash::Stream::new(hash);
        hash.update(&[self.disabled as u8]);
        hash.update(&(self.players.len() as u64).to_le_bytes());
        for (id, player) in &self.players {
            hash.update(&id.0.to_le_bytes());
            hash.update(&(player.explored.len() as u64).to_le_bytes());
            for ((x, y), bits) in player.explored_chunks() {
                hash.update(&x.to_le_bytes());
                hash.update(&y.to_le_bytes());
                for word in bits {
                    hash.update(&word.to_le_bytes());
                }
            }
            hash.update(&(player.remembered.len() as u64).to_le_bytes());
            for b in player.remembered.values() {
                hash.update(&[b.farm_reseeds]);
                if let Some(span) = b.bridge_span {
                    hash.update(&[u8::from(span.wooden)]);
                    for c in [span.from.x, span.from.y, span.to.x, span.to.y] {
                        hash.update(&c.to_le_bytes());
                    }
                }
                super::super::economy::training::rally::hash_rally(hash, b.rally_point);
                hash.update(&b.id.0.to_le_bytes());
                hash.update(&b.player.0.to_le_bytes());
                hash.update(&[
                    b.kind as u8,
                    b.state as u8,
                    b.los,
                    b.age as u8,
                    u8::from(b.gate_open),
                ]);
                for c in [
                    b.footprint.min.x,
                    b.footprint.min.y,
                    b.footprint.max.x,
                    b.footprint.max.y,
                ] {
                    hash.update(&c.to_le_bytes());
                }
                for v in [b.hp, b.max_hp] {
                    hash.update(&v.to_le_bytes());
                }
                for v in [b.work_done, b.work_total] {
                    hash.update(&v.to_le_bytes());
                }
                hash.update(&b.food_remaining.map_or(u32::MAX, u32::from).to_le_bytes());
                hash.hit(b.last_hit);
                super::super::economy::training::production::hash_production(hash, b);
            }
            hash.update(&(player.ghost_order.len() as u64).to_le_bytes());
            for id in &player.ghost_order {
                hash.update(&id.0.to_le_bytes());
            }
            hash.update(&(player.resources.len() as u64).to_le_bytes());
            for (id, remaining) in &player.resources {
                hash.update(&id.to_le_bytes());
                hash.update(&remaining.to_le_bytes());
            }
        }
        // Current visibility is derived from live observers. Exploration and
        // remembered state depend on history and therefore belong in replays.
    }
}
