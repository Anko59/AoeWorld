//! Validate, convert and publish a separate saved game.
use aoe_server::{
    SAVE_VERSION,
    save_upgrade::{MAX_SAVE_BYTES, SaveCard, SaveFile, valid_id},
};
use aoe_simulation::WORLD_SNAPSHOT_VERSION;
use ciborium::value::Value;
use std::{
    error::Error,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[cfg(test)]
mod tests;

type UpgradeResult<T> = Result<T, Box<dyn Error>>;

fn validate_source(source: &Path, card: &SaveCard) -> UpgradeResult<()> {
    if !valid_id(&card.id)
        || source.file_stem().and_then(|id| id.to_str()) != Some(&card.id)
        || card.bytes > MAX_SAVE_BYTES
        || fs::metadata(source)?.len() != card.bytes
    {
        return Err("the listing card does not match the saved game".into());
    }
    Ok(())
}

// Before shifting imported unit discriminants, verify the original layout
// round-trips. The isolated writer then moves all typed unit references together.
pub(super) fn upgrade(source: &Path, destination: &Path) -> UpgradeResult<PathBuf> {
    let card: SaveCard = serde_json::from_slice(&fs::read(source.with_extension("json"))?)?;
    validate_source(source, &card)?;
    let bytes = fs::read(source)?;
    if postcard::take_from_bytes::<u16>(&bytes)?.0 != 62 {
        return Err("expected save 62 / snapshot 77".into());
    }
    let (save, trailing) = postcard::take_from_bytes::<SaveFile>(&bytes)?;
    if (SAVE_VERSION, WORLD_SNAPSHOT_VERSION) != (62, 78)
        || (save.version, save.world.version) != (62, 77)
        || !trailing.is_empty()
        || postcard::to_allocvec(&save)? != bytes
    {
        return Err("expected exactly one round-trippable save 62 / snapshot 77".into());
    }
    check_archive(source, &mut Value::serialized(&save.saved_history())?)?;
    let kinds: Vec<_> = save
        .world
        .units
        .iter()
        .map(|row| row.unit.kind as u16)
        .collect();
    drop(save);
    drop(bytes);
    let stage = tempfile::tempdir()?;
    let converted = stage.path().join("converted.save");
    super::export(source, &converted)?;
    let save = read_converted(&fs::read(converted)?, &kinds)?;
    write_current(source, destination, card, save)
}

fn read_converted(bytes: &[u8], kinds: &[u16]) -> UpgradeResult<SaveFile> {
    let (mut save, trailing) = postcard::take_from_bytes::<SaveFile>(bytes)?;
    if !trailing.is_empty() || postcard::to_allocvec(&save)? != bytes {
        return Err("converted save failed its binary round trip".into());
    }
    if (save.version, save.world.version) != (62, 77)
        || save.world.units.len() != kinds.len()
        || save
            .world
            .units
            .iter()
            .zip(kinds)
            .any(|(row, &old)| row.unit.kind as u16 != old + u16::from(old >= 66))
    {
        return Err("converted save changed the unit roster".into());
    }
    save.world.version = WORLD_SNAPSHOT_VERSION;
    Ok(save)
}

fn write_current(
    source: &Path,
    destination: &Path,
    mut card: SaveCard,
    save: SaveFile,
) -> UpgradeResult<PathBuf> {
    if card.tick != save.world.tick
        || card.units != save.world.units.len()
        || card.buildings != save.world.buildings.len()
        || card.opponents != save.seats.iter().filter(|seat| !seat.human).count()
    {
        return Err("the imported world does not match the source listing counts".into());
    }
    let bytes = postcard::to_allocvec(&save)
        .map_err(|error| format!("could not write the current save format: {error}"))?;
    if bytes.len() as u64 > MAX_SAVE_BYTES {
        return Err("the upgraded save exceeds the server's load limit".into());
    }
    card.bytes = bytes.len() as u64;
    store(source, destination, &bytes, &card)
}

fn field<'a>(value: &'a mut Value, name: &str) -> UpgradeResult<&'a mut Value> {
    value
        .as_map_mut()
        .and_then(|fields| {
            fields
                .iter_mut()
                .find(|(key, _)| key.as_text() == Some(name))
                .map(|(_, value)| value)
        })
        .ok_or_else(|| format!("missing field {name} in the named export").into())
}

fn array<'a>(value: &'a mut Value, name: &str) -> UpgradeResult<&'a mut Vec<Value>> {
    value
        .as_array_mut()
        .ok_or_else(|| format!("{name} in the named export is not a sequence").into())
}

fn check_archive(source: &Path, history: &mut Value) -> UpgradeResult<()> {
    if matches!(history, Value::Null) {
        return Ok(());
    }
    let segments = array(field(history, "segments")?, "history segments")?;
    let archive = source.with_extension("statistics");
    for segment in segments {
        let id = field(segment, "id")?
            .as_text()
            .filter(|id| valid_id(id))
            .ok_or("invalid statistics segment name in the export")?;
        let path = archive.join(id);
        if !fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_dir()) {
            return Err(format!("missing saved statistics segment {}", path.display()).into());
        }
    }
    Ok(())
}

fn store(
    source: &Path,
    destination: &Path,
    bytes: &[u8],
    card: &SaveCard,
) -> UpgradeResult<PathBuf> {
    let parent = destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let stage = tempfile::Builder::new()
        .prefix(".save-upgrade-")
        .tempdir_in(parent)?;
    let name = format!("{}.save", card.id);
    let mut save = fs::File::create_new(stage.path().join(&name))?;
    save.write_all(bytes)?;
    save.sync_all()?;
    let listing = fs::File::create_new(stage.path().join(format!("{}.json", card.id)))?;
    serde_json::to_writer(&listing, card)?;
    listing.sync_all()?;
    let archive_name = format!("{}.statistics", card.id);
    let source_archive = source.with_extension("statistics");
    match fs::symlink_metadata(&source_archive) {
        Ok(_) => copy_archive(&source_archive, &stage.path().join(archive_name))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    fs::create_dir(destination)?;
    if let Err(error) = fs::rename(stage.path(), destination) {
        let _ = fs::remove_dir(destination);
        return Err(error.into());
    }
    Ok(destination.join(name))
}

fn copy_archive(from: &Path, to: &Path) -> UpgradeResult<()> {
    if !fs::symlink_metadata(from)?.is_dir() {
        return Err("the source statistics archive must be a directory".into());
    }
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_archive(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), target)?;
        } else {
            return Err("the statistics archive must contain only directories and files".into());
        }
    }
    Ok(())
}
