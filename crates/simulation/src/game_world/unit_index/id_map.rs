//! A map from entity id to a value with the interface and the ascending order
//! of a `BTreeMap`, but found by arithmetic: 64 ids share a page, 64 pages a
//! block. A lookup reads one page header and one value instead of walking four
//! or five tree nodes. Ids are allocated sequentially, so pages are well used;
//! the few ids far above (recruited herd animals) stay in an ordered map.
//! For maps of the whole world or a whole realm: each range of 4,096 ids it
//! touches costs two kilobytes, so the few people of one building or one
//! office are better kept in a `BTreeMap`.
use aoe_core::EntityId;
use std::collections::BTreeMap;
use std::ops::{Bound, RangeBounds};

mod common;
mod entry;
#[cfg(test)]
mod tests;
mod walk;
pub(crate) use entry::Entry;
pub(crate) use walk::{Iter, Range};

const HIGH: u32 = crate::game_world::wildlife::HERD_RECRUIT_ID_START;

#[derive(Clone)]
struct Page<V> {
    mask: u64,
    items: Vec<(EntityId, V)>,
}

impl<V> Page<V> {
    #[inline]
    fn insert(&mut self, at: usize, item: (EntityId, V)) {
        // Large office records are usually alone in their page. Avoid
        // allocating four of them together on the first insert. Ordinary
        // small records still grow geometrically from the start.
        if size_of::<(EntityId, V)>() >= 256 && self.items.len() < 2 {
            self.items.reserve_exact(1);
        }
        self.items.insert(at, item);
    }

    #[inline]
    fn release_large_buffer(&mut self) {
        // ID ranges age out as units and buildings disappear. Bound the
        // retained space per vacant page without reallocating small lists
        // on every change of task. A bulk clear still reuses all pages.
        debug_assert!(self.items.is_empty());
        if self.items.capacity() * size_of::<(EntityId, V)>() >= 4096 {
            self.items = Vec::new();
        }
    }

    #[inline]
    fn rank(&self, bit: u32) -> usize {
        (self.mask & ((1u64 << bit) - 1)).count_ones() as usize
    }
    #[inline]
    fn holds(&self, bit: u32) -> bool {
        self.mask >> bit & 1 != 0
    }
}

#[derive(Clone)]
struct Block<V> {
    used: u64,
    pages: [Page<V>; 64],
}

impl<V> Block<V> {
    fn new() -> Box<Self> {
        Box::new(Self {
            used: 0,
            pages: std::array::from_fn(|_| Page {
                mask: 0,
                items: Vec::new(),
            }),
        })
    }
}

#[derive(Clone)]
pub(crate) struct IdMap<V> {
    blocks: Vec<Option<Box<Block<V>>>>,
    low: usize,
    high: BTreeMap<EntityId, V>,
}

#[inline]
fn split(id: EntityId) -> (usize, usize, u32) {
    ((id.0 >> 12) as usize, (id.0 >> 6 & 63) as usize, id.0 & 63)
}

