//! The e2e tiers (`gates/e2e-tiers.json`): which Playwright specs a pull request runs.
//!
//! A pull request runs the specs of the `pull_request` tier, the spec files it adds or changes,
//! and, for a change to the client, `browser/**` or `web/**`, the specs of the area it touches (every
//! spec when no area covers a changed path). A push to `dev` and the daily run select everything,
//! so they run every spec. The data names spec files only; nothing edits a spec. See
//! `docs/ci-selection.md`.
use super::{
    imports::{self, Importers},
    rules::any,
};
use crate::gates::registry::helpers::valid_pattern;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
    path::Path,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// How many shards a pull request's specs are split over.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Shards {
    /// The fewest shards of a pull request.
    pub(crate) min: u32,
    /// The most: the whole suite (a push to `dev`, the daily run, a change no area covers) uses it.
    pub(crate) full: u32,
    /// The seconds of Playwright one shard should hold: the specs of a pull request, weighed with the
    /// shard plan's own weights (`crates/harness/src/e2e/shard/durations.json`), set the count.
    pub(crate) target_seconds: u64,
}

impl Default for Shards {
    fn default() -> Self {
        Self {
            min: 1,
            full: 4,
            target_seconds: 600,
        }
    }
}

/// The specs that answer for a changed client, browser or web path.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Area {
    /// Changed-path globs, from the repository root.
    pub(crate) paths: Vec<String>,
    /// Spec globs, from `browser/` (`tests/village/**`).
    pub(crate) specs: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Tiers {
    version: u16,
    pub(crate) shards: Shards,
    /// The paths that make a change a client or browser change.
    pub(crate) client_paths: Vec<String>,
    /// First match wins.
    pub(crate) areas: Vec<Area>,
    /// The specs a pull request always runs: the main journeys and the specs that caught real breakage.
    pub(crate) pull_request: Vec<String>,
    /// The specs only the push to `dev` and the daily run execute.
    pub(crate) post_merge: Vec<String>,
    /// Every `*.spec.ts` under `browser/tests`, from `browser/`: read from the checkout, not the file.
    #[serde(skip)]
    pub(crate) on_disk: BTreeSet<String>,
    /// The weight in seconds of each spec file's tests in the shard plan, from `browser/`.
    #[serde(skip)]
    pub(crate) seconds: BTreeMap<String, u64>,
    /// Which helper under `browser/tests` is imported by which file, from `browser/`.
    #[serde(skip)]
    pub(crate) importers: Importers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum E2eTier {
    PullRequest,
    Full,
}

/// What the `e2e` job runs. `full` for a job that does not run, so the value follows the paths alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct E2eScope {
    pub(crate) tier: E2eTier,
    /// The number of shards the suite is split into.
    pub(crate) count: u32,
    /// The matrix of the `e2e` job: `1..=count`.
    pub(crate) shards: Vec<u32>,
    /// The spec files to run, from `browser/`; empty for the whole suite.
    pub(crate) specs: Vec<String>,
}

impl E2eScope {
    fn new(tier: E2eTier, count: u32, specs: Vec<String>) -> Self {
        Self {
            tier,
            count,
            shards: (1..=count).collect(),
            specs,
        }
    }

    /// The summary line when the tier is narrowed.
    pub(crate) fn line(&self) -> Option<String> {
        (self.tier == E2eTier::PullRequest).then(|| {
            format!(
                "e2e: the pull-request tier, {} spec files on {} shards (the other specs run on the push to dev)",
                self.specs.len(),
                self.count
            )
        })
    }
}

/// The spec a changed path is, from `browser/`.
fn spec_of(path: &str) -> Option<String> {
    let spec = path.strip_prefix("browser/")?;
    (spec.starts_with("tests/") && spec.ends_with(".spec.ts")).then(|| spec.to_owned())
}

impl Tiers {
    pub(crate) fn load(root: &Path) -> Result<Self> {
        let mut tiers = Self::parse(&fs::read(root.join("gates/e2e-tiers.json"))?)?;
        tiers.on_disk = spec_files(&root.join("browser"))?;
        tiers.seconds = spec_seconds(include_str!("../../e2e/shard/durations.json"))?;
        tiers.importers = imports::load(&root.join("browser"))?;
        Ok(tiers)
    }

    pub(crate) fn parse(bytes: &[u8]) -> Result<Self> {
        let tiers: Self = serde_json::from_slice(bytes)?;
        let mut problems = Vec::new();
        if tiers.version != 1 {
            problems.push("e2e tiers version must be 1".to_owned());
        }
        let shards = &tiers.shards;
        for (name, count) in [("min", shards.min), ("full", shards.full)] {
            if !(1..=16).contains(&count) {
                problems.push(format!("shards.{name} must be 1 to 16, got {count}"));
            }
        }
        if shards.min > shards.full || shards.target_seconds == 0 {
            problems.push("shards: min must not exceed full and target_seconds is positive".into());
        }
        let areas = tiers
            .areas
            .iter()
            .flat_map(|a| a.paths.iter().chain(&a.specs));
        for pattern in tiers.client_paths.iter().chain(areas) {
            if !valid_pattern(pattern) {
                problems.push(format!("invalid glob {pattern}"));
            }
        }
        if problems.is_empty() {
            Ok(tiers)
        } else {
            Err(problems.join("\n").into())
        }
    }

    /// The scope with every spec.
    pub(crate) fn full(&self) -> E2eScope {
        E2eScope::new(E2eTier::Full, self.shards.full, Vec::new())
    }

