//! Walking an `IdMap` in ascending id order, from both ends.
use super::IdMap;
use aoe_core::EntityId;

pub(crate) struct Iter<'a, V> {
    pub(super) map: &'a IdMap<V>,
    pub(super) front: std::slice::Iter<'a, (EntityId, V)>,
    pub(super) next: Option<usize>,
    pub(super) back: std::slice::Iter<'a, (EntityId, V)>,
    pub(super) last: usize,
    pub(super) low: usize,
    pub(super) high: std::collections::btree_map::Iter<'a, EntityId, V>,
}
impl<V> Clone for Iter<'_, V> {
    fn clone(&self) -> Self {
        Self {
            map: self.map,
            front: self.front.clone(),
            next: self.next,
            back: self.back.clone(),
            last: self.last,
            low: self.low,
            high: self.high.clone(),
        }
    }
}
impl<'a, V> Iterator for Iter<'a, V> {
    type Item = (&'a EntityId, &'a V);
    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.low == 0 {
            return self.high.next();
        }
        self.low -= 1;
        loop {
            if let Some((id, value)) = self.front.next() {
                return Some((id, value));
            }
            let page = self.map.page_from(self.next?)?;
            self.next = Some(page + 1);
            self.front = self.map.page_items(page).iter();
        }
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.low + self.high.len();
        (left, Some(left))
    }
}
impl<V> DoubleEndedIterator for Iter<'_, V> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if let Some(found) = self.high.next_back() {
            return Some(found);
        }
        if self.low == 0 {
            return None;
        }
        self.low -= 1;
        loop {
            if let Some((id, value)) = self.back.next_back() {
                return Some((id, value));
            }
            let page = self.map.page_before(self.last)?;
            self.last = page;
            self.back = self.map.page_items(page).iter();
        }
    }
}
impl<V> ExactSizeIterator for Iter<'_, V> {}

pub(crate) struct Range<'a, V> {
    pub(super) map: &'a IdMap<V>,
    pub(super) from: u64,
    pub(super) to: u64,
}
impl<V> Clone for Range<'_, V> {
    fn clone(&self) -> Self {
        Self { ..*self }
    }
}
impl<'a, V> Iterator for Range<'a, V> {
    type Item = (&'a EntityId, &'a V);
    fn next(&mut self) -> Option<Self::Item> {
        if self.from >= self.to {
            return None;
        }
        let found = self
            .map
            .at_or_after(self.from as u32)
            .filter(|(id, _)| u64::from(id.0) < self.to);
        self.from = found.map_or(self.to, |(id, _)| u64::from(id.0) + 1);
        found
    }
}
impl<V> DoubleEndedIterator for Range<'_, V> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.from >= self.to {
            return None;
        }
        let found = self
            .map
            .at_or_before((self.to - 1) as u32)
            .filter(|(id, _)| u64::from(id.0) >= self.from);
        self.to = found.map_or(self.from, |(id, _)| u64::from(id.0));
        found
    }
}
