//! Far-view thumbnails share the detailed renderer's resolved building art.
use super::*;
use aoe_assets::catalog::civilisations::CivilisationArt;

#[wasm_bindgen(module = "/src/game_assets/manifest.js")]
extern "C" {
    fn thumbnail_part(
        source: &js_sys::Array,
        rect: &[u16],
        anchor: &[i32],
        dx: f64,
        dy: f64,
        scale: u8,
    ) -> JsValue;
    pub(in crate::game_assets) fn install_thumbnails(recipes: &js_sys::Map);
}

pub(crate) const fn civilisation_thumbnail_key(clip: u16) -> i32 {
    // Stock composition keys are DAT object IDs. Civilisation clips index a
    // separate table, with one thumbnail shared by all bindings to the clip.
    65536 + clip as i32
}

pub(in crate::game_assets) fn thumbnails(
    manifest: &Manifest,
    art: Option<&CivilisationArt>,
) -> Result<js_sys::Map, JsValue> {
    let recipes = js_sys::Map::new();
    for building in &manifest.buildings {
        let parts = js_sys::Array::new();
        for part in &building.parts {
            let Some(mut record) = part.record else {
                continue;
            };
            // A baked bridge piece starts at its steepest slope; show the
            // straight one.
            // The importer gives a baked piece 65 slopes, the straight one
            // in the middle.
            if (605..=610).contains(&building.unit_id) && part.angles == 65 {
                record += 32;
            }
            let [ne, se] = part.misplacement.map(f64::from);
            parts.push(&part_recipe(
                manifest,
                &manifest.frames[record],
                [
                    f64::from(part.offset[0]) + (ne + se) * 48.0,
                    f64::from(part.offset[1]) + (se - ne) * 24.0,
                ],
                1,
            )?);
        }
        if parts.length() != 0 {
            recipes.set(&building.unit_id.into(), &parts);
        }
    }
    if let Some(art) = art {
        let mut slots = vec![false; art.animations.len()];
        for slot in art.buildings.iter().filter_map(|row| row.idle) {
            slots[usize::from(slot)] = true;
        }
        for (index, used) in slots.into_iter().enumerate() {
            if !used {
                continue;
            }
            let slot = index as u16;
            let clip = art.animations[usize::from(slot)];
            let source = clip.source();
            let records = source_frames(manifest, &source, 1)
                .ok_or_else(|| error(format!("Missing building thumbnail {source}")))?;
            let part = part_recipe(manifest, &manifest.frames[records[0]], [0.0; 2], clip.scale)?;
            recipes.set(
                &civilisation_thumbnail_key(slot).into(),
                &js_sys::Array::of1(&part),
            );
        }
    }
    Ok(recipes)
}

fn part_recipe(
    manifest: &Manifest,
    frame: &manifest::FrameRecord,
    [dx, dy]: [f64; 2],
    scale: u8,
) -> Result<JsValue, JsValue> {
    let source = if let Some(location) = frame.native {
        let chunk = manifest
            .chunks
            .get(usize::from(location.chunk))
            .ok_or("Invalid thumbnail chunk")?;
        js_sys::Array::of3(
            &chunk.file.as_str().into(),
            &location.offset.into(),
            &location.length.into(),
        )
    } else {
        let page = manifest
            .pages
            .get(usize::from(frame.page))
            .ok_or("Invalid thumbnail page")?;
        js_sys::Array::of2(&page.color.as_str().into(), &page.player.as_str().into())
    };
    Ok(thumbnail_part(
        &source,
        &[frame.x, frame.y, frame.width, frame.height],
        &[frame.anchor_x, frame.anchor_y],
        dx,
        dy,
        scale,
    ))
}

#[wasm_bindgen]
pub fn strategic_frame(
    bytes: &[u8],
    width: u16,
    height: u16,
    colour: u32,
) -> Result<Vec<u8>, JsValue> {
    let [mut pixels, mask, shadow] =
        compressed::decode_frame(bytes, [width, height]).map_err(error)?;
    let team = [(colour >> 16) as u8, (colour >> 8) as u8, colour as u8];
    for (i, pixel) in pixels.chunks_exact_mut(4).enumerate() {
        let at = i * 4;
        let base = [pixel[0], pixel[1], pixel[2], pixel[3]];
        pixel.copy_from_slice(&aoe_assets::pack::blend_player(
            base,
            mask[at],
            mask[at + 3],
            team,
        ));
        if pixel[3] == 0 {
            pixel.copy_from_slice(&shadow[at..at + 4]);
        }
    }
    Ok(pixels)
}

#[cfg(test)]
#[path = "tests/far.rs"]
mod tests;
