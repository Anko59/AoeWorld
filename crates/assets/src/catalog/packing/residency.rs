//! Bounded native-frame residency in paired colour and owner-mask pages.
use super::{MAX_FRAME_EXTENT, MAX_LOGICAL_PAGES, PAGE_SIDE, Placement};

/// The native atlas is packed in 16 × 8 pixel steps. Queue writes
/// accept tight RGBA rows. Every cell has two pixels of transparent
/// padding along each edge, and occupies at least 32 × 32 pixels.
pub const COLUMN: u16 = 16;
pub const ROW: u16 = 8;
pub const GUTTER: u16 = 2;
const COLS: usize = (PAGE_SIDE / COLUMN) as usize;
const ROWS: usize = (PAGE_SIDE / ROW) as usize;
const _: () = assert!(COLS == u128::BITS as usize);

/// Exact padded extent used for reservations, pixel composition and upload.
pub fn tile_size(size: [u16; 2]) -> Result<[u16; 2], &'static str> {
    if size
        .into_iter()
        .any(|side| side == 0 || side > MAX_FRAME_EXTENT)
    {
        return Err("invalid native frame dimensions");
    }
    Ok(padded_size(size))
}

fn padded_size([w, h]: [u16; 2]) -> [u16; 2] {
    [
        ((w + 2 * GUTTER).div_ceil(COLUMN) * COLUMN).max(32),
        ((h + 2 * GUTTER).div_ceil(ROW) * ROW).max(32),
    ]
}

pub struct Reservation {
    pub placement: Option<Placement>,
    /// Every removed key is returned, even when protected cells prevent a fit.
    pub evicted: Vec<u64>,
}
struct Entry {
    placement: Placement,
    touched: u64,
    protected: u64,
}
impl Entry {
    fn pinned(&self, frame: u64) -> bool {
        self.protected != 0 && frame.saturating_sub(self.protected) < 3
    }
}
pub struct FrameCache {
    base: u16,
    layers: u16,
    limit: u16,
    occupied: Vec<[u128; ROWS]>,
    entries: Vec<(u64, Entry)>,
    frame: u64,
    // A failed search for any eviction candidate holds for every shape
    // until the next frame or the admission of an unprotected cell.
    all_pinned: bool,
    // At a given width, starts at or above this height cannot fit
    // until a rectangle is released or we add another page.
    no_space: [usize; COLS + 1],
    // Oldest untouched allocations of each padded size are at the end.
    // The snapshots can become stale, so admission verifies the key,
    // age and shape again before reusing a placement.
    cold: std::collections::BTreeMap<[u16; 2], Vec<(u64, u64)>>,
}

fn span(size: [u16; 2]) -> (usize, usize) {
    let [width, height] = padded_size(size);
    (usize::from(width / COLUMN), usize::from(height / ROW))
}
fn mask(width: usize, x: usize) -> u128 {
    if width == COLS {
        u128::MAX
    } else {
        ((1_u128 << width) - 1) << x
    }
}

