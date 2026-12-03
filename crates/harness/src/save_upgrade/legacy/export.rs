//! Compiled only in the pinned source checkout, against its original save types.
use super::{MAX_SAVE_BYTES, SaveCard, SaveFile};
use crate::GameplayService;
use ciborium::value::Value;
use serde::{Deserialize, Serialize};
use std::{
    error::Error,
    fs,
    io::{BufRead, BufReader, BufWriter, Write},
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
struct Portable {
    schema: u16,
    source_checksum: [u8; 32],
    save: SaveFile,
    card: SaveCard,
}

impl GameplayService {
    pub fn export_legacy_save() -> Result<(), Box<dyn Error>> {
        let paths = std::env::args_os().skip(1).map(PathBuf::from).collect::<Vec<_>>();
        let [source, target, envelope, snapshot] = paths.as_slice() else {
            return Err("usage: aoe-save-export SOURCE.save OUTPUT.cbor ENVELOPE SNAPSHOT".into());
        };
        let number = |value: &PathBuf| -> Result<u16, Box<dyn Error>> {
            Ok(value.to_str().ok_or("invalid version")?.parse()?)
        };
        export(source, target, (number(envelope)?, number(snapshot)?))
    }
}

fn export(source: &Path, target: &Path, versions: (u16, u16)) -> Result<(), Box<dyn Error>> {
    if fs::metadata(source)?.len() > MAX_SAVE_BYTES {
        return Err("the saved game is too large".into());
    }
    let bytes = fs::read(source)?;
    let (save, trailing) = postcard::take_from_bytes::<SaveFile>(&bytes)
        .map_err(|error| format!("could not decode the original saved game: {error}"))?;
    if !trailing.is_empty() || (save.version, save.world.version) != versions {
        return Err("expected exactly one save at the pinned envelope and snapshot".into());
    }
    let card: SaveCard = serde_json::from_slice(&fs::read(source.with_extension("json"))?)?;
    if card.tick != save.world.tick
        || source.file_stem().and_then(|id| id.to_str()) != Some(card.id.as_str())
        || card.bytes != bytes.len() as u64
    {
        return Err("the listing card does not match the saved game".into());
    }
    let portable = Value::serialized(&Portable {
        schema: 1,
        source_checksum: *blake3::hash(&bytes).as_bytes(),
        save,
        card,
    })?;
    let parent = target.parent().filter(|path| !path.as_os_str().is_empty());
    let mut file = tempfile::NamedTempFile::new_in(parent.unwrap_or_else(|| Path::new(".")))?;
    {
        let mut writer = BufWriter::new(file.as_file_mut());
        ciborium::into_writer(&portable, &mut writer)?;
        writer.flush()?;
    }
    let mut reader = BufReader::new(file.reopen()?);
    let written: Value = ciborium::from_reader(&mut reader)?;
    if !reader.fill_buf()?.is_empty() {
        return Err("the named export has trailing data".into());
    }
    let restored: Portable = written.deserialized()?;
    let roundtrip = postcard::to_allocvec(&restored.save)
        .map_err(|error| format!("could not verify the exported save: {error}"))?;
    if roundtrip != bytes {
        return Err("the written export does not round-trip to the original save".into());
    }
    file.as_file().sync_all()?;
    file.persist_noclobber(target)?;
    Ok(())
}
