//! Tested dependency and source-boundary rules for first-party crates.
mod caps;

use serde_json::Value;
use std::{collections::BTreeSet, error::Error, fs, path::Path, process::Command};

const RESTRICTED: [&str; 4] = ["aoe-core", "aoe-map", "aoe-scenario", "aoe-simulation"];

pub fn check(root: &Path) -> Result<(), Box<dyn Error>> {
    check_with_source(root, root)
}

/// Exported indexes have no history; read the ratchet base from the source repository.
pub(crate) fn check_with_source(root: &Path, base_source: &Path) -> Result<(), Box<dyn Error>> {
    let mut command = Command::new("cargo");
    command.current_dir(root);
    for (name, _) in std::env::vars_os() {
        if name.as_encoded_bytes().starts_with(b"GIT_") {
            command.env_remove(name);
        }
    }
    let output = command
        .args(["metadata", "--locked", "--no-deps", "--format-version", "1"])
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string().into());
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)?;
    let packages = metadata["packages"]
        .as_array()
        .ok_or("Cargo metadata has no packages")?;
    let mut violations = Vec::new();
    let mut restricted = Vec::new();
    for package in packages {
        let name = package["name"].as_str().ok_or("package has no name")?;
        let dependencies: BTreeSet<_> = package["dependencies"]
            .as_array()
            .ok_or("package has no dependencies")?
            .iter()
            .filter_map(|dep| dep["name"].as_str())
            .collect();
        for dep in &dependencies {
            if forbidden(name, dep) {
                violations.push(format!("{name} may not depend on {dep}"));
            }
        }
        if RESTRICTED.contains(&name) {
            let dir = name.trim_start_matches("aoe-");
            restricted.push(root.join(format!("crates/{dir}/src")));
        }
    }
    for source in sources(&root.join("crates"))? {
        if test_only(&source)? {
            continue;
        }
        let content = fs::read_to_string(&source)?;
        let production = content.split("#[cfg(test)]").next().unwrap_or(&content);
        if source.ends_with("crates/simulation/src/game_world/match_statistics/counters.rs") {
            crate::game_score::pr::numbers::check_source(root, &content)?;
        }
        if restricted.iter().any(|dir| source.starts_with(dir)) {
            for api in [
                "std::fs",
                "std::env",
                "std::time",
                "tokio::",
                "web_sys::",
                "js_sys::",
                "wasm_bindgen::",
            ] {
                if production.contains(api) {
                    violations.push(format!("{} uses boundary API {api}", source.display()));
                }
            }
        }
        for marker in [
            "unsafe {",
            "unsafe fn",
            ".unwrap()",
            ".expect(",
            "todo!",
            "unimplemented!",
            "panic!(",
        ] {
            if production.contains(marker) {
                violations.push(format!("{} contains production {marker}", source.display()));
            }
        }
    }
    violations.extend(caps::check(root, base_source)?);
    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations.join("\n").into())
    }
}

fn test_only(source: &Path) -> Result<bool, Box<dyn Error>> {
    if source.components().any(|part| part.as_os_str() == "tests") {
        return Ok(true);
    }
    if source.file_name().is_none_or(|name| name != "tests.rs") {
        return Ok(false);
    }
    let parent = source.parent().ok_or("test source has no parent")?;
    let module_name = parent.file_name().ok_or("test module has no name")?;
    let sibling_module = parent.with_file_name(format!("{}.rs", module_name.to_string_lossy()));
    let parent_module = if sibling_module.exists() {
        sibling_module
    } else {
        parent.join("mod.rs")
    };
    let declaration = fs::read_to_string(parent_module)?;
    if !declaration.contains("#[cfg(test)]\nmod tests;") {
        return Err("tests.rs must be declared behind #[cfg(test)]".into());
    }
    Ok(true)
}

fn forbidden(package: &str, dependency: &str) -> bool {
    if RESTRICTED.contains(&package) {
        return [
            "tokio",
            "axum",
            "web-sys",
            "js-sys",
            "wasm-bindgen",
            "wgpu",
            "aoe-server",
            "aoe-client",
            "aoe-harness",
            "aoe-rendering",
            "aoe-protocol",
            "gdal",
            "proj",
        ]
        .contains(&dependency);
    }
    if package != "aoe-harness" && dependency == "aoe-harness" {
        return true;
    }
    if package == "aoe-protocol"
        && ["aoe-simulation", "aoe-server", "aoe-client", "aoe-harness"].contains(&dependency)
    {
        return true;
    }
    false
}

fn sources(path: &Path) -> Result<Vec<std::path::PathBuf>, Box<dyn Error>> {
    if path.is_file() {
        return Ok(vec![path.to_owned()]);
    }
    if !path.exists() {
        return Ok(Vec::new());
    }
    let mut result = Vec::new();
    let mut entries = fs::read_dir(path)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            result.extend(sources(&path)?);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            result.push(path);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dependency_direction_is_explicit() {
        assert!(forbidden("aoe-simulation", "tokio"));
        assert!(forbidden("aoe-map", "gdal"));
        assert!(forbidden("aoe-protocol", "aoe-simulation"));
        assert!(forbidden("aoe-server", "aoe-harness"));
        assert!(!forbidden("aoe-server", "aoe-simulation"));
    }

    #[test]
    fn test_module_guard_accepts_directory_module_layout() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let module = directory.path().join("feature");
        fs::create_dir(&module).expect("module directory");
        fs::write(module.join("mod.rs"), "#[cfg(test)]\nmod tests;\n").expect("module declaration");
        fs::write(module.join("tests.rs"), "#[test] fn sample() {}\n").expect("test source");
        assert!(test_only(&module.join("tests.rs")).expect("guard"));
    }
}
