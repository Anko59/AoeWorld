//! Fixed-work browser counters. Wall time is deliberately absent from the score.
use super::{BrowserContainer, Server, ready};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    net::TcpListener,
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
mod load;
mod saved;

#[cfg(test)]
mod tests;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(clap::Args, Debug)]
pub(crate) struct Options {
    #[arg(long)]
    package_directory: PathBuf,
    /// The package to play over. Omitted: the one package of `--package-directory`.
    #[arg(long)]
    content_hash: Option<String>,
    /// The original art (`local-assets/packs/…`). Omitted: the client's placeholders, as in CI.
    #[arg(long)]
    asset_pack: Option<PathBuf>,
    /// Also write each counter's mean per frame here, with the package and whether the runs
    /// agreed: the browser rows of the performance comment (`perf_comment::browser`).
    #[arg(long)]
    summary: Option<PathBuf>,
    /// The browser that renders: `chromium` (the pull request rows) or `firefox` (every night).
    #[arg(long, default_value = "chromium", value_parser = ["chromium", "firefox"])]
    browser: String,
    #[arg(long, default_value = ".cache/client-frame-bench/report.json")]
    out: PathBuf,
    /// Add three runs while an owned, cold Dockerized Make compilation runs.
    #[arg(long)]
    compile_load: bool,
    /// Historical client artifact, served with this checkout's current map server.
    #[arg(long)]
    client_package_directory: Option<PathBuf>,
    /// Time ordinary gameplay frames after restoring this ID from DIRECTORY/saves.
    #[arg(long, conflicts_with = "compile_load")]
    save_id: Option<String>,
    /// Seconds per timed scene in the saved-game benchmark.
    #[arg(long, requires = "save_id", default_value_t = 45, value_parser = clap::value_parser!(u32).range(10..=120))]
    scene_seconds: u32,
}

/// Six eight-frame holds: near, pan, far, far pan, near, return.
fn script(side: u64) -> Result<Vec<[f64; 3]>> {
    if side < 256 {
        return Err("benchmark map must be at least 256 tiles wide".into());
    }
    let c = (side / 2) as f64;
    Ok([
        [c, c, 1.0],
        [c + 32.0, c + 16.0, 1.0],
        [c + 32.0, c + 16.0, 0.25],
        [c - 32.0, c - 16.0, 0.25],
        [c - 32.0, c - 16.0, 1.0],
        [c, c, 1.0],
    ]
    .into_iter()
    .flat_map(|view| std::iter::repeat_n(view, 8))
    .collect())
}

#[derive(Serialize)]
struct Summary {
    means: Vec<f64>,
    spread_percent: Vec<f64>,
    max_frame_spread_percent: Vec<f64>,
}

fn summarize(runs: &[Vec<Vec<u64>>]) -> Result<Summary> {
    let frames = runs
        .first()
        .filter(|r| !r.is_empty())
        .ok_or("no frames")?
        .len();
    let width = runs[0][0].len();
    if width == 0
        || runs
            .iter()
            .any(|r| r.len() != frames || r.iter().any(|f| f.len() != width))
    {
        return Err("incomplete counter matrix".into());
    }
    let mut means = Vec::new();
    let mut spread_percent = Vec::new();
    let mut max_frame_spread_percent = Vec::new();
    for column in 0..width {
        let totals: Vec<f64> = runs
            .iter()
            .map(|run| {
                run.iter().map(|f| u128::from(f[column])).sum::<u128>() as f64 / frames as f64
            })
            .collect();
        let mean = totals.iter().sum::<f64>() / runs.len() as f64;
        let range = totals.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            - totals.iter().copied().fold(f64::INFINITY, f64::min);
        means.push(mean);
        spread_percent.push(if mean == 0.0 {
            0.0
        } else {
            range / mean * 100.0
        });
        let mut worst = 0.0_f64;
        for frame in 0..frames {
            let values: Vec<f64> = runs.iter().map(|r| r[frame][column] as f64).collect();
            let average = values.iter().sum::<f64>() / values.len() as f64;
            let range = values.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                - values.iter().copied().fold(f64::INFINITY, f64::min);
            if average > 0.0 {
                worst = worst.max(range / average * 100.0);
            }
        }
        max_frame_spread_percent.push(worst);
    }
    Ok(Summary {
        means,
        spread_percent,
        max_frame_spread_percent,
    })
}

