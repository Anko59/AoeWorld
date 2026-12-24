//! Validate, convert and publish a separate saved game.
use aoe_server::{
    SAVE_VERSION,
    save_upgrade::{MAX_SAVE_BYTES, SaveCard, SaveFile, SaveSeat, valid_id},
};
use aoe_simulation::{WORLD_SNAPSHOT_VERSION, WorldSnapshot};
use ciborium::value::Value;
use serde::de::{Deserialize, Deserializer, Error as _, Visitor};
use std::{
    error::Error,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[cfg(test)]
mod tests;

type UpgradeResult<T> = Result<T, Box<dyn Error>>;

/// The snapshot version this conversion reads. Snapshot 84 added the war camps
/// players laid out, a field of its own (`CAMPS`), empty in every older save.
const SOURCE: u16 = 82;
const CAMPS: &str = "camps";
/// An empty map as postcard writes it: its length.
const NO_CAMPS: u8 = 0;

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
fn is_source(bytes: &[u8]) -> bool {
    postcard::take_from_bytes::<(u16, Vec<SaveSeat>, u16)>(bytes).is_ok_and(
        |((envelope, _seats, snapshot), _)| envelope == SAVE_VERSION && snapshot == SOURCE,
    )
}

pub(super) fn upgrade(source: &Path, destination: &Path) -> UpgradeResult<PathBuf> {
    let card: SaveCard = serde_json::from_slice(&fs::read(source.with_extension("json"))?)?;
    validate_source(source, &card)?;
    let save = convert(&fs::read(source)?)?;
    check_archive(source, &mut Value::serialized(&save.saved_history())?)?;
    write_current(source, destination, card, save)
}

/// Puts in the empty camps, reads the save under the current types and requires
/// that they write back exactly the bytes they read, so nothing was taken for
/// something else.
fn convert(bytes: &[u8]) -> UpgradeResult<SaveFile> {
    if !is_source(bytes) {
        return Err(format!("expected save {SAVE_VERSION} / snapshot {SOURCE}").into());
    }
    let at = camps_offset(bytes)?;
    let mut current = Vec::with_capacity(bytes.len() + 1);
    current.extend_from_slice(&bytes[..at]);
    current.push(NO_CAMPS);
    current.extend_from_slice(&bytes[at..]);
    let (mut save, trailing) = postcard::take_from_bytes::<SaveFile>(&current)?;
    if !trailing.is_empty() || postcard::to_allocvec(&save)? != current {
        return Err("the save failed its binary round trip".into());
    }
    save.world.version = WORLD_SNAPSHOT_VERSION;
    Ok(save)
}

/// Where the camps belong: the world is read up to that field, whatever stands
/// before it.
fn camps_offset(bytes: &[u8]) -> UpgradeResult<usize> {
    let mut reader = postcard::Deserializer::from_bytes(bytes);
    <(u16, Vec<SaveSeat>)>::deserialize(&mut reader)?;
    let mut reached = false;
    let read = WorldSnapshot::deserialize(FieldsBefore {
        reader: &mut reader,
        field: CAMPS,
        reached: &mut reached,
    });
    // The world is incomplete without its later fields, so reading it fails
    // where it stops: a full world means that no field was left out.
    if !reached || read.is_ok() {
        return Err("the world has no camps field to fill".into());
    }
    Ok(bytes.len() - reader.finalize()?.len())
}

/// Reads only the fields of a struct that come before `field`.
struct FieldsBefore<'a, D> {
    reader: D,
    field: &'static str,
    reached: &'a mut bool,
}

impl<'de, D: Deserializer<'de>> Deserializer<'de> for FieldsBefore<'_, D> {
    type Error = D::Error;

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, D::Error> {
        let count = fields
            .iter()
            .position(|name| *name == self.field)
            .ok_or_else(|| D::Error::custom("no such field"))?;
        *self.reached = true;
        self.reader.deserialize_tuple(count, visitor)
    }

    fn deserialize_any<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, D::Error> {
        Err(D::Error::custom("only a struct can be read up to a field"))
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option unit unit_struct newtype_struct seq tuple
        tuple_struct map enum identifier ignored_any
    }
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
