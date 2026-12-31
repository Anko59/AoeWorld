//! Bounded native animation chunks and their visible GPU working set.
use super::*;
use aoe_assets::{
    catalog::packing::residency::FrameCache,
    pack::{
        compressed,
        frame_chunks::{FrameChunk, FrameLocation, MAX_CHUNKS},
    },
};
use std::collections::{HashMap, HashSet};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::prelude::wasm_bindgen;

mod colours;
mod demand;
pub(super) mod far;
mod pixels;
mod prepare;
mod retry;
mod reuse;
mod runtime;
pub(super) use prepare::prepare;
use retry::Retry;
const ENCODED_BYTES: usize = 96 * 1024 * 1024;
const INFLIGHT_BYTES: usize = 64 * 1024 * 1024;
const MAX_REQUESTS: usize = 4;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) struct Cell {
    pub location: FrameLocation,
    pub size: [u16; 2],
    pub owned: bool,
    pub team: [u8; 3],
}
impl std::hash::Hash for Cell {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(
            &(
                self.location.chunk,
                self.location.offset,
                self.location.length,
                self.size,
                self.owned,
                self.team,
            ),
            state,
        );
    }
}
struct Encoded {
    bytes: Vec<u8>,
    touched: u64,
    // None while demanded. Late responses have not earned any grace time.
    expires: Option<f64>,
}
pub(crate) struct NativeFrames {
    chunks: Vec<FrameChunk>,
    cells: Vec<Cell>,
    sources: demand::Sources,
    detailed: bool,
    ground: colours::Colours,
    cache: FrameCache,
    reuse: reuse::Reuse,
    encoded: Vec<Option<Encoded>>,
    inflight: Vec<u16>,
    retries: Vec<Retry>,
    clock: u64,
    completed: Rc<RefCell<Vec<(u16, Result<Vec<u8>, JsValue>)>>>,
    failed: bool,
    directory: Vec<u8>,
    directory_pending: bool,
    /// The renderer's `atlas_restorations` when these cells were uploaded.
    restorations: u32,
}

