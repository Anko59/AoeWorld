//! An animated source may need other chunks on its next pose. Retain its
//! fetched bytes while visible and briefly across a camera reversal.
use super::*;
use std::mem::size_of;

#[derive(Default)]
pub(super) struct Sources {
    by_cell: Vec<u32>,
    chunks: Vec<Vec<u16>>,
    visible: Vec<bool>,
}

impl Sources {
    pub(super) fn record(&mut self, stream: u32, source: u32, chunk: u16) {
        let index = stream as usize - 1;
        if index == self.by_cell.len() {
            self.by_cell.push(source);
        } else if self.by_cell[index] != source {
            // Identical pixels shared by unrelated sources only demand their own chunk.
            self.by_cell[index] = u32::MAX;
        }
        let source = source as usize;
        if source == self.chunks.len() {
            self.chunks.push(Vec::new());
            self.visible.push(false);
        }
        if !self.chunks[source].contains(&chunk) {
            self.chunks[source].push(chunk);
        }
    }

    pub(super) fn metadata_bytes(&self) -> usize {
        self.by_cell.capacity() * size_of::<u32>()
            + self.chunks.capacity() * size_of::<Vec<u16>>()
            + self
                .chunks
                .iter()
                .map(|ids| ids.capacity() * size_of::<u16>())
                .sum::<usize>()
            + self.visible.capacity() * size_of::<bool>()
    }
}

// Spare capacity can cover a short pan out and back. The next request
// can always reclaim this space immediately.
const REVISIT_MS: f64 = 20_000.0;

impl NativeFrames {
    pub(super) fn retain_demand(
        &mut self,
        frames: impl Iterator<Item = u32>,
    ) -> Result<(), JsValue> {
        self.retain_at(frames, retry::now())
    }

    pub(super) fn retain_at(
        &mut self,
        frames: impl Iterator<Item = u32>,
        now: f64,
    ) -> Result<(), JsValue> {
        // A scene without any native layers releases the whole working set.
        let mut frames = frames.peekable();
        if frames.peek().is_none() {
            self.encoded.fill_with(|| None);
            return Ok(());
        }
        let mut wanted = [0_u32; (2 * MAX_CHUNKS).div_ceil(32)];
        let mut mark = |chunk: u16| {
            let at = usize::from(chunk);
            wanted[at / 32] |= 1 << (at % 32);
        };
        self.sources.visible.fill(false);
        for id in frames {
            mark(self.cell(id)?.location.chunk);
            let Some(&source) = self.sources.by_cell.get(id as usize - 1) else {
                continue;
            };
            if let Some(visible) = self.sources.visible.get_mut(source as usize)
                && !*visible
            {
                *visible = true;
                for &chunk in &self.sources.chunks[source as usize] {
                    mark(chunk);
                }
            }
        }
        for (index, entry) in self.encoded.iter_mut().enumerate() {
            let Some(chunk) = entry else { continue };
            if wanted[index / 32] & (1 << (index % 32)) != 0 {
                chunk.expires = None;
            } else if now >= *chunk.expires.get_or_insert(now + REVISIT_MS) {
                *entry = None;
            }
        }
        self.detailed = true;
        Ok(())
    }

    pub(crate) fn suspend(&mut self) {
        if self.detailed {
            self.encoded.fill_with(|| None);
            self.detailed = false;
        }
        // Requests can complete after the user has left the detailed view.
        if !self.completed.borrow().is_empty() {
            let completed = std::mem::take(&mut *self.completed.borrow_mut());
            for (index, _) in completed {
                self.finish_request(index);
            }
        }
    }
}
