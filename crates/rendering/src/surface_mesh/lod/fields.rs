//! Only the outside of a continuous patch of furrows meets the apron.
//! Read neighbours from the source halo, including across chunk boundaries.
use super::*;

pub(super) fn borders(terrain: &[SceneTerrain], faces: &mut [ProjectedSurfaceTriangle]) {
    let field = |f: &ProjectedSurfaceTriangle| {
        !f.skirt() && appearance::is_farm_field(f.material) && f.appearance == 0
    };
    if !faces.iter().any(field) {
        return;
    }
    let mut crops = crate::WorldKeyIndex::default();
    for sample in terrain {
        if appearance::is_farm_field(sample.material) {
            crops.entry(tile_key(sample.position));
        }
    }
    for face in faces.iter_mut().filter(|f| field(f)) {
        let [x, y] = face.texture_tile;
        let side = face
            .points
            .iter()
            .map(|p| p.world[0] as i32 - x)
            .max()
            .unwrap_or(0);
        if !(1..=32).contains(&side) {
            continue;
        }
        // On a coarse patch, protect a whole side if any of it touches
        // another field. The mesh budget can combine several planted tiles.
        let mut edges = 15;
        for i in 0..side {
            let adjacent = [
                [x - 1, y + i],
                [x + side, y + i],
                [x + i, y - 1],
                [x + i, y + side],
            ];
            for (bit, tile) in adjacent.into_iter().enumerate() {
                if crops.get(tile).is_some() {
                    edges &= !(1 << bit);
                }
            }
        }
        if edges != 0 {
            // Palette 7 has no forest. Its floor bits hold four exposed sides
            // and the patch width in tiles, identical on both triangles.
            face.appearance = 15 | edges << 4 | (side as u32) << 8;
        }
    }
}
