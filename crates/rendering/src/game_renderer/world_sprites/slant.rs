//! Map the authored deck along the bank line. As for diagonal roads, measure
//! width perpendicular to travel in tile space, before isometric projection.
use super::*;

impl SceneUnit {
    pub fn along_bridge(
        mut self,
        tiles: &[aoe_core::TileCoord],
        index: usize,
        wooden: bool,
    ) -> Self {
        self.facing = 0;
        if tiles.len() < 2 || index >= tiles.len() {
            return self.with_bridge_material(wooden);
        }
        let first = tiles[0];
        let last = tiles[tiles.len() - 1];
        let dx = f64::from(last.x - first.x);
        let dy = f64::from(last.y - first.y);
        let slope = if dx.abs() >= dy.abs() {
            dy / dx
        } else {
            dx / dy
        };
        // The major axis is in the art slot. Keep material and signed slope
        // in facing so even the longest preview (63 steps) has a nonzero turn.
        self.facing = (slope * 63.).round() as i8 as u8 & 127;
        if dx != 0. && dy != 0. {
            let t = index as f64 / (tiles.len() - 1) as f64;
            let tile = tiles[index];
            let [x, y] = &mut self.position;
            for (p, start, delta, cell) in [(x, first.x, dx, tile.x), (y, first.y, dy, tile.y)] {
                // Bias exact half-cell ties into the walkable cell for Decks.
                *p = (f64::from(start) + 0.5 + t * delta)
                    .clamp(f64::from(cell), f64::from(cell) + 1. - 1e-8);
            }
        }
        self.with_bridge_material(wooden)
    }
}

fn transform(frame: &mut GameFrame, along_x: bool, slope: f32) -> [f32; 4] {
    let n = (1. + slope * slope).sqrt().recip();
    // One piece per major-axis step. Only stretch along the span.
    let project = |x: f32, y: f32| {
        let (u, v) = (y + x * 0.5, y - x * 0.5);
        let (u, v) = if along_x {
            (u - slope * n * v, slope * u + n * v)
        } else {
            (n * u + slope * v, v - slope * n * u)
        };
        [u - v, (u + v) * 0.5]
    };
    let [w, h] = frame.size;
    let [a, c] = project(w, 0.);
    let [b, d] = project(0., h);
    let [x, y] = project(w * 0.5 - frame.anchor[0], h * 0.5 - frame.anchor[1]);
    let (width, height) = (a.abs() + b.abs(), c.abs() + d.abs());
    frame.size = [width, height];
    frame.anchor = [width * 0.5 - x, height * 0.5 - y];
    [a / width, b / width, c / height, d / height]
}

pub(super) fn building_sprite(
    mut frame: GameFrame,
    unit: SceneUnit,
    camera: SceneCamera,
) -> Option<(Sprite, GameFrame)> {
    let deck = bounds::bridge_deck(unit);
    let turn = ((unit.facing << 1) as i8) >> 1;
    let matrix = (deck && turn != 0).then(|| {
        transform(
            &mut frame,
            unit.kind.building_slot().is_some_and(|s| s >= 68),
            f32::from(turn) / 63.,
        )
    });
    let sprite = scene_sprite(
        frame,
        unit.position,
        f64::from(unit.elevation_meters),
        camera,
    )?;
    let mut sprite = if deck {
        sprite.with_unit_contour(unit.visual.outline_colour())
    } else {
        sprite.with_owner(unit.visual)
    };
    if let Some(matrix) = matrix {
        sprite.pages[3] |= Sprite::SLANTED;
        sprite.terrain_blend[1] = matrix;
    }
    Some((sprite, scaled(frame, camera.zoom as f32)))
}

// Normalized rows have positive diagonals and absolute sum one. Only the
// off-diagonals need to survive for picking after the sprite buffer is gone.
pub(in crate::game_renderer) fn skew(sprite: &Sprite) -> [f32; 2] {
    if sprite.pages[3] & Sprite::SLANTED == 0 {
        return [0.; 2];
    }
    let [_, b, c, _] = sprite.terrain_blend[1];
    [b, c]
}

pub(in crate::game_renderer) fn local(skew: [f32; 2], x: f64, y: f64) -> [f64; 2] {
    if skew == [0.; 2] {
        return [x, y];
    }
    let [b, c] = skew.map(f64::from);
    let (a, d) = (1. - b.abs(), 1. - c.abs());
    let det = a * d - b * c;
    let (x, y) = (x - 0.5, y - 0.5);
    [0.5 + (d * x - b * y) / det, 0.5 + (a * y - c * x) / det]
}
