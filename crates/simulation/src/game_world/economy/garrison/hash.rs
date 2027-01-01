use super::*;

fn hash_intent(hash: &mut blake3::Hasher, intent: controls::ShelterIntent) {
    use controls::Work;
    if intent == Default::default() {
        return;
    }
    let (kind, target) = match intent.work {
        None => (0, 0),
        Some(Work::Gather(id)) => (1, id),
        Some(Work::Farm(id)) => (2, u64::from(id.0)),
        Some(Work::Hunt(id)) => (3, u64::from(id.0)),
        Some(Work::Build(id)) => (4, u64::from(id.0)),
    };
    hash.update(b"shelter intent");
    hash.update(&[kind, u8::from(intent.office), u8::from(intent.hired)]);
    hash.update(&target.to_le_bytes());
    hash.update(
        &intent
            .bell
            .map_or(u64::MAX, |id| u64::from(id.0))
            .to_le_bytes(),
    );
}

fn occupants(hash: &mut blake3::Hasher, units: &[GarrisonedUnit]) {
    hash.update(&(units.len() as u64).to_le_bytes());
    for g in units {
        hash.update(&g.unit.id.0.to_le_bytes());
        hash.update(&g.unit.player.0.to_le_bytes());
        hash.update(&(g.unit.kind as u16).to_le_bytes());
        if let Some(root) = g.unit.upgrade_origin {
            hash.update(&(root as u16).to_le_bytes());
        }
        hash.update(&[g.unit.stance as u8]);
        hash.update(&g.unit.hp.to_le_bytes());
        hash.update(&g.unit.max_hp.to_le_bytes());
        hash.update(&g.next_hit_tick.to_le_bytes());
        hash.update(&g.heal_at.to_le_bytes());
        crate::game_world::combat::hash_hit(hash, g.unit.last_hit);
        hash.update(&[g.unit.carried.map_or(u8::MAX, |c| c.kind as u8)]);
        hash.update(&g.unit.carried.map_or(0, |c| c.amount).to_le_bytes());
        hash_intent(hash, g.intent);
    }
}

impl super::super::Economy {
    pub(crate) fn hash_garrisons(&self, hash: &mut blake3::Hasher) {
        // Sparse state has a domain marker; empty shelter state adds no work.
        if self.garrison_orders.is_empty()
            && self.occupied_garrisons.is_empty()
            && self.ejections.is_empty()
            && self.town_bells.is_empty()
        {
            return;
        }
        hash.update(b"garrisons");
        hash.update(&(self.garrison_orders.len() as u64).to_le_bytes());
        for (id, building) in &self.garrison_orders {
            hash.update(&id.0.to_le_bytes());
            hash.update(&building.0.to_le_bytes());
            hash_intent(
                hash,
                self.shelter_intents.get(id).copied().unwrap_or_default(),
            );
        }
        if !self.steward_waiting.is_empty() {
            hash.update(b"stewards waiting");
            for id in &self.steward_waiting {
                hash.update(&id.0.to_le_bytes());
            }
        }
        hash.update(&(self.occupied_garrisons.len() as u64).to_le_bytes());
        for id in &self.occupied_garrisons {
            hash.update(&id.0.to_le_bytes());
            if let Some(b) = self.buildings.get(id) {
                occupants(hash, &b.garrison);
            }
        }
        hash.update(&(self.ejections.len() as u64).to_le_bytes());
        for (id, (rect, units)) in &self.ejections {
            hash.update(&id.0.to_le_bytes());
            for value in [rect.min.x, rect.min.y, rect.max.x, rect.max.y] {
                hash.update(&value.to_le_bytes());
            }
            occupants(hash, units);
        }
        if !self.town_bells.is_empty() {
            hash.update(b"town bells");
            hash.update(&(self.town_bells.len() as u64).to_le_bytes());
            for id in &self.town_bells {
                hash.update(&id.0.to_le_bytes());
            }
        }
    }
}
