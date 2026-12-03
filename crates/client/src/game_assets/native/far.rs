//! Far-view thumbnails share the detailed renderer's resolved DAT building recipes.
use super::*;

#[wasm_bindgen(module = "/src/game_assets/manifest.js")]
extern "C" {
    fn thumbnail_part(
        source: &js_sys::Array,
        rect: &[u16],
        anchor: &[i32],
        dx: f64,
        dy: f64,
    ) -> JsValue;
    pub(in crate::game_assets) fn install_thumbnails(recipes: &js_sys::Map);
}

pub(in crate::game_assets) fn thumbnails(manifest: &Manifest) -> Result<js_sys::Map, JsValue> {
    let recipes = js_sys::Map::new();
    for building in &manifest.buildings {
        let parts = js_sys::Array::new();
        for part in &building.parts {
            let Some(record) = part.record else { continue };
            let frame = &manifest.frames[record];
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
            let [ne, se] = part.misplacement.map(f64::from);
            parts.push(&thumbnail_part(
                &source,
                &[frame.x, frame.y, frame.width, frame.height],
                &[frame.anchor_x, frame.anchor_y],
                f64::from(part.offset[0]) + (ne + se) * 48.0,
                f64::from(part.offset[1]) + (se - ne) * 24.0,
            ));
        }
        if parts.length() != 0 {
            recipes.set(&building.unit_id.into(), &parts);
        }
    }
    Ok(recipes)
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
