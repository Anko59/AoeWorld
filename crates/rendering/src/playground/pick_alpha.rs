//! Packed 1-bit alpha masks, one per atlas frame rectangle, for picking.
//!
//! A frame's mask is keyed by its physical atlas rectangle
//! `[page, x, y, width, height]` in texels, so resident remapping and
//! altitude streaming never invalidate geometry: re-noting a rectangle
//! replaces its bits. Bits are row-major, set when the texel alpha exceeds
//! [`PICK_ALPHA_THRESHOLD`]. Rectangles without a mask fall back to the
//! historical rectangle hit, which keeps synthetic and missing art usable.

use super::{GAME_ATLAS_PAGE_BYTES, GAME_ATLAS_SIDE, GameArt, GameFrame};
use std::{collections::BTreeMap, rc::Rc};

pub const PICK_ALPHA_THRESHOLD: u8 = 0x40;

#[derive(Clone, Default)]
pub struct PickMasks {
    by_rect: BTreeMap<[u32; 5], Rc<[u8]>>,
}

fn atlas_rect(address: crate::AtlasAddress) -> Option<[u32; 5]> {
    let [u, v, du, dv] = address.uv;
    if du == 0.0 || dv == 0.0 {
        return None;
    }
    let side = f64::from(GAME_ATLAS_SIDE);
    let x = (f64::from(u.min(u + du)) * side).floor();
    let y = (f64::from(v.min(v + dv)) * side).floor();
    let width = (f64::from(du.abs()) * side).round();
    let height = (f64::from(dv.abs()) * side).round();
    if x < 0.0 || y < 0.0 || width < 1.0 || height < 1.0 {
        return None;
    }
    let (x, y, width, height) = (x as u32, y as u32, width as u32, height as u32);
    if x + width > GAME_ATLAS_SIDE || y + height > GAME_ATLAS_SIDE {
        return None;
    }
    Some([address.page, x, y, width, height])
}

impl PickMasks {
    /// Release the exact body rectangle before its padded slot is reused.
    pub fn evict(&mut self, address: crate::AtlasAddress) {
        if let Some(rect) = atlas_rect(address) {
            self.by_rect.remove(&rect);
        }
    }

    /// Records the mask for one atlas rectangle from a packed RGBA tile whose
    /// texel `(0, 0)` sits at `origin` within rows of `stride_px` texels.
    pub fn note_tile(&mut self, rect: [u32; 5], tile: &[u8], stride_px: u32, origin: [u32; 2]) {
        let [_, _, _, width, height] = rect;
        if width == 0 || height == 0 {
            return;
        }
        let needed = (origin[1] + height) as usize * stride_px as usize * 4;
        if tile.len() < needed || (origin[0] + width) as usize * 4 > stride_px as usize * 4 {
            return;
        }
        let mut bits = vec![0_u8; (width * height).div_ceil(8) as usize];
        for row in 0..height {
            let src_row = ((origin[1] + row) * stride_px + origin[0]) as usize * 4;
            for col in 0..width {
                if tile[src_row + col as usize * 4 + 3] > PICK_ALPHA_THRESHOLD {
                    let bit = (row * width + col) as usize;
                    bits[bit / 8] |= 1 << (bit % 8);
                }
            }
        }
        self.by_rect.insert(rect, bits.into());
    }

    /// Records a static frame's mask from the full multi-page atlas. Native
    /// streamed frames are skipped: their pixels arrive per cell instead.
    pub fn note_frame(&mut self, frame: GameFrame, atlas: &[u8]) {
        if frame.stream != 0 {
            return;
        }
        let Some(rect) = atlas_rect(frame.atlas) else {
            return;
        };
        let start = rect[0] as usize * GAME_ATLAS_PAGE_BYTES;
        let Some(page) = atlas.get(start..start + GAME_ATLAS_PAGE_BYTES) else {
            return;
        };
        self.note_tile(rect, page, GAME_ATLAS_SIDE, [rect[1], rect[2]]);
    }

    /// Records static frames landing on `page` from that page's filled pixels.
    pub fn note_frame_page(&mut self, frame: GameFrame, page_pixels: &[u8], page: u32) {
        if frame.stream != 0 {
            return;
        }
        let Some(rect) = atlas_rect(frame.atlas) else {
            return;
        };
        if rect[0] == page {
            self.note_tile(rect, page_pixels, GAME_ATLAS_SIDE, [rect[1], rect[2]]);
        }
    }