#[derive(Deserialize, Serialize)]
struct Capture {
    counters: Vec<String>,
    frames: Vec<Vec<u64>>,
    wasm_sha256: String,
    bridge_sha256: String,
    chunks_sha256: String,
    video: Option<String>,
}

fn validate_captures(captures: &[Capture], frames: usize) -> Result<()> {
    let first = captures.first().ok_or("no captures")?;
    let labels = first.counters.len();
    let unique: std::collections::BTreeSet<_> = first.counters.iter().collect();
    if labels == 0 || unique.len() != labels || first.counters.iter().any(String::is_empty) {
        return Err("missing or duplicate counter labels".into());
    }
    if captures.iter().any(|c| {
        c.counters != first.counters
            || c.wasm_sha256 != first.wasm_sha256
            || c.bridge_sha256 != first.bridge_sha256
            || c.chunks_sha256 != first.chunks_sha256
            || c.frames.len() != frames
            || c.frames.iter().any(|f| f.len() != labels)
    }) {
        return Err("capture identity, labels or frame shape changed".into());
    }
    Ok(())
}

/// The hash of the one package in `directory`: a `<64 hex digits>.json` file.
fn only_package(directory: &std::path::Path) -> Result<String> {
    let mut found = fs::read_dir(directory)?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter_map(|name| name.strip_suffix(".json").map(str::to_owned))
        .filter(|stem| stem.len() == 64 && stem.bytes().all(|b| b.is_ascii_hexdigit()));
    match (found.next(), found.next()) {
        (Some(hash), None) => Ok(hash),
        (None, _) => Err(format!("no map package in {}", directory.display()).into()),
        (Some(_), Some(_)) => {
            Err(format!("{} holds several packages: name one", directory.display()).into())
        }
    }
}

/// Each counter's mean per frame and the script's length, for the performance comment and the
/// nightly run page (`GITHUB_STEP_SUMMARY`, when the job has one).
fn write_summary(
    path: &std::path::Path,
    browser: &str,
    package: &str,
    frames: usize,
    names: &[String],
    summary: &Summary,
    repeatable: bool,
) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let counters: serde_json::Map<String, serde_json::Value> = names
        .iter()
        .cloned()
        .zip(summary.means.iter().map(|mean| serde_json::json!(mean)))
        .collect();
    fs::write(
        path,
        serde_json::to_vec_pretty(&serde_json::json!({
            "browser": browser, "package": package, "frames": frames,
            "repeatable": repeatable, "counters": counters,
        }))?,
    )?;
    if let Some(page) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        let mut table = format!(
            "### Browser frames: {browser}\n\nMap `{}`, {frames}-frame camera script, the runs {}.\n\n| counter | per frame |\n|---|---:|\n",
            &package[..8.min(package.len())],
            if repeatable {
                "agree"
            } else {
                "differ by more than 1%"
            }
        );
        for (name, mean) in names.iter().zip(&summary.means) {
            table.push_str(&format!("| {name} | {mean:.3} |\n"));
        }
        use std::io::Write;
        fs::OpenOptions::new()
            .append(true)
            .open(page)?
            .write_all(table.as_bytes())?;
    }
    Ok(())
}

