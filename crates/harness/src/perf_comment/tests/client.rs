use super::super::{
    Job,
    collect::parse_jobs_at,
    render,
    reports::{self, Report, WasmRule},
};
use std::{fs, path::Path};
use tempfile::tempdir;
/// One artifact directory: `bundle.json` plus the optional sibling files.
fn fixture(
    dir: &Path,
    ticks: &[(&str, Vec<u64>)],
    wasm_raw: usize,
    wasm_gzip: usize,
    pressure: Option<(Vec<u64>, u64, u64)>,
) {
    fs::create_dir_all(dir).expect("directory");
    let workloads: Vec<_> = ticks
        .iter()
        .map(|(name, samples)| serde_json::json!({"scenario": name, "tick_duration_ns": samples}))
        .collect();
    fs::write(
        dir.join("bundle.json"),
        serde_json::json!({
            "version": 1,
            "revision": "a".repeat(40),
            "dirty": false,
            "workloads": workloads,
            "comparisons": []
        })
        .to_string(),
    )
    .expect("bundle.json");
    fs::write(dir.join("optimized.wasm"), vec![0u8; wasm_raw]).expect("wasm");
    fs::write(dir.join("optimized.wasm.gz"), vec![0u8; wasm_gzip]).expect("wasm.gz");
    if let Some((latency, backlog, missed)) = pressure {
        fs::write(
            dir.join("pressure.json"),
            serde_json::json!({
                "snapshot_latency_us": latency,
                "max_response_backlog": backlog,
                "missed_offer_deadlines": missed
            })
            .to_string(),
        )
        .expect("pressure.json");
    }
}

fn read(dir: &Path) -> Report {
    reports::read(dir).expect("report")
}

#[test]
fn timing_rows_come_from_devs_own_band() {
    let dir = tempdir().expect("directory");
    let mut devs = Vec::new();
    for (i, hotspot) in [1000u64, 900, 1100, 1000, 1000].into_iter().enumerate() {
        let path = dir.path().join(format!("dev-{i}"));
        fixture(
            &path,
            &[
                ("smoke", vec![1000; 4]),
                ("target-hotspot", vec![hotspot; 4]),
            ],
            1000,
            100,
            Some((vec![1000; 10], 5, 0)),
        );
        devs.push((100 + i as u64, read(&path)));
    }
    let pr_path = dir.path().join("pr");
    fixture(
        &pr_path,
        &[("smoke", vec![1300; 4]), ("target-hotspot", vec![1140; 4])],
        1100,
        120,
        Some((vec![2400; 10], 5, 2)),
    );
    let noise = render::Noise::load().expect("noise.json");
    let comment = render::comment(render::Input {
        repository: "o/r",
        run: 1,
        devs: &devs,
        pr: Some(&read(&pr_path)),
        jobs: &[],
        wasm: Some(WasmRule {
            baseline: 150,
            cap: 157,
        }),
        noise: &noise,
    });
    assert!(comment.contains("| Metric | dev before | dev after |"));
    // Deterministic rows: absolute values, the change, baseline and cap.
    assert!(
        comment.contains(
            "| Optimized WASM raw (bytes) | 1000 | 1100 | +100 (+10.0%) | deterministic |"
        )
    );
    assert!(comment.contains(
        "| Optimized WASM gzip (bytes) | 100 | 120 | +20 (+20.0%) | deterministic; baseline 150, cap 157 |"
    ));
    // Shown: outside dev's own band. Smoke spans [750, 1250]; the pressure
    // latency and the missed deadlines leave their bands by far.
    assert!(
        comment.contains(
            "| Tick p50, smoke (ns) | 1000 | 1300 | +300 (+30.0%) | timing, noisy runner |"
        )
    );
    // The nearest-rank p95 of the same samples is their maximum, so it sits
    // outside the same band and shows too.
    assert!(
        comment.contains(
            "| Tick p95, smoke (ns) | 1000 | 1300 | +300 (+30.0%) | timing, noisy runner |"
        )
    );
    assert!(comment.contains(
        "| Pressure snapshot latency p50 (µs) | 1000 | 2400 | +1400 (+140.0%) | timing, noisy runner |"
    ));
    assert!(
        comment.contains("| Pressure missed offer deadlines | 0 | 2 | +2 | timing, noisy runner |")
    );
    // Hidden: inside dev's own band, even when they moved against the newest
    // dev run. target-hotspot spans [850, 1150], so p50 1140 and p95 1140 stay quiet.
    assert!(!comment.contains("Tick p50, target-hotspot"));
    assert!(!comment.contains("Tick p95, target-hotspot"));
    assert!(!comment.contains("max response backlog |"));
    // The band is described.
    assert!(comment.contains("across its last 5 runs whose `target-performance` job passed"));
    assert!(comment.contains("widened by 25% of that range"));
}

#[test]
fn fewer_than_three_dev_reports_hide_all_timings_with_the_note() {
    let dir = tempdir().expect("directory");
    let mut devs = Vec::new();
    for i in 0..2 {
        let path = dir.path().join(format!("dev-{i}"));
        fixture(
            &path,
            &[("smoke", vec![1000; 4])],
            1000,
            100,
            Some((vec![1000; 10], 5, 0)),
        );
        devs.push((10 + i as u64, read(&path)));
    }
    let pr_path = dir.path().join("pr");
    fixture(
        &pr_path,
        &[("smoke", vec![2000; 4])],
        1000,
        100,
        Some((vec![2000; 10], 5, 3)),
    );
    let noise = render::Noise::load().expect("noise.json");
    let comment = render::comment(render::Input {
        repository: "o/r",
        run: 1,
        devs: &devs,
        pr: Some(&read(&pr_path)),
        jobs: &[],
        wasm: None,
        noise: &noise,
    });
    // No timing row appears, however large the gap, and the comment says why.
    assert!(!comment.contains("timing, noisy runner"));
    assert!(
        comment.contains("No timing rows: only 2 `dev` runs whose `target-performance` job passed")
    );
    assert!(comment.contains("needs at least 3"));
}

