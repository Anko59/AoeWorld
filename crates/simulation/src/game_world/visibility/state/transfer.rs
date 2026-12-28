//! Transfer a standing army's overlapping lines of sight once per visible
//! tile, rather than removing and recreating thousands of identical discs.
use super::{PlayerVision, VisibleChunk};
use crate::GameWorld;
use crate::game_world::visibility::{resources::observe_tiles, watchers::WatchIndex};
use aoe_core::{EntityId, PlayerId, TileCoord};

impl GameWorld {
    /// The two maps must count raw observers. A strategic AI can instead
    /// share a report with other scouts, so it uses the usual disc change.
    pub(crate) fn shares_sight_counts(&self, from: PlayerId, to: PlayerId) -> bool {
        let humans = &self.vision.human_seats;
        !self.vision.disabled
            && (humans.is_empty() || humans.contains(&from) && humans.contains(&to))
    }

    /// During a whole-realm handover only. An unchanged disc stays counted
    /// on the old map until the last building, passenger and herd has passed.
    pub(crate) fn keep_army_disc(&mut self, id: EntityId, to: PlayerId, los: u8) -> bool {
        let Some(mut eye) = self.vision.observers.get(&id) else {
            return false;
        };
        if eye.los != los {
            return false;
        }
        eye.player = to;
        self.vision.observers.insert(id, eye);
        true
    }

    /// Every surviving observer now belongs to its new owner. Any disc
    /// with a changed radius was transferred individually. The remaining
    /// counts are exactly the unchanged discs. Never give away exploration,
    /// remembered resources or buildings outside the army's current sight.
    pub(crate) fn finish_army_sight(&mut self, from: PlayerId, to: PlayerId) {
        let vision = &mut self.vision;
        #[cfg(test)]
        assert!(vision.observers.iter().all(|eye| eye.player != from));
        let Some(mut source) = vision.players.remove(&from) else {
            return;
        };
        let mut pages: Vec<_> = source.visible.drain().collect();
        pages.sort_unstable_by_key(|(key, _)| *key);
        let target = vision.players.entry(to).or_default();
        source.visible_tiles = 0;
        source.revision += 1;
        target.revision += 1;
        vision.revision += 1;
        let size = (self.config.width_tiles, self.config.height_tiles);
        let index = WatchIndex {
            building_at_tile: &vision.building_at_tile,
            watched: &vision.building_watchers,
        };
        let (mut lost, mut gained, mut entered) = (Vec::new(), Vec::new(), Vec::new());
        let (mut losses, mut gains) = (Vec::new(), Vec::new());
        let mut dirty = Vec::new();
        for (key, page) in pages {
            let chunk = aoe_core::ChunkCoord { x: key.0, y: key.1 };
            vision.viewers.remove(chunk, from);
            if !target.visible.contains_key(&key) {
                vision.viewers.add(chunk, to);
            }
            dirty.push(key);
            lost.clear();
            gained.clear();
            entered.clear();
            source.tile_work += page.occupied as u64;
            target.tile_work += page.occupied as u64;
            source.fog_stamps.insert(key, source.revision);
            target.inherit_chunk(key, page, &mut lost, &mut gained);
            for &(tile, _) in &lost {
                source.touch_overview(tile, false, size.0, size.1);
            }
            for &(tile, _) in &gained {
                target.set_explored(tile);
                target.touch_overview(tile, true, size.0, size.1);
                entered.push(tile);
            }
            source.sight_events(from, &lost, &index, &mut losses);
            target.sight_events(to, &gained, &index, &mut gains);
            if let crate::Terrain::Map { overlay, .. } = &self.terrain {
                observe_tiles(overlay, &mut target.resources, &entered);
            }
        }
        vision.players.insert(from, source);
        for watch in losses {
            vision.apply_watch(from, watch);
        }
        for watch in gains {
            self.apply_sighting(to, watch);
        }
        self.meet_in_chunks(&mut dirty);
    }
}

impl PlayerVision {
    fn inherit_chunk(
        &mut self,
        key: (i32, i32),
        page: VisibleChunk,
        lost: &mut Vec<(TileCoord, bool)>,
        gained: &mut Vec<(TileCoord, bool)>,
    ) {
        let mut existing = self.visible.get_mut(&key);
        for (i, &count) in page.counts.iter().enumerate() {
            if count == 0 {
                continue;
            }
            let tile = TileCoord::new(key.0 * 32 + i as i32 % 32, key.1 * 32 + i as i32 / 32);
            lost.push((tile, false));
            if let Some(here) = existing.as_deref_mut() {
                let fresh = here.counts[i] == 0;
                let incoming = u32::from(count) + page.excess.as_ref().map_or(0, |row| row[i]);
                let sum = u32::from(here.counts[i]) + incoming;
                here.counts[i] = sum.min(255) as u8;
                if sum > 255 {
                    here.excess.get_or_insert_with(|| Box::new([0; 1024]))[i] += sum - 255;
                }
                if !fresh {
                    continue;
                }
                here.occupied += 1;
            }
            gained.push((tile, true));
        }
        if existing.is_none() {
            self.visible.insert(key, page);
        }
        self.visible_tiles += gained.len();
        if !gained.is_empty() {
            self.fog_stamps.insert(key, self.revision);
        }
    }
}
