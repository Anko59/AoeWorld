//! Bounded building subset from trial and optional DE overlay packs.
use super::*;

/// Optional overlay is served from a private pack link made by assets-import-de.
#[inline(never)]
pub(super) async fn overlay(manifest: &mut Manifest) -> Result<(), JsValue> {
    if append_category(manifest, "buildings").await?
        && !append_category(manifest, "buildings/actors").await?
    {
        return Err(error(
            "Missing native actor category; regenerate the DE pack",
        ));
    }
    Ok(())
}

pub(super) async fn append_category(
    manifest: &mut Manifest,
    prefix: &str,
) -> Result<bool, JsValue> {
    let path = format!("/asset-pack/{prefix}/manifest.json");
    let Some(bytes) = fetch_optional(&path).await? else {
        return Ok(false);
    };
    merge(manifest, manifest::decode(bytes)?, prefix)?;
    Ok(true)
}

pub(super) fn merge(
    manifest: &mut Manifest,
    mut extra: Manifest,
    prefix: &str,
) -> Result<(), JsValue> {
    if extra.version != 1
        || extra.pages.len() > 256
        || extra.frames.len() > aoe_assets::pack::MAX_FRAMES
        || manifest.pages.len() + extra.pages.len() > u16::MAX as usize
    {
        return Err(JsValue::from_str("Invalid building pack"));
    }
    let offset = manifest.pages.len() as u16;
    let old_chunks = if prefix == "civilisations" {
        0
    } else {
        manifest.chunks.len()
    };
    if old_chunks + extra.chunks.len() > aoe_assets::pack::frame_chunks::MAX_CHUNKS
        || manifest.chunks.len() + extra.chunks.len() > usize::from(u16::MAX)
    {
        return Err(JsValue::from_str("Too many native chunks"));
    }
    let chunk_offset = manifest.chunks.len() as u16;
    if prefix == "civilisations"
        && (!extra.terrains.is_empty()
            || extra.building_data != "00"
            || extra
                .frames
                .iter()
                .any(|frame| frame.native.is_none() && !frame.source.starts_with("de/interface/")))
    {
        return Err(JsValue::from_str("Invalid streamed civilisation pack"));
    }
    if prefix == "civilisations" {
        // UI icons are read by the command card, outside the world atlas.
        extra.frames.retain(|frame| frame.native.is_some());
    }
    for chunk in &mut extra.chunks {
        if chunk.file.contains('/')
            || chunk.file.contains('\\')
            || chunk.file == ".."
            || chunk.file == "."
        {
            return Err(JsValue::from_str("Invalid native chunk name"));
        }
        chunk.file = format!("{prefix}/{}", chunk.file);
    }
    for page in &mut extra.pages {
        for name in [&mut page.color, &mut page.player, &mut page.shadow] {
            if name.contains('/') || name.contains('\\') {
                return Err(JsValue::from_str("Invalid building page"));
            }
            *name = format!("{prefix}/{name}");
        }
    }
    for frame in &mut extra.frames {
        if let Some(location) = &mut frame.native {
            if usize::from(location.chunk) >= extra.chunks.len() {
                return Err(JsValue::from_str("Invalid native chunk index"));
            }
            location.chunk += chunk_offset;
            continue;
        }
        if usize::from(frame.page) >= extra.pages.len() {
            return Err(JsValue::from_str("Invalid building page index"));
        }
        frame.page += offset;
    }
    if extra.building_data != "00" {
        let mut recipes =
            super::recipes::decode(&extra.building_data, &extra.frames).map_err(error)?;
        for b in &mut recipes {
            for p in b
                .parts
                .iter_mut()
                .chain(&mut b.construction)
                .chain(b.states.iter_mut().flat_map(|(_, p)| p))
                .chain(b.damage.iter_mut().flat_map(|d| &mut d.parts))
            {
                if let Some(record) = &mut p.record {
                    *record += manifest.frames.len();
                }
            }
        }
        if prefix == "buildings/actors" {
            merge_fire(manifest, &extra, recipes)?;
        } else {
            replace_buildings(manifest, recipes);
        }
    }
    if !extra.terrains.is_empty() {
        manifest.terrains = extra.terrains;
    }
    if prefix == "buildings/actors" {
        manifest.animals = extra.animals;
    }
    manifest.pages.extend(extra.pages);
    manifest.chunks.extend(extra.chunks);
    manifest.frames.extend(extra.frames);
    Ok(())
}