    /// Packed-bit bytes held by every mask. For a fully packed atlas this is
    /// at most texels/8: 524,288 bytes per 2048x2048 page.
    pub fn bytes(&self) -> usize {
        self.by_rect.values().map(|bits| bits.len()).sum()
    }

    #[cfg(test)]
    fn opaque(&self, rect: [u32; 5], col: u32, row: u32) -> Option<bool> {
        Some(opaque(self.by_rect.get(&rect)?, rect, col, row))
    }
}

impl GameArt {
    /// Every object frame a click can land on: actors, buildings, resource
    /// and scenery recipes. Terrain sheets are ground, never pick targets.
    pub fn pick_frames(&self) -> Vec<GameFrame> {
        let mut frames = Vec::new();
        frames.extend(
            self.actors
                .iter()
                .flatten()
                .chain(self.buildings.iter().flatten())
                .chain(self.fishing.iter().flatten())
                .chain(self.village.iter().flatten())
                .chain(self.standing.iter())
                .chain(self.walking.iter())
                .chain(self.resources.iter().flatten())
                .chain(self.tree_shadows.iter())
                .chain(self.tree_families.iter().flatten())
                .chain(self.scenery.rocks.iter())
                .chain(self.scenery.shrubs.iter())
                .chain(self.scenery.snags.iter())
                .chain(self.scenery.stumps.iter())
                .chain(self.scenery.logs.iter())
                .copied(),
        );
        for recipe in self.compositions.iter().chain(self.environment.iter()) {
            for part in recipe
                .parts
                .iter()
                .chain(&recipe.construction)
                .chain(recipe.states.iter().flat_map(|(_, parts)| parts))
                .chain(recipe.damage.iter().flat_map(|damage| &damage.parts))
            {
                frames.push(part.frame);
                frames.extend(part.animation.iter().copied());
            }
        }
        frames
    }

    /// Whether the drawn pixel at fraction `(fx, fy)` of `frame` is opaque.
    /// Frames without a registered mask (or not yet resident) keep the
    /// rectangle behaviour, so missing art stays clickable.
    pub fn pick_alpha_hit(&self, frame: GameFrame, fx: f64, fy: f64, mirrored: bool) -> bool {
        let Some(frame) = self.resident_frame(frame) else {
            return true;
        };
        let mut atlas = frame.atlas;
        if mirrored {
            atlas.uv[0] += atlas.uv[2];
            atlas.uv[2] = -atlas.uv[2];
        }
        self.pick_masks.sample(atlas).hit(fx, fy)
    }
}

fn opaque(bits: &[u8], rect: [u32; 5], col: u32, row: u32) -> bool {
    let bit = (row * rect[3] + col) as usize;
    bits.get(bit / 8)
        .is_some_and(|byte| byte >> (bit % 8) & 1 == 1)
}

/// Retain the immutable bits even after the atlas slot is recycled.
pub(crate) struct Sample {
    pub atlas: crate::AtlasAddress,
    bits: Option<Rc<[u8]>>,
}

impl PickMasks {
    pub(crate) fn sample(&self, atlas: crate::AtlasAddress) -> Sample {
        let bits = atlas_rect(atlas)
            .and_then(|rect| self.by_rect.get(&rect))
            .cloned();
        Sample { atlas, bits }
    }
}
impl Sample {
    pub(crate) fn retired(&self, masks: &PickMasks) -> Option<&[u8]> {
        let bits = self.bits.as_ref()?;
        let current = masks.by_rect.get(&atlas_rect(self.atlas)?);
        current.is_none_or(|b| !Rc::ptr_eq(b, bits)).then_some(bits)
    }
    pub(crate) fn hit(&self, fx: f64, fy: f64) -> bool {
        let Some(bits) = &self.bits else {
            return true;
        };
        let rect = atlas_rect(self.atlas).unwrap();
        let [u, v, du, dv] = self.atlas.uv;
        let side = f64::from(GAME_ATLAS_SIDE);
        let clamp_texel = |value: f64, start: u32, extent: u32| {
            let (first, last) = (f64::from(start), f64::from(start + extent - 1));
            aoe_core::clamp_f64((value * side).floor(), first, last) as u32 - start
        };
        let col = clamp_texel(f64::from(u) + fx * f64::from(du), rect[1], rect[3]);
        let row = clamp_texel(f64::from(v) + fy * f64::from(dv), rect[2], rect[4]);
        opaque(bits, rect, col, row)
    }
}

#[path = "pick_alpha/tests.rs"]
#[cfg(test)]
mod tests;