pub(crate) fn run(mut options: Options) -> Result<()> {
    let root = std::env::current_dir()?.canonicalize()?;
    let content_hash = match options.content_hash.clone() {
        Some(hash) => hash,
        None => only_package(&options.package_directory)?,
    };
    options.content_hash = Some(content_hash.clone());
    let client_package_directory = options
        .client_package_directory
        .as_deref()
        .unwrap_or(std::path::Path::new(".cache/client-frame-bench/pkg"))
        .canonicalize()?;
    if !client_package_directory.starts_with(&root) {
        return Err("client package must be inside this checkout".into());
    }
    let package: aoe_map::MapPackage = serde_json::from_slice(&fs::read(
        options
            .package_directory
            .join(format!("{content_hash}.json")),
    )?)?;
    package.validate()?;
    if package.content_hash_hex() != content_hash {
        return Err("package identity mismatch".into());
    }
    let side = package.estimate.tiles_per_side;
    fs::create_dir_all(options.out.parent().ok_or("output needs a directory")?)?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    drop(listener);
    let mut command = Command::new(root.join("target/release/aoe-server"));
    if options.save_id.is_some() {
        command
            .env("AOE_ARENA", "1")
            .env("AOE_SIM_HZ", "20")
            .env("AOE_MATCH_TOKEN", saved::LOCAL_ADMIN_TOKEN)
            .env("AOE_AI_RUNTIME", "rust");
    }
    let stdout = if options.save_id.is_some() {
        Stdio::from(fs::File::create(options.out.with_extension("server.log"))?)
    } else {
        Stdio::null()
    };
    if let Some(pack) = &options.asset_pack {
        command.env("AOE_ASSET_PACK", pack.canonicalize()?);
    }
    let mut server = Server(
        command
            .env("AOE_BIND", address.to_string())
            .env("AOE_SCENARIO", "smoke")
            .env(
                "AOE_MAP_PACKAGE_DIRECTORY",
                options.package_directory.canonicalize()?,
            )
            .stdin(Stdio::null())
            .stdout(stdout)
            .stderr(Stdio::inherit())
            .spawn()?,
    );
    let deadline = Instant::now() + Duration::from_secs(60);
    while !ready(address) {
        if let Some(status) = server.0.try_wait()? {
            return Err(format!("benchmark server exited: {status}").into());
        }
        if Instant::now() >= deadline {
            return Err("benchmark server readiness timed out".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let url = format!("http://{address}");
    if let Some(save_id) = &options.save_id {
        saved::run(
            &options,
            &root,
            &client_package_directory,
            &url,
            side,
            save_id,
        )?;
        return server.shutdown();
    }
    let script = script(side)?;
    let config = options.out.with_extension("input.json");
    fs::write(
        &config,
        serde_json::to_vec(&serde_json::json!({
            "url": format!("http://{address}"), "content_hash": content_hash,
        "script": script, "side": package.estimate.tiles_per_side, "client_package_directory": client_package_directory,
        "original_art": options.asset_pack.is_some(), "browser": options.browser,
        }))?,
    )?;
    let mut captures = Vec::<Capture>::new();
    let mut compile_load = None;
    for run in 0..if options.compile_load { 6 } else { 3 } {
        if run == 3 {
            compile_load = Some(load::CompileLoad::start(
                &options.out.with_extension("compile.log"),
            )?);
        }
        if let Some(load) = &mut compile_load {
            load.live()?;
        }
        let output = options.out.with_extension(format!("run-{run}.json"));
        run_browser(&root, "frame.mjs", &config, &output, run)?;
        if let Some(load) = &mut compile_load {
            load.live()?;
        }
        captures.push(serde_json::from_slice(&fs::read(output)?)?);
    }
    drop(compile_load);
    server.shutdown()?;
    validate_captures(&captures, script.len())?;
    let summary = summarize(
        &captures
            .iter()
            .map(|c| c.frames.clone())
            .collect::<Vec<_>>(),
    )?;
    let repeatable = summary
        .spread_percent
        .iter()
        .chain(&summary.max_frame_spread_percent)
        .all(|spread| *spread <= 1.0);
    let git = |args: &[&str]| -> Result<String> {
        let output = Command::new("git").args(args).output()?;
        if !output.status.success() {
            return Err("git identity failed".into());
        }
        Ok(String::from_utf8(output.stdout)?.trim().to_owned())
    };
    let report = serde_json::json!({ "revision": git(&["rev-parse", "HEAD"])?, "dirty": !git(&["status", "--porcelain"])?.is_empty(),
        "client_revision": git(&["-C", client_package_directory.to_str().ok_or("non-UTF8 client path")?, "rev-parse", "HEAD"])?,
        "client_source_diff_blake3": blake3::hash(&Command::new("git").args(["-C", client_package_directory.to_str().ok_or("non-UTF8 client path")?, "diff", "HEAD", "--binary"]).output()?.stdout).to_hex().to_string(),
        "asset_manifest_blake3": options.asset_pack.as_ref().map(|pack| fs::read(pack.join("manifest.json")).map(|bytes| blake3::hash(&bytes).to_hex().to_string())).transpose()?,
        "source_diff_blake3": blake3::hash(&Command::new("git").args(["diff", "HEAD", "--", "crates", "browser/bench", "make"]).output()?.stdout).to_hex().to_string(),
        "package": content_hash, "script": script, "viewport": [1280,720], "runs": captures,
        "summary": summary, "repeatable": repeatable, "idle_runs": 3, "compiling_runs": if options.compile_load {3} else {0},
        "idle": summarize(&captures[..3].iter().map(|c| c.frames.clone()).collect::<Vec<_>>())?,
        "compiling": if options.compile_load {Some(summarize(&captures[3..].iter().map(|c| c.frames.clone()).collect::<Vec<_>>())?)} else {None} });
    fs::write(&options.out, serde_json::to_vec_pretty(&report)?)?;
    if let Some(path) = &options.summary {
        write_summary(
            path,
            &options.browser,
            &content_hash,
            script.len(),
            &captures[0].counters,
            &summary,
            repeatable,
        )?;
    }
    for (index, name) in report["runs"][0]["counters"]
        .as_array()
        .ok_or("counter names missing")?
        .iter()
        .enumerate()
    {
        println!(
            "{name}: {} / frame; spread {}%",
            summary.means[index], summary.spread_percent[index]
        );
    }
    if !repeatable {
        return Err("counter spread exceeds 1%".into());
    }
    Ok(())
}

fn run_browser(
    root: &std::path::Path,
    driver: &str,
    config: &std::path::Path,
    output: &std::path::Path,
    run: usize,
) -> Result<()> {
    let name = format!("aoeworld-client-frame-{}-{run}", std::process::id());
    let _cleanup = BrowserContainer(name.clone());
    let modules = root.join("browser/node_modules").canonicalize()?;
    let mut args = vec![
        "run".to_owned(),
        "--rm".into(),
        "--init".into(),
        "--network".into(),
        "host".into(),
        "--ipc".into(),
        "host".into(),
        "--name".into(),
        name,
        "--user".into(),
        format!(
            "{}:{}",
            nix::unistd::Uid::current(),
            nix::unistd::Gid::current()
        ),
        "-e".into(),
        format!("HOME={}/.cache/browser-home", root.display()),
        "-v".into(),
        format!("{}:{}", root.display(), root.display()),
        "-v".into(),
        format!("{}:{}:ro", modules.display(), modules.display()),
        "-w".into(),
        root.join("browser").display().to_string(),
        "aoeworld/browser-tools:1.65.1".into(),
        // Headless Firefox has no WebGL2 in the container; the headed one under Xvfb does.
        "xvfb-run".into(),
        "-a".into(),
        "node".into(),
        format!("bench/{driver}"),
        root.join(config).display().to_string(),
        root.join(output).display().to_string(),
        if run == 0 {
            "record".into()
        } else {
            "no-record".into()
        },
    ];
    args.splice(1..1, crate::jobs::cap_args());
    crate::process::run(
        "docker",
        &args.iter().map(String::as_str).collect::<Vec<_>>(),
        Duration::from_secs(900),
    )?;
    Ok(())
}
