use super::*;
use aoe_assets::catalog::civilisations::{CATALOGUE_FILE, CivilisationArt, NativeAnimation};
use std::{cell::RefCell, rc::Rc};

const CATEGORY: &str = "civilisations";

thread_local! {
    static ART: RefCell<Option<Rc<CivilisationArt>>> = const { RefCell::new(None) };
}

pub(crate) fn art() -> Option<Rc<CivilisationArt>> {
    ART.with_borrow(Clone::clone)
}

#[cfg(test)]
pub(crate) fn replace_art(data: Option<Rc<CivilisationArt>>) -> Option<Rc<CivilisationArt>> {
    ART.replace(data)
}

pub(super) fn install(data: Option<CivilisationArt>) {
    ART.replace(data.map(Rc::new));
}

pub(crate) fn animation(art: &CivilisationArt, index: u16) -> Option<(u16, NativeAnimation)> {
    let base = crate::building_ui::content::sprites().len();
    let animation = *art.animations.get(usize::from(index))?;
    Some((u16::try_from(base + usize::from(index)).ok()?, animation))
}

pub(super) async fn load(manifest: &mut Manifest) -> Result<Option<CivilisationArt>, JsValue> {
    let path = format!("/asset-pack/{CATEGORY}/{CATALOGUE_FILE}");
    let Some(bytes) = fetch_optional(&path).await? else {
        return Ok(None);
    };
    let catalogue = CivilisationArt::decode(&bytes.to_vec()).map_err(JsValue::from_str)?;
    if !building_sprites::append_category(manifest, CATEGORY).await? {
        return Err(JsValue::from_str(
            "Civilisation art catalogue has no sprite manifest",
        ));
    }
    Ok(Some(catalogue))
}

pub(super) fn select(
    manifest: &Manifest,
    catalogue: &CivilisationArt,
) -> Result<Vec<usize>, JsValue> {
    let mut selected = Vec::new();
    for &a in &catalogue.animations {
        let source = a.source();
        let count = a.frame_count();
        if count as usize > MAX_SELECTED_FRAMES.saturating_sub(selected.len()) {
            return Err(JsValue::from_str(
                "Civilisation frames exceed the bounded logical atlas",
            ));
        }
        let frames = source_frames(manifest, &source, count)
            .ok_or_else(|| error(format!("Missing civilisation animation {}", a.id)))?;
        if frames.iter().any(|&i| {
            let frame = &manifest.frames[i];
            frame.x != 0
                || frame.y != 0
                || frame.page != 0
                || frame
                    .native
                    .and_then(|entry| manifest.chunks.get(entry.chunk as usize))
                    .is_none_or(|chunk| !chunk.file.starts_with("civilisations/"))
        }) || manifest.frames.sources().len(&source) != frames.len()
        {
            return Err(error(format!("Invalid civilisation animation {}", a.id)));
        }
        selected.extend_from_slice(frames);
    }
    Ok(selected)
}

pub(super) fn resolve(art: &mut GameArt, mut records: &[GameFrame], catalogue: &CivilisationArt) {
    for clip in &catalogue.animations {
        let (cells, remaining) = records.split_at(clip.frame_count() as usize);
        records = remaining;
        let frames = cells
            .iter()
            .map(|frame| geometry(*frame, clip.scale))
            .collect();
        art.actor_rows.push(usize::from(clip.rows));
        art.actors.push(frames);
    }
}

fn geometry(frame: GameFrame, resolution: u8) -> GameFrame {
    // Stock world sprites already use 1x DE pixels. The shared renderer
    // applies the world and camera scales after this projection.
    let scale = 1.0 / f32::from(resolution);
    GameFrame {
        size: frame.size.map(|px| px * scale),
        anchor: frame.anchor.map(|px| px * scale),
        ..frame
    }
}

#[path = "civilisations/tests.rs"]
#[cfg(test)]
mod tests;
