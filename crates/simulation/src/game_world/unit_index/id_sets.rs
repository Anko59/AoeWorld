//! Two sets of entity ids with the interface and the ascending order of a
//! `BTreeSet`: `IdList`, a sorted vector for the members of one owner, and
//! `IdTree`, pages of 64 ids for the large sets of a whole world.
use super::id_map::{IdMap, Iter, Range};
use aoe_core::EntityId;
use std::ops::RangeBounds;

#[derive(Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, serde::Serialize)]
#[serde(transparent)]
pub struct IdList(Vec<EntityId>);

impl IdList {
    pub const fn new() -> Self {
        Self(Vec::new())
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    #[inline]
    pub fn contains(&self, id: &EntityId) -> bool {
        self.0.binary_search(id).is_ok()
    }
    pub fn insert(&mut self, id: EntityId) -> bool {
        if self.0.last().is_none_or(|last| *last < id) {
            self.0.push(id);
            return true;
        }
        match self.0.binary_search(&id) {
            Ok(_) => false,
            Err(at) => {
                self.0.insert(at, id);
                true
            }
        }
    }
    pub fn remove(&mut self, id: &EntityId) -> bool {
        match self.0.binary_search(id) {
            Ok(at) => {
                self.0.remove(at);
                true
            }
            Err(_) => false,
        }
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    pub fn retain(&mut self, keep: impl FnMut(&EntityId) -> bool) {
        self.0.retain(keep);
    }
    pub fn iter(&self) -> std::slice::Iter<'_, EntityId> {
        self.0.iter()
    }
    pub fn first(&self) -> Option<&EntityId> {
        self.0.first()
    }
    pub fn last(&self) -> Option<&EntityId> {
        self.0.last()
    }
    pub fn pop_first(&mut self) -> Option<EntityId> {
        (!self.0.is_empty()).then(|| self.0.remove(0))
    }
    pub fn range(&self, range: impl RangeBounds<EntityId>) -> std::slice::Iter<'_, EntityId> {
        use std::ops::Bound::{Excluded, Included, Unbounded};
        let from = match range.start_bound() {
            Included(id) => self.0.partition_point(|at| at < id),
            Excluded(id) => self.0.partition_point(|at| at <= id),
            Unbounded => 0,
        };
        let to = match range.end_bound() {
            Included(id) => self.0.partition_point(|at| at <= id),
            Excluded(id) => self.0.partition_point(|at| at < id),
            Unbounded => self.0.len(),
        };
        self.0[from..to.max(from)].iter()
    }
    pub fn difference<'a>(&'a self, other: &'a Self) -> impl Iterator<Item = &'a EntityId> + 'a {
        self.0.iter().filter(|id| !other.contains(id))
    }
    pub fn intersection<'a>(&'a self, other: &'a Self) -> impl Iterator<Item = &'a EntityId> + 'a {
        self.0.iter().filter(|id| other.contains(id))
    }
    fn settle(&mut self) {
        if !self.0.is_sorted_by(|a, b| a < b) {
            self.0.sort_unstable();
            self.0.dedup();
        }
    }
}
impl Extend<EntityId> for IdList {
    fn extend<I: IntoIterator<Item = EntityId>>(&mut self, ids: I) {
        let ids = ids.into_iter();
        // Restoring buildings can report a few of the same ids on every
        // flush. A handful of binary searches avoids revisiting the list.
        if ids.size_hint().1.is_some_and(|n| n <= 8) {
            for id in ids {
                self.insert(id);
            }
            return;
        }
        let old = self.len();
        self.0.extend(ids);
        if self.0[old.saturating_sub(1)..].is_sorted_by(|a, b| a < b) {
            return;
        }
        if old == 0 {
            self.settle();
            return;
        }
        // Only sort the new run. Merge backwards so the old prefix can
        // stay in place, stopping as soon as the incoming run runs out.
        let mut incoming = Self(self.0.split_off(old));
        incoming.settle();
        let mut left = old;
        self.0.resize(old + incoming.len(), EntityId(0));
        let mut out = self.len();
        while let Some(&next) = incoming.last() {
            out -= 1;
            if left > 0 && self.0[left - 1] > next {
                left -= 1;
                self.0[out] = self.0[left];
            } else {
                if left > 0 && self.0[left - 1] == next {
                    left -= 1;
                }
                self.0[out] = next;
                incoming.0.pop();
            }
        }
        if left < out {
            self.0.copy_within(out.., left);
            self.0.truncate(self.len() - (out - left));
        }
    }
}
impl<'a> Extend<&'a EntityId> for IdList {
    fn extend<I: IntoIterator<Item = &'a EntityId>>(&mut self, ids: I) {
        self.extend(ids.into_iter().copied());
    }
}
impl FromIterator<EntityId> for IdList {
    fn from_iter<I: IntoIterator<Item = EntityId>>(ids: I) -> Self {
        let mut list = Self(ids.into_iter().collect());
        list.settle();
        list
    }
}
impl<const N: usize> From<[EntityId; N]> for IdList {
    fn from(ids: [EntityId; N]) -> Self {
        ids.into_iter().collect()
    }
}
impl IntoIterator for IdList {
    type Item = EntityId;
    type IntoIter = std::vec::IntoIter<EntityId>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}
