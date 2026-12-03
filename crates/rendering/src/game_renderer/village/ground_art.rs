//! Ground art lies on the terrain plane, as DE draws its shadow, rubble and
//! corpse layers under every standing object. A flat sprite at one sort depth
//! hid whatever stood behind its contact: rubble and corpses covered units
//! walking over them, a tree's shadow covered a woodcutter beside it, and the
//! terrain in front of a footprint painted over a collapse's falling debris.
//! Ground quads instead take the plane's depth row by row, so a standing body
//! wins every pixel at or above its feet and nearer ground never covers them.
use super::*;

/// Above the plane, so coplanar or coarser terrain never covers ground art,
/// and far below the 1.5 clearance that keeps every standing body in front.
pub(super) const GROUND_LIFT: f64 = 0.25;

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

    fn depth(self, row: f64) -> f64 {
        self.depth + (row - self.row) * self.per_pixel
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
        let key = self.depth + GROUND_LIFT;
        let [top, bottom] = self.rows(&sprite);
        sprite.pages[3] &= !(Sprite::OCCLUDER | Sprite::UNIT_CONTOUR | 48);
        sprite.pages[3] |= Sprite::GROUND;
        sprite.depths[0] = (self.depth(top) + GROUND_LIFT - key) as f32;
        sprite.depths[1] = (self.depth(bottom) + GROUND_LIFT - key) as f32;
        (sprite, key)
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

    /// A body standing on the plane: its opaque texels keep the flat sort
    /// depth, its translucent shadow texels lie on the ground.
    pub(in crate::game_renderer) fn standing(
        self,
        (sprite, frame, depth, id): (Sprite, GameFrame, f64, u64),
        emit: &mut dyn FnMut((Sprite, GameFrame, f64, u64)),
    ) {
        let mut body = sprite;
        body.pages[3] |= Sprite::BODY_TEXELS;
        emit((body, frame, depth, id));
        let mut shadow = sprite;
        shadow.pages[3] |= Sprite::SHADOW_TEXELS;
        let (shadow, key) = self.ground(shadow);
        emit((shadow, frame, key, id));
    }

    /// A footprint body sorted at its near corner `depth`: above that corner's
    /// row it stands, while its shadow and everything drawn below the corner
    /// (foundation edges, a collapse's debris and dust) lie on the ground.
    pub(in crate::game_renderer) fn footprint(
        self,
        (sprite, frame, depth, id): (Sprite, GameFrame, f64, u64),
        emit: &mut dyn FnMut((Sprite, GameFrame, f64, u64)),
    ) {
        let corner = self.row(depth);
        if let Some((upper, frame)) = self.crop(sprite, frame, corner, true) {
            self.standing((upper, frame, depth, id), emit);
        }
        if let Some((lower, frame)) = self.crop(sprite, frame, corner, false) {
            let (lower, key) = self.ground(lower);
            emit((lower, frame, key, id));
        }
    }

    /// Flat art (corpses, rubble, stumps, cast shadows) entirely on the ground.
    pub(in crate::game_renderer) fn lay(
        self,
        (sprite, frame, _, id): (Sprite, GameFrame, f64, u64),
        emit: &mut dyn FnMut((Sprite, GameFrame, f64, u64)),
    ) {
        let (sprite, key) = self.ground(sprite);
        emit((sprite, frame, key, id));
    }
}