fn valid_name(name: &str) -> bool {
    let file = name
        .strip_prefix("buildings/actors/")
        .or_else(|| name.strip_prefix("buildings/"))
        .or_else(|| name.strip_prefix("civilisations/"))
        .unwrap_or(name);
    !file.is_empty()
        && !file.contains('/')
        && !file.contains('\\')
        && file.ends_with(".bin")
        && file
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

impl NativeFrames {
    pub(super) fn new(
        chunks: Vec<FrameChunk>,
        cells: Vec<Cell>,
        base: u16,
    ) -> Result<Self, JsValue> {
        use aoe_assets::pack::frame_chunks::MAX_TOTAL_BYTES;
        if chunks.len() > 2 * MAX_CHUNKS || cells.len() > 2 * MAX_SELECTED_FRAMES {
            return Err(JsValue::from_str("Native metadata exceeds bounds"));
        }
        let mut names = HashSet::new();
        let mut category = [(0_usize, 0_u64); 2];
        for chunk in &chunks {
            if !valid_name(&chunk.file)
                || !names.insert(chunk.file.as_str())
                || chunk.bytes == 0
                || chunk.bytes as usize > compressed::MAX_ENCODED_FRAME_BYTES
                || chunk.hash.len() != 64
                || !chunk.hash.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(JsValue::from_str("Invalid native chunk metadata"));
            }
            let index = usize::from(chunk.file.starts_with("civilisations/"));
            let (count, bytes) = &mut category[index];
            *count += 1;
            *bytes += u64::from(chunk.bytes);
        }
        if category
            .into_iter()
            .any(|(count, bytes)| count > MAX_CHUNKS || bytes > MAX_TOTAL_BYTES)
        {
            return Err(JsValue::from_str("Native chunks exceed byte budget"));
        }
        let mut frame_counts = [0_usize; 2];
        for cell in &cells {
            let chunk = chunks
                .get(usize::from(cell.location.chunk))
                .ok_or("Invalid native chunk reference")?;
            if cell
                .size
                .into_iter()
                .any(|n| n == 0 || n > aoe_assets::catalog::packing::MAX_FRAME_EXTENT)
                || cell.location.length == 0
                || u64::from(cell.location.offset) + u64::from(cell.location.length)
                    > u64::from(chunk.bytes)
            {
                return Err(JsValue::from_str("Invalid native cell metadata"));
            }
            frame_counts[usize::from(chunk.file.starts_with("civilisations/"))] += 1;
        }
        if frame_counts
            .into_iter()
            .any(|count| count > MAX_SELECTED_FRAMES)
        {
            return Err(JsValue::from_str(
                "Native frames exceed their category budget",
            ));
        }
        // Total colour/mask storage, including startup layers, stays within
        // 512 MiB; growth temporarily retains at most one previous texture.
        let limit = (512 * 1024 * 1024 / GAME_ATLAS_PAGE_BYTES)
            .min(aoe_rendering::MAX_GAME_ATLAS_PAGES as usize) as u16;
        let pairs = limit.saturating_sub(base) / 2;
        let cache = FrameCache::new(base, pairs.min(4), limit).map_err(error)?;
        let mut encoded = Vec::new();
        encoded.resize_with(chunks.len(), || None);
        let retries = vec![Retry::default(); chunks.len()];
        Ok(Self {
            chunks,
            cells,
            sources: demand::Sources::default(),
            detailed: false,
            ground: Default::default(),
            cache,
            reuse: Default::default(),
            encoded,
            inflight: Vec::with_capacity(MAX_REQUESTS),
            retries,
            clock: 0,
            completed: Rc::default(),
            failed: false,
            directory: Vec::new(),
            directory_pending: false,
            restorations: 0,
        })
    }
    pub(crate) fn layer_count(&self) -> u16 {
        self.cache.layer_count()
    }
    pub(crate) fn len(&self) -> usize {
        self.cells.len()
    }
    pub(crate) fn failed(&self) -> bool {
        self.failed
    }
    pub(crate) fn ready(&self) -> bool {
        !self.failed && !self.directory_pending
    }
    #[cfg(feature = "frame-bench")]
    pub(crate) fn benchmark_settled(&self) -> bool {
        self.ready() && self.inflight.is_empty() && self.completed.borrow().is_empty()
    }
    /// Encoded payload, reserved network bytes, metadata payload and resident
    /// frame count. Reservations are a budget, not additional owned memory.
    pub(crate) fn memory_usage(&self, art: &GameArt) -> [usize; 4] {
        use std::mem::size_of;
        let completed = self.completed.borrow();
        let bytes = self
            .encoded
            .iter()
            .flatten()
            .map(|e| e.bytes.capacity())
            .sum::<usize>()
            + completed
                .iter()
                .filter_map(|(_, r)| r.as_ref().ok())
                .map(Vec::capacity)
                .sum::<usize>();
        let metadata = size_of::<Self>()
            + self.directory.capacity()
            + self.cache.metadata_bytes()
            + self.reuse.metadata_bytes()
            + self.sources.metadata_bytes()
            + self.cells.capacity() * size_of::<Cell>()
            + self.chunks.capacity() * size_of::<FrameChunk>()
            + self
                .chunks
                .iter()
                .map(|c| c.file.capacity() + c.hash.capacity())
                .sum::<usize>()
            + self.encoded.capacity() * size_of::<Option<Encoded>>()
            + self.inflight.capacity() * size_of::<u16>()
            + self.retries.capacity() * size_of::<Retry>()
            + completed.capacity() * size_of::<(u16, Result<Vec<u8>, JsValue>)>()
            + art.resident.capacity() * size_of::<Option<AtlasAddress>>()
            + art.resident_shadows.capacity() * size_of::<u32>()
            + art.actor_rows.capacity() * size_of::<usize>()
            + art
                .actors
                .iter()
                .filter(|frames| frames.iter().any(|f| f.stream != 0))
                .map(|frames| frames.capacity() * size_of::<GameFrame>())
                .sum::<usize>();
        [bytes, self.inflight_bytes(), metadata, self.cache.len()]
    }
    fn cell(&self, id: u32) -> Result<&Cell, JsValue> {
        // Stream IDs start at one. Zero wraps outside the bounded cell table.
        self.cells
            .get(id.wrapping_sub(1) as usize)
            .ok_or_else(|| JsValue::from_str("Invalid native frame id"))
    }
    fn cached_bytes(&self) -> usize {
        self.encoded.iter().flatten().map(|e| e.bytes.len()).sum()
    }
    fn inflight_bytes(&self) -> usize {
        self.inflight
            .iter()
            .map(|&id| self.chunks[id as usize].bytes as usize)
            .sum()
    }
    pub(crate) fn requests(&mut self, required: &[u32]) -> Result<Vec<u16>, JsValue> {
        let mut wanted = [0_u32; (2 * MAX_CHUNKS).div_ceil(32)];
        let mut order = Vec::new();
        for &id in required {
            let chunk = self.cell(id)?.location.chunk;
            let index = usize::from(chunk);
            let seen = &mut wanted[index / 32];
            let mask = 1 << (index % 32);
            if *seen & mask == 0 {
                *seen |= mask;
                order.push(chunk);
            }
        }
        let mut requests = Vec::new();
        let now = retry::now();
        let mut inflight = self.inflight_bytes();
        let mut cached = self.cached_bytes();
        for &id in &order {
            if self.encoded[id as usize].is_some()
                || self.inflight.contains(&id)
                || now < self.retries[id as usize].until
            {
                continue;
            }
            let bytes = self.chunks[id as usize].bytes as usize;
            if self.inflight.len() >= MAX_REQUESTS || inflight + bytes > INFLIGHT_BYTES {
                break;
            }
            while cached + inflight + bytes > ENCODED_BYTES {
                let victim = self
                    .encoded
                    .iter()
                    .enumerate()
                    .filter_map(|(id, entry)| {
                        entry
                            .as_ref()
                            .map(|e| (id, (e.expires.is_none(), e.touched), e.bytes.len()))
                    })
                    .min_by_key(|&(id, touched, _)| (touched, id));
                let Some((victim, _, removed)) = victim else {
                    break;
                };
                self.encoded[victim] = None;
                cached -= removed;
            }
            if cached + inflight + bytes > ENCODED_BYTES {
                continue;
            }
            self.inflight.push(id);
            inflight += bytes;
            requests.push(id);
        }
        Ok(requests)
    }
    pub(crate) fn accept(&mut self, id: u16, bytes: Vec<u8>) -> Result<(), JsValue> {
        if !self.inflight.contains(&id) {
            return Err(error("Unexpected native chunk response"));
        }
        self.chunks[id as usize]
            .verify_payload(&bytes)
            .map_err(error)?;
        self.finish_request(id);
        self.retries[id as usize] = Retry {
            verified: true,
            ..Retry::default()
        };
        self.clock += 1;
        self.encoded[id as usize] = Some(Encoded {
            bytes,
            touched: self.clock,
            expires: Some(0.0),
        });
        Ok(())
    }
    fn finish_request(&mut self, id: u16) -> bool {
        let Some(index) = self.inflight.iter().position(|&request| request == id) else {
            return false;
        };
        self.inflight.swap_remove(index);
        true
    }
    fn decode(&mut self, id: u32) -> Result<Option<[Vec<u8>; 3]>, JsValue> {
        let cell = *self.cell(id)?;
        self.clock += 1;
        let Some(chunk) = self.encoded[cell.location.chunk as usize].as_mut() else {
            return Ok(None);
        };
        chunk.touched = self.clock;
        compressed::decode_frame(cell.location.slice(&chunk.bytes).map_err(error)?, cell.size)
            .map(Some)
            .map_err(error)
    }
}

#[wasm_bindgen(module = "/src/game_assets/native/fetch.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    async fn fetch_chunk(
        name: &str,
        expected: u32,
        digest: &str,
        verified: bool,
    ) -> Result<Uint8Array, JsValue>;
}

#[cfg(test)]
mod tests;
