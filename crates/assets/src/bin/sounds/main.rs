//! Attach sound effects to a local pack: the user's own WAV files, or the installed DE's.
use aoe_assets::{
    dat::de_civ::{DAT_PATH, decode},
    wwise::{
        Library,
        catalogue::{Catalogue, Set, build, publish, store},
        names::{self, Names},
    },
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::error::Error as Failure;
use std::fs::{self, File};
use std::io::{Error, Read, Result};
use std::path::{Path, PathBuf};

const MAX_BYTES: usize = 44 + 48_000 * 2 * 4;

fn check(ok: bool) -> Result<()> {
    if !ok {
        return Err(Error::other("invalid local sound pack or unsupported WAV"));
    }
    Ok(())
}

fn validate(bytes: &[u8]) -> Result<f64> {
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
    )?;
    Ok(f64::from(len - 44) / f64::from(rate * 2))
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

/// The user's own effects: `select-Villager.1.wav` is a variant of `select-Villager`.
fn own(source: &Path, pack: &Path) -> std::result::Result<Catalogue, Box<dyn Failure>> {
    let mut out = Catalogue::default();
    let mut cues = BTreeMap::<String, Vec<(String, f64)>>::new();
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
        let seconds = validate(&bytes)?;
        let clip = (store(pack, &bytes, "wav")?, seconds);
        cues.entry(key.to_owned()).or_default().push(clip);
    }
    for (key, mut clips) in cues {
        clips.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let first = out.clips.len();
        out.clips.extend(
            clips
                .into_iter()
                .map(|(file, seconds)| (file, 1.0, seconds)),
        );
        out.cues.insert(key, out.sets.len());
        out.sets
            .push(Set::Shared((first..out.clips.len()).collect()));
    }
    Ok(out)
}

/// The sounds of the owner's DE installation, for private play only.
fn installed(install: &Path, pack: &Path) -> std::result::Result<Catalogue, Box<dyn Failure>> {
    let own = Names::read(Path::new(names::PATH))?;
    let mut packages = Vec::new();
    for folder in ["wwise", "wwise/en"] {
        let mut files = fs::read_dir(install.join(folder))?
            .map(|entry| Ok(entry?.path()))
            .collect::<Result<Vec<PathBuf>>>()?;
        files.retain(|path| path.extension().is_some_and(|x| x == "pck"));
        files.sort();
        for path in files {
            packages.push(File::open(path)?);
        }
    }
    check(!packages.is_empty())?;
    let (mut library, graph) = Library::open(packages, &own.voice_switch)?;
    let dat = decode(&read(&install.join(DAT_PATH), 64 << 20)?)?;
    let names = install.join("resources/_common/dat/civilizations.json");
    let names = fs::read_to_string(names)?;
    let names: Value = serde_json::from_str(names.trim_start_matches('\u{feff}'))?;
    let voices = names["civilization_list"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|civ| civ["internal_name"].as_str().map(|name| own.voice(name)))
        .collect::<Option<Vec<_>>>()
        .ok_or("a civilisation has no name")?;
    let out = build(&mut library, &graph, &dat, &own, &voices, pack)?;
    if out.clips.is_empty() {
        return Err("no sound could be read; the pack keeps its list".into());
    }
    println!(
        "{} clips, {} sets, {} named cues, {} unit rows, {:.0} minutes",
        out.clips.len(),
        out.sets.len(),
        out.cues.len(),
        out.units.len(),
        out.clips.iter().map(|clip| clip.2).sum::<f64>() / 60.0
    );
    println!("{} skipped", out.skipped.len());
    for line in out.skipped.iter().take(20) {
        println!("  {line}");
    }
    Ok(out)
}

/// Point the pack at its new list; its art stays as it is.
fn attach(pack: &Path, list: &Catalogue) -> std::result::Result<(), Box<dyn Failure>> {
    let path = pack.join("interface.json");
    let mut catalog: Value = serde_json::from_slice(&read(&path, 16 << 20)?)?;
    let entries = catalog.as_object_mut();
    let entries = entries.ok_or_else(|| Error::other("invalid interface.json"))?;
    // Without clips the game keeps its Sound button off.
    entries.remove("sounds");
    if !list.clips.is_empty() {
        entries.insert("sounds".into(), list.publish(pack)?.into());
    }
    let json = serde_json::to_vec_pretty(&catalog)?;
    check(json.len() <= 16 << 20)?;
    Ok(publish(&path, &json)?)
}

fn main() -> std::result::Result<(), Box<dyn Failure>> {
    let root = Path::new("local-assets/packs").canonicalize()?;
    let mut arguments = std::env::args_os().skip(1);
    let name = arguments
        .next()
        .ok_or_else(|| Error::other("set AOE_ASSET_PACK"))?;
    let pack = Path::new(&name).canonicalize()?;
    check(pack.parent() == Some(&root) && pack.join("manifest.json").is_file())?;
    let list = match arguments.next() {
        Some(install) => installed(Path::new(&install), &pack)?,
        None => own(Path::new("local-assets/sounds"), &pack)?,
    };
    attach(&pack, &list)
}

#[cfg(test)]
mod tests;
