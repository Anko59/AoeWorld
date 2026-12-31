//! Ground art blends between terrain and upright objects. Native shadow
//! pixels live in the alpha channel of the aligned mask texture.
use super::*;

/// The import keeps authored shadows at half their strength (peak 128 of 255).
/// Definitive Edition pictures leave about 40 % of the light in a shadow's
/// core, so draw them beyond the authored value; the layer caps the core.
pub(super) const NATIVE_SHADOW_WEIGHT: f32 = 3.5;

/// A squashed, darkened copy of a body cast on the ground beside it.
pub(super) fn alpha_shadow(
    frame: GameFrame,
    position: [f64; 2],
    elevation_meters: f64,
    camera: SceneCamera,
    opacity: f32,
) -> Option<(Sprite, GameFrame)> {
    let mut shadow_frame = frame;
    shadow_frame.size[0] *= 0.88;
    shadow_frame.size[1] *= 0.2;
    shadow_frame.anchor[0] *= 0.88;
    shadow_frame.anchor[1] *= 0.2;
    let mut sprite = scene_sprite(shadow_frame, position, elevation_meters, camera)?;
    // Fixed sun: six screen pixels right and four down at unit zoom (NDC × 2).
    sprite.position[0] += (12.0 * camera.zoom / camera.viewport[0]) as f32;
    sprite.position[1] -= (8.0 * camera.zoom / camera.viewport[1]) as f32;
    sprite.color = [0.0, 0.0, 0.0, opacity];
    sprite.pages[3] |= Sprite::CAST_SHADOW;
    Some((sprite, scaled(shadow_frame, camera.zoom as f32)))
}

/// The terrain plane through a ground contact, by screen row.
#[derive(Clone, Copy, Debug)]
pub(in crate::game_renderer) struct Plane {
    row: f64,
    depth: f64,
    per_pixel: f64,
    viewport: [f64; 2],
}

impl Plane {
    pub(in crate::game_renderer) fn at(
        position: [f64; 2],
        elevation: f64,
        camera: SceneCamera,
    ) -> Self {
        let projection = Camera {
            center: camera.center,
            zoom: camera.zoom,
            viewport: camera.viewport,
            focus_elevation_meters: camera.focus_elevation_meters,
        };
        Self {
            row: projection.world_to_screen_at_height(position, elevation).y,
            depth: crate::ground_contact::depth(position, elevation),
            // One world-depth unit spans half a tile of screen travel.
            per_pixel: 2.0 / (aoe_core::ISO_TILE_HEIGHT * camera.zoom),
            viewport: camera.viewport,
        }
    }

    /// The screen row where this plane reaches `depth` (a footprint's near corner).
    fn row(self, depth: f64) -> f64 {
        self.row + (depth - self.depth) / self.per_pixel
    }

    fn rows(self, sprite: &Sprite) -> [f64; 2] {
        let center = (1.0 - f64::from(sprite.position[1])) * self.viewport[1] / 2.0;
        let half = f64::from(sprite.radius[1]) * self.viewport[1] / 2.0;
        [center - half, center + half]
    }

    /// Lay a quad on the plane. It never occludes or outlines a body.
    pub(in crate::game_renderer) fn ground(self, mut sprite: Sprite) -> (Sprite, f64) {
        sprite.pages[3] &= !(Sprite::OCCLUDER | Sprite::UNIT_CONTOUR | 48);
        sprite.pages[3] |= Sprite::GROUND;
        (sprite, self.depth)
    }

    /// The rows of a quad above (`upper`) or below `row`, if any.
    fn crop(
        self,
        sprite: Sprite,
        frame: GameFrame,
        row: f64,
        upper: bool,
    ) -> Option<(Sprite, GameFrame)> {
        let [top, bottom] = self.rows(&sprite);
        let cut = ((row - top) / (bottom - top)).clamp(0.0, 1.0);
        let (from, to) = if upper { (0.0, cut) } else { (cut, 1.0) };
        if !(to > from) {
            return None;
        }
        let (mut part, mut cropped) = (sprite, frame);
        part.uv[1] += sprite.uv[3] * from as f32;
        part.uv[3] = sprite.uv[3] * (to - from) as f32;
        let [start, end] = [from, to].map(|t| top + (bottom - top) * t);
        part.position[1] = (1.0 - (start + end) / self.viewport[1]) as f32;
        part.radius[1] = ((end - start) / self.viewport[1]) as f32;
        cropped.size[1] = frame.size[1] * (to - from) as f32;
        cropped.anchor[1] = frame.anchor[1] - frame.size[1] * from as f32;
        Some((part, cropped))
    }

    /// Blend the authored shadow under the body, even where they overlap.
    /// A bridge deck's own shadow stays under the deck and is drawn as it is.
    #[inline(never)]
    pub(in crate::game_renderer) fn native_shadow(
        self,
        art: &GameArt,
        deck: bool,
        (mut sprite, frame, depth, id): (Sprite, GameFrame, f64, u64),
        emit: &mut dyn FnMut((Sprite, GameFrame, f64, u64)),
    ) {
        if art.has_resident_shadow(frame.stream) {
            sprite.pages[0] = crate::atlas_mask_page(sprite.pages[0]);
            sprite.pages[3] = Sprite::CAST_SHADOW;
            let weight = if deck { 1.0 } else { NATIVE_SHADOW_WEIGHT };
            sprite.color = [0.0, 0.0, 0.0, weight];
            // A deck's shadow has no outline, so only the layer bit differs.
            sprite.pages[3] |= u32::from(deck) * Sprite::DECK;
            self.lay((sprite, frame, depth, id), emit);
        }
    }

    /// A footprint body sorted at its near corner `depth`: above that corner's
    /// row it stands, while everything drawn below the corner
    /// (foundation edges, a collapse's debris and dust) lie on the ground.
    #[inline(never)]
    pub(in crate::game_renderer) fn footprint(
        self,
        (sprite, frame, depth, id): (Sprite, GameFrame, f64, u64),
        emit: &mut dyn FnMut((Sprite, GameFrame, f64, u64)),
    ) {
        let corner = self.row(depth);
        if let Some((upper, frame)) = self.crop(sprite, frame, corner, true) {
            emit((upper, frame, depth, id));
        }
        if let Some((lower, frame)) = self.crop(sprite, frame, corner, false) {
            let (lower, key) = self.ground(lower);
            emit((lower, frame, key, id));
        }
    }

    /// A finished deck is ground art that keeps its owner's outline where a
    /// building stands in front of it.
    #[inline(never)]
    pub(in crate::game_renderer) fn lay_deck(
        self,
        (sprite, frame, _, id): (Sprite, GameFrame, f64, u64),
        emit: &mut dyn FnMut((Sprite, GameFrame, f64, u64)),
    ) {
        let outline = sprite.pages[3] & Sprite::UNIT_CONTOUR;
        let (mut laid, key) = self.ground(sprite);
        laid.pages[3] |= outline | Sprite::DECK;
        emit((laid, frame, key, id));
    }

    /// Flat art (corpses, rubble, stumps, cast shadows) entirely on the ground.
    #[inline(never)]
    pub(in crate::game_renderer) fn lay(
        self,
        (sprite, frame, _, id): (Sprite, GameFrame, f64, u64),
        emit: &mut dyn FnMut((Sprite, GameFrame, f64, u64)),
    ) {
        let (sprite, key) = self.ground(sprite);
        emit((sprite, frame, key, id));
    }
}
