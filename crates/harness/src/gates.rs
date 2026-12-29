//! Single gate registry, documentation rendering, and path-based impact selection.
pub(crate) mod flaky;
mod paths;
pub(crate) mod pins;
pub(crate) mod registry;
mod resource_limits;
pub(crate) mod scopes;
use registry::Registry;

use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[cfg(test)]
fn parse(bytes: &[u8]) -> Result<Registry, Box<dyn Error>> {
    Registry::parse(bytes)
}

fn table(registry: &Registry) -> String {
    let mut output = "# Implemented gate registry\n\nGenerated from `gates/registry.json`. `make docs-check` detects drift.\n\nRegistry v2 drives selection and dependency plans.\n\n".to_owned();
    output.push_str(&resource_limits::paragraph());
    output.push_str("| Gate | Command | Depends on | Suites | Cadences | Budget (s) | Long job | Evidence |\n|---|---|---|---|---|---|---|---|\n");
    for gate in &registry.gates {
        let requires = if gate.requires.is_empty() {
            "—".to_owned()
        } else {
            gate.requires.join(", ")
        };
        output.push_str(&format!(
            "| {} | `{}` | {} | {} | {:?} | {} | {} | {} |\n",
            gate.id,
            gate.command,
            requires,
            gate.suites.join(", "),
            gate.cadences,
            gate.budget_s,
            if gate.long { "yes" } else { "—" },
            gate.evidence
        ));
    }
    output
}

fn markdown_files(root: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut result = Vec::new();
    for directory in [root.to_path_buf(), root.join("docs"), root.join("crates")] {
        collect_markdown(&directory, &mut result)?;
    }
    result.sort();
    result.dedup();
    Ok(result)
}

fn collect_markdown(directory: &Path, output: &mut Vec<PathBuf>) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| {
                matches!(
                    name.to_str(),
                    Some(
                        "target" | ".git" | ".cache" | "node_modules" | "local-assets" | "reports"
                    )
                )
            }) {
                continue;
            }
            collect_markdown(&path, output)?;
        } else if path.extension().is_some_and(|ext| ext == "md") {
            output.push(path);
        }
    }
    Ok(())
}

fn local_links_exist(path: &Path) -> Result<(), Box<dyn Error>> {
    let content = fs::read_to_string(path)?;
    for tail in content.split("](").skip(1) {
        let Some(raw) = tail.split(')').next() else {
            continue;
        };
        if raw.starts_with("https://")
            || raw.starts_with("http://")
            || raw.starts_with('#')
            || raw.starts_with("mailto:")
        {
            continue;
        }
        let target = raw.split('#').next().unwrap_or(raw);
        if target.is_empty() {
            continue;
        }
        let resolved = path
            .parent()
            .ok_or("Markdown path has no parent")?
            .join(target);
        if !resolved.exists() {
            return Err(format!("{} links to missing {}", path.display(), target).into());
        }
    }
    Ok(())
}

/// `make docs-check`: the documentation checks, then the data pins (`gates/pins`).
pub fn docs_gate(root: &Path) -> Result<(), Box<dyn Error>> {
    docs_check(root)?;
    pins::verify(pins::nightly_cadence(root)?)
}

pub fn docs_check(root: &Path) -> Result<(), Box<dyn Error>> {
    flaky::Policy::load(root)?;
    let registry = Registry::load(root)?;
    let expected = table(&registry);
    let actual = fs::read_to_string(root.join("docs/gates.md"))?;
    if actual != expected {
        return Err("docs/gates.md has drifted from registry".into());
    }
    for path in markdown_files(root)? {
        local_links_exist(&path)?;
    }
    Ok(())
}

#[derive(Debug, Serialize, Eq, PartialEq)]
pub struct Impact {
    pub suites: BTreeSet<String>,
    pub paths: Vec<String>,
    pub reasons: BTreeMap<String, BTreeSet<String>>,
}

fn classify(registry: &Registry, paths: &[String]) -> Impact {
    let classification = registry.classify(paths);
    Impact {
        suites: classification.suites,
        paths: paths.to_vec(),
        reasons: classification.reasons,
    }
}

fn repository_root() -> Result<PathBuf, Box<dyn Error>> {
    let output = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string().into());
    }
    let text = String::from_utf8(output.stdout)?;
    Ok(PathBuf::from(text.strip_suffix('\n').unwrap_or(&text)))
}

fn changed_paths(base: &str) -> Result<Vec<String>, Box<dyn Error>> {
    paths::changed(Path::new("."), base)
}

pub fn impact(base: Option<&str>, paths: Vec<String>) -> Result<(), Box<dyn Error>> {
    let paths = if let Some(base) = base {
        changed_paths(base)?
    } else {
        paths
    };
    println!(
        "{}",
        serde_json::to_string_pretty(&classify(&Registry::load(&repository_root()?)?, &paths))?
    );
    Ok(())
}

pub fn docs_generate(root: &Path) -> Result<(), Box<dyn Error>> {
    fs::write(root.join("docs/gates.md"), table(&Registry::load(root)?))?;
    Ok(())
}

#[cfg(test)]
mod tests;
