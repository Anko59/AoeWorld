//! Disposable browser stack, with an isolated port and cleanup on every return path.
use crate::process;
pub(crate) mod client_frame;
mod command;
mod country;
mod filter;
pub(crate) mod landscape;
mod matrix;
mod output;
mod repeat;
mod servers;
mod source;
pub(crate) mod stale;
mod visual;
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

struct Server(Child);

impl Server {
    fn shutdown(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let pid = nix::unistd::Pid::from_raw(i32::try_from(self.0.id())?);
        nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGTERM)?;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(status) = self.0.try_wait()? {
                return if status.success() {
                    Ok(())
                } else {
                    Err(format!("test server did not exit gracefully: {status}").into())
                };
            }
            if Instant::now() >= deadline {
                return Err("test server did not shut down within 5s".into());
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct BrowserContainer(String);

impl Drop for BrowserContainer {
    fn drop(&mut self) {
        let _ = Command::new("docker")
            .args(["rm", "-f", &self.0])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

fn ready(address: SocketAddr) -> bool {
    let Ok(mut stream) = TcpStream::connect_timeout(&address, Duration::from_millis(100)) else {
        return false;
    };
    if stream
        .write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .is_err()
    {
        return false;
    }
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    let mut prefix = [0u8; 12];
    stream.read_exact(&mut prefix).is_ok() && &prefix == b"HTTP/1.1 200"
}

/// `source-country-probe` arguments: one verified external country package.
#[derive(clap::Args, Debug)]
pub struct CountryProbeArgs {
    #[arg(long)]
    package_directory: std::path::PathBuf,
    #[arg(long)]
    content_hash: String,
    #[arg(long)]
    browser: bool,
}

pub fn country_probe(args: &CountryProbeArgs) -> Result<(), Box<dyn std::error::Error>> {
    let (directory, hash) = (&args.package_directory, args.content_hash.as_str());
    if args.browser {
        country::run(directory, hash)
    } else {
        println!(
            "{}",
            serde_json::to_string_pretty(&aoe_server::run_source_country_probe(directory, hash)?)?
        );
        Ok(())
    }
}

pub fn run_source() -> Result<(), Box<dyn std::error::Error>> {
    source::run()
}

pub fn run_repeat() -> Result<(), Box<dyn std::error::Error>> {
    repeat::run()
}

pub fn run_matrix() -> Result<(), Box<dyn std::error::Error>> {
    matrix::run()
}

pub fn run_visuals() -> Result<(), Box<dyn std::error::Error>> {
    visual::run()
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let specs = filter::parse_specs(&std::env::var("AOE_E2E_SPECS").unwrap_or_default());
    filter::refuse_in_ci(
        &specs,
        std::env::var("GITHUB_ACTIONS").ok().as_deref(),
        std::env::var("CI").ok().as_deref(),
    )?;
    if specs.is_empty() {
        return run_specs(&[], None);
    }
    let root = std::env::current_dir()?.canonicalize()?;
    let selected = filter::resolve(&filter::candidates(&root.join("browser"))?, &specs)?;
    // The JSON reporter creates its file exclusively, so a stale report goes first.
    let _ = std::fs::remove_file(filter::FILTERED_REPORT);
    run_specs(
        &selected,
        Some(std::path::Path::new(filter::FILTERED_REPORT)),
    )?;
    if let Some(report) = filter::expected_report(&selected) {
        filter::check_report(&root, report)?;
    }
    Ok(())
}

fn run_specs(
    specs: &[String],
    report: Option<&std::path::Path>,
) -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::current_dir()?.canonicalize()?;
    // The browser specs write their evidence here; the harness makes the directory first.
    std::fs::create_dir_all("reports/e2e")?;
    let run_deadline = Duration::from_secs(900);
    let binary = root.join(SERVER_BINARY);
    if !binary.is_file() {
        return Err(format!("test server binary missing: {}", binary.display()).into());
    }
    let existing_maps =
        match std::env::var_os("AOE_MAP_PACKAGE_DIRECTORY").filter(|value| !value.is_empty()) {
            Some(path) => std::path::PathBuf::from(path).canonicalize()?,
            None => root.join(aoe_server::Config::DEFAULT_MAP_PACKAGE_DIRECTORY),
        };
    let start = Instant::now();
    let mut game = servers::Game::start(&root, &binary, &existing_maps)?;
    println!("browser map and server ready in {:.2?}", start.elapsed());
    let name = command::container_name(std::process::id(), game.address.port());
    let _cleanup = BrowserContainer(name.clone());
    let args = command::docker_args(&command::Run {
        root: &root,
        base_url: format!("http://{}", game.address),
        container: name,
        landscape_hash: &game.fixture.hash,
        nightly: std::env::var("GITHUB_EVENT_NAME").as_deref() == Ok("schedule"),
        specs,
    })?;
    let cancellation = process::Cancellation::default();
    let browser_result = thread::scope(|scope| -> Result<(), Box<dyn std::error::Error>> {
        let worker_cancellation = cancellation.clone();
        let (sender, receiver) = mpsc::channel();
        scope.spawn(move || {
            let run = || -> Result<(), String> {
                let mut command = Command::new("docker");
                command.args(&args);
                let captured = if let Some(report) = report {
                    let mut retained = output::JsonOutput::create(report, "Playwright")
                        .map_err(|e| e.to_string())?;
                    process::capture_command_retaining_stdout(
                        command,
                        run_deadline,
                        &worker_cancellation,
                        &mut retained,
                    )
                } else {
                    process::capture_command_retaining_stdout(
                        command,
                        run_deadline,
                        &worker_cancellation,
                        &mut std::io::stdout(),
                    )
                };
                match captured.exit {
                    process::CaptureExit::Success => Ok(()),
                    other => Err(format!(
                        "Playwright failed: {other:?}\n{}",
                        stderr_tail(&captured.stderr)
                    )),
                }
            };
            let _ = sender.send(run());
        });
        loop {
            match receiver.recv_timeout(Duration::from_millis(50)) {
                Ok(result) => return result.map_err(Into::into),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("browser test worker disconnected".into());
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if let Err(error) = game.check_alive() {
                        cancellation.cancel();
                        return Err(error);
                    }
                }
            }
        }
    });
    // Always stop the server; focused failure reports remain available to the driver.

    game.server.shutdown()?;
    browser_result.map_err(|error| stale::annotate(error, &existing_maps))?;
    if !specs.is_empty() {
        return Ok(());
    }
    let report = release_report(&game.fixture.hash)?;
    std::fs::write("reports/e2e/pass.json", serde_json::to_vec_pretty(&report)?)?;
    Ok(())
}

/// The evidence one passing run records: what was run and against which fixture.
fn release_report(fixture_hash: &str) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let revision = Command::new("git").args(["rev-parse", "HEAD"]).output()?;
    if !revision.status.success() {
        return Err("cannot identify E2E source revision".into());
    }
    let asset_pack = std::env::var("AOE_ASSET_PACK")
        .ok()
        .filter(|value| !value.is_empty());
    Ok(serde_json::json!({
        "version": 1,
        "revision": String::from_utf8(revision.stdout)?.trim(),
        "server_binary": SERVER_BINARY,
        "asset_source": if asset_pack.is_some() { "local AoE II pack" } else { "generated CI fixtures" },
        "asset_pack": asset_pack.unwrap_or_default(),
        "landscape_fixture": {
            "kind": "synthetic-prepared-flat-temperate",
            "content_hash": fixture_hash,
            "schema_version": aoe_map::MAP_SCHEMA_VERSION,
            "generation_recipe_version": aoe_map::GENERATION_RECIPE_VERSION,
            "real_source_qualification": false
        },
        "result": "PASS"
    }))
}

fn stderr_tail(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let lines: Vec<_> = text.lines().rev().take(40).collect();
    lines.into_iter().rev().collect::<Vec<_>>().join("\n")
}

const SERVER_BINARY: &str = "target/debug/aoe-server";

#[cfg(test)]
mod tests;
