//! The common traits: an `IdMap` compares, prints, saves and collects like the
//! ordered map it stands for.
use super::{IdMap, Iter};
use aoe_core::EntityId;
use std::collections::BTreeMap;
use std::ops::Index;

impl<V> Index<&EntityId> for IdMap<V> {
    type Output = V;
    fn index(&self, id: &EntityId) -> &V {
        // An id that is not there panics, as it does in the ordered map.
        self.get(id).unwrap_or_else(|| &self.high[id])
    }
}
impl<V> Extend<(EntityId, V)> for IdMap<V> {
    fn extend<I: IntoIterator<Item = (EntityId, V)>>(&mut self, items: I) {
        for (id, value) in items {
            self.insert(id, value);
        }
    }
}
impl<'a, V: Copy> Extend<(&'a EntityId, &'a V)> for IdMap<V> {
    fn extend<I: IntoIterator<Item = (&'a EntityId, &'a V)>>(&mut self, items: I) {
        for (&id, &value) in items {
            self.insert(id, value);
        }
    }
}
impl<V> FromIterator<(EntityId, V)> for IdMap<V> {
    fn from_iter<I: IntoIterator<Item = (EntityId, V)>>(items: I) -> Self {
        let mut map = Self::new();
        map.extend(items);
        map
    }
}
impl<V, const N: usize> From<[(EntityId, V); N]> for IdMap<V> {
    fn from(items: [(EntityId, V); N]) -> Self {
        items.into_iter().collect()
    }
}
impl<V> IntoIterator for IdMap<V> {
    type Item = (EntityId, V);
    type IntoIter = std::vec::IntoIter<(EntityId, V)>;
    fn into_iter(self) -> Self::IntoIter {
        let mut all = Vec::with_capacity(self.len());
        for block in self.blocks.into_iter().flatten() {
            for page in block.pages {
                all.extend(page.items);
            }
        }
        all.extend(self.high);
        all.into_iter()
    }
}
impl<'a, V> IntoIterator for &'a IdMap<V> {
    type Item = (&'a EntityId, &'a V);
    type IntoIter = Iter<'a, V>;
    fn into_iter(self) -> Iter<'a, V> {
        self.iter()
    }
}
impl<'a, V> IntoIterator for &'a mut IdMap<V> {
    type Item = (&'a EntityId, &'a mut V);
    type IntoIter = Box<dyn Iterator<Item = (&'a EntityId, &'a mut V)> + 'a>;
    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.iter_mut())
    }
}
impl<V: std::fmt::Debug> std::fmt::Debug for IdMap<V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}
impl<V: PartialEq> PartialEq for IdMap<V> {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().eq(other.iter())
    }
}
impl<V: Eq> Eq for IdMap<V> {}
impl<V: serde::Serialize> serde::Serialize for IdMap<V> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.iter())
    }
}
impl<'de, V: serde::Deserialize<'de>> serde::Deserialize<'de> for IdMap<V> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        BTreeMap::<EntityId, V>::deserialize(deserializer).map(|map| map.into_iter().collect())
    }
}