fn replace_buildings(manifest: &mut Manifest, mut recipes: Vec<manifest::BuildingComposition>) {
    // Keep trial fire until the corresponding native fire stage is loaded.
    for building in &mut recipes {
        if let Some(base) = manifest
            .buildings
            .iter()
            .find(|old| old.unit_id == building.unit_id)
        {
            for damage in &mut building.damage {
                if damage.parts.is_empty()
                    && let Some(base) = base.damage.iter().find(|old| same_stage(old, damage))
                {
                    damage.parts = base.parts.clone();
                }
            }
        }
    }
    manifest
        .buildings
        .retain(|old| !recipes.iter().any(|new| new.unit_id == old.unit_id));
    manifest.buildings.extend(recipes);
}

fn same_stage(a: &manifest::BuildingDamage, b: &manifest::BuildingDamage) -> bool {
    a.damage_percent == b.damage_percent && a.apply_mode == b.apply_mode
}

fn merge_fire(
    manifest: &mut Manifest,
    actors: &Manifest,
    recipes: Vec<manifest::BuildingComposition>,
) -> Result<(), JsValue> {
    let first_actor = manifest.frames.len();
    for recipe in recipes {
        if !recipe.parts.is_empty() || !recipe.construction.is_empty() || !recipe.states.is_empty()
        {
            return Err(error("Invalid actor building recipe"));
        }
        let building = manifest
            .buildings
            .iter_mut()
            .find(|building| building.unit_id == recipe.unit_id)
            .ok_or_else(|| error("Missing world building recipe"))?;
        for fire in recipe
            .damage
            .into_iter()
            .filter(|stage| !stage.parts.is_empty())
        {
            if !fire.parts.iter().all(|part| {
                part.record
                    .and_then(|index| index.checked_sub(first_actor))
                    .and_then(|index| actors.frames.get(index))
                    .is_some_and(|frame| frame.source.starts_with("de/particles/"))
            }) {
                return Err(error("Invalid building fire frame"));
            }
            let stage = building
                .damage
                .iter_mut()
                .find(|stage| same_stage(stage, &fire))
                .ok_or_else(|| error("Missing world damage stage"))?;
            stage.parts.retain(|part| {
                part.record
                    .and_then(|index| manifest.frames.get(index))
                    .is_some_and(|frame| frame.source.starts_with("de/"))
            });
            stage.parts.extend(fire.parts);
        }
    }
    Ok(())
}

/// The licensed DE install supplies the waypoint flag absent from the trial.
/// Sample its 90-cell loop into ten cells; classic MFLAG remains the base pack.
pub(super) fn rally(
    manifest: &Manifest,
    selected: &mut Vec<usize>,
    domains: &mut Vec<AtlasDomain>,
) -> Result<Option<std::ops::Range<usize>>, JsValue> {
    let source = "de/b_misc_waypoint_flag_x1.sld";
    let Some(frames) = source_frames(manifest, source, 90) else {
        if source_present(manifest, source) {
            return Err(error("Corrupt rally flag art"));
        }
        return Ok(None);
    };
    if selected.len() > MAX_SELECTED_FRAMES - 10 {
        return Err(error("Too many selected flag frames"));
    }
    let start = selected.len();
    selected.extend(frames.iter().step_by(9));
    domains.extend(std::iter::repeat_n(AtlasDomain::Objects, 10));
    Ok(Some(start..selected.len()))
}

pub(super) fn rally_frames(
    records: &[GameFrame],
    range: Option<std::ops::Range<usize>>,
    classic: Vec<GameFrame>,
) -> Vec<GameFrame> {
    range.map_or(classic, |r| records[r].to_vec())
}
