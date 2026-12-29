use crate::GeodataError;
use aoe_map::{ENVIRONMENT_PAGE_SAMPLES, FieldPyramid, HistoricalLandUsePage, MapRequest};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read},
    path::{Path, PathBuf},
};
use zip::ZipArchive;

mod area;
mod area_reader;
pub(super) mod area_stream;
mod geographic_correction;
pub use area::{
    HydeAreaAllocation, HydeAreaState, HydeGeographicPoint, HydeSourceAreaCell, HydeTargetAreaCell,
    allocate_hyde_area_window, prepare_hyde_area_pyramid,
};
pub use area_reader::prepare_hyde_area_600;
pub use area_reader::prepare_hyde_area_600_with_corrections;
pub use geographic_correction::{
    GEOGRAPHIC_HISTORICAL_CORRECTION_SCHEMA_VERSION, GeographicHistoricalCorrection,
    GeographicHistoricalCorrectionDocument, GeographicHistoricalEvidence, HistoricalGridBinding,
    HistoricalQuantityPatch, HistoricalSourceCitation,
};

const HYDE_600_MEMBERS: [&str; 5] = [
    "baseline/asc/600AD_lu/cropland600AD.asc",
    "baseline/asc/600AD_lu/grazing600AD.asc",
    "baseline/asc/600AD_pop/popc_600AD.asc",
    "general_files/landlake.asc",
    "general_files/maxln_cr.asc",
];
const MAX_HYDE_MEMBER_BYTES: u64 = 128 * 1024 * 1024;
/// Historical land-use fields may be prepared more finely than overview
/// elevation. This is an independent field limit, not an elevation limit.
pub const MAX_HISTORICAL_GRID_SAMPLES_PER_AXIS: u16 = 1_024;
pub const HYDE_AREA_PREPROCESSING_IDENTITY: &str = "hyde-600ad-area-pages-v3";

#[derive(Clone, Debug)]
pub struct PreparedHistoricalLandUse {
    pub field: FieldPyramid,
    pub pages: Vec<HistoricalLandUsePage>,
}

/// Samples HYDE's fixed 5' land/lake mask. The release notes define land as
/// one, lakes as zero, and ocean as nodata; only lakes become inland coverage.
pub fn prepare_hyde_lake_coverage(
    supplementary_archive: &Path,
    request: MapRequest,
    samples_per_axis: u16,
) -> Result<Vec<u8>, GeodataError> {
    area_reader::prepare_hyde_lake_coverage(supplementary_archive, request, samples_per_axis)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct LandUseValue {
    crop_percent: u8,
    grazing_percent: u8,
    population_pressure_per_square_kilometer: u16,
}

fn extract_member(archive: &Path, member: &str) -> Result<PathBuf, GeodataError> {
    if !HYDE_600_MEMBERS.contains(&member)
        || member.starts_with('/')
        || member
            .split('/')
            .any(|segment| segment == ".." || segment.is_empty())
    {
        return Err(GeodataError::Preparation(
            "historical archive member is invalid",
        ));
    }
    let archive = archive.canonicalize().map_err(GeodataError::Io)?;
    let archive_name =
        archive
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or(GeodataError::Preparation(
                "historical archive path is invalid",
            ))?;
    let leaf = Path::new(member)
        .file_name()
        .ok_or(GeodataError::Preparation(
            "historical archive member is invalid",
        ))?;
    let directory = archive
        .parent()
        .ok_or(GeodataError::Preparation(
            "historical archive path is invalid",
        ))?
        .join("extracted")
        .join(archive_name);
    let destination = directory.join(leaf);
    if let Ok(metadata) = fs::symlink_metadata(&destination) {
        return (!metadata.file_type().is_symlink()
            && metadata.is_file()
            && metadata.len() <= MAX_HYDE_MEMBER_BYTES)
            .then_some(destination)
            .ok_or(GeodataError::Preparation(
                "historical extracted member is invalid",
            ));
    }
    let mut archive = ZipArchive::new(File::open(&archive)?)
        .map_err(|_| GeodataError::Preparation("historical ZIP archive is invalid"))?;
    let mut entry = archive
        .by_name(member)
        .map_err(|_| GeodataError::Preparation("historical ZIP member is missing"))?;
    if entry.enclosed_name() != Some(Path::new(member).to_path_buf())
        || entry.is_dir()
        || entry.size() > MAX_HYDE_MEMBER_BYTES
    {
        return Err(GeodataError::Preparation("historical ZIP member is unsafe"));
    }
    fs::create_dir_all(&directory)?;
    let temporary = directory.join(format!(
        ".{}.{}.tmp",
        leaf.to_string_lossy(),
        std::process::id()
    ));
    let mut output = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temporary)?;
    let copied = io::copy(
        &mut entry.by_ref().take(MAX_HYDE_MEMBER_BYTES + 1),
        &mut output,
    )?;
    output.sync_all()?;
    if copied != entry.size() || copied > MAX_HYDE_MEMBER_BYTES {
        let _ = fs::remove_file(&temporary);
        return Err(GeodataError::Preparation(
            "historical ZIP member size is invalid",
        ));
    }
    match fs::hard_link(&temporary, &destination) {
        Ok(()) => fs::remove_file(temporary)?,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => fs::remove_file(temporary)?,
        Err(error) => {
            let _ = fs::remove_file(&temporary);
            return Err(GeodataError::Io(error));
        }
    }
    Ok(destination)
}

