//! Scene addresses keep page selection attached to UVs across every backend.

pub const GAME_ATLAS_SIDE: u32 = 2048;
pub const GAME_ATLAS_PAGES: u32 = 8;
pub const GAME_ATLAS_PAGE_BYTES: usize = GAME_ATLAS_SIDE as usize * GAME_ATLAS_SIDE as usize * 4;
pub const GAME_ATLAS_BYTES: usize = GAME_ATLAS_PAGE_BYTES * GAME_ATLAS_PAGES as usize;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtlasAddress {
    pub page: u32,
    /// Normalized origin and extent; an extent may be negative for mirroring.
    pub uv: [f32; 4],
}

impl AtlasAddress {
    /// Gameplay's explicitly reserved object-page texel. Diagnostics use page 0.
    pub const WHITE: Self = Self {
        page: 2,
        uv: [
            0.0,
            0.0,
            1.0 / GAME_ATLAS_SIDE as f32,
            1.0 / GAME_ATLAS_SIDE as f32,
        ],
    };

    pub const fn new(page: u32, uv: [f32; 4]) -> Self {
        Self { page, uv }
    }
}

/// Explicit scene metadata, supplied by the catalog adapter, never frame count.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerrainTopology {
    Dds {
        size: [u16; 2],
        period: [u16; 2],
        level: u8,
    },
    PeriodicXMajorReversedY {
        columns: u16,
        rows: u16,
    },
    CoordinateStableAccents,
}

#[path = "atlas/dds.rs"]
mod dds;

impl TerrainTopology {
    pub fn periodic_frame(self, x: i32, y: i32, frames: usize) -> Option<usize> {
        if let Some((index, _, _)) = self.planar([f64::from(x), f64::from(y)]) {
            return (index < frames).then_some(index);
        }
        let Self::PeriodicXMajorReversedY { columns, rows } = self else {
            return None;
        };
        if columns == 0 || rows == 0 || usize::from(columns) * usize::from(rows) != frames {
            return None;
        }
        let row_count = i32::from(rows);
        let column = x.rem_euclid(i32::from(columns)) as usize;
        // Authored row zero stays zero: this is not rows - 1 - y.
        let row = (row_count - y.rem_euclid(row_count)).rem_euclid(row_count) as usize;
        Some(column * usize::from(rows) + row)
    }
}

#[path = "atlas/tests.rs"]
#[cfg(test)]
mod tests;

/// Rows of one RGBA page up to its last non-zero byte. Uploads stop there:
/// WebGPU and WebGL zero-initialize textures, and packed pages are mostly
/// empty, so trailing rows never need staging.
pub fn occupied_rows(page: &[u8]) -> u32 {
    let row = GAME_ATLAS_SIDE as usize * 4;
    page.chunks(row)
        .rposition(|bytes| bytes.iter().any(|&byte| byte != 0))
        .map_or(0, |last| last as u32 + 1)
}

#[cfg(test)]
#[path = "atlas/occupied_rows_tests.rs"]
mod occupied_rows_tests;

/// Bounded texture-array growth. Pages 0–7 are the base; further object
/// colour/mask pairs are allocated only when the selected art needs them.
pub const MAX_GAME_ATLAS_PAGES: u32 = 64;
pub fn atlas_pages(bytes: usize) -> Option<u32> {
    let pages = bytes / GAME_ATLAS_PAGE_BYTES;
    (bytes.is_multiple_of(GAME_ATLAS_PAGE_BYTES)
        && (GAME_ATLAS_PAGES as usize..=MAX_GAME_ATLAS_PAGES as usize).contains(&pages)
        && pages.is_multiple_of(2))
    .then_some(pages as u32)
}
pub const fn atlas_mask_page(colour: u32) -> u32 {
    if colour < 5 { colour + 3 } else { colour + 1 }
}

impl super::GameArt {
    pub fn set_resident_shadow(&mut self, stream: u32, shadow: bool) {
        let Some(index) = stream.checked_sub(1).map(|id| id as usize) else {
            return;
        };
        if index >= self.resident.len() {
            return;
        }
        if self.resident_shadows.len() <= index / 32 {
            self.resident_shadows.resize(index / 32 + 1, 0);
        }
        let bit = 1 << (index % 32);
        let mask = &mut self.resident_shadows[index / 32];
        *mask = (*mask & !bit) | if shadow { bit } else { 0 };
    }

    pub(crate) fn has_resident_shadow(&self, stream: u32) -> bool {
        stream.checked_sub(1).is_some_and(|index| {
            self.resident_shadows
                .get(index as usize / 32)
                .is_some_and(|word| word & (1 << (index % 32)) != 0)
        })
    }

    /// A cold animation cell retains a resident phase in the same facing row.
    /// Return that phase's complete geometry as well as its physical address.
    pub fn resident_animation(
        &self,
        frames: &[super::GameFrame],
        index: usize,
        stride: usize,
    ) -> Option<super::GameFrame> {
        self.animation_fallback(frames, index, stride, true)
    }

    pub(crate) fn animation_fallback(
        &self,
        frames: &[super::GameFrame],
        index: usize,
        stride: usize,
        looping: bool,
    ) -> Option<super::GameFrame> {
        self.indexed_fallback(frames, index, stride, looping)
            .map(|(frame, _)| frame)
    }

    pub(crate) fn indexed_fallback(
        &self,
        frames: &[super::GameFrame],
        index: usize,
        stride: usize,
        looping: bool,
    ) -> Option<(super::GameFrame, usize)> {
        let current = *frames.get(index)?;
        self.resident_frame(current)
            .map(|f| (f, index))
            .or_else(|| {
                if current.stream == 0 || stride == 0 {
                    return None;
                }
                let row = index / stride * stride;
                let limit = if looping { stride } else { index % stride + 1 };
                (1..limit).find_map(|ago| {
                    let actual = row + (index % stride + stride - ago) % stride;
                    let frame = *frames.get(actual)?;
                    (frame.stream != 0)
                        .then(|| self.resident_frame(frame).map(|f| (f, actual)))
                        .flatten()
                })
            })
    }
    pub fn resident_frame(&self, mut frame: super::GameFrame) -> Option<super::GameFrame> {
        if frame.stream != 0 {
            frame.atlas = self
                .resident
                .get(frame.stream as usize - 1)
                .copied()
                .flatten()?;
        }
        Some(frame)
    }
}
