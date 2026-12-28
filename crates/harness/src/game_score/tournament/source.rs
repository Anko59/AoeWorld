//! Offline tournament source builds, shared by the night and the optional play pool.
//! Only selected Rust modules come from the public tree. The manifest is ours.
use super::BoxError;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

pub(crate) fn read(repo: &Path, object: &str) -> Result<Vec<u8>, BoxError> {
    let out = Command::new("git")
        .current_dir(repo)
        .args(["show", object])
        .output()?;
    if !out.status.success() {
        return Err(format!("missing {object}").into());
    }
    Ok(out.stdout)
}

pub(crate) fn extract(repo: &Path, tree: &str, dir: &Path) -> Result<(), BoxError> {
    let list = Command::new("git")
        .current_dir(repo)
        .args(["ls-tree", "-r", "--name-only", tree])
        .output()?;
    if !list.status.success() {
        return Err("missing source tree".into());
    }
    for path in std::str::from_utf8(&list.stdout)?.lines() {
        if path != "ai.rs" && !(path.starts_with("ai/") && path.ends_with(".rs")) {
            continue;
        }
        if !path
            .split('/')
            .all(|part| !part.starts_with('.') && !part.is_empty())
        {
            return Err("invalid module path".into());
        }
        let target = dir.join("src").join(path);
        fs::create_dir_all(target.parent().ok_or("missing source directory")?)?;
        fs::write(target, read(repo, &format!("{tree}/{path}"))?)?;
    }
    Ok(())
}

/// Share dependencies across checks and the play binary. Every bot gets a
/// separate crate root so its original crate-relative module paths work.
pub(crate) fn compile(
    root: &Path,
    dir: &Path,
    name: &str,
    dependencies: &str,
) -> Result<PathBuf, BoxError> {
    let manifest = format!(
        r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2024"
autobins = false
build = false
[workspace]
[[bin]]
name = "{name}"
path = "src/main.rs"
[dependencies]
aoe-sdk = {{ path = "{}/crates/sdk" }}
aoe-ai = {{ path = "{}/crates/ai" }}
{dependencies}
"#,
        root.display(),
        root.display()
    );
    fs::write(dir.join("Cargo.toml"), manifest)?;
    fs::copy(root.join("Cargo.lock"), dir.join("Cargo.lock"))?;
    let target = root.join("target");
    let output = Command::new("cargo")
        .current_dir(dir)
        .args(["build", "--offline", "--release", "--target-dir"])
        .arg(&target)
        .output()?;
    let log = target.join(format!("{name}.build.log"));
    fs::write(&log, &output.stderr)?;
    if !output.status.success() {
        return Err(format!("build failed, see {}", log.display()).into());
    }
    Ok(target.join("release").join(name))
}
