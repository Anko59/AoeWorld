//! Attach short, user-supplied PCM effects to a local interface catalogue.
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Error, Read, Result, Write};
use std::path::Path;

const MAX_BYTES: usize = 44 + 48_000 * 2 * 4;

fn check(ok: bool) -> Result<()> {
    if !ok {
        return Err(Error::other("invalid local sound pack or unsupported WAV"));
    }
    Ok(())
}

fn validate(bytes: &[u8]) -> Result<()> {
    check((46..=MAX_BYTES).contains(&bytes.len()) && bytes.len().is_multiple_of(2))?;
    let field = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let rate = field(24);
    let len = bytes.len() as u32;
    check(
        &bytes[..4] == b"RIFF"
            && field(4) == len - 8
            && &bytes[8..16] == b"WAVEfmt "
            && field(16) == 16
            && field(20) == 0x0001_0001
            && (8000..=48000).contains(&rate)
            && field(28) == rate * 2
            && field(32) == 0x0010_0002
            && &bytes[36..40] == b"data"
            && field(40) == len - 44
            && len - 44 <= rate * 8,
    )
}

fn read(path: &Path, limit: usize) -> Result<Vec<u8>> {
    check(path.symlink_metadata()?.is_file())?;
    let mut bytes = Vec::new();
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    check(bytes.len() <= limit)?;
    Ok(bytes)
}

fn publish(path: &Path, bytes: &[u8]) -> Result<()> {
    let draft = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = File::create_new(&draft)?;
    let result = file
        .write_all(bytes)
        .and_then(|()| fs::rename(&draft, path));
    if result.is_err() {
        let _ = fs::remove_file(draft);
    }
    result
}

fn import(source: &Path, pack: &Path) -> Result<()> {
    let path = pack.join("interface.json");
    let mut catalog: Value = serde_json::from_slice(&read(&path, 16 << 20)?)?;
    check(catalog.is_object())?;
    let mut sounds = BTreeMap::<String, Vec<String>>::new();
    for (index, entry) in fs::read_dir(source)?.enumerate() {
        check(index < 2048)?;
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| Error::other("invalid name"))?;
        let stem = name
            .strip_suffix(".wav")
            .ok_or_else(|| Error::other("expected .wav"))?;
        let key = stem.split_once('.').map_or(stem, |(key, _)| key);
        check(
            !key.is_empty()
                && stem.len() <= 100
                && stem
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-.".contains(&c)),
        )?;
        let bytes = read(&entry.path(), MAX_BYTES)?;
        validate(&bytes)?;
        let id = blake3::hash(&bytes).to_hex().to_string();
        publish(&pack.join(format!("sound-{id}.wav")), &bytes)?;
        sounds.entry(key.to_owned()).or_default().push(id);
    }
    for variants in sounds.values_mut() {
        variants.sort_unstable();
    }
    catalog["sounds"] = serde_json::to_value(sounds)?;
    let json = serde_json::to_vec_pretty(&catalog)?;
    check(json.len() <= 16 << 20)?;
    publish(&path, &json)
}

fn main() -> Result<()> {
    let root = Path::new("local-assets/packs").canonicalize()?;
    let name = std::env::args_os()
        .nth(1)
        .ok_or_else(|| Error::other("set AOE_ASSET_PACK"))?;
    let pack = Path::new(&name).canonicalize()?;
    check(pack.parent() == Some(&root) && pack.join("manifest.json").is_file())?;
    import(Path::new("local-assets/sounds"), &pack)
}

#[cfg(test)]
mod tests;
