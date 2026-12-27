use super::Wildlife;

impl Wildlife {
    pub(crate) fn update_hash(&self, hash: &mut blake3::Hasher) {
        self.recovery.update_hash(hash);
        if self.graze_steps != 0 {
            hash.update(b"graze steps");
            hash.update(&self.graze_steps.to_le_bytes());
        }
        if !self.carcass_patches.is_empty() {
            hash.update(b"carcass patches\0");
            hash.update(&(self.carcass_patches.len() as u64).to_le_bytes());
            for (&id, patch) in &self.carcass_patches {
                hash.update(&id.0.to_le_bytes());
                hash.update(&[patch.kind as u8]);
                hash.update(&patch.tile.x.to_le_bytes());
                hash.update(&patch.tile.y.to_le_bytes());
            }
        }
        if self.next_herd_recruit != 0 {
            hash.update(b"herd recruit identity\0");
            hash.update(&self.next_herd_recruit.to_le_bytes());
        }
        hash.update(&(self.animals.len() as u64).to_le_bytes());
        for a in self.animals.values() {
            let s = a.state;
            hash.update(&s.id.0.to_le_bytes());
            hash.update(&[s.kind as u8, s.task as u8]);
            hash.update(&[s.facing as u8, s.moving as u8]);
            hash.update(&s.death_tick.map_or(u64::MAX, |t| t.0).to_le_bytes());
            hash.update(&s.owner.map_or(u32::MAX, |p| u32::from(p.0)).to_le_bytes());
            hash.update(
                &s.target
                    .map_or(u64::MAX, |id| u64::from(id.0))
                    .to_le_bytes(),
            );
            if a.hp_quarters != 0 {
                hash.update(b"animal hp quarters\0");
                hash.update(&[a.hp_quarters]);
            }
            for n in [s.hp, s.food_remaining] {
                hash.update(&n.to_le_bytes());
            }
            for p in [s.position, a.home] {
                hash.update(&p.x.to_le_bytes());
                hash.update(&p.y.to_le_bytes());
            }
            if let Some(to) = a.graze {
                hash.update(b"grazing");
                hash.update(&to.x.to_le_bytes());
                hash.update(&to.y.to_le_bytes());
            }
            if a.returning {
                hash.update(b"returning");
            }
            hash.update(&a.cooldown.to_le_bytes());
            hash.update(&a.speed_carry.to_le_bytes());
            hash.update(&a.decay_carry.to_le_bytes());
            hash.update(&a.herd.map_or(i32::MIN, |p| p.x).to_le_bytes());
            hash.update(&a.herd.map_or(i32::MIN, |p| p.y).to_le_bytes());
        }
        hash.update(&(self.hunts.len() as u64).to_le_bytes());
        for (id, job) in &self.hunts {
            hash.update(&id.0.to_le_bytes());
            hash.update(&job.animal.0.to_le_bytes());
            hash.update(&job.repath_tick.to_le_bytes());
            hash.update(&job.swing_started.to_le_bytes());
            let (stage, lead) = match job.stage {
                super::HuntStage::Approach => (0u8, None),
                super::HuntStage::Lead(to) => (1, Some(to)),
                super::HuntStage::Kill => (2, None),
            };
            hash.update(&[stage]);
            hash.update(&lead.map_or(i32::MIN, |p| p.x).to_le_bytes());
            hash.update(&lead.map_or(i32::MIN, |p| p.y).to_le_bytes());
        }
        hash.update(&(self.due.len() as u64).to_le_bytes());
        for (due, id) in &self.due {
            hash.update(&due.to_le_bytes());
            hash.update(&id.0.to_le_bytes());
        }
    }
}
