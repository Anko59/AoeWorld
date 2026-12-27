//! Where the games of this server keep what they write while they run: beside the saves, on disk.
//! The system's temporary folder often lies in memory, and there the statistics of a long game
//! are memory the server seems to need.
use std::{
    fs::{self, File, TryLockError},
    io,
    path::Path,
    sync::OnceLock,
};
use tempfile::{Builder, TempDir};

/// Each server has a folder of its own among the saves.
const SERVER: &str = ".running-";
/// A file in it, locked while the server runs. The system opens the lock however the server ends.
/// Servers in two containers see each other's lock; their process ids say nothing to each other.
const RUNS: &str = "server.lock";
/// One server at a time comes in or clears up: a folder made but not locked yet looks abandoned.
const DOOR: &str = ".running.lock";

static HOME: OnceLock<Home> = OnceLock::new();

struct Home {
    folder: TempDir,
    _runs: File,
}

/// From now on the games of this server keep their files beside the saves of the map packages in
/// `packages`. Clears up after servers that were stopped before they could. The first call counts.
pub(crate) fn settle(packages: &Path) {
    if HOME.get().is_some() {
        return;
    }
    let saves = packages.join(super::super::saves::FOLDER);
    match Home::open(&saves) {
        Ok(home) => {
            let _ = HOME.set(home);
        }
        Err(error) => tracing::warn!(
            %error, saves = %saves.display(),
            "running games keep their statistics in the system's temporary folder"
        ),
    }
}

/// A folder for files of a running game, gone with it. A server that never settled takes `beside`,
/// or else the system's temporary folder.
pub(super) fn folder(prefix: &str, beside: Option<&Path>) -> io::Result<TempDir> {
    let place = HOME.get().map(|home| home.folder.path()).or(beside);
    let mut make = Builder::new();
    make.prefix(prefix);
    match place.map(|place| make.tempdir_in(place)) {
        Some(Ok(folder)) => Ok(folder),
        Some(Err(_)) | None => make.tempdir(),
    }
}

impl Home {
    fn open(saves: &Path) -> io::Result<Self> {
        fs::create_dir_all(saves)?;
        let door = File::create(saves.join(DOOR))?;
        door.lock()?;
        clear_up(saves)?;
        let folder = Builder::new().prefix(SERVER).tempdir_in(saves)?;
        let runs = File::create(folder.path().join(RUNS))?;
        runs.lock()?;
        Ok(Self {
            folder,
            _runs: runs,
        })
    }
}

/// Removes the folders of servers that no longer run.
fn clear_up(saves: &Path) -> io::Result<()> {
    for entry in fs::read_dir(saves)? {
        let entry = entry?;
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with(SERVER) || !entry.file_type()?.is_dir() {
            continue;
        }
        let path = entry.path();
        if abandoned(&path)
            && let Err(error) = fs::remove_dir_all(&path)
        {
            tracing::warn!(%error, folder = %path.display(), "a stopped server's folder stays");
        }
    }
    Ok(())
}

fn abandoned(folder: &Path) -> bool {
    match File::open(folder.join(RUNS)) {
        Ok(runs) => match runs.try_lock() {
            Ok(()) => true,
            Err(TryLockError::WouldBlock | TryLockError::Error(_)) => false,
        },
        // Stopped between making its folder and locking it.
        Err(error) => error.kind() == io::ErrorKind::NotFound,
    }
}

#[cfg(test)]
mod tests;
