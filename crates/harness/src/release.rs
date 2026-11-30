//! Local immutable-image build and evidence binding. Published signing is a separate gate.
mod content;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

trait Runtime {
    fn output(&self, program: &str, args: &[&str]) -> Result<String>;
    fn checked(&self, program: &str, args: &[&str]) -> Result<()>;
}

struct RealRuntime;

impl Runtime for RealRuntime {
    fn output(&self, program: &str, args: &[&str]) -> Result<String> {
        output(program, args)
    }

    fn checked(&self, program: &str, args: &[&str]) -> Result<()> {
        checked(program, args)
    }
}

struct Staging {
    path: PathBuf,
    published: bool,
}

impl Drop for Staging {
    fn drop(&mut self) {
        if !self.published {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Manifest {
    pub version: u32,
    pub source_commit: String,
    pub source_tree: String,
    pub server_image_id: String,
    pub browser_image_id: String,
    pub bundle_hash: String,
    pub protocol_version: u16,
    pub asset_pack_version: u32,
    pub rustc: String,
    pub e2e_report_hash: String,
    pub perf_report_hash: String,
}

fn output(program: &str, args: &[&str]) -> Result<String> {
    let result = Command::new(program).args(args).output()?;
    if !result.status.success() {
        return Err(format!(
            "{program} {args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(result.stdout)?.trim().to_owned())
}

fn checked(program: &str, args: &[&str]) -> Result<()> {
    let status = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} {args:?} failed: {status}").into())
    }
}

fn collect_files(root: &Path, directory: &Path, paths: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        let metadata = fs::symlink_metadata(&path)?;
        if metadata.file_type().is_symlink() {
            return Err(format!("bundle symlink: {}", path.display()).into());
        }
        if metadata.is_dir() {
            collect_files(root, &path, paths)?;
        } else if metadata.is_file() {
            paths.push(path.strip_prefix(root)?.to_path_buf());
        } else {
            return Err(format!("unsupported bundle entry: {}", path.display()).into());
        }
    }
    Ok(())
}

pub fn hash_bundle(root: &Path) -> Result<String> {
    let mut files = Vec::new();
    collect_files(root, root, &mut files)?;
    files.sort();
    if files.is_empty() {
        return Err("release bundle is empty".into());
    }
    let mut hasher = blake3::Hasher::new();
    for relative in files {
        let name = relative.to_str().ok_or("non-UTF-8 bundle filename")?;
        let bytes = fs::read(root.join(&relative))?;
        hasher.update(&(name.len() as u64).to_le_bytes());
        hasher.update(name.as_bytes());
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

pub(crate) fn evidence(path: &Path, revision: &str, result_key: &str) -> Result<String> {
    let bytes = fs::read(path)?;
    let value: Value = serde_json::from_slice(&bytes)?;
    if value["revision"] != revision || value[result_key] != "PASS" {
        return Err(format!("{} lacks PASS evidence for {revision}", path.display()).into());
    }
    if result_key == "verdict" && value["dirty"] != false {
        return Err("performance evidence was produced from a dirty tree".into());
    }
    Ok(blake3::hash(&bytes).to_hex().to_string())
}

fn image_id<R: Runtime>(runtime: &R, tag: &str) -> Result<String> {
    let id = runtime.output("docker", &["image", "inspect", "--format", "{{.Id}}", tag])?;
    if !id.starts_with("sha256:") {
        return Err(format!("invalid image ID for {tag}").into());
    }
    Ok(id)
}

pub fn build() -> Result<()> {
    build_with(&RealRuntime, Path::new("."))
}

fn check_source<R: Runtime>(runtime: &R, revision: &str, tree: &str) -> Result<()> {
    if runtime.output("git", &["rev-parse", "HEAD"])? != revision
        || runtime.output("git", &["rev-parse", "HEAD^{tree}"])? != tree
    {
        return Err("release source revision or tree changed during build".into());
    }
    if !runtime
        .output("git", &["status", "--porcelain", "--untracked-files=all"])?
        .is_empty()
    {
        return Err("release build requires a clean source tree".into());
    }
    if runtime.output("git", &["branch", "--show-current"])? != "dev" {
        return Err("release build must remain on dev".into());
    }
    // Bracket the status/branch probes with HEAD checks as well.
    if runtime.output("git", &["rev-parse", "HEAD"])? != revision
        || runtime.output("git", &["rev-parse", "HEAD^{tree}"])? != tree
    {
        return Err("release source revision or tree changed during inspection".into());
    }
    Ok(())
}

fn build_with<R: Runtime>(runtime: &R, root: &Path) -> Result<()> {
    let revision = runtime.output("git", &["rev-parse", "HEAD"])?;
    let tree = runtime.output("git", &["rev-parse", &format!("{revision}^{{tree}}")])?;
    check_source(runtime, &revision, &tree)?;
    let e2e = evidence(&root.join("reports/e2e/pass.json"), &revision, "result")?;
    let perf = evidence(&root.join("reports/perf/bundle.json"), &revision, "verdict")?;
    let release_dir = root.join("reports/release");
    let final_dir = release_dir.join(&revision);
    if final_dir.exists() {
        return Err(format!("release already exists: {}", final_dir.display()).into());
    }
    fs::create_dir_all(&release_dir)?;
    let staging_path = release_dir.join(format!("{revision}.staging-{}", std::process::id()));
    fs::create_dir(&staging_path)?;
    let mut staging = Staging {
        path: staging_path,
        published: false,
    };
    fs::create_dir(staging.path.join("bundle"))?;
    let artifact_tag = format!("aoeworld/artifacts:{revision}");
    let server_tag = format!("aoeworld/server:{revision}");
    let browser_tag = format!("aoeworld/browser:{revision}");
    let build_arg = format!("SOURCE_SHA={revision}");
    check_source(runtime, &revision, &tree)?;
    runtime.checked(
        "docker",
        &[
            "build",
            "-f",
            "docker/build-artifacts.Dockerfile",
            "--build-arg",
            &build_arg,
            "-t",
            &artifact_tag,
            ".",
        ],
    )?;
    let image_arg = format!("BUILD_IMAGE={artifact_tag}");
    runtime.checked(
        "docker",
        &[
            "build",
            "-f",
            "docker/server-runtime.Dockerfile",
            "--build-arg",
            &image_arg,
            "-t",
            &server_tag,
            ".",
        ],
    )?;
    runtime.checked(
        "docker",
        &[
            "build",
            "-f",
            "docker/browser-runtime.Dockerfile",
            "--build-arg",
            &image_arg,
            "-t",
            &browser_tag,
            ".",
        ],
    )?;
    let container = runtime.output("docker", &["create", &artifact_tag])?;
    let copy_result = runtime.checked(
        "docker",
        &[
            "cp",
            &format!("{container}:/source/web/."),
            staging
                .path
                .join("bundle")
                .to_str()
                .ok_or("non-UTF-8 staging path")?,
        ],
    );
    let remove_result = runtime.checked("docker", &["rm", "-f", &container]);
    copy_result?;
    remove_result?;
    content::verify_shaders(&staging.path.join("bundle"))?;
    let manifest = Manifest {
        version: 1,
        source_commit: revision.clone(),
        source_tree: tree.clone(),
        server_image_id: image_id(runtime, &server_tag)?,
        browser_image_id: image_id(runtime, &browser_tag)?,
        bundle_hash: hash_bundle(&staging.path.join("bundle"))?,
        protocol_version: aoe_protocol::VERSION,
        asset_pack_version: 1,
        rustc: runtime.output("rustc", &["--version"])?,
        e2e_report_hash: e2e,
        perf_report_hash: perf,
    };
    fs::copy(
        root.join("reports/e2e/pass.json"),
        staging.path.join("e2e.json"),
    )?;
    fs::copy(
        root.join("reports/perf/bundle.json"),
        staging.path.join("perf.json"),
    )?;
    check_source(runtime, &revision, &tree)?;
    if evidence(&staging.path.join("e2e.json"), &revision, "result")? != manifest.e2e_report_hash
        || evidence(&staging.path.join("perf.json"), &revision, "verdict")?
            != manifest.perf_report_hash
    {
        return Err("release report changed while copying evidence".into());
    }
    // Reject bundle changes before comparing the runtime image contents.
    if hash_bundle(&staging.path.join("bundle"))? != manifest.bundle_hash {
        return Err("release static bundle changed during build".into());
    }
    content::verify_images(runtime, &manifest, &staging.path.join("bundle"))?;
    check_source(runtime, &revision, &tree)?;
    // Image extraction must not move the final binding before runtime commands.
    if hash_bundle(&staging.path.join("bundle"))? != manifest.bundle_hash {
        return Err("release static bundle changed during image extraction".into());
    }
    fs::write(
        staging.path.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    fs::rename(&staging.path, &final_dir)?;
    staging.published = true;
    println!("{}", final_dir.join("manifest.json").display());
    Ok(())
}

pub fn load_and_verify(path: &Path) -> Result<Manifest> {
    load_and_verify_with(&RealRuntime, path)
}

fn load_and_verify_with<R: Runtime>(runtime: &R, path: &Path) -> Result<Manifest> {
    let manifest: Manifest = serde_json::from_slice(&fs::read(path)?)?;
    if manifest.version != 1
        || manifest.protocol_version != aoe_protocol::VERSION
        || manifest.asset_pack_version != 1
    {
        return Err("release format or protocol mismatch".into());
    }
    if manifest.source_commit.len() != 40
        || !manifest
            .source_commit
            .bytes()
            .all(|b| b.is_ascii_hexdigit())
    {
        return Err("invalid source commit in release manifest".into());
    }
    let actual_tree = runtime.output(
        "git",
        &["rev-parse", &format!("{}^{{tree}}", manifest.source_commit)],
    )?;
    if actual_tree != manifest.source_tree {
        return Err("release source tree mismatch".into());
    }
    let directory = path.parent().ok_or("manifest lacks parent directory")?;
    if hash_bundle(&directory.join("bundle"))? != manifest.bundle_hash {
        return Err("release static bundle hash mismatch".into());
    }
    content::verify_shaders(&directory.join("bundle"))?;
    let server_tag = format!("aoeworld/server:{}", manifest.source_commit);
    let browser_tag = format!("aoeworld/browser:{}", manifest.source_commit);
    if image_id(runtime, &server_tag)? != manifest.server_image_id
        || image_id(runtime, &browser_tag)? != manifest.browser_image_id
    {
        return Err("release image ID mismatch".into());
    }
    if evidence(
        &directory.join("e2e.json"),
        &manifest.source_commit,
        "result",
    )? != manifest.e2e_report_hash
    {
        return Err("release E2E evidence mismatch".into());
    }
    if evidence(
        &directory.join("perf.json"),
        &manifest.source_commit,
        "verdict",
    )? != manifest.perf_report_hash
    {
        return Err("release performance evidence mismatch".into());
    }
    content::verify_images(runtime, &manifest, &directory.join("bundle"))?;
    Ok(manifest)
}

pub fn verify(path: &Path) -> Result<()> {
    let manifest = load_and_verify(path)?;
    println!("verified local release {}", manifest.source_commit);
    Ok(())
}

pub fn rehearse(candidate: &Path, previous: &Path) -> Result<()> {
    let candidate = load_and_verify(candidate)?;
    let previous = load_and_verify(previous)?;
    crate::release_stack::rehearse(&candidate, &previous)
}

#[cfg(test)]
mod tests;
