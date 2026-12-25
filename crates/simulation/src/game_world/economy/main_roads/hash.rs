use crate::game_world::economy::Economy;
use aoe_core::TileCoord;

fn tiles<'a>(h: &mut blake3::Hasher, count: usize, tiles: impl Iterator<Item = &'a TileCoord>) {
    h.update(&(count as u64).to_le_bytes());
    for tile in tiles {
        h.update(&tile.x.to_le_bytes());
        h.update(&tile.y.to_le_bytes());
    }
}

impl Economy {
    pub(crate) fn hash_main_roads(&self, h: &mut blake3::Hasher) {
        let realms = &self.main_roads.realms;
        if realms.is_empty() {
            return;
        }
        h.update(b"main-roads");
        h.update(&(realms.len() as u64).to_le_bytes());
        for (player, realm) in realms {
            h.update(&player.0.to_le_bytes());
            for ids in [&realm.towns, &realm.sites, &realm.apart] {
                h.update(&(ids.len() as u64).to_le_bytes());
                for id in ids {
                    h.update(&id.0.to_le_bytes());
                }
            }
            tiles(h, realm.way.len(), realm.way.iter());
            tiles(h, realm.refused.len(), realm.refused.iter());
            h.update(&[
                u8::from(realm.blocked),
                u8::from(realm.dirty),
                u8::from(realm.survey.is_some()),
            ]);
            h.update(&realm.retry_at.unwrap_or(u64::MAX).to_le_bytes());
            h.update(&realm.crew_at.to_le_bytes());
            if let Some(survey) = &realm.survey {
                survey.hash(h);
            }
        }
    }
}
