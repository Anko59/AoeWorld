//! Changes to sight find stationary units. Changes of observer position
//! find units entering unchanged sight, even inside a shared scout report.
//! In both cases check only changed chunks with an unfamiliar owner.
use super::{GameWorld, PlayerVision, change::Change, state::counter_index, watchers::Watch};
use aoe_core::{ChunkCoord, PlayerId};

impl PlayerVision {
    pub(super) fn note_chunk(&mut self, key: (i32, i32)) {
        if self.changed_chunks.last() != Some(&key) {
            self.changed_chunks.push(key);
        }
    }
}

impl GameWorld {
    pub(super) fn apply_sighting(&mut self, player: PlayerId, watch: Watch) {
        if let Watch::Gain(id) = watch
            && let Some(site) = self.vision.building_watchers.get(&id)
        {
            self.diplomacy.meetings.record(player, site.owner);
        }
        self.vision.apply_watch(player, watch);
    }

    pub(super) fn update_viewers(
        &mut self,
        player: PlayerId,
        sight: &mut PlayerVision,
        changes: &[Change],
        dirty: &mut Vec<(i32, i32)>,
    ) {
        for &change in changes {
            let at = match change {
                Change::Disc {
                    observer,
                    add: true,
                } => observer.center,
                Change::Edge { new, .. } => new.center,
                _ => continue,
            };
            let key = counter_index(at).0;
            if dirty.last() != Some(&key) {
                dirty.push(key);
            }
        }
        for (key, add) in sight.viewer_changes.drain(..) {
            let chunk = ChunkCoord { x: key.0, y: key.1 };
            if add {
                self.vision.viewers.add(chunk, player);
            } else {
                self.vision.viewers.remove(chunk, player);
            }
        }
        dirty.append(&mut sight.changed_chunks);
    }

    pub(in crate::game_world) fn meet_in_chunks(&mut self, dirty: &mut [(i32, i32)]) {
        dirty.sort_unstable();
        let mut previous = None;
        let mut meetings = Vec::new();
        let mut unknown = Vec::new();
        for &(x, y) in dirty.iter() {
            if previous == Some((x, y)) {
                continue;
            }
            previous = Some((x, y));
            let chunk = ChunkCoord { x, y };
            for viewer in self.vision.viewers.players(chunk) {
                unknown.clear();
                unknown.extend(
                    self.chunks
                        .presence
                        .players(chunk)
                        .filter(|&p| !self.has_met(viewer, p)),
                );
                if unknown.is_empty() {
                    continue;
                }
                let Some(ids) = self.chunks.get(&chunk) else {
                    continue;
                };
                for &id in ids {
                    let owner = self.lookup.bucket_owner(id);
                    if let Some(index) = unknown.iter().position(|&p| p == owner)
                        && self.units[self.lookup[&id]].state.hp > 0
                        && self.unit_visible_to(viewer, id)
                    {
                        meetings.push((viewer.min(owner), viewer.max(owner)));
                        unknown.swap_remove(index);
                        if unknown.is_empty() {
                            break;
                        }
                    }
                }
            }
        }
        // Bucket layout and worker scheduling cannot decide meeting order.
        meetings.sort_unstable();
        meetings.dedup();
        for (a, b) in meetings {
            self.introduce(a, b);
        }
    }
}
