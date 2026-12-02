use super::{
    DirectoryLayer, PageKey, PageValue, ensure_directory, invalid, verify, write_immutable,
};
use crate::GeodataError;
use aoe_map::{
    EnvironmentPage, EnvironmentPageError, EnvironmentPageKey, EnvironmentPageProvider, MapPackage,
    PageLayer, ProvinceAtlas,
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

#[derive(Debug)]
struct Pages {
    directory: PathBuf,
    hash: String,
}

impl EnvironmentPageProvider for Pages {
    fn page(
        &self,
        key: EnvironmentPageKey,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Arc<EnvironmentPage>, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        let layer = match key.layer {
            PageLayer::Elevation => DirectoryLayer::Elevation,
            PageLayer::Water => DirectoryLayer::Water,
            PageLayer::Vegetation => DirectoryLayer::Vegetation,
            PageLayer::HistoricalLandUse => DirectoryLayer::HistoricalLandUse,
            PageLayer::HydrologyEvidence => DirectoryLayer::HydrologyEvidence,
            PageLayer::ModernLandCover => DirectoryLayer::ModernLandCover,
        };
        let page = verify::read_page(
            &self.directory,
            &self.hash,
            PageKey {
                layer,
                level: key.level,
                x: key.x,
                y: key.y,
            },
        )
        .map_err(|_| EnvironmentPageError::Corrupt)?;
        Ok(Arc::new(match page {
            PageValue::Elevation(page) => EnvironmentPage::Elevation(page),
            PageValue::Water(page) => EnvironmentPage::Water(page),
            PageValue::Vegetation(page) => EnvironmentPage::Vegetation(page),
            PageValue::HistoricalLandUse(page) => EnvironmentPage::HistoricalLandUse(page),
            PageValue::HydrologyEvidence(page) => EnvironmentPage::HydrologyEvidence(page),
            PageValue::ModernLandCover(page) => EnvironmentPage::ModernLandCover(page),
        }))
    }
}

pub(super) fn bake(
    directory: &Path,
    package: &MapPackage,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<(), GeodataError> {
    let hash = package.content_hash_hex();
    let path = directory.join(ProvinceAtlas::file_name(&hash));
    let parent = path
        .parent()
        .ok_or_else(|| invalid("province file has no parent directory"))?;
    ensure_directory(parent)?;
    if fs::symlink_metadata(&path).is_ok() {
        return verify_atlas(directory, package);
    }
    crate::preparation_progress::trace_mark("provinces started");
    let started = Instant::now();
    let generator = if package.environment.samples_per_axis == 0 {
        package.generator()
    } else {
        package.generator_with_page_provider(Arc::new(Pages {
            directory: directory.to_owned(),
            hash,
        }))?
    };
    let atlas = ProvinceAtlas::generate(&generator, 4, cancelled).map_err(|error| {
        if error == EnvironmentPageError::Cancelled {
            GeodataError::Cache(crate::CacheError::Cancelled)
        } else {
            invalid(&error.to_string())
        }
    })?;
    let bytes = atlas
        .encode(package.content_hash)
        .map_err(|error| invalid(&error.to_string()))?;
    if cancelled() {
        return Err(crate::CacheError::Cancelled.into());
    }
    write_immutable(&path, &bytes, bytes.len() as u64)?;
    crate::preparation_progress::trace_mark(&format!(
        "provinces finished: {} regions, {} land tiles, {} bytes, {} ms",
        atlas.provinces.len(),
        atlas
            .provinces
            .iter()
            .map(|province| u64::from(province.area))
            .sum::<u64>(),
        bytes.len(),
        started.elapsed().as_millis(),
    ));
    Ok(())
}

pub(super) fn verify_atlas(directory: &Path, package: &MapPackage) -> Result<(), GeodataError> {
    let path = directory.join(ProvinceAtlas::file_name(&package.content_hash_hex()));
    let parent = path
        .parent()
        .ok_or_else(|| invalid("province file has no parent directory"))?;
    super::validate_existing_directories(parent)?;
    if !fs::symlink_metadata(&path)?.is_file() {
        return Err(invalid("province layer must be a regular file"));
    }
    ProvinceAtlas::verify(fs::File::open(path)?, package.content_hash)
        .map_err(|error| invalid(&error.to_string()))
}
