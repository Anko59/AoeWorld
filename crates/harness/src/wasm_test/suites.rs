//! The wasm-bindgen-test suites: one table for `make test-wasm` and `make test-wasm-focused`.
use super::{CARGO_DEADLINE, Result, with_driver};
use crate::process::{Cancellation, capture_in};

/// One `cargo test` invocation under the wasm runner.
#[derive(PartialEq, Eq, Debug)]
pub(crate) struct Suite {
    pub(crate) package: &'static str,
    /// `--lib` or `--test <name>`.
    pub(crate) target: &'static [&'static str],
}

pub(crate) const SUITES: [Suite; 3] = [
    Suite {
        package: "aoe-client",
        target: &["--test", "browser"],
    },
    Suite {
        package: "aoe-client",
        target: &["--lib"],
    },
    Suite {
        package: "aoe-rendering",
        target: &["--lib"],
    },
];

pub(super) fn group(package: &str) -> Result<Vec<Suite>> {
    let selected: Vec<_> = SUITES
        .into_iter()
        .filter(|s| package == "all" || package == s.package)
        .collect();
    if selected.is_empty() {
        return Err(format!("unknown WASM group {package}").into());
    }
    Ok(selected)
}

impl Suite {
    pub(crate) fn cargo_arguments(&self) -> Vec<String> {
        ["test", "--locked", "--release", "-p", self.package]
            .into_iter()
            .chain(["--target", "wasm32-unknown-unknown"])
            .chain(self.target.iter().copied())
            .map(str::to_owned)
            .collect()
    }
}

/// Packages whose tests run under the wasm runner.
pub(crate) fn packages() -> Vec<&'static str> {
    let mut packages: Vec<_> = SUITES.iter().map(|suite| suite.package).collect();
    packages.dedup();
    packages
}

pub(super) fn focused_arguments(package: &str, filter: &str) -> Result<Vec<String>> {
    if filter.trim().is_empty() {
        return Err("AOE_WASM_TEST_FILTER must name a test or module".into());
    }
    let suite = SUITES
        .iter()
        .find(|suite| suite.package == package && suite.target == ["--lib"])
        .ok_or("AOE_WASM_TEST_PACKAGE must be aoe-client or aoe-rendering")?;
    let mut arguments = suite.cargo_arguments();
    arguments.extend(["--".into(), filter.into()]);
    Ok(arguments)
}

/// Developer-selected tests use the same driver, capabilities and deadline.
/// They do not write the full-suite PASS report.
pub(crate) fn run_selected() -> Result<()> {
    let package = std::env::var("AOE_WASM_TEST_PACKAGE")?;
    let filter = std::env::var("AOE_WASM_TEST_FILTER")?;
    let arguments = focused_arguments(&package, &filter)?;
    let root = std::env::current_dir()?.canonicalize()?;
    let arguments = arguments.iter().map(String::as_str).collect::<Vec<_>>();
    with_driver(&root, |env| {
        let captured = capture_in(
            &root,
            "cargo",
            &arguments,
            env,
            CARGO_DEADLINE,
            &Cancellation::default(),
        );
        let output = format!(
            "{}{}",
            String::from_utf8_lossy(&captured.stdout),
            String::from_utf8_lossy(&captured.stderr)
        );
        print!("{output}");
        crate::process::report_captured("cargo", captured, CARGO_DEADLINE)?;
        if selected_nothing(&output) {
            return Err(format!(
            "make test-wasm-focused: AOE_WASM_TEST_FILTER={filter} selected no test of {package}; name a test or module path (for example `playground::game::map`)"
        )
        .into());
        }
        Ok(())
    })
}

/// Whether a wasm-bindgen-test run selected no test: it says `no tests to run!`, or every
/// `running N tests` line has N = 0.
pub(super) fn selected_nothing(output: &str) -> bool {
    let counts: Vec<&str> = output
        .lines()
        .filter_map(|l| l.trim().strip_prefix("running "))
        .filter_map(|r| r.split_whitespace().next())
        .collect();
    output.contains("no tests to run!") || (!counts.is_empty() && counts.iter().all(|n| *n == "0"))
}
