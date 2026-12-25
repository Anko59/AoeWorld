//! One small still picture per attached video, `data/stills/<id>.webp` of the
//! history, so the page shows what a video holds without loading it. Made once,
//! from the start of the file, with the pinned ffmpeg of `make ship-tools`.
use super::text;
use crate::site::{collect::Result, store::Row};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

/// Bytes read of each video: enough for its first seconds.
const START: &str = "0-3999999";
/// Videos fetched together.
const TOGETHER: usize = 6;
/// A run starts no new batch after this long; the next run goes on with the rest.
const TIME: Duration = Duration::from_secs(240);
/// A larger file is no still picture of this module.
pub(crate) const LARGEST: usize = 60_000;

/// Whether `bytes` are a WebP picture of a still's size.
pub(crate) fn is_still(bytes: &[u8]) -> bool {
    bytes.len() <= LARGEST && bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP")
}

/// The videos without a still picture, of the newest pull request first.
pub(crate) fn missing(rows: &[Row], have: &std::collections::BTreeSet<String>) -> Vec<String> {
    let media = rows
        .iter()
        .rev()
        .filter_map(|row| row.get("media")?.as_array());
    let mut ids: Vec<String> = Vec::new();
    for item in media.flatten() {
        let id = item.get("id").and_then(Value::as_str).unwrap_or("");
        let picture = item.get("picture").and_then(Value::as_bool) == Some(true);
        if !picture && text::is_id(id) && !have.contains(id) && !ids.iter().any(|i| i == id) {
            ids.push(id.to_owned());
        }
    }
    ids
}

/// Reads the start of a video from GitHub's attachment store; false when it did not answer with one.
/// The store lets a request hang now and then and answers the next one in seconds, so a try is short.
fn fetch(id: &str, to: &Path) -> bool {
    let output = Command::new("curl")
        .args(["-sSL", "--proto", "=https", "--proto-redir", "=https"])
        .args(["--max-time", "15", "--max-filesize", "400000000"])
        .args(["--retry", "1", "--retry-all-errors"])
        .args(["-r", START, "-w", "%{content_type}", "-o"])
        .arg(to)
        .arg(format!("{}{id}", text::STORE))
        .output();
    output.is_ok_and(|o| o.status.success() && o.stdout.starts_with(b"video/"))
}

/// Takes the most typical picture of the first seconds of every video in `work`.
fn draw(image: &str, work: &Path) -> Result<()> {
    const EACH: &str = "for f in *.video; do timeout 60 ffmpeg -nostdin -v error -y -i \"$f\" \
        -vf thumbnail=100,scale=480:-2 -frames:v 1 -c:v libwebp -quality 55 \
        \"${f%.video}.webp\" || true; done";
    crate::resources::policy::check().map_err(|e| e.to_string())?;
    let user = format!("{}:{}", nix::unistd::getuid(), nix::unistd::getgid());
    let output = Command::new("docker")
        .args(["run", "--rm", "--network", "none", "--user", &user])
        .args(crate::jobs::cap_args())
        .arg("--mount")
        .arg(format!("type=bind,source={},target=/work", work.display()))
        .args(["-w", "/work", image, "sh", "-c", EACH])
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// Makes the missing still pictures into `data`, and says how many are still
/// missing. A video that cannot be read now is tried again by the next run.
pub(crate) fn make(rows: &[Row], data: &Path) -> Result<()> {
    let wanted = missing(rows, &super::stored(data));
    if wanted.is_empty() {
        return Ok(());
    }
    let start = Instant::now();
    let variable = |name: &str| {
        std::env::var(name).map_err(|_| format!("{name} is unset: run `make site-collect`"))
    };
    let image = variable("SHIP_TOOLS_IMAGE")?;
    let built = Command::new(variable("MAKE")?)
        .args(["--no-print-directory", "ship-tools"])
        .status()
        .map_err(|e| e.to_string())?;
    if !built.success() {
        return Err("building the ship-tools image failed".into());
    }
    let stills: PathBuf = data.join("data/stills");
    fs::create_dir_all(&stills).map_err(|e| e.to_string())?;
    let mut made = 0;
    for batch in wanted.chunks(TOGETHER) {
        if start.elapsed() > TIME {
            break;
        }
        let work = tempfile::tempdir().map_err(|e| e.to_string())?;
        std::thread::scope(|scope| {
            for id in batch {
                let to = work.path().join(format!("{id}.video"));
                scope.spawn(move || {
                    if !fetch(id, &to) {
                        let _ = fs::remove_file(&to);
                    }
                });
            }
        });
        draw(&image, work.path())?;
        for id in batch {
            let name = format!("{id}.webp");
            let bytes = fs::read(work.path().join(&name)).unwrap_or_default();
            if is_still(&bytes) {
                fs::write(stills.join(&name), bytes).map_err(|e| e.to_string())?;
                made += 1;
            }
        }
    }
    println!(
        "site collect: stills: {made} made, {} still missing",
        wanted.len() - made
    );
    Ok(())
}
