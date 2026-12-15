//! `gates/review.json`: review tiers, model families per runtime, and the
//! minimum tier each registry suite demands. Parsed strictly.
use crate::agents::Runtime;
use crate::gates::registry::{Classification, Registry, glob::glob, helpers::valid_pattern};
use serde::Deserialize;
use std::{collections::BTreeMap, collections::BTreeSet, path::Path};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Tier {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl Tier {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Xhigh => "xhigh",
            Self::Max => "max",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Strength {
    Average,
    Strong,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TierConfig {
    pub(crate) personas: Vec<String>,
    pub(crate) strength: Strength,
    pub(crate) reasoning_bump: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Model {
    pub(crate) model: String,
    pub(crate) effort: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Family {
    pub(crate) average: Model,
    pub(crate) strong: Model,
    /// A lighter model for the reviewers of tier low only; absent
    /// means the average model is used, as before.
    #[serde(default)]
    pub(crate) light: Option<Model>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Config {
    pub(crate) version: u16,
    pub(crate) merge_grade: u8,
    pub(crate) tiers: BTreeMap<Tier, TierConfig>,
    pub(crate) models: BTreeMap<String, Family>,
    tooling: Vec<String>,
    pub(crate) floors: BTreeMap<String, Tier>,
}

#[cfg(test)]
pub(super) const PERSONAS: [&str; 4] = ["quick", "correctness", "spec", "hostile-input"];
/// The reasoning efforts each runtime accepts, lowest first.
pub(crate) fn efforts(runtime: &str) -> &'static [&'static str] {
    match runtime {
        "claude" => &["low", "medium", "high", "xhigh", "max"],
        "codex" => &["minimal", "low", "medium", "high", "xhigh"],
        "pi" => &["minimal", "low", "medium", "high", "xhigh"],
        _ => &["low", "medium", "high", "max"],
    }
}

impl Config {
    /// The trusted copy (origin/dev's): a branch cannot lower its own bar.
    pub(crate) fn load(root: &Path) -> Result<Self, String> {
        let names = super::trusted::personas(root)?;
        Self::parse_with(
            &super::trusted(root, "gates/review.json")?,
            &names.iter().map(String::as_str).collect::<Vec<_>>(),
        )
    }

    #[cfg(test)]
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        Self::parse_with(text, &PERSONAS)
    }

    fn parse_with(text: &str, personas: &[&str]) -> Result<Self, String> {
        let config: Self =
            serde_json::from_str(text).map_err(|e| format!("gates/review.json: {e}"))?;
        let mut problems = Vec::new();
        if config.tooling.iter().any(|pattern| !valid_pattern(pattern)) {
            problems.push("invalid review tooling path pattern".to_owned());
        }
        if config.version != 1 {
            problems.push("version must be 1".to_owned());
        }
        if !(1..=10).contains(&config.merge_grade) {
            problems.push("merge_grade must be 1-10".to_owned());
        }
        for tier in [Tier::Low, Tier::Medium, Tier::High, Tier::Xhigh, Tier::Max] {
            match config.tiers.get(&tier) {
                None => problems.push(format!("tier {} is missing", tier.name())),
                Some(t) => {
                    if t.personas.is_empty() {
                        problems.push(format!("tier {} needs personas", tier.name()));
                    }
                    let unique: BTreeSet<_> = t.personas.iter().collect();
                    if unique.len() != t.personas.len() {
                        problems.push(format!("tier {} repeats a persona", tier.name()));
                    }
                    for persona in &t.personas {
                        if !personas.contains(&persona.as_str()) {
                            problems.push(format!("unknown persona {persona}"));
                        }
                    }
                }
            }
        }
        for runtime in ["claude", "codex", "dsh", "pi"] {
            match config.models.get(runtime) {
                None => problems.push(format!("models for {runtime} are missing")),
                Some(family) => {
                    let light = family.light.iter();
                    for model in [&family.average, &family.strong].into_iter().chain(light) {
                        if model.model.trim().is_empty()
                            || !efforts(runtime).contains(&model.effort.as_str())
                        {
                            problems.push(format!("{runtime}: invalid model or effort"));
                        }
                    }
                }
            }
        }
        if problems.is_empty() {
            Ok(config)
        } else {
            Err(format!("gates/review.json: {}", problems.join("; ")))
        }
    }

    /// Only the review sees this class. CI and the PR description still use the
    /// entire registry. Keep an empty diff conservative and both sides of renames.
    pub(super) fn classify(&self, registry: &Registry, files: &[String]) -> Classification {
        let is_tooling = |path: &str| {
            path.starts_with("crates/harness/src/") || path == "gates/benchmark/rows.json"
        };
        let (tooling, other): (Vec<_>, Vec<_>) = files.iter().cloned().partition(|path| {
            is_tooling(path)
                && self.floors.contains_key("tooling")
                && !path.ends_with("/AGENTS.md")
                && !path.ends_with("/CLAUDE.md")
                && self.tooling.iter().any(|pattern| glob(pattern, path))
        });
        if tooling.is_empty() {
            return registry.classify(files);
        }
        let mut result = if other.is_empty() {
            Classification {
                suites: BTreeSet::from(["static".into()]),
                reasons: BTreeMap::new(),
            }
        } else {
            registry.classify(&other)
        };
        result.suites.insert("tooling".into());
        result.reasons.insert(
            "tooling".into(),
            tooling.iter().map(|file| format!("path: {file}")).collect(),
        );
        result
    }

    /// The lowest tier the selected suites allow.
    pub(crate) fn floor(&self, suites: &BTreeSet<String>) -> Tier {
        suites
            .iter()
            .filter_map(|suite| self.floors.get(suite).copied())
            .max()
            .unwrap_or(Tier::Low)
    }

    /// Why `tier` is the floor: each suite whose floor it is, and the first
    /// few reasons the registry gave for selecting that suite.
    pub(crate) fn floor_reason(
        &self,
        tier: Tier,
        classification: &crate::gates::registry::Classification,
    ) -> String {
        const SHOWN: usize = 3;
        let parts: Vec<String> = classification
            .suites
            .iter()
            .filter(|suite| self.floors.get(*suite) == Some(&tier))
            .map(|suite| {
                let reasons = classification.reasons.get(suite);
                let mut listed: Vec<&str> = reasons
                    .into_iter()
                    .flatten()
                    .take(SHOWN)
                    .map(String::as_str)
                    .collect();
                let rest = reasons.map_or(0, |r| r.len().saturating_sub(SHOWN));
                let more = format!("{rest} more");
                if rest > 0 {
                    listed.push(&more);
                }
                format!("suite `{suite}` ({})", listed.join(", "))
            })
            .collect();
        if parts.is_empty() {
            format!("{} is the default floor", tier.name())
        } else {
            format!(
                "{} sets the {} floor (gates/review.json)",
                parts.join("; "),
                tier.name()
            )
        }
    }

    /// The arbiter's model: the runtime's strong one, at its own effort.
    pub(crate) fn arbiter_model(&self, runtime: Runtime) -> Model {
        self.models[runtime_key(runtime)].strong.clone()
    }

    /// The other runtime uses the tier's configured strength, without its
    /// optional low-tier light model.
    pub(crate) fn fallback_model_for(&self, tier: Tier, runtime: Runtime, closing: bool) -> Model {
        let config = &self.tiers[&tier];
        if tier != Tier::Low || closing || config.strength == Strength::Strong {
            return self.model_for(tier, runtime, closing);
        }
        let mut model = self.models[runtime_key(runtime)].average.clone();
        if config.reasoning_bump {
            model.effort = bump(runtime_key(runtime), &model.effort).to_owned();
        }
        model
    }

    /// The model for a review: a closing review (docs/review.md) runs on the
    /// strong models whatever the tier. Tier low's reviewers use
    /// the family's `light` model when it has one; the arbiter never does.
    pub(crate) fn model_for(&self, tier: Tier, runtime: Runtime, closing: bool) -> Model {
        let family = &self.models[runtime_key(runtime)];
        let tier_config = &self.tiers[&tier];
        let mut model = match (closing, tier_config.strength, &family.light) {
            (false, _, Some(light)) if tier == Tier::Low => light.clone(),
            (true, _, _) | (_, Strength::Strong, _) => family.strong.clone(),
            (false, Strength::Average, _) => family.average.clone(),
        };
        if tier_config.reasoning_bump {
            model.effort = bump(runtime_key(runtime), &model.effort).to_owned();
        }
        model
    }
}

pub(crate) fn runtime_key(runtime: Runtime) -> &'static str {
    match runtime {
        Runtime::Claude => "claude",
        Runtime::Codex => "codex",
        Runtime::Dsh => "dsh",
        Runtime::Pi => "pi",
    }
}

/// One reasoning step higher, capped at the runtime's highest effort.
pub(crate) fn bump(runtime: &str, effort: &str) -> &'static str {
    let levels = efforts(runtime);
    let at = levels.iter().position(|e| *e == effort).unwrap_or(0);
    levels[(at + 1).min(levels.len() - 1)]
}
