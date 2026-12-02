use super::{MapStoreError, PageResidency, ensure_directory_path, publish_immutable};
use aoe_map::{EnvironmentPageError, MapPackage, ProvinceAtlas};
use std::{fs, path::Path};

/// Build the immutable province data from the same verified source pages the
/// server will use for terrain. Used by procedural packages and local fixtures.
pub fn bake_package_provinces(directory: &Path, package: &MapPackage) -> Result<(), MapStoreError> {
    bake(directory, package, &|| false)
}

pub(super) fn bake(
    directory: &Path,
    package: &MapPackage,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<(), MapStoreError> {
    if cancelled() {
        return Err(MapStoreError::Cancelled);
    }
    let path = directory.join(ProvinceAtlas::file_name(&package.content_hash_hex()));
    let parent = path.parent().ok_or_else(|| MapStoreError::InvalidPackage {
        path: path.clone(),
        reason: "province file has no parent directory".to_owned(),
    })?;
    ensure_directory_path(parent)?;
    if fs::symlink_metadata(&path).is_ok() {
        return verify(directory, package);
    }
    let invalid = |reason: &dyn std::fmt::Display| MapStoreError::InvalidPackage {
        path: path.clone(),
        reason: reason.to_string(),
    };
    let generator = if package.environment.samples_per_axis == 0 {
        package.generator()
    } else {
        let provider = PageResidency::open(directory, package, cancelled)?;
        package
            .generator_with_page_provider(provider)
            .map_err(|error| invalid(&error))?
    };
    let atlas = ProvinceAtlas::generate(&generator, 4, cancelled).map_err(|error| {
        if error == EnvironmentPageError::Cancelled {
            MapStoreError::Cancelled
        } else {
            invalid(&error)
        }
    })?;
    let bytes = atlas
        .encode(package.content_hash)
        .map_err(|error| invalid(&error))?;
    if cancelled() {
        return Err(MapStoreError::Cancelled);
    }
    publish_immutable(&path, &bytes, || verify(directory, package))
}

pub(super) fn verify(directory: &Path, package: &MapPackage) -> Result<(), MapStoreError> {
    let (path, file) = open(directory, package)?;
    ProvinceAtlas::verify(file, package.content_hash).map_err(|error| {
        MapStoreError::InvalidPackage {
            path,
            reason: error.to_string(),
        }
    })
}

pub(crate) fn view(directory: &Path, package: &MapPackage) -> Result<Vec<u8>, MapStoreError> {
    let (path, file) = open(directory, package)?;
    ProvinceAtlas::read_view(file, package.content_hash).map_err(|error| {
        MapStoreError::InvalidPackage {
            path,
            reason: error.to_string(),
        }
    })
}

fn open(
    directory: &Path,
    package: &MapPackage,
) -> Result<(std::path::PathBuf, fs::File), MapStoreError> {
    let path = directory.join(ProvinceAtlas::file_name(&package.content_hash_hex()));
    let parent = path.parent().ok_or_else(|| MapStoreError::InvalidPackage {
        path: path.clone(),
        reason: "province file has no parent directory".to_owned(),
    })?;
    super::validate_existing_ancestors(parent)?;
    if !fs::symlink_metadata(&path)?.is_file() {
        return Err(MapStoreError::InvalidPackage {
            path,
            reason: "province layer must be a regular file".to_owned(),
        });
    }
    let file = fs::File::open(&path)?;
    Ok((path, file))
}
