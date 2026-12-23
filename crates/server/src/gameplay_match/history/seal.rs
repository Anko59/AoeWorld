use super::{Path, PathBuf, Prefix, io};
use std::fs;

pub(super) fn resolve(folder: &Path, prefix: &Prefix) -> Option<PathBuf> {
    (!prefix.id.is_empty()
        && prefix
            .id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-'))
    .then(|| folder.join(&prefix.id))
}

/// Published files are append-only. A link to a live file is safe because the
/// reader applies the sealed timestamp before reaching its sample ordinals.
pub(super) fn prefix(source: &Path, directory: &Path, through: u64) -> io::Result<Prefix> {
    fs::create_dir_all(directory)?;
    let target = tempfile::Builder::new()
        .prefix("prefix-")
        .tempdir_in(directory)?;
    copy(source, target.path(), true)?;
    let id = target
        .path()
        .file_name()
        .ok_or_else(|| io::Error::other("statistics prefix needs a directory name"))?
        .to_string_lossy()
        .into_owned();
    let _ = target.keep();
    fs::File::open(directory)?.sync_all()?;
    Ok(Prefix { id, through })
}

pub(super) fn copy(source: &Path, target: &Path, sync: bool) -> io::Result<()> {
    fs::create_dir_all(target)?;
    // Write everything, then flush: flushing between two links makes the disk
    // commit once for every small file.
    let (mut files, mut seats) = (Vec::new(), Vec::new());
    for seat in fs::read_dir(source)? {
        let seat = seat?;
        let out = target.join(seat.file_name());
        fs::create_dir(&out)?;
        for file in fs::read_dir(seat.path())? {
            let file = file?;
            let to = out.join(file.file_name());
            if fs::hard_link(file.path(), &to).is_err() {
                fs::copy(file.path(), &to)?;
            }
            if sync {
                files.push(to);
            }
        }
        if sync {
            seats.push(out);
        }
    }
    if sync {
        // Files, then the folders that name them, then the prefix itself.
        for path in files.iter().chain(&seats) {
            fs::File::open(path)?.sync_all()?;
        }
        fs::File::open(target)?.sync_all()?;
    }
    Ok(())
}