impl FrameCache {
    /// The renderer supplies its existing physical layer limit. Additional
    /// colour/mask pairs begin at an even layer after the eight base layers.
    pub fn new(base: u16, pairs: u16, limit: u16) -> Result<Self, &'static str> {
        let layers = pairs
            .checked_mul(2)
            .and_then(|n| base.checked_add(n))
            .ok_or("invalid native cache budget")?;
        if base < 8
            || !base.is_multiple_of(2)
            || pairs == 0
            || layers > limit
            || usize::from(limit) > MAX_LOGICAL_PAGES
        {
            return Err("invalid native cache budget");
        }
        Ok(Self {
            base,
            layers,
            limit,
            occupied: vec![[0; ROWS]; usize::from(pairs)],
            entries: Vec::new(),
            frame: 1,
            all_pinned: false,
            no_space: [ROWS + 1; COLS + 1],
            cold: Default::default(),
        })
    }
    pub fn layer_count(&self) -> u16 {
        self.layers
    }

    /// Forget every cell and keep the layers: their pixels are gone.
    pub fn clear(&mut self) {
        self.occupied.fill([0; ROWS]);
        self.entries.clear();
        self.cold.clear();
        self.no_space.fill(ROWS + 1);
        self.all_pinned = false;
    }

    /// Add space for visible cells without relocating any existing pixels.
    /// The caller must have permission to resize the renderer's atlas.
    pub fn grow(&mut self) -> bool {
        let pairs = self.occupied.len();
        let maximum = usize::from((self.limit - self.base) / 2);
        if pairs >= maximum {
            return false;
        }
        let next = (pairs * 2).min(maximum);
        self.occupied.resize(next, [0; ROWS]);
        self.no_space.fill(ROWS + 1);
        self.layers = self.base + next as u16 * 2;
        true
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    /// Owned allocations; allocator bookkeeping is excluded.
    pub fn metadata_bytes(&self) -> usize {
        self.occupied.capacity() * std::mem::size_of::<[u128; ROWS]>()
            + self.entries.capacity() * std::mem::size_of::<(u64, Entry)>()
            + self
                .cold
                .values()
                .map(|list| {
                    std::mem::size_of::<([u16; 2], Vec<(u64, u64)>)>()
                        + list.capacity() * std::mem::size_of::<(u64, u64)>()
                })
                .sum::<usize>()
    }
    pub fn lookup(&self, key: u64) -> Option<Placement> {
        self.index(key)
            .ok()
            .map(|index| self.entries[index].1.placement)
    }
    // Residency is physically bounded by atlas tiles. A sorted contiguous
    // inventory keeps lookups logarithmic without per-node allocations.
    fn index(&self, key: u64) -> Result<usize, usize> {
        self.entries.binary_search_by_key(&key, |(key, _)| *key)
    }
    /// Protect current demand before admission. A cell remains pinned through
    /// three frames, including the last frame in which it was required.
    pub fn begin_frame(&mut self, required: &[u64]) {
        self.frame = self.frame.wrapping_add(1);
        self.all_pinned = false;
        if self.frame.is_multiple_of(256) {
            // Bound stale shape lists across repeated camera changes.
            self.cold.clear();
        }
        if self.frame == 0 {
            self.frame = 1;
            for (_, entry) in &mut self.entries {
                entry.touched = 0;
                entry.protected = 0;
            }
        }
        self.protect(required);
    }
    /// Mark the cells used by a successfully presented frame without advancing
    /// the turn. This includes animation fallbacks admitted during that turn.
    pub fn protect(&mut self, used: &[u64]) {
        for key in used {
            if let Ok(index) = self.index(*key) {
                let entry = &mut self.entries[index].1;
                entry.protected = self.frame;
                entry.touched = self.frame;
            }
        }
    }
    fn space(&mut self, size: [u16; 2]) -> Option<Placement> {
        let (width, height) = span(size);
        if height >= self.no_space[width] {
            return None;
        }
        for (page, rows) in self.occupied.iter().enumerate() {
            let mut y = 0;
            'search: while y + height <= ROWS {
                // Starting at the bottom means a failed set of rows
                // excludes all starts up to the first of those rows.
                let mut free = u128::MAX;
                for line in (y..y + height).rev() {
                    free &= !rows[line];
                    if free == 0 {
                        y = line + 1;
                        continue 'search;
                    }
                }
                let mut covered = 1;
                while covered < width && free != 0 {
                    let step = covered.min(width - covered);
                    free &= free >> step;
                    covered += step;
                }
                if free != 0 {
                    let x = free.trailing_zeros() as u16;
                    return Some(Placement {
                        page: self.base + page as u16 * 2,
                        x: x * COLUMN + GUTTER,
                        y: y as u16 * ROW + GUTTER,
                        width: size[0],
                        height: size[1],
                    });
                }
                y += 1;
            }
        }
        for limit in &mut self.no_space[width..] {
            *limit = (*limit).min(height);
        }
        None
    }
    fn mark(&mut self, placement: Placement, occupied: bool) {
        let page = usize::from((placement.page - self.base) / 2);
        let x = usize::from((placement.x - GUTTER) / COLUMN);
        let y = usize::from((placement.y - GUTTER) / ROW);
        let (width, height) = span([placement.width, placement.height]);
        if !occupied {
            self.no_space.fill(ROWS + 1);
        }
        let bits = mask(width, x);
        for row in &mut self.occupied[page][y..y + height] {
            if occupied {
                *row |= bits;
            } else {
                *row &= !bits;
            }
        }
    }
    // One eviction did not open a rectangle. Removing a longer prefix
    // of the same (last use, key) order can only increase the free area.
    // Probe progressively longer prefixes, then find the first fit. Only
    // change occupancy during probes. Compact the inventory once, keeping
    // every entry after that prefix at its exact old address.
    fn reclaim_more(&mut self, size: [u16; 2], evicted: &mut Vec<u64>) -> bool {
        let mut order: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, (_, e))| !e.pinned(self.frame))
            .map(|(i, (key, e))| (e.touched, *key, i))
            .collect();
        if order.is_empty() {
            return false;
        }
        order.sort_unstable();
        let mut freed: usize = 0;
        let mut failed = 0;
        let mut fits = None;
        let mut probe = 1;
        loop {
            let release = probe > freed;
            for &(_, _, index) in &order[freed.min(probe)..freed.max(probe)] {
                self.mark(self.entries[index].1.placement, !release);
            }
            freed = probe;
            if self.space(size).is_some() {
                fits = Some(freed);
            } else {
                failed = freed;
            }
            probe = match fits {
                None if freed == order.len() => break,
                None => (freed * 2).min(order.len()),
                Some(end) if failed + 1 == end && freed == end => break,
                Some(end) => failed + (end - failed).div_ceil(2),
            };
        }
        evicted.extend(order[..freed].iter().map(|&(_, key, _)| key));
        let (stamp, last, _) = order[freed - 1];
        let now = self.frame;
        self.entries
            .retain(|(key, entry)| entry.pinned(now) || (entry.touched, *key) > (stamp, last));
        true
    }
    pub fn reserve(
        &mut self,
        key: u64,
        size: [u16; 2],
        required: bool,
        allow_growth: bool,
    ) -> Result<Reservation, &'static str> {
        let padded = tile_size(size)?;
        if let Ok(index) = self.index(key) {
            let entry = &mut self.entries[index].1;
            if [entry.placement.width, entry.placement.height] != size {
                return Err("native frame dimensions changed");
            }
            entry.touched = self.frame;
            if required {
                entry.protected = self.frame;
            }
            return Ok(Reservation {
                placement: Some(entry.placement),
                evicted: Vec::new(),
            });
        }
        let mut evicted = Vec::new();
        loop {
            if let Some(placement) = self.space(size) {
                self.mark(placement, true);
                if !required {
                    self.all_pinned = false;
                }
                let Err(index) = self.index(key) else {
                    return Err("native frame already resident");
                };
                self.entries.insert(
                    index,
                    (
                        key,
                        Entry {
                            placement,
                            touched: self.frame,
                            protected: if required { self.frame } else { 0 },
                        },
                    ),
                );
                return Ok(Reservation {
                    placement: Some(placement),
                    evicted,
                });
            }
            // No untouched rectangle of this shape qualified before the
            // first eviction. Further removals cannot make one eligible.
            if !evicted.is_empty() && self.reclaim_more(size, &mut evicted) {
                continue;
            }
            // On a full atlas, a run of differently sized victims can
            // empty several pages without opening the required rectangle.
            // Reuse a cold allocation of precisely this padded shape when
            // one exists. Fresh animations and all pinned frames stay put.
            let exact = !self.all_pinned && self.layers == self.limit && required;
            let mut first = None;
            let mut same = None;
            if exact {
                while let Some((stamp, id)) = self.cold.get_mut(&padded).and_then(Vec::pop) {
                    let Ok(index) = self.index(id) else {
                        continue;
                    };
                    let entry = &self.entries[index].1;
                    if entry.touched == stamp
                        && padded_size([entry.placement.width, entry.placement.height]) == padded
                        && !entry.pinned(self.frame)
                    {
                        same = Some((id, index));
                        break;
                    }
                }
            }
            if !self.all_pinned && same.is_none() {
                let mut candidates = Vec::new();
                for (index, (id, entry)) in self.entries.iter().enumerate() {
                    if entry.pinned(self.frame) {
                        continue;
                    }
                    let candidate = (entry.touched, *id, index);
                    if first.is_none_or(|old| candidate < old) {
                        first = Some(candidate);
                    }
                    if exact
                        && self.frame.saturating_sub(entry.touched) >= 16
                        && padded_size([entry.placement.width, entry.placement.height]) == padded
                    {
                        candidates.push((entry.touched, *id));
                    }
                }
                // A key that becomes eligible after this snapshot was
                // touched more recently than every key already in it.
                candidates.sort_unstable_by(|a, b| b.cmp(a));
                if let Some((_, id)) = candidates.pop() {
                    same = self.index(id).ok().map(|index| (id, index));
                    self.cold.insert(padded, candidates);
                }
            }
            if let Some((old, index)) = same {
                let (_, mut replacement) = self.entries.remove(index);
                replacement.placement.width = size[0];
                replacement.placement.height = size[1];
                replacement.touched = self.frame;
                replacement.protected = self.frame;
                let placement = Some(replacement.placement);
                let Err(destination) = self.index(key) else {
                    return Err("native frame already resident");
                };
                self.entries.insert(destination, (key, replacement));
                evicted.push(old);
                return Ok(Reservation { placement, evicted });
            }
            let victim = first.map(|(_, _, i)| i);
            let Some(victim) = victim else {
                self.all_pinned = true;
                if required && allow_growth && self.grow() {
                    continue;
                }
                return Ok(Reservation {
                    placement: None,
                    evicted,
                });
            };
            let (key, entry) = self.entries.remove(victim);
            self.mark(entry.placement, false);
            evicted.push(key);
        }
    }
}
#[path = "residency/tests.rs"]
#[cfg(test)]
mod tests;