impl<'a> IntoIterator for &'a IdList {
    type Item = &'a EntityId;
    type IntoIter = std::slice::Iter<'a, EntityId>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}
impl<'de> serde::Deserialize<'de> for IdList {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::<EntityId>::deserialize(deserializer).map(|ids| ids.into_iter().collect())
    }
}

#[derive(Clone, Default, Eq, PartialEq)]
pub(crate) struct IdTree(IdMap<()>);

impl IdTree {
    pub(crate) const fn new() -> Self {
        Self(IdMap::new())
    }
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    #[inline]
    pub(crate) fn contains(&self, id: &EntityId) -> bool {
        self.0.contains_key(id)
    }
    pub(crate) fn insert(&mut self, id: EntityId) -> bool {
        self.0.insert(id, ()).is_none()
    }
    pub(crate) fn remove(&mut self, id: &EntityId) -> bool {
        self.0.remove(id).is_some()
    }
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(&EntityId) -> bool) {
        self.0.retain(|id, _| keep(id));
    }
    pub(crate) fn iter(&self) -> Keys<'_> {
        Keys(self.0.iter())
    }
    pub(crate) fn range(&self, range: impl RangeBounds<EntityId>) -> KeyRange<'_> {
        KeyRange(self.0.range(range))
    }
    pub(crate) fn append(&mut self, other: &mut Self) {
        self.0.append(&mut other.0);
    }
}
#[derive(Clone)]
pub(crate) struct Keys<'a>(Iter<'a, ()>);
impl<'a> Iterator for Keys<'a> {
    type Item = &'a EntityId;
    fn next(&mut self) -> Option<&'a EntityId> {
        self.0.next().map(|(id, _)| id)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}
impl DoubleEndedIterator for Keys<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0.next_back().map(|(id, _)| id)
    }
}
impl ExactSizeIterator for Keys<'_> {}
#[derive(Clone)]
pub(crate) struct KeyRange<'a>(Range<'a, ()>);
impl<'a> Iterator for KeyRange<'a> {
    type Item = &'a EntityId;
    fn next(&mut self) -> Option<&'a EntityId> {
        self.0.next().map(|(id, _)| id)
    }
}
impl DoubleEndedIterator for KeyRange<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0.next_back().map(|(id, _)| id)
    }
}
impl std::fmt::Debug for IdTree {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}
impl Extend<EntityId> for IdTree {
    fn extend<I: IntoIterator<Item = EntityId>>(&mut self, ids: I) {
        for id in ids {
            self.insert(id);
        }
    }
}
impl<'a> Extend<&'a EntityId> for IdTree {
    fn extend<I: IntoIterator<Item = &'a EntityId>>(&mut self, ids: I) {
        self.extend(ids.into_iter().copied());
    }
}
impl FromIterator<EntityId> for IdTree {
    fn from_iter<I: IntoIterator<Item = EntityId>>(ids: I) -> Self {
        let mut set = Self::new();
        set.extend(ids);
        set
    }
}
impl IntoIterator for IdTree {
    type Item = EntityId;
    type IntoIter = std::vec::IntoIter<EntityId>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter().copied().collect::<Vec<_>>().into_iter()
    }
}
impl<'a> IntoIterator for &'a IdTree {
    type Item = &'a EntityId;
    type IntoIter = Keys<'a>;
    fn into_iter(self) -> Keys<'a> {
        self.iter()
    }
}
impl serde::Serialize for IdTree {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.iter())
    }
}
impl<'de> serde::Deserialize<'de> for IdTree {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::<EntityId>::deserialize(deserializer).map(|ids| ids.into_iter().collect())
    }
}

impl IdTree {
    pub(crate) fn storage_bytes(&self) -> usize {
        self.0.storage_bytes()
    }
}

impl IdList {
    pub(crate) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::vector;
        vector(&self.0)
    }
}
