//! Offline import of a named export from a pinned save writer.
use aoe_core::{PlayerId, TileRect};
use aoe_server::{
    SAVE_VERSION,
    save_upgrade::{MAX_SAVE_BYTES, SaveCard, SaveFile, valid_id},
};
use aoe_simulation::{
    BuildingKind, ConstructionState, Stockpile, WORLD_SNAPSHOT_VERSION,
    civilisation::CivilisationRules,
};
use ciborium::value::Value;
use serde::Deserialize;
use std::{
    error::Error,
    fs,
    io::{BufReader, Write},
    path::{Path, PathBuf},
};

mod defaults;
#[cfg(test)]
mod tests;

type UpgradeResult<T> = Result<T, Box<dyn Error>>;

#[derive(Deserialize)]
struct LegacyBuilding {
    player: PlayerId,
    kind: BuildingKind,
    footprint: TileRect,
    state: ConstructionState,
}

/// Convert an export into the compiled save format and copy its archive.
pub(super) fn import_legacy_save(
    export: &Path,
    source: &Path,
    destination: &Path,
) -> UpgradeResult<PathBuf> {
    let mut portable: Value = ciborium::from_reader(BufReader::new(fs::File::open(export)?))?;
    if *field(&mut portable, "schema")? != Value::from(1u16) {
        return Err("unsupported named save export version".into());
    }
    let card: SaveCard = field(&mut portable, "card")?.deserialized()?;
    validate_source(source, &card)?;
    let original_card: SaveCard =
        serde_json::from_slice(&fs::read(source.with_extension("json"))?)?;
    if Value::serialized(&original_card)? != Value::serialized(&card)? {
        return Err("the named export does not match the source listing card".into());
    }
    let checksum: [u8; 32] = field(&mut portable, "source_checksum")?.deserialized()?;
    let mut original = BufReader::new(fs::File::open(source)?);
    let mut hasher = blake3::Hasher::new();
    std::io::copy(&mut original, &mut hasher)?;
    if *hasher.finalize().as_bytes() != checksum {
        return Err("the named export checksum does not match the source save".into());
    }
    let data = field(&mut portable, "save")?;
    check_archive(source, field(data, "history")?)?;
    migrate(data)?;
    let save: SaveFile = data.deserialized()?;
    check_preserved(data, &Value::serialized(&save)?, "save")?;
    write_current(source, destination, card, save)
}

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
// round-trips. The pinned writer then moves all typed unit references together.
pub(super) fn upgrade_77(source: &Path, destination: &Path) -> UpgradeResult<PathBuf> {
    let card: SaveCard = serde_json::from_slice(&fs::read(source.with_extension("json"))?)?;
    validate_source(source, &card)?;
    let bytes = fs::read(source)?;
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
    super::export(source, &converted, &super::WORLD_77)?;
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

/// Bring an exported save from any supported source envelope to the compiled
/// format. Each source lists only the fields added after it was written.
fn migrate(save: &mut Value) -> UpgradeResult<()> {
    let version = field(save, "version")?;
    let envelope = version.clone();
    *version = Value::from(SAVE_VERSION);
    let world = field(save, "world")?;
    let version = field(world, "version")?;
    let snapshot = version.clone();
    *version = Value::from(WORLD_SNAPSHOT_VERSION);
    if envelope == Value::from(47u16) && snapshot == Value::from(53u16) {
        defaults::world(world, defaults::EMPTY_WORLD_FIELDS)?;
        migrate_47(world)?;
    } else if envelope == Value::from(52u16) && snapshot == Value::from(58u16) {
        defaults::world(world, defaults::SINCE_58)?;
    } else {
        return Err(
            "expected an exported save at envelope 47 / world 53 or envelope 52 / world 58".into(),
        );
    }
    defaults::relics(field(world, "relics")?)
}

fn migrate_47(world: &mut Value) -> UpgradeResult<()> {
    let damage = defaults::damage()?;
    let saved_rules = field(world, "civilisations")?;
    for seat in array(saved_rules, "civilisations")? {
        let [_, rules] = array(seat, "saved civilisation")?.as_mut_slice() else {
            return Err("expected a player and rules for each saved civilisation".into());
        };
        defaults::civilisation(rules, &damage)?;
    }
    let rules: Vec<(PlayerId, CivilisationRules)> = saved_rules.deserialized()?;
    for building in array(field(world, "buildings")?, "buildings")? {
        add_construction_paid(building, &rules)?;
    }
    for memory in array(field(world, "building_memory")?, "building memory")? {
        for building in array(field(memory, "buildings")?, "remembered buildings")? {
            add_construction_paid(building, &rules)?;
        }
    }
    Ok(())
}

fn add_construction_paid(
    building: &mut Value,
    rules: &[(PlayerId, CivilisationRules)],
) -> UpgradeResult<()> {
    let row: LegacyBuilding = building.deserialized()?;
    let mut paid = Stockpile::default();
    if row.state != ConstructionState::Complete {
        let player_rules = rules
            .iter()
            .find_map(|(player, rules)| (*player == row.player).then_some(rules));
        let baseline = if row.kind.is_imported() {
            player_rules
                .and_then(|rules| rules.imported_building(row.kind))
                .or_else(|| {
                    rules
                        .iter()
                        .find_map(|(_, rules)| rules.imported_building(row.kind))
                })
                .map(|building| building.baseline)
        } else {
            player_rules.and_then(|rules| rules.building(row.kind))
        };
        paid = baseline.map_or(row.kind.rules().cost, |row| row.cost);
        if row.kind == BuildingKind::Bridge {
            let width = i64::from(row.footprint.max.x) - i64::from(row.footprint.min.x);
            let height = i64::from(row.footprint.max.y) - i64::from(row.footprint.min.y);
            let segments = u32::try_from(width.max(height) - 2)
                .map_err(|_| "invalid bridge span in the named export")?;
            paid = Stockpile {
                food: paid
                    .food
                    .checked_mul(segments)
                    .ok_or("bridge cost exceeds u32")?,
                wood: paid
                    .wood
                    .checked_mul(segments)
                    .ok_or("bridge cost exceeds u32")?,
                gold: paid
                    .gold
                    .checked_mul(segments)
                    .ok_or("bridge cost exceeds u32")?,
                stone: paid
                    .stone
                    .checked_mul(segments)
                    .ok_or("bridge cost exceeds u32")?,
            };
        }
    }
    insert(building, "construction_paid", &paid)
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

fn insert(value: &mut Value, name: &str, data: &impl serde::Serialize) -> UpgradeResult<()> {
    let record = value.as_map_mut().ok_or("expected a named record")?;
    if record.iter().any(|(key, _)| key.as_text() == Some(name)) {
        return Err(format!("the named export already contains {name}").into());
    }
    record.push((name.into(), Value::serialized(data)?));
    Ok(())
}

// Serde may reorder struct fields and silently skip an unknown field. Compare
// named fields by key and preserve the order of every saved sequence.
fn check_preserved(expected: &Value, actual: &Value, path: &str) -> UpgradeResult<()> {
    match (expected, actual) {
        (Value::Map(before), Value::Map(after)) if before.len() == after.len() => {
            for (index, (key, value)) in before.iter().enumerate() {
                let path = format!("{path}.{}", key.as_text().unwrap_or("<map key>"));
                let same_key = |(candidate, _): &&(Value, Value)| candidate == key;
                let (_, converted) = after
                    .get(index)
                    .filter(same_key)
                    .or_else(|| after.iter().find(same_key))
                    .ok_or_else(|| format!("upgrade dropped saved field at {path}"))?;
                check_preserved(value, converted, &path)?;
            }
        }
        (Value::Array(before), Value::Array(after)) if before.len() == after.len() => {
            for (index, (value, converted)) in before.iter().zip(after).enumerate() {
                check_preserved(value, converted, &format!("{path}[{index}]"))?;
            }
        }
        _ if expected == actual => {}
        _ => return Err(format!("upgrade changed saved value at {path}").into()),
    }
    Ok(())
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