fn pages_for(
    level: u8,
    axis: u16,
    values: &[LandUseValue],
) -> Result<Vec<HistoricalLandUsePage>, GeodataError> {
    if values.len() != usize::from(axis).pow(2) {
        return Err(GeodataError::Preparation(
            "historical grid shape is invalid",
        ));
    }
    let mut pages = Vec::new();
    for y in (0..axis).step_by(usize::from(ENVIRONMENT_PAGE_SAMPLES)) {
        for x in (0..axis).step_by(usize::from(ENVIRONMENT_PAGE_SAMPLES)) {
            let width = (axis - x).min(u16::from(ENVIRONMENT_PAGE_SAMPLES));
            let height = (axis - y).min(u16::from(ENVIRONMENT_PAGE_SAMPLES));
            let mut crop_percent = Vec::with_capacity(usize::from(width) * usize::from(height));
            let mut grazing_percent = Vec::with_capacity(crop_percent.capacity());
            let mut population_pressure_per_square_kilometer =
                Vec::with_capacity(crop_percent.capacity());
            for row in y..y + height {
                for column in x..x + width {
                    let value = values[usize::from(row) * usize::from(axis) + usize::from(column)];
                    crop_percent.push(value.crop_percent);
                    grazing_percent.push(value.grazing_percent);
                    population_pressure_per_square_kilometer
                        .push(value.population_pressure_per_square_kilometer);
                }
            }
            pages.push(HistoricalLandUsePage {
                level,
                x: x / u16::from(ENVIRONMENT_PAGE_SAMPLES),
                y: y / u16::from(ENVIRONMENT_PAGE_SAMPLES),
                width: width as u8,
                height: height as u8,
                crop_percent,
                grazing_percent,
                population_pressure_per_square_kilometer,
                coverage: Vec::new(),
            });
        }
    }
    Ok(pages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_members_are_an_explicit_safe_allowlist() {
        assert!(HYDE_600_MEMBERS.contains(&"baseline/asc/600AD_lu/cropland600AD.asc"));
        assert!(!HYDE_600_MEMBERS.contains(&"../../outside.asc"));
    }
}

#[cfg(test)]
#[path = "tests/hyde.rs"]
mod hyde_tests;

#[cfg(test)]
#[path = "tests/hyde_area_reader.rs"]
mod area_reader_tests;
