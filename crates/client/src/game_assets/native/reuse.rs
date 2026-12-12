//! Detect a cycling animation set without reserving more GPU space for a
//! one-way pan through new scenery. Only recent visible reloads count.
const SLOTS: usize = 4096;

#[derive(Default)]
pub(super) struct Reuse {
    evicted: Vec<(u32, f64)>,
    start: f64,
    repeats: u32,
    bytes: usize,
}

impl Reuse {
    pub(super) fn metadata_bytes(&self) -> usize {
        self.evicted.capacity() * size_of::<(u32, f64)>()
    }

    pub(super) fn evict(&mut self, id: u32, now: f64) {
        if self.evicted.is_empty() {
            self.evicted.resize(SLOTS, (0, 0.0));
        }
        // A collision can only forget a previous candidate.
        self.evicted[id as usize % SLOTS] = (id, now);
    }

    pub(super) fn visible(&mut self, id: u32, bytes: usize, now: f64) -> bool {
        let Some(entry) = self.evicted.get_mut(id as usize % SLOTS) else {
            return false;
        };
        if entry.0 != id || now - entry.1 > 12_000.0 {
            return false;
        }
        *entry = (0, 0.0);
        if now - self.start >= 2_000.0 {
            self.start = now;
            self.repeats = 0;
            self.bytes = 0;
        }
        self.repeats += 1;
        self.bytes = self.bytes.saturating_add(bytes);
        self.repeats >= 32 && self.bytes >= 4 * 1024 * 1024
    }
}
