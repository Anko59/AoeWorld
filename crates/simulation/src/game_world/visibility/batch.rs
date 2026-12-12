//! Observer changes made during a movement tick or as fog returns, applied per
//! viewer in parallel. Each viewer's own and allied changes run in order on
//! its `PlayerVision` as one task.
//! That task also decides its building-watch events, which read only its own
//! sight; the shared watcher sets are then written in the same per-player
//! order. Players touch disjoint memberships there, so the result equals the
//! sequential replay for any number of threads.
use super::PlayerVision;
use super::change::{Change, Scratch};
use super::resources::observe_tiles;
use super::watchers::{Watch, WatchIndex};
use crate::game_world::parallel::par_each_mut;
use crate::{DiplomaticStance, GameWorld, Terrain};
use aoe_core::PlayerId;
use std::collections::BTreeMap;

/// Changes that returning fog queues before it applies them.
pub(super) const FOG_SLICE: usize = 65_536;

struct Job {
    player: PlayerId,
    vision: PlayerVision,
    changes: Vec<Change>,
    watches: Vec<Watch>,
    scratch: Scratch,
}

impl Job {
    fn run(
        &mut self,
        size: (i32, i32),
        overlay: Option<&aoe_map::ResourceOverlay>,
        index: &WatchIndex,
        humans: &[PlayerId],
    ) {
        let strategic = !humans.is_empty() && !humans.contains(&self.player);
        for &change in &self.changes {
            let change = if strategic {
                let Some(change) = self.vision.scouts.project(change, size) else {
                    continue;
                };
                change
            } else {
                change
            };
            self.vision.apply_change(change, size, &mut self.scratch);
            self.vision
                .sight_events(self.player, &self.scratch.flips, index, &mut self.watches);
            if let Some(overlay) = overlay {
                observe_tiles(overlay, &mut self.vision.resources, &self.scratch.entered);
            }
        }
    }
}

#[derive(Default)]
struct Jobs {
    values: Vec<Job>,
    slots: BTreeMap<PlayerId, usize>,
}

impl Jobs {
    fn enqueue(
        &mut self,
        vision: &mut BTreeMap<PlayerId, PlayerVision>,
        viewer: PlayerId,
        change: Change,
    ) {
        let slot = *self.slots.entry(viewer).or_insert_with(|| {
            self.values.push(Job {
                player: viewer,
                vision: vision.remove(&viewer).unwrap_or_default(),
                changes: Vec::new(),
                watches: Vec::new(),
                scratch: Scratch::default(),
            });
            self.values.len() - 1
        });
        self.values[slot].changes.push(change);
    }
}

impl GameWorld {
    /// A change of viewer roles changes whose map uses sector reports.
    /// Rebuild current counters from the raw discs in entity order. Explored
    /// tiles and memories survive, just as when fog is switched back on.
    pub(super) fn refresh_scouts(&mut self) {
        if self.vision.disabled || self.vision.observers.iter().next().is_none() {
            return;
        }
        let changes = self
            .vision
            .observers
            .iter()
            .map(|observer| Change::Disc {
                observer,
                add: true,
            })
            .collect();
        self.vision.revision += 1;
        for v in self.vision.players.values_mut() {
            v.revision += 1;
            v.reset_stamp = v.revision;
            v.scouts.clear();
            v.visible.clear();
            v.visible_tiles = 0;
            v.overview.clear_counts();
        }
        self.rebuild_building_sight_index();
        self.apply_vision_changes(changes);
    }

    pub(crate) fn shared_scout_reports(&self) -> u64 {
        self.vision.players.values().map(|v| v.scouts.saved).sum()
    }

    /// Starts queueing observer changes instead of applying their tile work.
    pub(crate) fn begin_vision_batch(&mut self) {
        self.vision.batch = Some(Vec::new());
    }

    /// Applies the queued changes, one player per parallel task.
    #[inline(never)] // a symbol of its own for the Callgrind stage counters
    pub(crate) fn flush_vision_batch(&mut self) {
        let Some(changes) = self.vision.batch.take() else {
            return;
        };
        self.apply_vision_changes(changes);
    }

