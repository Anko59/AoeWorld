//! Bind semantic ground roles to the current DAT terrain directory.
use super::*;
use aoe_assets::pack::TerrainSheet;
use std::ops::Range;

/// DAT terrain per renderer slot: twelve base grounds, then the regional DE
/// grounds (savannah 41, cracked desert 45, jungle grass 60, flower grass 122)
/// and last the water depth sheets, ending with 24 (g_rd1), clean paving.
const IDS: [u16; 21] = [
    12, 100, 6, 14, 40, 1, 10, 11, 9, 0, 2, 124, 41, 45, 60, 122, 23, 22, 26, 4, 24,
];
const GROUNDS: usize = 16;
type SelectedSheet = (Range<usize>, TerrainTopology);
pub(super) type ExtraSheets = [Option<SelectedSheet>; 3];

pub(super) fn selection(
    manifest: &Manifest,
    selected: &mut Vec<usize>,
    domains: &mut Vec<AtlasDomain>,
    ranges: &mut RoleRanges,
    topologies: &mut [Option<TerrainTopology>; 16],
    depths: &mut [Option<TerrainTopology>; 5],
) -> Result<ExtraSheets, JsValue> {
    if manifest.terrains.is_empty() {
        return Ok([None, None, None]);
    }
    let mut select = |sheet: &TerrainSheet| -> Result<SelectedSheet, JsValue> {
        let topology = TerrainTopology::Dds {
            size: sheet.size,
            period: sheet.period,
            level: sheet.size[0].max(sheet.size[1]).ilog2().saturating_sub(8) as u8,
        };
        let count = topology
            .dds_frames()
            .ok_or("Invalid native terrain topology")?;
        let frames = source_frames(manifest, &sheet.source, count as u32)
            .ok_or("Incomplete native terrain mip chain")?;
        if frames.iter().any(|&i| manifest.frames[i].native.is_none()) {
            return Err(error("Native terrain must use chunks"));
        }
        if selected.len() + frames.len() > MAX_SELECTED_FRAMES {
            return Err(error("Too many terrain frames"));
        }
        let start = selected.len();
        domains.extend(std::iter::repeat_n(AtlasDomain::Terrain, frames.len()));
        selected.extend_from_slice(frames);
        Ok((start..selected.len(), topology))
    };
    for (slot, id) in IDS.into_iter().enumerate() {
        let sheet = manifest
            .terrains
            .iter()
            .find(|t| t.id == id)
            .ok_or("Missing DAT terrain binding")?;
        let (range, topology) = select(sheet)?;
        let role = if slot < GROUNDS {
            TERRAIN_ROLES[slot]
        } else {
            WATER_DEPTH_ROLES[slot - GROUNDS]
        };
        ranges[role as usize] = Some(range);
        if slot < GROUNDS {
            topologies[slot] = Some(topology);
        } else {
            depths[slot - GROUNDS] = Some(topology);
        }
    }
    // DAT 7 is the planted surface (g_fm1). DAT 29 is Farm, 0% (g_fc1).
    // DAT 78 is the worn road (g_rd5). Older packs can lack it.
    let mut extra = [None, None, None];
    for (id, target) in [7, 29, 78].into_iter().zip(&mut extra) {
        *target = manifest
            .terrains
            .iter()
            .find(|t| t.id == id)
            .map(&mut select)
            .transpose()?;
    }
    Ok(extra)
}
