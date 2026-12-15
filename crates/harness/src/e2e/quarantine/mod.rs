//! Rust-owned selective retries; Playwright itself keeps retries disabled.
use crate::{
    gates::flaky,
    process::{self, Cancellation, CaptureExit},
};
use serde_json::Value;
use std::{error::Error, fs, path::Path, process::Command, time::Duration};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
mod diagnostics;
mod evidence;
mod identity;
mod record;
use identity::Identity;

/// Playwright's output directory, relative to `browser/` (`outputDir` in its config).
const RESULTS: &str = "../.cache/playwright-results";

/// Most failed tests (timeouts included) of one run that still earn the unlisted one retry.
const MAX_FLAKY_FAILURES: usize = 3;

pub(super) const REPORTER: &str = "--reporter=./quarantine-reporter.ts,json";

#[derive(Debug, PartialEq)]
struct Case {
    key: String,
    identity: Identity,
    status: String,
    passed: bool,
    actual: String,
    /// First line of the attempt's error; empty when it passed.
    error: String,
}

fn escape(text: &str) -> String {
    let mut escaped = String::new();
    for c in text.chars() {
        if "\\^$.*+?()[]{}|".contains(c) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

impl Case {
    fn selector(&self) -> [String; 3] {
        [
            format!(
                "/^{}$/:{}:{}",
                escape(&self.identity.file),
                self.identity.line,
                self.identity.column
            ),
            format!("--project={}", self.identity.project),
            format!("--grep=/{}$/", escape(&self.identity.titles.join(" "))),
        ]
    }

    fn name(&self) -> String {
        format!(
            "{} [{}] {}",
            self.key,
            self.identity.project,
            self.identity.titles.join(" ")
        )
    }
}

fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Playwright report missing {key}").into())
}

fn cases(value: &Value) -> Result<Vec<Case>> {
    let mut evidence = evidence::Evidence::new(value)?;
    if !value
        .get("errors")
        .and_then(Value::as_array)
        .is_some_and(Vec::is_empty)
    {
        return Err("Playwright report has missing/global errors".into());
    }
    value
        .get("suites")
        .and_then(Value::as_array)
        .ok_or("missing Playwright suites")?;
    let root = Path::new(string(
        value.get("config").ok_or("missing Playwright config")?,
        "rootDir",
    )?);
    if !root.is_absolute()
        || root
            .components()
            .any(|part| part == std::path::Component::ParentDir)
    {
        return Err("invalid Playwright rootDir".into());
    }
    let mut cases = Vec::new();
    collect(value, &[], root, &mut cases, &mut evidence)?;
    evidence.finish()?;
    let stats = value
        .get("stats")
        .ok_or("Playwright report missing stats")?;
    for (field, status) in [
        ("expected", "expected"),
        ("unexpected", "unexpected"),
        ("flaky", "flaky"),
        ("skipped", "skipped"),
    ] {
        if stats.get(field).and_then(Value::as_u64)
            != Some(cases.iter().filter(|case| case.status == status).count() as u64)
        {
            return Err(format!("incomplete Playwright report: {field}").into());
        }
    }
    Ok(cases)
}

fn collect(
    suite: &Value,
    parents: &[String],
    root: &Path,
    cases: &mut Vec<Case>,
    evidence: &mut evidence::Evidence<'_>,
) -> Result<()> {
    if let Some(specs) = suite.get("specs").and_then(Value::as_array) {
        for spec in specs {
            let file = string(spec, "file")?;
            let key = file
                .strip_suffix(".spec.ts")
                .ok_or("invalid Playwright spec file")?;
            if file.starts_with('/') || file.split('/').any(|part| part == "..") {
                return Err("invalid Playwright spec path".into());
            }
            let mut titles = parents.to_vec();
            titles.push(string(spec, "title")?.to_owned());
            for test in spec
                .get("tests")
                .and_then(Value::as_array)
                .ok_or("missing Playwright tests")?
            {
                let status = string(test, "status")?;
                if !matches!(status, "expected" | "unexpected" | "skipped") {
                    return Err("unexpected Playwright retry/status".into());
                }
                let results = test
                    .get("results")
                    .and_then(Value::as_array)
                    .ok_or("missing test results")?;
                let [result] = results.as_slice() else {
                    return Err("test must have exactly one attempt".into());
                };
                let actual = string(result, "status")?;
                let expected = string(test, "expectedStatus")?;
                if !matches!(actual, "passed" | "failed" | "timedOut" | "skipped")
                    || (status == "unexpected"
                        && (expected != "passed" || !matches!(actual, "failed" | "timedOut")))
                    || (status == "expected" && actual != expected)
                    || (status == "skipped" && (actual != "skipped" || expected != "skipped"))
                {
                    return Err("inconsistent Playwright test result".into());
                }
                evidence.case(test, status == "unexpected", actual == "timedOut")?;
                cases.push(Case {
                    key: key.to_owned(),
                    identity: Identity::parse(spec, test, &titles, root)?,
                    status: status.to_owned(),
                    passed: actual == "passed",
                    actual: actual.to_owned(),
                    error: result
                        .get("error")
                        .filter(|error| !error.is_null())
                        .or_else(|| result.get("errors")?.as_array()?.first())
                        .map(diagnostics::first_error)
                        .unwrap_or_default(),
                });
            }
        }
    }
    for child in suite
        .get("suites")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
    {
        let mut titles = parents.to_vec();
        let title = string(child, "title")?;
        // The outer file suite is not part of the spec's title path.
        if !title.ends_with(".spec.ts") && !title.is_empty() {
            titles.push(title.to_owned());
        }
        collect(child, &titles, root, cases, evidence)?;
    }
    Ok(())
}

fn failures(value: &Value) -> Result<Vec<Case>> {
    Ok(cases(value)?
        .into_iter()
        .filter(|case| case.status == "unexpected")
        .collect())
}

fn check_exit(success: bool, value: &Value) -> Result<()> {
    if success != (value["config"]["metadata"]["aoeQuarantine"]["status"] == "passed") {
        return Err("Playwright exit disagrees with full-run status".into());
    }
    Ok(())
}

fn retry_args(original: &[String], case: &Case, output: &str) -> Result<Vec<String>> {
    let separator = original
        .iter()
        .position(|arg| arg == REPORTER)
        .ok_or("missing JSON reporter")?;
    let mut args = original[..=separator].to_vec();
    // A Playwright run empties its output directory first: the rerun writes its own, inside
    // the run's, so the traces of the failed first attempt survive for the flaky record.
    args.push(format!("--output={output}"));
    // Initial spec filters and sharding apply once; select exactly this failed case.
    args.extend(case.selector());
    Ok(args)
}

fn attempt(
    args: &[String],
    report: &Path,
    deadline: Duration,
    cancellation: &Cancellation,
) -> Result<(bool, Value)> {
    let _ = fs::remove_file(report);
    let mut output = crate::ship::JsonOutput::create(report, "Playwright")?;
    let mut command = Command::new("docker");
    command.args(args);
    let captured =
        process::capture_command_retaining_stdout(command, deadline, cancellation, &mut output);
    let success = match captured.exit {
        CaptureExit::Success => true,
        CaptureExit::Failed(Some(1)) => false,
        _ => {
            process::report_captured("docker", captured, deadline)?;
            return Err("Playwright unavailable".into());
        }
    };
    if !success {
        let _ = process::report_captured("docker", captured, deadline);
    }
    drop(output);
    let value = serde_json::from_slice(&fs::read(report)?)?;
    Ok((success, value))
}

pub(super) fn run(
    args: &[String],
    report: &Path,
    journal: &Path,
    deadline: Duration,
    cancellation: &Cancellation,
    enable_quarantine: bool,
) -> Result<()> {
    let policy = enable_quarantine
        .then(|| flaky::Policy::load(Path::new(".")))
        .transpose()?;
    let mut journal = flaky::Journal::create(journal)?;
    let mut flakes = record::Log::new(report.with_extension("flaky.jsonl"))?;
    let result = resolve(
        policy.as_ref(),
        &mut journal,
        &mut flakes,
        args,
        report,
        |args, report| attempt(args, report, deadline, cancellation),
    );
    // Flakes are reported whether or not another case failed the run.
    flakes.publish();
    result
}

fn resolve(
    policy: Option<&flaky::Policy>,
    journal: &mut flaky::Journal,
    flakes: &mut record::Log,
    args: &[String],
    report: &Path,
    mut run_attempt: impl FnMut(&[String], &Path) -> Result<(bool, Value)>,
) -> Result<()> {
    // With no listed exceptions, the fourth failure already rules out a pass.
    // Leave discovery, individual retries and the duel's evidence run untouched.
    let mut initial = args.to_vec();
    if policy.is_some_and(|p| !p.has_gate("test-e2e")) {
        initial.push(format!("--max-failures={}", MAX_FLAKY_FAILURES + 1));
    }
    let (success, value) = run_attempt(&initial, report)?;
    let failed = diagnostics::checked(&value, failures(&value))?;
    diagnostics::checked(&value, check_exit(success, &value))?;
    if success {
        if !failed.is_empty() {
            return Err(diagnostics::failure(
                &value,
                "successful Playwright exit with failed tests",
                None,
            ));
        }
        println!("test-e2e: Playwright passed; report: {}", report.display());
        return Ok(());
    }
    if failed.is_empty() {
        return Err(diagnostics::failure(
            &value,
            "no complete named failures",
            None,
        ));
    }
    // The duel's browser_exit recognizes this completed assertion-failure line.
    // Keep runner/cancellation errors distinct from ordinary red evidence.
    if policy.is_none() {
        return Err(format!(
            "focused Playwright check unavailable: Failed(Some(1))\n{}",
            diagnostics::failure(&value, "completed test failures", None)
        )
        .into());
    }
    let mut unresolved: Vec<_> = failed.iter().map(|case| case.identity.clone()).collect();
    // A few failures are flakes; more are a broken change, which no retry will fix and
    // which would cost one browser start per failed test.
    let isolated = failed.len() <= MAX_FLAKY_FAILURES;
    for (index, case) in failed.iter().enumerate() {
        if case.actual == "timedOut" {
            continue;
        }
        let mut attempt_number = 1_u8;
        let mut rerun = || {
            attempt_number += 1;
            let report =
                report.with_extension(format!("retry-{}-{attempt_number}.json", index + 1));
            let output = format!("{RESULTS}/retry-{}-{attempt_number}", index + 1);
            let (success, value) = run_attempt(&retry_args(args, case, &output)?, &report)?;
            let selected = diagnostics::checked(&value, cases(&value))?;
            diagnostics::checked(&value, check_exit(success, &value))?;
            let [selected] = selected.as_slice() else {
                return Err("Playwright rerun did not select exactly one case".into());
            };
            if selected.identity != case.identity {
                return Err("Playwright rerun selected a different case".into());
            }
            match (success, selected.status.as_str()) {
                (true, "expected") if selected.passed => Ok(true),
                (false, "unexpected") if selected.actual == "failed" => Ok(false),
                _ => Err(diagnostics::failure(
                    &value,
                    "rerun did not complete a recoverable assertion",
                    None,
                )),
            }
        };
        // A quarantined case keeps its two reruns. Every other case gets exactly one: a failure
        // that does not repeat is recorded as flaky instead of failing the pull request, and
        // one that repeats fails the run.
        let entry = policy.and_then(|policy| policy.find("test-e2e", &case.key));
        let recovered = match entry {
            Some(_) => flaky::retry(entry, &case.name(), journal, &mut 0, &mut rerun),
            None if isolated => rerun(),
            None => Ok(false),
        }
        .map_err(|error| -> Box<dyn Error> {
            format!(
                "{error}\n{}",
                diagnostics::failure(&value, "initial run unresolved tests", Some(&unresolved))
            )
            .into()
        })?;
        if recovered {
            flakes.record(
                case,
                attempt_number,
                entry.map(|entry| entry.issue.as_str()),
            )?;
            unresolved.retain(|identity| identity != &case.identity);
        }
    }
    if !unresolved.is_empty() {
        return Err(diagnostics::failure(
            &value,
            "unresolved tests",
            Some(&unresolved),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "tests/diagnostics.rs"]
mod diagnostics_tests;

#[cfg(test)]
#[path = "tests/identity.rs"]
mod identity_tests;

#[cfg(test)]
#[path = "tests/record.rs"]
mod record_tests;
