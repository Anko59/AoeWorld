//! The shared home of the game score: one folder for every worktree of a checkout, beside
//! `aoe-cargo` in the common Git directory. The Makefile already mounts that directory in every
//! container, so the map and the results are visible where the game score runs and never in Git.
//!
//! ```text
//! aoe-game-score/
//!   packages/          the map package (`make game-map`, `make game-score`)
//!   states/            the game states of the nightly long game, when a run by hand has them
//!   results/<key>.json one entry of the results cache per game state (see `key`)
//!   base/              the scratch worktree the merge base is built and played in
//! ```
use std::{
    ffi::OsString,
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

pub(crate) fn states(home: &Path) -> PathBuf {
    home.join("states")
}

pub(super) fn results(home: &Path) -> PathBuf {
    home.join("results")
}

pub(super) fn base_checkout(home: &Path) -> PathBuf {
    home.join("base")
}

/// Where CI keeps the package: `.github/actions/game-map-restore` restores it there and the
/// `game-map` workflow saves it from there, so a CI run keeps that place whatever the home is.
const CI_PACKAGES: &str = ".cache/game-map/packages";

/// The package directory when no flag names one: the home's, in CI the folder its workflows
/// cache, and outside a Git checkout a folder of the current directory. Read at run time, never
/// when the command line is built.
pub(crate) fn default_packages() -> PathBuf {
    let ci = std::env::var_os("GITHUB_ACTIONS").is_some_and(|value| !value.is_empty());
    packages_default(ci, directory(Path::new(".")).ok())
}

fn packages_default(ci: bool, home: Option<PathBuf>) -> PathBuf {
    match home {
        Some(home) if !ci => packages(&home),
        _ if ci => PathBuf::from(CI_PACKAGES),
        _ => PathBuf::from(".cache/game-score/packages"),
    }
}

/// Where CI keeps the game states: `.github/actions/game-map-restore` (input `states`) restores the Actions cache
/// there and the nightly `game-states` workflow saves it from there.
const CI_STATES: &str = ".cache/game-states";

/// The states directory when no flag names one: the home's, in CI the folder its cache is
/// restored to, and outside a Git checkout a folder of the current directory.
pub(crate) fn default_states() -> PathBuf {
    let ci = std::env::var_os("GITHUB_ACTIONS").is_some_and(|value| !value.is_empty());
    states_default(ci, directory(Path::new(".")).ok())
}

fn states_default(ci: bool, home: Option<PathBuf>) -> PathBuf {
    match home {
        Some(home) if !ci => states(&home),
        _ if ci => PathBuf::from(CI_STATES),
        _ => PathBuf::from(".cache/game-score/states"),
    }
}

#[cfg(test)]
#[path = "tests/home.rs"]
mod tests;
