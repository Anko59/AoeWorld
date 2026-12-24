//! The shared home of the game score: one folder for every worktree of a checkout, beside
//! `aoe-cargo` in the common Git directory. The Makefile already mounts that directory in every
//! container, so the map and the results are visible where the game score runs and never in Git.
//!
//! ```text
//! aoe-game-score/
//!   packages/          the map package (`make game-map`, `make game-score`)
//!   results/<key>.json one entry of the results cache per game state (see `key`)
//!   base/              the scratch worktree the merge base is built and played in
//! ```
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

/// Names another home for the harness binary run directly (the tests). The `make` goals do not
/// pass it to their containers, which mount only the checkout and the common Git directory: under
/// `make` the home is always the one in the common Git directory.
pub(crate) const ENV: &str = "AOE_GAME_SCORE_HOME";
const FOLDER: &str = "aoe-game-score";

/// The home of the checkout at `root`: the one `AOE_GAME_SCORE_HOME` names, else the one beside
/// `aoe-cargo` in the common Git directory.
pub(crate) fn directory(root: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    if let Some(named) = std::env::var_os(ENV).filter(|named| !named.is_empty()) {
        return Ok(PathBuf::from(named));
    }
    Ok(in_directory(None, &crate::hooks::common_directory(root)?))
}

/// `named` if given, else `aoe-game-score` in the common Git directory.
fn in_directory(named: Option<OsString>, common: &Path) -> PathBuf {
    match named.filter(|name| !name.is_empty()) {
        Some(name) => PathBuf::from(name),
        None => common.join(FOLDER),
    }
}

pub(crate) fn packages(home: &Path) -> PathBuf {
    home.join("packages")
}

pub(super) fn results(home: &Path) -> PathBuf {
    home.join("results")
}

pub(super) fn base_checkout(home: &Path) -> PathBuf {
    home.join("base")
}

/// The package directory when no flag names one: the home's, and outside a Git checkout a folder
/// of the current directory. CI names its own (`--package-directory`). Read at run time, never when
/// the command line is built.
pub(crate) fn default_packages() -> PathBuf {
    packages_default(directory(Path::new(".")).ok())
}

fn packages_default(home: Option<PathBuf>) -> PathBuf {
    home.map_or_else(
        || PathBuf::from(".cache/game-score/packages"),
        |home| packages(&home),
    )
}

/// Why a stored package cannot be played by this code: another package schema wrote it. Only the
/// owner's Mac makes the pool again (`make benchmark-pool`, docs/scale/benchmark-locations.md).
/// A missing or unreadable file is left to the game itself.
pub(crate) fn stale_schema(package: &Path) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Header {
        schema_version: u16,
    }
    let file = fs::File::open(package).ok()?;
    let header: Header = serde_json::from_reader(std::io::BufReader::new(file)).ok()?;
    (header.schema_version != aoe_map::MAP_SCHEMA_VERSION).then(|| {
        format!(
            "the stored map is package schema {}, this code reads {}; the benchmark pool must be \
             made again (make benchmark-pool, docs/scale/benchmark-locations.md)",
            header.schema_version,
            aoe_map::MAP_SCHEMA_VERSION
        )
    })
}

#[cfg(test)]
#[path = "tests/home.rs"]
mod tests;
