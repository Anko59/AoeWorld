//! Decision cost (#2359). Only the reference game writes inputs. Each score
//! starts a fresh process with one fixed stream and a fresh candidate.
#[cfg(test)]
mod tests;

use super::{BoxError, Config, HeadlessMatch, HeadlessPlan, Options, registry};
use crate::perf_scale::callgrind::parse;
use gungraun::client_requests::callgrind;
use std::{fs, path::Path, process::Command};

const DECISIONS: usize = 200;
const STATES: [(&str, u32, Option<u32>); 3] = [
    ("opening", 128, None),
    ("developed", 256, Some(25)),
    ("large", 512, Some(100)),
];

async fn save(
    packages: &Path,
    path: &Path,
    side: u32,
    late_game_percent: Option<u32>,
    decisions: usize,
) -> Result<(), BoxError> {
    fs::create_dir_all(packages)?;
    let plan = HeadlessPlan {
        package_directory: packages.to_owned(),
        map_hash: HeadlessMatch::store_square_package(packages, side, 3)?,
        seats: 2,
        seed: 3,
        late_game_percent,
        record_orders: false,
        human: false,
    };
    let (bytes, peak) = HeadlessMatch::capture_probe(&plan, decisions, 3000).await?;
    eprintln!("{}: peak {peak} units in one observation", path.display());
    let mut file =
        tempfile::NamedTempFile::new_in(path.parent().ok_or("missing probe directory")?)?;
    std::io::Write::write_all(&mut file, &bytes)?;
    file.persist(path)?;
    Ok(())
}

pub(super) fn run(options: &Options, name: &str) -> Result<(), BoxError> {
    let config = Config {
        strategy: registry::resolve(name)?,
        ..Config::default()
    };
    if let Some(path) = &options.replay_probe {
        return replay(path, config, DECISIONS);
    }
    fs::create_dir_all(&options.probe_dir)?;
    rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build_global()?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let dir = tempfile::tempdir_in(&options.probe_dir)?;
    for (state, side, scale) in STATES {
        let path = options.probe_dir.join(format!("{state}.bin"));
        if options.save_probes || !path.try_exists()? {
            eprintln!("saving {state} probe");
            runtime.block_on(save(&options.packages, &path, side, scale, DECISIONS))?;
        }
        let profile = dir.path().join(state);
        let mut cmd = callgrind(&profile)?;
        cmd.args(["ai-games", "--cost", name, "--replay-probe"])
            .arg(&path);
        let total = measure(cmd, &profile)?;
        fs::rename(
            &profile,
            options.probe_dir.join(format!("{state}.callgrind")),
        )?;
        println!(
            "{}",
            serde_json::json!({
                "candidate": name, "state": state, "probe": blake3::hash(&fs::read(path)?).to_hex().as_str(),
                "decisions":DECISIONS,"instructions":total,"instructions_per_decision":total as f64 / DECISIONS as f64
            })
        );
    }
    Ok(())
}

fn callgrind(profile: &Path) -> Result<Command, BoxError> {
    let mut cmd = Command::new("valgrind");
    cmd.args([
        "--tool=callgrind",
        "--instr-atstart=no",
        "--collect-atstart=no",
    ])
    .arg(format!("--callgrind-out-file={}", profile.display()))
    .arg(std::env::current_exe()?);
    Ok(cmd)
}

fn measure(mut cmd: Command, profile: &Path) -> Result<u64, BoxError> {
    let status = cmd.status()?;
    if !status.success() {
        return Err(format!("decision probe child failed: {status}").into());
    }
    let data = parse(&fs::read_to_string(profile)?)?;
    let index = data
        .events
        .iter()
        .position(|event| event == "Ir")
        .ok_or("missing Ir")?;
    data.totals
        .get(index)
        .copied()
        .filter(|n| *n > 0)
        .ok_or_else(|| "no counted instructions".into())
}

fn replay(path: &Path, config: Config, expected: usize) -> Result<(), BoxError> {
    let bytes = fs::read(path)?;
    callgrind::start_instrumentation();
    let count = HeadlessMatch::replay_probe(&bytes, config, callgrind::toggle_collect);
    callgrind::stop_instrumentation();
    if count? != expected {
        return Err("wrong number of decisions".into());
    }
    Ok(())
}