#[test]
fn the_wasm_note_marks_only_values_over_the_cap() {
    let dir = tempdir().expect("directory");
    let mut devs = Vec::new();
    for i in 0..3 {
        let path = dir.path().join(format!("dev-{i}"));
        fixture(&path, &[("smoke", vec![1000; 4])], 1000, 100, None);
        devs.push((10 + i as u64, read(&path)));
    }
    let noise = render::Noise::load().expect("noise.json");
    let at_cap = dir.path().join("at-cap");
    fixture(&at_cap, &[], 1000, 157, None);
    let comment = render::comment(render::Input {
        repository: "o/r",
        run: 1,
        devs: &devs,
        pr: Some(&read(&at_cap)),
        jobs: &[],
        wasm: Some(WasmRule {
            baseline: 150,
            cap: 157,
        }),
        noise: &noise,
    });
    assert!(comment.contains(
        "| Optimized WASM gzip (bytes) | 100 | 157 | +57 (+57.0%) | deterministic; baseline 150, cap 157 |"
    ));
    assert!(!comment.contains("dev over cap"));
    let over_cap = dir.path().join("over-cap");
    fixture(&over_cap, &[], 1000, 158, None);
    let comment = render::comment(render::Input {
        repository: "o/r",
        run: 1,
        devs: &devs,
        pr: Some(&read(&over_cap)),
        jobs: &[],
        wasm: Some(WasmRule {
            baseline: 150,
            cap: 157,
        }),
        noise: &noise,
    });
    assert!(comment.contains(
        "| Optimized WASM gzip (bytes) | 100 | 158 | +58 (+58.0%) | deterministic; baseline 150, cap 157; dev over cap |"
    ));
}

#[test]
fn missing_dev_report_says_so_instead_of_failing() {
    let dir = tempdir().expect("directory");
    let pr = dir.path().join("pr");
    fixture(&pr, &[("smoke", vec![1000; 4])], 10, 10, None);
    let noise = render::Noise::load().expect("noise.json");
    let comment = render::comment(render::Input {
        repository: "o/r",
        run: 1,
        devs: &[],
        pr: Some(&read(&pr)),
        jobs: &[],
        wasm: None,
        noise: &noise,
    });
    assert!(comment.contains(
        "dev` run whose `target-performance` job passed uploaded a `performance-report`"
    ));
    assert!(comment.contains("| Optimized WASM raw (bytes) | — | 10 | — | deterministic |"));
    // Without dev values nothing can move beyond the band: no timing rows.
    assert!(!comment.contains("timing, noisy runner"));
    assert!(
        comment
            .contains("| Optimized WASM gzip (bytes) | — | 10 | — | deterministic; cap unknown |")
    );
    assert!(
        comment.contains("No timing rows: only 0 `dev` runs whose `target-performance` job passed")
    );
}

#[test]
fn missing_pr_artifact_is_stated_and_job_durations_render() {
    let noise = render::Noise::load().expect("noise.json");
    let comment = render::comment(render::Input {
        repository: "o/r",
        run: 5,
        devs: &[(2, fixture_report())],
        pr: None,
        jobs: &[
            Job {
                name: "target-performance".to_owned(),
                conclusion: Some("success".to_owned()),
                seconds: Some(1243),
            },
            Job {
                name: "static".to_owned(),
                conclusion: Some("failure".to_owned()),
                seconds: Some(60),
            },
            Job {
                name: "native-coverage".to_owned(),
                conclusion: Some("skipped".to_owned()),
                seconds: Some(5),
            },
        ],
        wasm: None,
        noise: &noise,
    });
    assert!(comment.contains("uploaded no `performance-report` artifact"));
    assert!(comment.contains("| target-performance | 20m43s |"));
    assert!(comment.contains("| static (failure) | 1m00s |"));
    assert!(!comment.contains("native-coverage"));
    assert!(comment.contains("**Not measured here:** real frame rate"));
    assert!(!comment.contains("| Metric |"));
}

/// One fixture dev report, for inputs that only need the dev side to exist.
/// The parsed `Report` owns its data, so the temporary directory may go.
fn fixture_report() -> Report {
    let dir = tempdir().expect("directory");
    fixture(
        &dir.path().join("dev"),
        &[("smoke", vec![1000; 4])],
        10,
        10,
        None,
    );
    read(&dir.path().join("dev"))
}

#[test]
fn job_durations_use_each_jobs_own_completion() {
    // Shape of `repos/{repo}/actions/runs/38553757064/jobs`: every job ends at
    // its own time, not at the end of the run.
    let text = r#"{"total_count": 2, "jobs": [
        {"name": "select", "conclusion": "success",
         "started_at": "2026-10-14T11:02:21Z", "completed_at": "2026-10-14T11:04:17Z"},
        {"name": "static", "conclusion": "success",
         "started_at": "2026-10-14T11:04:20Z", "completed_at": "2026-10-14T11:15:14Z"}]}"#;
    let jobs = parse_jobs_at(text, 38553757064, None).unwrap();
    let seconds: Vec<_> = jobs
        .iter()
        .map(|job| (job.name.as_str(), job.seconds))
        .collect();
    assert_eq!(seconds, [("select", Some(116)), ("static", Some(654))]);
}
