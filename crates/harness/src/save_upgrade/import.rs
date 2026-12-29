//! Validate, convert and publish a separate saved game.
use aoe_server::{
    SAVE_VERSION,
    save_upgrade::{MAX_SAVE_BYTES, SaveCard, SaveFile, SaveSeat, valid_id},
};
use aoe_simulation::{Tech, TradeRecord, WORLD_SNAPSHOT_VERSION, WorldSnapshot};
use ciborium::value::Value;
use serde::Deserialize;
use std::{
    error::Error,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

mod older;
#[cfg(test)]
mod tests;

type UpgradeResult<T> = Result<T, Box<dyn Error>>;

/// The snapshot versions this conversion reads. What each later version added
/// is listed in `older.rs`.
const SOURCES: std::ops::Range<u16> = 82..WORLD_SNAPSHOT_VERSION;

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

/// Whether this is a save to convert in the current envelope. The envelope
/// starts with its version, the seats, then the world, whose first field is its
/// own version.
pub(super) fn is_source(bytes: &[u8]) -> bool {
    postcard::take_from_bytes::<(u16, Vec<SaveSeat>, u16)>(bytes).is_ok_and(
        |((envelope, _seats, snapshot), _)| envelope == SAVE_VERSION && SOURCES.contains(&snapshot),
    )
}

pub(super) fn upgrade(source: &Path, destination: &Path) -> UpgradeResult<PathBuf> {
    let card: SaveCard = serde_json::from_slice(&fs::read(source.with_extension("json"))?)?;
    validate_source(source, &card)?;
    let save = convert(&fs::read(source)?)?;
    check_archive(source, &mut Value::serialized(&save.saved_history())?)?;
    write_current(source, destination, card, save)
}

/// Reads the save as its version wrote it. The current format must need exactly
/// the bytes accounted for by additions and removals, so nothing was
/// taken for something else.
fn convert(bytes: &[u8]) -> UpgradeResult<SaveFile> {
    if !is_source(bytes) {
        let (oldest, newest) = (SOURCES.start, SOURCES.end - 1);
        return Err(format!("expected save {SAVE_VERSION} / snapshot {oldest} to {newest}").into());
    }
    let (_, _, version) = postcard::from_bytes::<(u16, Vec<SaveSeat>, u16)>(bytes)?;
    let changes = older::Changes::since(version);
    let mut reader = postcard::Deserializer::from_bytes(bytes);
    let mut save = SaveFile::deserialize(older::Older::new(&mut reader, &changes))?;
    let trailing = reader.finalize()?;
    save.world.version = WORLD_SNAPSHOT_VERSION;
    let current = postcard::to_allocvec(&save)?;
    if !trailing.is_empty()
        || current.len() + changes.removed.get() != bytes.len() + changes.added()
    {
        return Err("the save failed its binary round trip".into());
    }
    start_trades(&mut save.world, version);
    stop_spies(&mut save.world, version);
    Ok(save)
}

fn write_current(
    source: &Path,
    destination: &Path,
    mut card: SaveCard,
    save: SaveFile,
) -> UpgradeResult<PathBuf> {
    if card.tick != save.world.tick
        // The card counts the soldiers in a file one by one.
        || card.units != save.world.all_unit_count()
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

/// Before 89 a save did not name the trade runs, nor who was stopped: every
/// trader starts again, from a Market or Dock the game finds for it.
fn start_trades(world: &mut WorldSnapshot, version: u16) {
    if version >= 89 {
        return;
    }
    let traders = world.units.iter().map(|u| &u.unit);
    world.trades = traders
        .filter(|u| u.hp > 0 && u.kind.is_trader())
        .map(|u| TradeRecord {
            unit: u.id,
            from: u.id,
            visited: false,
            to: None,
        })
        .collect();
}

/// Spies became a repeatable service in 98. Forget the one-time research
/// and refund pending orders, which cannot name any target Kings.
fn stop_spies(world: &mut WorldSnapshot, version: u16) {
    if version >= 98 {
        return;
    }
    for player in &mut world.players {
        player.researched &= !Tech::Spies.bit();
    }
    for building in &mut world.buildings {
        let owner = building.player;
        building.production_queue.retain(|entry| {
            if entry.kind.technology() != Some(Tech::Spies) {
                return true;
            }
            if let Some(player) = world.players.iter_mut().find(|p| p.player == owner) {
                let stock = &mut player.stockpile;
                stock.food = stock.food.saturating_add(entry.paid.food);
                stock.wood = stock.wood.saturating_add(entry.paid.wood);
                stock.gold = stock.gold.saturating_add(entry.paid.gold);
                stock.stone = stock.stone.saturating_add(entry.paid.stone);
            }
            false
        });
    }
}
