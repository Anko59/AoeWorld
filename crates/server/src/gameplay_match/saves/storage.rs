use super::{SaveCard, slug};
use crate::gameplay_match::history::SavedHistory;
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use tempfile::TempDir;

// Opening a save pins its history before deletion can unlink it. Each save
// owns separate hard links, and active matches own temporary links.
static SAVES: Mutex<()> = Mutex::new(());

pub(super) struct Prepared {
    pub(super) id: String,
    pub(super) saved_at: u64,
    pub(super) archive: Arc<TempDir>,
    stage: TempDir,
}

impl Prepared {
    pub(super) fn new(directory: &Path, name: &str) -> io::Result<Self> {
        fs::create_dir_all(directory)?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let id = format!("{}-{}", now.as_nanos(), slug(name))
            .trim_end_matches('-')
            .to_owned();
        Ok(Self {
            id,
            saved_at: now.as_secs(),
            archive: Arc::new(
                tempfile::Builder::new()
                    .prefix(".saving-history-")
                    .tempdir_in(directory)?,
            ),
            stage: tempfile::Builder::new()
                .prefix(".saving-match-")
                .tempdir_in(directory)?,
        })
    }

    pub(super) fn publish(self, directory: &Path, bytes: &[u8], card: &SaveCard) -> io::Result<()> {
        let snapshot = self.stage.path().join("match");
        let listing = self.stage.path().join("card");
        fs::write(&snapshot, bytes)?;
        fs::write(
            &listing,
            serde_json::to_vec(card).map_err(io::Error::other)?,
        )?;
        fs::File::open(self.archive.path())?.sync_all()?;
        let _guard = SAVES.lock().unwrap_or_else(|e| e.into_inner());
        let archive = archive_path(directory, &self.id);
        let stored_snapshot = save_path(directory, &self.id, "save");
        let stored_listing = save_path(directory, &self.id, "json");
        if archive.exists() || stored_snapshot.exists() || stored_listing.exists() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "save ID already exists",
            ));
        }
        fs::rename(self.archive.path(), &archive)?;
        let result = fs::rename(snapshot, stored_snapshot)
            .and_then(|()| fs::rename(listing, stored_listing));
        if result.is_err() {
            let _ = remove_files(directory, &self.id);
        }
        result
    }
}

pub(super) fn archive_path(directory: &Path, id: &str) -> PathBuf {
    save_path(directory, id, "statistics")
}

fn save_path(directory: &Path, id: &str, extension: &str) -> PathBuf {
    directory.join(format!("{id}.{extension}"))
}

pub(super) fn pin(
    directory: &Path,
    id: &str,
    history: &SavedHistory,
) -> io::Result<Option<Arc<TempDir>>> {
    let _guard = SAVES.lock().unwrap_or_else(|e| e.into_inner());
    history.pin(&archive_path(directory, id))
}

pub(super) fn remove(directory: &Path, id: &str) -> io::Result<()> {
    let _guard = SAVES.lock().unwrap_or_else(|e| e.into_inner());
    remove_files(directory, id)
}

fn remove_files(directory: &Path, id: &str) -> io::Result<()> {
    ignore_missing(fs::remove_file(save_path(directory, id, "save")))?;
    ignore_missing(fs::remove_file(save_path(directory, id, "json")))?;
    ignore_missing(fs::remove_dir_all(archive_path(directory, id)))
}

fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}
