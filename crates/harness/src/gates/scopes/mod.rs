//! Exact Git input scopes, not a hostile same-user sandbox.
//! Never execute candidate policy as a trusted judge merely because inputs are exact.
use serde::Serialize;
use std::{
    collections::BTreeSet,
    error::Error,
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
};
use tempfile::TempDir;

mod checks;
mod content;
mod git;
mod index;
mod metadata;
mod witness;
use index::*;
use metadata::*;
use witness::*;
mod entries;
mod export;
mod probe;
use entries::*;
use export::*;
use git::*;
use probe::*;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub enum Kind {
    Working,
    Index,
    /// Only a full verified object ID, never a movable ref.
    Commit(String),
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Identity {
    pub kind: Kind,
    pub source_head: String,
    pub tree: Option<String>,
    pub index_fingerprint: Option<String>,
    pub effective_index: PathBuf,
    /// Scope contents are exactly a committed tree (NOT a trusted-policy claim).
    pub clean_commit: bool,
    pub isolated_inputs: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
struct Probe {
    head: String,
    entries: Vec<u8>,
    fingerprint: String,
    paths: Vec<String>,
    working: Option<Vec<u8>>,
    working_clean: bool,
}

pub struct Snapshot {
    source: PathBuf,
    source_index: PathBuf,
    checkout: PathBuf,
    // Retain the owning TempDir until execution and endpoint checks finish.
    _temporary: Option<TempDir>,
    probe: Probe,
    metadata: Option<Seal>,
    objects: Objects,
    pub identity: Identity,
    /// Against source HEAD. Renames contain BOTH names; deletion paths survive.
    pub paths: Vec<String>,
}

impl Snapshot {
    pub fn prepare(root: &Path, kind: Kind) -> Result<Self> {
        let index = std::env::var_os("GIT_INDEX_FILE").map(PathBuf::from);
        Self::prepare_index(root, kind, index.as_deref())
    }

    /// Independent source snapshots never inherit the caller's hook index.
    pub(crate) fn prepare_independent(root: &Path, kind: Kind) -> Result<Self> {
        Self::prepare_index(root, kind, None)
    }

    fn prepare_index(root: &Path, kind: Kind, requested_index: Option<&Path>) -> Result<Self> {
        let source = fs::canonicalize(root)?;
        // Reject a subdirectory: all recorded paths are repository-root-relative.
        let top = line(git(&source, &["rev-parse", "--show-toplevel"], None)?)?;
        if fs::canonicalize(top)? != source {
            return Err("scope root must be Git checkout root".into());
        }
        let source_index = source_index(&source, requested_index)?;
        let observed = probe(&source, &source_index, kind == Kind::Working)?;
        let objects = referenced_objects(&source, &kind, &observed)?;
        let (temporary, checkout, tree, metadata) = if kind == Kind::Working {
            let tree = if observed.working_clean {
                Some(resolve(&source, &observed.head, "tree")?)
            } else {
                None
            };
            (None, source.clone(), tree, None)
        } else {
            let (temporary, checkout, tree) =
                prepare_checkout(&source, &observed, &kind, &export_parent(&source)?)?;
            let metadata = verify_checkout(&checkout, &tree, None)?;
            (Some(temporary), checkout, Some(tree), Some(metadata))
        };
        if probe(&source, &source_index, kind == Kind::Working)? != observed {
            return Err("source changed while preparing snapshot; retry".into());
        }
        let head_tree = resolve(&source, &observed.head, "tree")?;
        let clean_commit = tree
            .as_ref()
            .is_some_and(|tree| matches!(kind, Kind::Commit(_)) || tree == &head_tree);
        let identity = Identity {
            kind: kind.clone(),
            source_head: observed.head.clone(),
            tree,
            index_fingerprint: Some(observed.fingerprint.clone()),
            effective_index: source_index.clone(),
            clean_commit,
            isolated_inputs: kind != Kind::Working,
        };
        let paths = if let Kind::Commit(commit) = &kind {
            names(&git(
                &source,
                &[
                    "diff",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--no-renames",
                    "--name-only",
                    "-z",
                    &observed.head,
                    commit,
                    "--",
                ],
                None,
            )?)?
        } else {
            observed.paths.clone()
        };
        Ok(Self {
            source,
            source_index,
            checkout,
            _temporary: temporary,
            probe: observed,
            metadata,
            objects,
            identity,
            paths,
        })
    }

    pub fn root(&self) -> &Path {
        &self.checkout
    }

    /// Trusted runner supplies a typed operation; never parse a shell gate string.
    /// Source identity checks still run when the gate fails. Endpoint checks cannot
    /// detect an edit reverted between probes; Working is feedback only.
    pub fn run_checked<T>(&self, operation: impl FnOnce(&Path) -> Result<T>) -> Result<T> {
        self.verify_inputs()?;
        let result = operation(self.root());
        self.verify_inputs()?;
        result
    }

    fn verify_inputs(&self) -> Result<()> {
        self.verify_source()?;
        if self.identity.isolated_inputs {
            let (Some(tree), Some(seal)) = (&self.identity.tree, &self.metadata) else {
                return Err("isolated snapshot missing tree or private Git metadata".into());
            };
            verify_checkout(self.root(), tree, Some(seal))?;
        }
        Ok(())
    }

    pub fn verify_source(&self) -> Result<()> {
        if probe(
            &self.source,
            &self.source_index,
            self.identity.kind == Kind::Working,
        )? != self.probe
            || referenced_objects(&self.source, &self.identity.kind, &self.probe)? != self.objects
        {
            return Err("source identity changed; snapshot result is stale".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;

/// Every static check, compilers included: CI's `checks` leg and `make preflight`.
pub fn static_checks(root: &Path) -> Result<()> {
    checks::run(root, Kind::Working, true)
}

/// The commit hook: the checks that compile nothing, on the exact staged index. An experiment
/// (docs/planning.md#experiments) is only held to what never goes to Git.
pub fn pre_commit(root: &Path) -> Result<()> {
    use crate::planning::experiment::{guard, here};
    if here(root) {
        return Ok(guard::check_index(root)?);
    }
    checks::run(root, Kind::Index, false)
}

/// The static checks that compile nothing: what CI's `light` leg runs when no Rust code changed.
pub fn static_checks_without_compilers(root: &Path) -> Result<()> {
    checks::run(root, Kind::Working, false)
}

pub fn inspect(root: &Path, revision: Option<&str>) -> Result<()> {
    let snapshot = Snapshot::prepare(
        root,
        revision.map_or(Kind::Index, |revision| Kind::Commit(revision.to_owned())),
    )?;
    let content_witness = snapshot.content_witness()?;
    println!(
        "{}",
        serde_json::to_string_pretty(
            &serde_json::json!({"identity": snapshot.identity, "paths": snapshot.paths, "content_witness": content_witness, "authoritative": false})
        )?
    );
    Ok(())
}
