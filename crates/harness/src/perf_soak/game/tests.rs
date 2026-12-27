use super::*;
use aoe_scenario::SMOKE;
use serde_json::json;

fn after(waves: u64, sessions: u64) -> Sample {
    Sample {
        waves,
        elapsed_ms: waves * 60_000,
        rss_bytes: waves * 1_048_576,
        server: json!({ "sessions": sessions }),
    }
}

#[test]
fn a_wave_comes_and_leaves_and_the_server_keeps_no_session() {
    let directory = tempfile::tempdir().expect("report directory");
    let path = directory.path().join("soak-game.json");
    run_to(SMOKE, 0, &path).expect("one wave");
    let report: Value =
        serde_json::from_slice(&fs::read(&path).expect("report")).expect("report JSON");
    assert_eq!(report["verdict"], "PASS");
    assert_eq!(report["clients_connected"], SMOKE.players);
    let samples = report["samples"].as_array().expect("samples");
    assert_eq!(
        samples.len(),
        2,
        "before the first client and after the wave"
    );
    for sample in samples {
        assert!(sample["rss_bytes"].as_u64().is_some_and(|bytes| bytes > 0));
        assert_eq!(sample["server"]["sessions"], 0);
        assert_eq!(sample["server"]["units"], SMOKE.entities);
    }
    assert!(path.with_extension("md").is_file());
}

#[test]
fn a_client_without_its_view_and_a_session_left_behind_are_faults() {
    let whole = ClientResult {
        snapshots: SMOKE.players,
        deltas: u64::from(SMOKE.players) * 2,
        ..Default::default()
    };
    let short = ClientResult {
        snapshots: SMOKE.players - 1,
        ..Default::default()
    };
    assert_eq!(fault(SMOKE, &whole, &after(1, 0)), None);
    assert!(fault(SMOKE, &short, &after(1, 0)).is_some_and(|text| text.contains("7 of 8")));
    assert!(fault(SMOKE, &whole, &after(3, 2)).is_some_and(|text| text.contains("2 sessions")));
}

#[test]
fn the_table_has_the_start_the_end_and_at_most_ten_rows() {
    let rows = |count: u64| {
        let samples: Vec<_> = (0..count).map(|waves| after(waves, 0)).collect();
        let table = table(&samples);
        table.lines().skip(2).map(str::to_owned).collect::<Vec<_>>()
    };
    assert!(rows(0).is_empty());
    assert_eq!(rows(1), ["| 0.0 | 0 | 0 |"]);
    let long = rows(1_000);
    assert_eq!(long.len(), 10);
    assert_eq!(long[0], "| 0.0 | 0 | 0 |");
    assert_eq!(long[9], "| 999.0 | 999 | 999 |");
}
