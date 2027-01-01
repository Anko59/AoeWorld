//! Player colours on bodies, contours and roofs; the palette is `aoe_core`'s.
#[cfg(test)]
use aoe_core::{PLAYER_COLOURS, player_colour};
use aoe_core::{PlayerId, palette_colour, player_index};

/// Compose the retained ramp/weight/base-alpha mask before filtering or fog.
/// Base alpha already includes player coverage, so shadows use the same shape.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn player_texel(base: [u8; 4], mask: [u8; 4], colour: [u8; 3]) -> [u8; 4] {
    let weight = u32::from(mask[1]);
    if weight == 0 {
        return base;
    }
    let shade = 0.65 + f32::from(mask[0].min(7)) / 7.0 * 0.35;
    let foreground = weight * 255;
    let background = u32::from(mask[2]) * (255 - weight);
    let coverage = foreground + background;
    let mut result = base;
    for index in 0..3 {
        let tinted = (f32::from(colour[index]) * shade) as u8;
        result[index] =
            ((u32::from(tinted) * foreground + u32::from(base[index]) * background + coverage / 2)
                / coverage) as u8;
    }
    result
}

#[cfg(test)]
mod tests;

/// Seven palette bits plus movement, contour, disposition and selection flags.
/// Buildings carry tile dimensions and the native construction flag.
#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
#[repr(C)]
pub struct SceneUnitVisual(u16, [u8; 2]);
impl SceneUnitVisual {
    /// Roof flags share the building's footprint at emission. Use their
    /// dimensions bytes for the lift in quarter pixels at zoom one.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn with_roof_lift(mut self, pixels: f32) -> Self {
        self.0 = (self.0 & !1024) | 4096;
        self.1 = ((pixels * 4.0).ceil() as u16).to_le_bytes();
        self
    }

    #[cfg(any(target_arch = "wasm32", test))]
    pub(crate) fn is_roof_flag(self) -> bool {
        self.0 & (2048 | 4096) == 4096
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn roof_lift(self) -> Option<f64> {
        self.is_roof_flag()
            .then(|| f64::from(u16::from_le_bytes(self.1)) / 4.0)
    }

    /// Keep a building's ground dimensions with its flat animation frame.
    pub fn with_building_size(mut self, dimensions: [u8; 2]) -> Self {
        let foundation = self.1[0] & 128;
        self.1 = if dimensions.contains(&0) {
            [foundation, 0]
        } else {
            let [width, height] = dimensions.map(|size| size.min(128));
            [foundation | (width & 127), height]
        };
        self
    }

    pub fn with_construction_foundation(mut self) -> Self {
        self.1[0] |= 128;
        self
    }

    /// A projectile or particle has no footprint, owner highlight or cast shadow.
    pub fn with_effect(mut self) -> Self {
        self.1 = [1, 0];
        self
    }

    /// A plain shaft needs contrast when downsampling would erase it.
    pub fn with_plain_arrow(mut self) -> Self {
        self.1 = [2, 0];
        self
    }

    #[cfg(any(target_arch = "wasm32", test))]
    pub(crate) fn sprite_style(self, zoom: f64) -> (f64, [f32; 4]) {
        if self.1 == [2, 0] && zoom < 1.0 && !self.is_roof_flag() {
            let shade = (zoom as f32).max(0.35);
            (zoom.max(0.90), [shade, shade, shade, 1.0])
        } else {
            (zoom, [1.0; 4])
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn effect(self) -> bool {
        matches!(self.1, [1 | 2, 0]) && !self.is_roof_flag()
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn building_half_size(self) -> Option<[f64; 2]> {
        if self.is_roof_flag() {
            return None;
        }
        let [packed, height] = self.1;
        (height != 0).then(|| {
            let width = match packed & 127 {
                0 => 128,
                width => width,
            };
            [width, height].map(|size| f64::from(size) / 2.0)
        })
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn construction_foundation(self) -> bool {
        self.1[0] & 128 != 0 && !self.is_roof_flag()
    }

    /// Placement previews share native sprites without changing scene layout.
    pub fn with_ghost(mut self, valid: bool) -> Self {
        self.0 = (self.0 & !4096) | 2048 | u16::from(!valid) << 12;
        self
    }
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn ghost(self) -> bool {
        self.0 & 2048 != 0
    }
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn invalid_ghost(self) -> bool {
        self.0 & 4096 != 0
    }
    pub fn with_damage_stage(mut self, stage: u8) -> Self {
        self.0 = (self.0 & 0x1fff) | u16::from(stage.min(7)) << 13;
        self
    }
    pub fn damage_stage(self) -> u8 {
        (self.0 >> 13) as u8
    }
    pub fn new(moving: bool) -> Self {
        Self(u16::from(moving), [0; 2])
    }
    pub fn moving(self) -> bool {
        self.0 & 1 != 0
    }
    pub fn set_moving(&mut self, moving: bool) {
        self.0 = (self.0 & !1) | u16::from(moving);
    }
    pub fn selected(self) -> bool {
        self.0 & 1024 != 0
    }
    pub fn with_selected(mut self, selected: bool) -> Self {
        self.0 = (self.0 & !1024) | u16::from(selected) << 10;
        self
    }
    pub fn with_player(
        self,
        player: Option<PlayerId>,
        local: PlayerId,
        chosen: [u8; 3],
        contour: bool,
    ) -> Self {
        self.with_index(
            player.map(|p| player_index(p, local, chosen)),
            // A watcher (nobody) has no enemies.
            player.is_some_and(|p| p != local && local.0 != u16::MAX),
            contour,
        )
    }
    pub fn with_owner(self, colour: Option<[u8; 3]>, hostile: bool, contour: bool) -> Self {
        self.with_index(
            colour.and_then(|c| (0..104).find(|i| palette_colour(*i) == c)),
            hostile,
            contour,
        )
    }
    fn with_index(mut self, index: Option<u8>, hostile: bool, contour: bool) -> Self {
        self.0 &= 1 | 1024;
        if let Some(index) = index {
            self.0 |= u16::from(index + 1) << 1 | u16::from(contour) << 8 | u16::from(hostile) << 9;
        }
        self
    }
    pub fn colour(self) -> Option<[u8; 3]> {
        ((self.0 >> 1) as u8 & 127)
            .checked_sub(1)
            .map(palette_colour)
    }
    pub fn hostile(self) -> bool {
        self.0 & 512 != 0
    }
    pub fn outline_colour(self) -> Option<[u8; 3]> {
        self.colour().filter(|_| self.0 & 256 != 0)
    }
}
