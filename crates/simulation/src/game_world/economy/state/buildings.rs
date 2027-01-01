//! A published sighting can outlive sight or the building itself. Share its
//! record with the live index until a write, keeping ID-ordered queries and
//! the publication boundary even when a write and a read share a tick.
use super::{EntityId, GameBuilding, IdMap};
use aoe_core::PlayerId;
use std::collections::BTreeMap;
use std::ops::Index;
use std::sync::{Arc, Mutex};

type Plot = (u16, PlayerId, bool);

/// The global overview draws counts, not individual structures. Keep the
/// unrestricted counts separate from the per-player fog journals. A planned
/// building belongs only on its owner's layer.
#[derive(Debug, Default)]
struct MapSites {
    size: (i32, i32),
    sites: IdMap<Plot>,
    totals: BTreeMap<Plot, u32>,
    changed: Vec<EntityId>,
}

impl MapSites {
    fn plot(&self, b: &GameBuilding) -> Plot {
        let axis =
            |twice: i32, size: i32| (i64::from(twice) * 128 / i64::from(size)).clamp(0, 255) as u16;
        let f = b.footprint;
        let x = axis(f.min.x + f.max.x, self.size.0);
        let y = axis(f.min.y + f.max.y, self.size.1);
        (x + 256 * y, b.player, b.is_unstarted())
    }

    fn add(&mut self, id: EntityId, plot: Plot) {
        self.sites.insert(id, plot);
        *self.totals.entry(plot).or_default() += 1;
    }

    fn refresh(&mut self, buildings: &Buildings) {
        while let Some(id) = self.changed.pop() {
            let new = buildings.get(&id).map(|b| self.plot(b));
            if self.sites.get(&id).copied() == new {
                continue;
            }
            if let Some(old) = self.sites.remove(&id) {
                let count = self.totals.entry(old).or_default();
                *count -= 1;
                if *count == 0 {
                    self.totals.remove(&old);
                }
            }
            if let Some(plot) = new {
                self.add(id, plot);
            }
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Buildings(IdMap<Arc<GameBuilding>>, Mutex<Option<MapSites>>);

impl Buildings {
    fn revise(&mut self, id: EntityId) {
        let cache = self.1.get_mut().unwrap_or_else(|e| e.into_inner());
        if let Some(m) = cache {
            // A spectator can disconnect and never ask for another map.
            if m.changed.len() >= 262_144 {
                *cache = None;
            } else {
                m.changed.push(id);
            }
        }
    }

    pub(crate) fn overview(&self, size: (i32, i32), viewer: PlayerId) -> Vec<(u16, PlayerId, u32)> {
        let mut cache = self.1.lock().unwrap_or_else(|e| e.into_inner());
        if cache.as_ref().is_some_and(|m| m.size != size) {
            *cache = None;
        }
        let map = cache.get_or_insert_with(|| {
            let mut map = MapSites {
                size,
                ..Default::default()
            };
            for (&id, b) in self.0.iter() {
                map.add(id, map.plot(b));
            }
            map
        });
        map.refresh(self);
        map.totals
            .iter()
            .filter_map(|(&(cell, owner, private), &n)| {
                (!private || owner == viewer).then_some((cell, owner, n))
            })
            .collect()
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn contains_key(&self, id: &EntityId) -> bool {
        self.0.contains_key(id)
    }

    pub(crate) fn get(&self, id: &EntityId) -> Option<&GameBuilding> {
        self.shared(id).map(Arc::as_ref)
    }

    pub(crate) fn shared(&self, id: &EntityId) -> Option<&Arc<GameBuilding>> {
        self.0.get(id)
    }

    pub(crate) fn get_mut(&mut self, id: &EntityId) -> Option<&mut GameBuilding> {
        self.revise(*id);
        self.0.get_mut(id).map(Arc::make_mut)
    }

    pub(crate) fn insert(&mut self, id: EntityId, building: GameBuilding) {
        self.revise(id);
        self.0.insert(id, Arc::new(building));
    }

    pub(crate) fn remove(&mut self, id: &EntityId) -> Option<GameBuilding> {
        self.revise(*id);
        self.0.remove(id).map(Arc::unwrap_or_clone)
    }

    pub(crate) fn keys(
        &self,
    ) -> impl DoubleEndedIterator<Item = &EntityId> + ExactSizeIterator + Clone {
        self.0.keys()
    }

    pub(crate) fn values(
        &self,
    ) -> impl DoubleEndedIterator<Item = &GameBuilding> + ExactSizeIterator + Clone {
        self.0.values().map(Arc::as_ref)
    }

    #[track_caller]
    pub(crate) fn par_filter_map<R: Send>(
        &self,
        f: impl Fn(EntityId, &GameBuilding) -> Option<R> + Sync + Send,
    ) -> Vec<R> {
        self.0.par_filter_map(|id, b| f(id, b))
    }

    pub(crate) fn storage_bytes(&self) -> usize {
        let map = self.1.lock().unwrap_or_else(|e| e.into_inner());
        let extra = map.as_ref().map_or(0, |m| {
            m.sites.storage_bytes()
                + m.changed.capacity() * size_of::<EntityId>()
                + m.totals.len() * size_of::<(Plot, u32)>()
        });
        self.0.storage_bytes()
            + self.0.len() * (size_of::<GameBuilding>() + 2 * size_of::<usize>())
            + extra
    }
}

impl Index<&EntityId> for Buildings {
    type Output = GameBuilding;

    fn index(&self, id: &EntityId) -> &GameBuilding {
        &self.0[id]
    }
}