impl<V> Default for IdMap<V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V> IdMap<V> {
    pub(crate) const fn new() -> Self {
        Self {
            blocks: Vec::new(),
            low: 0,
            high: BTreeMap::new(),
        }
    }
    pub(crate) fn len(&self) -> usize {
        self.low + self.high.len()
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// `f` of every entry in ascending order, a block of ids a task.
    #[track_caller]
    pub(crate) fn par_filter_map<R: Send>(
        &self,
        f: impl Fn(EntityId, &V) -> Option<R> + Sync + Send,
    ) -> Vec<R>
    where
        V: Sync,
    {
        // The separate high-id tree is visited on the caller. Retained
        // empty blocks and sparse ids must not buy additional workers.
        let participants = self.low / 1024;
        if participants < 2 {
            return self
                .iter()
                .filter_map(|(id, value)| f(*id, value))
                .collect();
        }
        let blocks: Vec<&Block<V>> = self
            .blocks
            .iter()
            .flatten()
            .filter(|b| b.used != 0)
            .map(|b| &**b)
            .collect();
        let grain = blocks.len().div_ceil(participants).max(1);
        let parts = crate::game_world::parallel::map_with_grain(&blocks, grain, |block| {
            let mut out = Vec::new();
            let mut used = block.used;
            while used != 0 {
                let page = &block.pages[used.trailing_zeros() as usize];
                out.extend(page.items.iter().filter_map(|(id, value)| f(*id, value)));
                used &= used - 1;
            }
            out
        });
        let mut out = Vec::with_capacity(parts.iter().map(Vec::len).sum::<usize>() + 8);
        out.extend(parts.into_iter().flatten());
        out.extend(self.high.iter().filter_map(|(id, value)| f(*id, value)));
        out
    }
    pub(crate) fn clear(&mut self) {
        // Keep the pages: most maps fill again with the same ids.
        for block in self.blocks.iter_mut().flatten() {
            let mut used = std::mem::take(&mut block.used);
            while used != 0 {
                let page = &mut block.pages[used.trailing_zeros() as usize];
                page.mask = 0;
                page.items.clear();
                used &= used - 1;
            }
        }
        self.low = 0;
        self.high.clear();
    }
    #[inline]
    fn page(&self, id: EntityId) -> Option<(&Page<V>, u32)> {
        let (block, page, bit) = split(id);
        Some((&self.blocks.get(block)?.as_ref()?.pages[page], bit))
    }
    #[inline]
    pub(crate) fn get(&self, id: &EntityId) -> Option<&V> {
        if id.0 >= HIGH {
            return self.high.get(id);
        }
        let (page, bit) = self.page(*id)?;
        page.holds(bit).then(|| &page.items[page.rank(bit)].1)
    }
    #[inline]
    pub(crate) fn contains_key(&self, id: &EntityId) -> bool {
        if id.0 >= HIGH {
            return self.high.contains_key(id);
        }
        self.page(*id).is_some_and(|(page, bit)| page.holds(bit))
    }
    #[inline]
    pub(crate) fn get_mut(&mut self, id: &EntityId) -> Option<&mut V> {
        if id.0 >= HIGH {
            return self.high.get_mut(id);
        }
        let (block, page, bit) = split(*id);
        let page = &mut self.blocks.get_mut(block)?.as_mut()?.pages[page];
        if !page.holds(bit) {
            return None;
        }
        let at = page.rank(bit);
        Some(&mut page.items[at].1)
    }
    pub(crate) fn insert(&mut self, id: EntityId, value: V) -> Option<V> {
        if id.0 >= HIGH {
            return self.high.insert(id, value);
        }
        let (block, page, bit) = split(id);
        if block >= self.blocks.len() {
            self.blocks.resize_with(block + 1, || None);
        }
        let block = self.blocks[block].get_or_insert_with(Block::new);
        block.used |= 1 << page;
        let page = &mut block.pages[page];
        let at = page.rank(bit);
        if page.holds(bit) {
            return Some(std::mem::replace(&mut page.items[at].1, value));
        }
        page.mask |= 1 << bit;
        page.insert(at, (id, value));
        self.low += 1;
        None
    }
    pub(crate) fn remove(&mut self, id: &EntityId) -> Option<V> {
        self.remove_entry(id).map(|(_, value)| value)
    }
    pub(crate) fn remove_entry(&mut self, id: &EntityId) -> Option<(EntityId, V)> {
        if id.0 >= HIGH {
            return self.high.remove_entry(id);
        }
        let (block, at_page, bit) = split(*id);
        let block = self.blocks.get_mut(block)?.as_mut()?;
        let page = &mut block.pages[at_page];
        if !page.holds(bit) {
            return None;
        }
        let at = page.rank(bit);
        page.mask &= !(1 << bit);
        let removed = page.items.remove(at);
        if page.mask == 0 {
            block.used &= !(1 << at_page);
            page.release_large_buffer();
        }
        self.low -= 1;
        Some(removed)
    }
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(&EntityId, &mut V) -> bool) {
        for block in self.blocks.iter_mut().flatten() {
            let mut used = block.used;
            while used != 0 {
                let at = used.trailing_zeros();
                used &= used - 1;
                let page = &mut block.pages[at as usize];
                let (before, mask) = (page.items.len(), &mut page.mask);
                page.items.retain_mut(|(id, value)| {
                    let kept = keep(id, value);
                    if !kept {
                        *mask &= !(1 << (id.0 & 63));
                    }
                    kept
                });
                self.low -= before - page.items.len();
                if page.mask == 0 {
                    block.used &= !(1 << at);
                    page.release_large_buffer();
                }
            }
        }
        self.high.retain(keep);
    }
    pub(crate) fn entry(&mut self, id: EntityId) -> Entry<'_, V> {
        Entry { map: self, id }
    }
    /// The value of `id`, which `make` provides when there is none.
    fn place(&mut self, id: EntityId, make: impl FnOnce() -> V) -> &mut V {
        if id.0 >= HIGH {
            return self.high.entry(id).or_insert_with(make);
        }
        let (block, page, bit) = split(id);
        if block >= self.blocks.len() {
            self.blocks.resize_with(block + 1, || None);
        }
        let block = self.blocks[block].get_or_insert_with(Block::new);
        let slot = &mut block.pages[page];
        let at = slot.rank(bit);
        if !slot.holds(bit) {
            slot.insert(at, (id, make()));
            slot.mask |= 1 << bit;
            block.used |= 1 << page;
            self.low += 1;
        }
        &mut slot.items[at].1
    }
    pub(crate) fn iter(&self) -> Iter<'_, V> {
        Iter {
            map: self,
            front: [].iter(),
            next: Some(0),
            back: [].iter(),
            last: self.blocks.len() * 64,
            low: self.low,
            high: self.high.iter(),
        }
    }
    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = (&EntityId, &mut V)> {
        self.blocks
            .iter_mut()
            .flatten()
            .filter(|block| block.used != 0)
            .flat_map(|block| block.pages.iter_mut())
            .flat_map(|page| page.items.iter_mut())
            .map(|(id, value)| (&*id, value))
            .chain(self.high.iter_mut())
    }
    pub(crate) fn keys(
        &self,
    ) -> impl DoubleEndedIterator<Item = &EntityId> + ExactSizeIterator + Clone {
        self.iter().map(|(id, _)| id)
    }
    pub(crate) fn values(&self) -> impl DoubleEndedIterator<Item = &V> + ExactSizeIterator + Clone {
        self.iter().map(|(_, value)| value)
    }
    pub(crate) fn values_mut(&mut self) -> impl Iterator<Item = &mut V> {
        self.iter_mut().map(|(_, value)| value)
    }
    pub(crate) fn into_keys(self) -> impl Iterator<Item = EntityId> {
        self.into_iter().map(|(id, _)| id)
    }
    /// The first used page at or after `from` (counted over all blocks).
    fn page_from(&self, from: usize) -> Option<usize> {
        let mut block = from / 64;
        let mut skip = from % 64;
        while let Some(slot) = self.blocks.get(block) {
            let used = slot.as_ref().map_or(0, |b| b.used) >> skip;
            if used != 0 {
                return Some(block * 64 + skip + used.trailing_zeros() as usize);
            }
            block += 1;
            skip = 0;
        }
        None
    }
    /// The last used page before `to`.
    fn page_before(&self, to: usize) -> Option<usize> {
        let mut to = to.min(self.blocks.len() * 64);
        while to > 0 {
            let (block, bit) = ((to - 1) / 64, (to - 1) % 64);
            let used = self.blocks[block].as_ref().map_or(0, |b| b.used) << (63 - bit);
            if used != 0 {
                return Some(block * 64 + bit - used.leading_zeros() as usize);
            }
            to = block * 64;
        }
        None
    }
    fn page_items(&self, page: usize) -> &[(EntityId, V)] {
        self.blocks[page / 64]
            .as_ref()
            .map_or(&[], |block| &block.pages[page % 64].items)
    }
    fn at_or_after(&self, id: u32) -> Option<(&EntityId, &V)> {
        if id >= HIGH {
            return self.high.range(EntityId(id)..).next();
        }
        let (block, page, bit) = split(EntityId(id));
        if let Some(Some(b)) = self.blocks.get(block) {
            let page = &b.pages[page];
            if page.mask >> bit != 0 {
                let (id, value) = &page.items[page.rank(bit)];
                return Some((id, value));
            }
        }
        match self.page_from((id >> 6) as usize + 1) {
            Some(page) => self.page_items(page).first().map(|(id, value)| (id, value)),
            None => self.high.iter().next(),
        }
    }
    fn at_or_before(&self, id: u32) -> Option<(&EntityId, &V)> {
        if id >= HIGH
            && let Some(found) = self.high.range(..=EntityId(id)).next_back()
        {
            return Some(found);
        }
        let id = id.min(HIGH - 1);
        let (block, page, bit) = split(EntityId(id));
        if let Some(Some(b)) = self.blocks.get(block) {
            let page = &b.pages[page];
            let below = page.mask << (63 - bit);
            if below != 0 {
                let (id, value) = &page.items[below.count_ones() as usize - 1];
                return Some((id, value));
            }
        }
        let page = self.page_before((id >> 6) as usize)?;
        self.page_items(page).last().map(|(id, value)| (id, value))
    }
    pub(crate) fn range(&self, range: impl RangeBounds<EntityId>) -> Range<'_, V> {
        let from = match range.start_bound() {
            Bound::Included(id) => u64::from(id.0),
            Bound::Excluded(id) => u64::from(id.0) + 1,
            Bound::Unbounded => 0,
        };
        let to = match range.end_bound() {
            Bound::Included(id) => u64::from(id.0) + 1,
            Bound::Excluded(id) => u64::from(id.0),
            Bound::Unbounded => 1 << 32,
        };
        Range {
            map: self,
            from,
            to,
        }
    }
    pub(crate) fn first_key_value(&self) -> Option<(&EntityId, &V)> {
        self.at_or_after(0)
    }
    pub(crate) fn pop_first(&mut self) -> Option<(EntityId, V)> {
        let id = *self.first_key_value()?.0;
        self.remove_entry(&id)
    }
    pub(crate) fn append(&mut self, other: &mut Self) {
        self.extend(std::mem::take(other));
    }
}

impl<V> IdMap<V> {
    /// Empty pages can still have spare item capacity after removals.
    pub(crate) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::{tree, vector};
        vector(&self.blocks)
            + tree(&self.high)
            + self
                .blocks
                .iter()
                .flatten()
                .map(|block| {
                    size_of::<Block<V>>()
                        + block
                            .pages
                            .iter()
                            .map(|page| vector(&page.items))
                            .sum::<usize>()
                })
                .sum::<usize>()
    }
}
