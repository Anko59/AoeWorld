//! Building the decision crate for wasm32 and finding the repository root.
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn root() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .and_then(Path::parent)
        .map_or_else(|| manifest.to_path_buf(), Path::to_path_buf)
}

/// The guest build's own target directory, so it never contends for the
/// native one while a test or the benchmark is running.
pub fn target_dir() -> PathBuf {
    root().join("target/ai-guest")
}

pub fn wasm_path() -> PathBuf {
    target_dir().join("wasm32-unknown-unknown/release/aoe_ai_decide.wasm")
}

pub fn build_args() -> Vec<String> {
    let target = target_dir();
    [
        "build",
        "--release",
        "--locked",
        "--target",
        "wasm32-unknown-unknown",
        "-p",
        "aoe-ai-decide",
        "--lib",
        "--target-dir",
    ]
    .iter()
    .map(|s| s.to_string())
    .chain([target.display().to_string()])
    .collect()
}

pub fn cargo() -> Command {
    let mut command = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    command.current_dir(root());
    command
}

/// Build the guest and return its bytes.
pub fn build() -> Result<Vec<u8>, String> {
    let status = cargo()
        .args(build_args())
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("guest build failed: {status}"));
    }
    std::fs::read(wasm_path()).map_err(|e| format!("{}: {e}", wasm_path().display()))
}