    /// The disc of every unit, building and living owned animal, in that order,
    /// when fog returns. Slices of `slice` changes bound the queue whatever the
    /// population. They skip `flush_vision_batch`, which is a measured stage of
    /// the tick.
    pub(super) fn observe_all(&mut self, slice: usize) {
        self.begin_vision_batch();
        let units = self.units().map(|u| u.id).collect::<Vec<_>>();
        let buildings = self.buildings().map(|b| b.id).collect::<Vec<_>>();
        for id in units {
            self.update_unit_vision(id);
            self.apply_full_slice(slice);
        }
        for id in buildings {
            self.update_building_vision(id);
            self.apply_full_slice(slice);
        }
        let animals = self
            .animals()
            .filter(|a| a.hp > 0)
            .filter_map(|a| {
                a.owner
                    .map(|p| (a.id, p, a.position.tile_floor(), a.kind.rules().los_tiles))
            })
            .collect::<Vec<_>>();
        for (id, p, tile, los) in animals {
            self.update_observer(id, Some((p, tile, los)));
            self.apply_full_slice(slice);
        }
        // Closes the batch; a full last slice leaves nothing to apply.
        if let Some(rest) = self.vision.batch.take().filter(|rest| !rest.is_empty()) {
            self.apply_vision_changes(rest);
        }
    }

    /// Applies the queue once it holds `slice` changes; the batch stays open.
    fn apply_full_slice(&mut self, slice: usize) {
        let queue = self.vision.batch.as_mut();
        if let Some(full) = queue.filter(|queue| queue.len() >= slice) {
            let changes = std::mem::take(full);
            self.apply_vision_changes(changes);
        }
    }

    /// Queues the changes while a batch is open, otherwise applies them now.
    pub(super) fn submit_vision_changes(&mut self, changes: Vec<Change>) {
        match self.vision.batch.as_mut() {
            Some(batch) => batch.extend(changes),
            None => self.apply_vision_changes(changes),
        }
    }

    fn apply_vision_changes(&mut self, changes: Vec<Change>) {
        self.vision.applications += 1;
        let mut jobs = Jobs::default();
        let mut recipients = BTreeMap::new();
        let share = self.diplomacy.has_stance_overrides();
        for change in changes {
            let owner = change.player();
            jobs.enqueue(&mut self.vision.players, owner, change);
            if share {
                let allies = recipients.entry(owner).or_insert_with(|| {
                    self.diplomatic_overrides(owner)
                        .filter(|&(seat, stance)| {
                            stance == DiplomaticStance::Ally && self.allied_seats(seat, owner)
                        })
                        .map(|(seat, _)| seat)
                        .collect::<Vec<_>>()
                });
                for &viewer in allies.iter() {
                    jobs.enqueue(&mut self.vision.players, viewer, change);
                }
                self.vision.shared_updates += allies.len() as u64;
            }
        }
        self.apply_vision_jobs(jobs.values);
    }

    /// Add or remove the two seats' actual observer discs. An observer shared
    /// by a third seat belongs to that third seat throughout this operation.
    pub(crate) fn update_shared_vision(&mut self, a: PlayerId, b: PlayerId, add: bool) {
        if self.vision.disabled {
            return;
        }
        let mut jobs = Jobs::default();
        for observer in self.vision.observers.iter() {
            let viewer = if observer.player == a {
                b
            } else if observer.player == b {
                a
            } else {
                continue;
            };
            jobs.enqueue(
                &mut self.vision.players,
                viewer,
                Change::Disc { observer, add },
            );
            self.vision.shared_updates += 1;
        }
        if !jobs.values.is_empty() {
            self.vision.revision += 1;
            self.apply_vision_jobs(jobs.values);
        }
    }

    pub fn shared_vision_updates(&self) -> u64 {
        self.vision.shared_updates
    }

    fn apply_vision_jobs(&mut self, mut jobs: Vec<Job>) {
        let size = (self.config.width_tiles, self.config.height_tiles);
        let overlay = match &self.terrain {
            Terrain::Map { overlay, .. } => Some(overlay),
            _ => None,
        };
        let index = WatchIndex {
            building_at_tile: &self.vision.building_at_tile,
            watched: &self.vision.building_watchers,
        };
        if jobs.len() > 1 {
            par_each_mut(&mut jobs, |job| {
                job.run(size, overlay, &index, &self.vision.human_seats)
            });
        } else {
            for job in &mut jobs {
                job.run(size, overlay, &index, &self.vision.human_seats);
            }
        }
        for job in jobs {
            for watch in job.watches {
                self.vision.apply_watch(job.player, watch);
            }
            self.vision.players.insert(job.player, job.vision);
        }
    }
}
