//! Canvas counterpart of the two coast shader kernels.
use super::*;

fn smooth(low: f32, high: f32, at: f32) -> f32 {
    let t = ((at - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(super) fn sample(
    triangle: &ProjectedSurfaceTriangle,
    atlas: &(impl Pixels + ?Sized),
    locals: [[f64; 2]; 3],
    sheets: [directory::Sheet; 3],
    barycentric: [f64; 3],
    gradient: [[f64; 2]; 2],
    stencil: crate::AtlasAddress,
    ground: Option<[u8; 4]>,
) -> [u8; 4] {
    let position = [0, 1].map(|axis| {
        locals[0][axis] * barycentric[0]
            + locals[1][axis] * barycentric[1]
            + locals[2][axis] * barycentric[2]
    });
    let cell = position.map(f64::floor);
    let tile = [0, 1].map(|axis| triangle.texture_tile[axis].wrapping_add(cell[axis] as i32));
    let local = [0, 1].map(|i| position[i] - cell[i]);
    let inside = local.map(|v| v as f32);
    let read = |sheet: directory::Sheet| {
        let (frame, uv, grad) =
            sheet.sample(atlas.directory(), tile, directory::diamond(local), gradient);
        filter::sample(atlas, frame, uv, filter::offsets(frame, grad)).map(f32::from)
    };
    let position = position.map(|v| v as f32);
    let rows = stencil.uv;
    let [cover, depth] = mix::coast::profile(rows, position);
    let [x, y] = [0, 1].map(|i| ((tile[i] & 63) as f32 + inside[i]) * 0.09817477);
    let a = (x * 5.0 + y * 2.0).sin();
    let b = (y * 7.0 - x * 3.0).sin();
    let c = (x * 13.0 - y * 5.0).sin();
    let reach = smooth(0.0, 0.3, cover.min(1.0 - cover));
    let level = cover + reach * (0.071 * a + 0.047 * b + 0.021 * c);
    let wet = smooth(0.16 + 0.07 * b, 0.46, level);
    let sea = smooth(0.42, 0.69 + 0.08 * a, level);
    let depth = depth * smooth(0.62, 0.96, level);
    let middle = smooth(0.01, 8.0 / 15.0, depth);
    let deep = smooth(8.0 / 15.0, 0.99, depth);
    let masks = if ground.is_some() {
        let bits = rows[3] as u32 - 1;
        (bits & 511) | (bits >> 9) << 18
    } else {
        rows[3] as u32 | stencil.page << 24
    };
    let mut beach = [0.0; 4];
    if sea < 1.0 {
        let dry = triangle.texture_materials.map(|m| m[0]);
        let sand = read(directory::sheet(atlas.directory(), 2).unwrap_or(sheets[0]));
        let sand = if masks >> 18 != 0 {
            let pale = read(directory::sheet(atlas.directory(), 3).unwrap_or(sheets[0]));
            let amount = smooth(0.15, 0.85, mix::coast::mask(masks >> 18, position));
            std::array::from_fn(|i| sand[i] + (pale[i] - sand[i]) * amount)
        } else {
            sand
        };
        beach = sand;
        if let Some(ground) = ground {
            // The outer ring of a straight bank reaches 0.10 coverage.
            // Its dry edge must still match the unmodified inland face.
            let f = smooth(0.14, 0.24, cover);
            beach = std::array::from_fn(|i| f32::from(ground[i]) * (1.0 - f) + sand[i] * f);
        } else if dry != Some(2) {
            let mut apron = smooth(0.12, 0.32, cover);
            let land = masks >> 9;
            if matches!(dry, Some(17 | 19)) {
                apron = apron.max(landscape::soil(
                    land,
                    position,
                    landscape::margin(tile, inside),
                ));
            } else {
                let amount =
                    mix::coast::mask(land, position) + 0.19 * landscape::margin(tile, inside);
                apron = apron.max(1.0 - smooth(0.20, 0.80, amount));
            }
            if apron < 1.0 {
                let ground = read(sheets[0]);
                beach = std::array::from_fn(|i| ground[i] + (sand[i] - ground[i]) * apron);
            }
        }
        for (channel, loss) in beach.iter_mut().zip([0.24, 0.20, 0.14]) {
            *channel *= 1.0 - loss * wet;
        }
    }
    let mut water = [0.0; 4];
    if sea > 0.0 && middle < 1.0 {
        water = read(directory::sheet(atlas.directory(), 10).unwrap_or(sheets[1]));
        let wash = 1.0 - smooth(0.56, 0.94, level);
        for (channel, tint) in water.iter_mut().zip([0.085, 0.13, 0.065]) {
            *channel += 255.0 * tint * wash;
        }
    }
    if masks & 511 != 0 && sea > 0.0 && middle < 1.0 {
        let ford = mix::coast::mask(masks & 511, position);
        let lilies = read(directory::sheet(atlas.directory(), 12).unwrap_or(sheets[1]));
        let soil = read(directory::sheet(atlas.directory(), 2).unwrap_or(sheets[0]));
        for i in 0..4 {
            water[i] += (soil[i] * 0.15 + lilies[i] * 0.85 - water[i]) * ford;
        }
    }
    let mut blue = [0.0; 4];
    if middle > deep {
        blue = read(directory::sheet(atlas.directory(), 5).unwrap_or(sheets[2]));
    }
    let mut dark = [0.0; 4];
    if deep > 0.0 {
        dark = read(directory::sheet(atlas.directory(), 11).unwrap_or(sheets[2]));
    }
    let mut colour = std::array::from_fn(|i| {
        beach[i] * (1.0 - sea)
            + sea * (water[i] * (1.0 - middle) + blue[i] * (middle - deep) + dark[i] * deep)
    });
    if (level - 0.5).abs() < 0.05 {
        let grit = landscape::margin(tile, inside);
        let crest = 1.0 - smooth(0.003, 0.019, (level - 0.5 + 0.013 * grit).abs());
        let foam = crest * (0.23 + 1.90 * grit + 0.22 * c).clamp(0.0, 0.85);
        for (channel, tint) in colour.iter_mut().zip([0.99, 0.98, 0.89]) {
            *channel += (255.0 * tint - *channel) * foam;
        }
    }
    if ground.is_some() {
        return colour.map(|c| c.round() as u8);
    }
    let lit = landscape::blend(
        [colour; 3],
        [1.0, 0.0, 0.0],
        triangle.tint,
        triangle.appearance,
    );
    wear_sample(lit, triangle.wear())
}
