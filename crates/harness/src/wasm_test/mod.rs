//! Execute wasm-bindgen-test in pinned Chromium through a disposable WebDriver.
use std::{
    error::Error,
    fs,
    net::{SocketAddr, TcpStream},
    path::Path,
    process::Command,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

mod retry;
mod suites;
pub(crate) use suites::{packages, run_selected};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Driver {
    name: String,
}

impl Drop for Driver {
    fn drop(&mut self) {
        let _ = Command::new("docker")
            .args(["rm", "-f", &self.name])
            .output();
    }
}

fn docker(args: &[&str]) -> Result<String> {
    let output = crate::resources::docker_command(args)?.output()?;
    if !output.status.success() {
        return Err(format!(
            "docker {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

/// Reserve both listeners together before starting the driver or the runner.
fn browser_addresses() -> Result<(u16, String)> {
    let listeners = crate::browser_ports::configured(2)?;
    Ok((
        listeners[0].local_addr()?.port(),
        listeners[1].local_addr()?.to_string(),
    ))
}

fn start_driver(port: u16) -> Result<Driver> {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let name = format!("aoeworld-wasm-{}-{nonce}", std::process::id());
    let user = format!(
        "{}:{}",
        nix::unistd::Uid::current(),
        nix::unistd::Gid::current()
    );
    let port_arg = format!("--port={port}");
    let label = format!(
        "{}={}",
        crate::process::suspend::LABEL,
        crate::process::suspend::Watch::start(&crate::process::suspend::read)
            .gap_seconds()
            .map_or_else(String::new, |gap| gap.to_string())
    );
    let cap = crate::jobs::cap_args();
    let mut args = vec!["run"];
    args.extend(cap.iter().map(String::as_str));
    args.extend([
        "--rm",
        "-d",
        "--init",
        "--network",
        "host",
        "--user",
        &user,
        "--name",
        &name,
        "--label",
        &label,
        "-e",
        "HOME=/tmp",
        "--tmpfs",
        "/tmp:rw,nosuid,size=256m",
        "aoeworld/browser-tools:1.65.1",
        "chromedriver",
        &port_arg,
        "--allowed-ips=127.0.0.1",
    ]);
    docker(&args)?;
    let driver = Driver { name };
    let address: SocketAddr = format!("127.0.0.1:{port}").parse()?;
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if TcpStream::connect_timeout(&address, Duration::from_millis(200)).is_ok() {
            return Ok(driver);
        }
        thread::sleep(Duration::from_millis(100));
    }
    let logs = docker(&["logs", "--tail", "50", &driver.name]).unwrap_or_default();
    Err(format!("ChromeDriver did not become ready: {logs}").into())
}

/// Bound for one `cargo test` invocation, build included.
const CARGO_DEADLINE: Duration = Duration::from_secs(600);
/// Whole-suite bound inside the browser, against a hang only. Of the 542 rendering tests a slow CI
/// runner had started 495 after 300 s, and the job failed without a failing test.
const SUITE_TIMEOUT_SECONDS: &str = "480";

fn runner_environment<'a>(
    remote: &'a str,
    capabilities: &'a str,
    address: &'a str,
) -> [(&'static str, &'a str); 6] {
    [
        ("WASM_BINDGEN_USE_BROWSER", "1"),
        ("WASM_BINDGEN_TEST_ADDRESS", address),
        ("CHROMEDRIVER_REMOTE", remote),
        (
            "CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER",
            "wasm-bindgen-test-runner",
        ),
        ("WASM_BINDGEN_TEST_WEBDRIVER_JSON", capabilities),
        ("WASM_BINDGEN_TEST_TIMEOUT", SUITE_TIMEOUT_SECONDS),
    ]
}

fn with_driver(root: &Path, run: impl FnOnce(&[(&str, &str)]) -> Result<()>) -> Result<()> {
    let (port, address) = browser_addresses()?;
    let _driver = start_driver(port)?;
    let remote = format!("http://127.0.0.1:{port}/");
    let capabilities = root.join("browser/webdriver.json");
    let capabilities = capabilities
        .to_str()
        .ok_or("non-UTF-8 WebDriver configuration path")?;
    run(&runner_environment(&remote, capabilities, &address))
}

pub fn run() -> Result<()> {
    let root = std::env::current_dir()?.canonicalize()?;
    let policy = crate::gates::flaky::Policy::load(&root)?;
    let mut journal =
        crate::gates::flaky::Journal::create(Path::new("reports/wasm/quarantine.jsonl"))?;
    let package = std::env::var("AOE_WASM_GROUP").unwrap_or_else(|_| "all".into());
    let suites = suites::group(&package)?;
    let name = if package == "all" {
        "browser"
    } else {
        &package
    };
    let path = format!("reports/wasm/{name}.json");
    let _ = fs::remove_file(&path);
    with_driver(&root, |env| {
        let mut retries = std::collections::BTreeMap::new();
        let mut run = || retry::run_suites(&suites, env, &policy, &mut journal, &mut retries);
        if let Err(failure) = run() {
            let Some(names) = failure.context_failures else {
                return Err(failure.error);
            };
            eprintln!(
                "test-wasm: retrying once: runner WebGL context errors in: {} (#391)",
                names.join(", ")
            );
            run().map_err(|failure| failure.error)?;
        }
        Ok(())
    })?;
    let report = serde_json::json!({
        "version": 1,
        "revision": git("rev-parse", "HEAD")?,
        "dirty": !git("status", "--porcelain")?.is_empty(),
        "target": "wasm32-unknown-unknown",
        "runner": "wasm-bindgen-test-runner in pinned Chromium",
        "result": "PASS",
        "package": package,
    });
    fs::create_dir_all("reports/wasm")?;
    fs::write(path, serde_json::to_vec_pretty(&report)?)?;
    Ok(())
}

fn git(first: &str, second: &str) -> Result<String> {
    let output = Command::new("git").args([first, second]).output()?;
    if !output.status.success() {
        return Err("cannot read Git revision for WASM test report".into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

#[cfg(test)]
mod tests;
