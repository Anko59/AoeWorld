//! Local-only attachment of a DE pack to the selected trial pack.
use std::path::{Path, PathBuf};

/// The pack an import should fill when the caller did not name one: the only
/// existing pack that still has no building overlay. Several candidates stay
/// untouched because importing is not the place to choose the player's pack.
pub(super) fn default_base(
    packs: &Path,
    de: &Path,
) -> Result<Option<PathBuf>, Box<dyn std::error::Error>> {
    let packs = packs.canonicalize()?;
    let de = de.canonicalize()?;
    // The streamed actor category is a pack too, but belongs to this overlay
    // and must never compete with the trial pack for automatic attachment.
    let actors = de.join("actors").canonicalize().ok();
    let mut candidates = Vec::new();
    for entry in std::fs::read_dir(&packs)? {
        let path = entry?.path();
        if path == de
            || actors.as_deref() == Some(path.as_path())
            || path
                .join(aoe_assets::catalog::civilisations::CATALOGUE_FILE)
                .is_file()
            || !path.join("manifest.json").is_file()
            || std::fs::symlink_metadata(path.join("buildings")).is_ok()
        {
            continue;
        }
        candidates.push(path);
    }
    candidates.sort();
    Ok((candidates.len() == 1).then(|| candidates.remove(0)))
}

pub(super) fn attach(base: &Path, de: &Path) -> Result<(), Box<dyn std::error::Error>> {
    attach_in(Path::new("local-assets/packs"), base, de)
}

pub(super) fn attach_civilisations(
    base: &Path,
    art: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    attach_category(Path::new("local-assets/packs"), base, art, "civilisations")
}

pub(super) fn attach_in(
    packs: &Path,
    base: &Path,
    de: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    attach_category(packs, base, de, "buildings")
}

fn attach_category(
    packs: &Path,
    base: &Path,
    de: &Path,
    category: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let packs = packs.canonicalize()?;
    let base = base.canonicalize()?;
    let de = de.canonicalize()?;
    if base.parent() != Some(packs.as_path())
        || de.parent() != Some(packs.as_path())
        || base == de
        || !base.join("manifest.json").is_file()
        || !de.join("manifest.json").is_file()
    {
        return Err(format!(
            "{category} overlay requires two distinct local-assets/packs children"
        )
        .into());
    }
    let link = base.join(category);
    match std::fs::symlink_metadata(&link) {
        Ok(meta) if meta.file_type().is_symlink() => {
            if link.canonicalize().is_ok_and(|current| current == de) {
                return Ok(());
            }
            // Publish the new pointer only after creating it successfully.
            let staged = tempfile::tempdir_in(&base)?;
            let pointer = staged.path().join(category);
            std::os::unix::fs::symlink(&de, &pointer)?;
            std::fs::rename(pointer, &link)?;
        }
        Ok(_) => return Err(format!("{category} overlay path is already occupied").into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            std::os::unix::fs::symlink(&de, &link)?;
        }
        Err(e) => return Err(e.into()),
    }
    println!("attached {category} pack to {}", base.display());
    Ok(())
}
