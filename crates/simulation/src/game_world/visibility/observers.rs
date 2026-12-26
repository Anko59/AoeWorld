//! Current observer of every unit, building and animal, indexed by entity id.
//! Ids are allocated sequentially, so a flat vector replaces the ordered map
//! on the per-mover path. Herd recruits use sparse identities and slots.
use super::Observer;
use crate::game_world::IdMap;
use crate::game_world::wildlife::HERD_RECRUIT_ID_START;
use aoe_core::EntityId;

#[derive(Debug, Default)]
pub(super) struct Observers {
    slots: Vec<Option<Observer>>,
    herd_recruits: IdMap<Observer>,
}

impl Observers {
    pub(super) fn get(&self, id: &EntityId) -> Option<Observer> {
        if id.0 < HERD_RECRUIT_ID_START {
            self.slots.get(id.0 as usize).copied().flatten()
        } else {
            self.herd_recruits.get(id).copied()
        }
    }

    pub(super) fn insert(&mut self, id: EntityId, observer: Observer) {
        if id.0 >= HERD_RECRUIT_ID_START {
            self.herd_recruits.insert(id, observer);
            return;
        }
        let at = id.0 as usize;
        if at >= self.slots.len() {
            self.slots.resize(at + 1, None);
        }
        self.slots[at] = Some(observer);
    }

    pub(super) fn remove(&mut self, id: &EntityId) -> Option<Observer> {
        if id.0 < HERD_RECRUIT_ID_START {
            self.slots.get_mut(id.0 as usize)?.take()
        } else {
            self.herd_recruits.remove(id)
        }
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = Observer> + '_ {
        self.slots
            .iter()
            .flatten()
            .chain(self.herd_recruits.values())
            .copied()
    }

    pub(super) fn clear(&mut self) {
        self.slots.clear();
        self.herd_recruits.clear();
    }
}

/// Distant AI seats receive one report per occupied five-tile square
/// and sight radius. A viewer shares a square across its own forces.
/// A human viewer always receives the raw observer.
#[derive(Debug, Default)]
pub(super) struct Scouts {
    counts: std::collections::HashMap<
        (i32, i32, i32),
        u32,
        std::hash::BuildHasherDefault<super::TileHasher>,
    >,
    pub(super) saved: u64,
}

use super::change::Change;
use aoe_core::TileCoord;

impl Scouts {
    pub(super) fn clear(&mut self) {
        self.counts.clear();
    }

    fn square(mut eye: Observer, size: (i32, i32)) -> Observer {
        let middle = |x: i32, limit: i32| (x.div_euclid(5) * 5 + 2).min(limit - 1);
        eye.center = TileCoord::new(middle(eye.center.x, size.0), middle(eye.center.y, size.1));
        eye
    }

    /// True if this report changes whether a sector has eyes.
    fn report(&mut self, eye: Observer, add: bool) -> bool {
        let key = (eye.center.x, eye.center.y, i32::from(eye.los));
        if add {
            let count = self.counts.entry(key).or_default();
            *count += 1;
            *count == 1
        } else {
            let Some(count) = self.counts.get_mut(&key) else {
                // A report already gone cannot remove a second vision disc.
                return false;
            };
            *count -= 1;
            if *count > 0 {
                return false;
            }
            self.counts.remove(&key);
            true
        }
    }

    pub(super) fn project(&mut self, change: Change, size: (i32, i32)) -> Option<Change> {
        let projected = match change {
            Change::Disc { observer, add } if observer.los >= 4 => {
                let observer = Self::square(observer, size);
                self.report(observer, add)
                    .then_some(Change::Disc { observer, add })
            }
            Change::Edge { old, new } if old.los >= 4 => {
                let (old, new) = (Self::square(old, size), Self::square(new, size));
                if old == new {
                    None
                } else {
                    match (self.report(old, false), self.report(new, true)) {
                        (true, true) => Some(Change::Edge { old, new }),
                        (true, false) => Some(Change::Disc {
                            observer: old,
                            add: false,
                        }),
                        (false, true) => Some(Change::Disc {
                            observer: new,
                            add: true,
                        }),
                        _ => None,
                    }
                }
            }
            _ => Some(change),
        };
        self.saved += u64::from(projected.is_none());
        projected
    }
}

impl Observers {
    pub(super) fn storage_bytes(&self) -> usize {
        crate::game_world::changes::memory::vector(&self.slots) + self.herd_recruits.storage_bytes()
    }
}

impl Scouts {
    pub(super) fn storage_bytes(&self) -> usize {
        crate::game_world::changes::memory::hash(&self.counts)
    }
}
