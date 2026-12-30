//! Startup selection and static uploads beside the native animation cache.
use super::*;
mod art;
mod civilisations;
#[cfg(test)]
pub(crate) use civilisations::replace_art as replace_civilisation_art;
pub(crate) use civilisations::{animation as civilisation_animation, art as civilisation_art};
mod prepare;
mod terrain;

#[inline(never)]
pub(crate) async fn load(
    sink: &mut dyn AtlasSink,
) -> Result<(GameArt, [u8; 3], Option<NativeFrames>), JsValue> {
    let team = team_colour();
    let bytes = fetch_optional("/asset-pack/manifest.json")
        .await?
        .ok_or_else(missing_pack)?;
    let mut manifest = manifest::decode(bytes)?;
    manifest.buildings =
        recipes::decode(&manifest.building_data, &manifest.frames).map_err(error)?;
    building_sprites::overlay(&mut manifest).await?;
    crate::building_ui::content::install_animals(&manifest.animals)?;
    let civilisation_art = civilisations::load(&mut manifest).await?;
    // The strategic view also needs buildings that the gameplay atlas filters out.
    let thumbnails = native::far::thumbnails(&manifest, civilisation_art.as_ref())?;
    let mut prepared = prepare::prepare(manifest, team, civilisation_art.as_ref())?;
    prepared.art.pick_masks = streaming::Input {
        pages: prepared.pages,
        manifest: &prepared.manifest,
        selected: &prepared.selected,
        placements: &prepared.placements,
        maskable: &prepared.maskable,
        actor_ranges: &prepared.actor_ranges,
        art: &prepared.art,
        team,
    }
    .upload(sink)
    .await?;
    native::far::install_thumbnails(&thumbnails);
    civilisations::install(civilisation_art);
    Ok((prepared.art, team, prepared.native))
}