    /// The scope of a change and the sentence the job's reason ends with. `everything` is the
    /// selection's own "run all jobs" (a push to `dev`, a gate or workflow change).
    pub(crate) fn decide(&self, paths: &[String], everything: bool) -> (E2eScope, String) {
        let all = |why: &str| {
            let scope = self.full();
            let note = format!("every spec runs on {} shards: {why}", scope.count);
            (scope, note)
        };
        if everything {
            return all("everything is selected");
        }
        // The tiers themselves changed: every spec checks them (the rule of the file runs the e2e
        // job alone, not every job).
        if paths.iter().any(|path| path == "gates/e2e-tiers.json") {
            return all("gates/e2e-tiers.json changed");
        }
        if self.pull_request.is_empty() {
            return all("no pull-request tier is declared");
        }
        let mut specs: BTreeSet<String> = self.known(&self.pull_request);
        let tier = specs.len();
        let (mut changed, mut mapped) = (BTreeSet::new(), BTreeSet::new());
        for path in paths {
            if let Some(spec) = spec_of(path) {
                if self.on_disk.contains(&spec) {
                    changed.insert(spec);
                }
            } else if any(&self.client_paths, path) {
                if let Some(area) = self.areas.iter().find(|area| any(&area.paths, path)) {
                    mapped.extend(self.on_disk.iter().filter(|s| any(&area.specs, s)).cloned());
                    continue;
                }
                let importing = path
                    .strip_prefix("browser/")
                    .map(|helper| imports::specs_reaching(&self.importers, helper))
                    .unwrap_or_default();
                if importing.is_empty() {
                    return all(&format!(
                        "{path} is in no area of gates/e2e-tiers.json and no spec imports it, so the specs it touches are unknown"
                    ));
                }
                mapped.extend(importing);
            }
        }
        specs.extend(changed.iter().chain(&mapped).cloned());
        let seconds: u64 = specs.iter().filter_map(|spec| self.seconds.get(spec)).sum();
        // Combine the two builds only for the fixed, weight-pinned tier.
        // Changes that add specs keep the finer split and the same deadlines.
        let target = if specs.len() == tier {
            self.shards.target_seconds.saturating_mul(2)
        } else {
            self.shards.target_seconds
        };
        let count = u32::try_from(seconds.div_ceil(target))
            .unwrap_or(u32::MAX)
            .clamp(self.shards.min, self.shards.full);
        let note = format!(
            "the pull-request tier runs {} of {} spec files on {count} shards ({tier} of the tier, {} changed by the pull request, {} of the areas it touches); the other {} run on the push to dev",
            specs.len(),
            self.on_disk.len(),
            changed.len(),
            mapped.difference(&changed).count(),
            self.on_disk.len() - specs.len()
        );
        (
            E2eScope::new(E2eTier::PullRequest, count, specs.into_iter().collect()),
            note,
        )
    }

    /// The listed specs that exist.
    fn known(&self, list: &[String]) -> BTreeSet<String> {
        list.iter()
            .filter(|spec| self.on_disk.contains(*spec))
            .cloned()
            .collect()
    }

    /// What is wrong between the data and the specs on disk, as one instruction per problem:
    /// the other session that adds or removes a spec edits the data in the same pull request.
    pub(crate) fn disk_problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let listed: Vec<&String> = self.pull_request.iter().chain(&self.post_merge).collect();
        for spec in &self.on_disk {
            match listed.iter().filter(|listed| *listed == &spec).count() {
                1 => {}
                0 => problems.push(format!(
                    "browser/{spec} has no e2e tier: add \"{spec}\" to `pull_request` (it runs on every pull request) or `post_merge` (only on the push to dev) in gates/e2e-tiers.json"
                )),
                _ => problems.push(format!(
                    "browser/{spec} is in both tiers or twice: keep one entry for \"{spec}\" in gates/e2e-tiers.json"
                )),
            }
        }
        for spec in listed {
            if !self.on_disk.contains(spec) {
                problems.push(format!(
                    "gates/e2e-tiers.json lists \"{spec}\", but browser/{spec} does not exist: remove or rename the entry"
                ));
            }
        }
        for area in &self.areas {
            for pattern in &area.specs {
                if !self
                    .on_disk
                    .iter()
                    .any(|spec| any(std::slice::from_ref(pattern), spec))
                {
                    problems.push(format!(
                        "an area of gates/e2e-tiers.json names \"{pattern}\", which matches no spec: fix or remove it"
                    ));
                }
            }
        }
        problems
    }
}

/// The seconds of each spec file in the shard plan's weights (`[project] › file › title`: seconds),
/// from `browser/`.
fn spec_seconds(durations: &str) -> Result<BTreeMap<String, u64>> {
    let weights: BTreeMap<String, u64> = serde_json::from_str(durations)?;
    let mut seconds = BTreeMap::new();
    for (test, weight) in weights {
        let file = test.split(" › ").nth(1).ok_or("a weight with no file")?;
        *seconds.entry(format!("tests/{file}")).or_insert(0) += weight;
    }
    Ok(seconds)
}

/// Every `*.spec.ts` under `browser/tests`, from `browser/`.
fn spec_files(browser: &Path) -> Result<BTreeSet<String>> {
    fn walk(directory: &Path, browser: &Path, found: &mut BTreeSet<String>) -> Result<()> {
        for entry in fs::read_dir(directory)? {
            let path = entry?.path();
            if path.is_dir() {
                walk(&path, browser, found)?;
            } else if path.to_string_lossy().ends_with(".spec.ts") {
                found.insert(
                    path.strip_prefix(browser)?
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
        Ok(())
    }
    let mut found = BTreeSet::new();
    walk(&browser.join("tests"), browser, &mut found)?;
    Ok(found)
}
