use super::super::browser::{Browser, known, lines};
use std::{collections::BTreeMap, fs};

fn browser(package: &str, draws: f64) -> Browser {
    Browser {
        package: package.to_owned(),
        frames: 48,
        repeatable: true,
        counters: BTreeMap::from([("webgl.draw_calls".to_owned(), draws)]),
    }
}

#[test]
fn every_counter_the_benchmark_records_has_a_row() {
    let rows: Vec<String> = known()
        .expect("the file reads")
        .into_iter()
        .map(|row| row.counter)
        .collect();
    let rendering = fs::read_to_string("../rendering/src/frame_cost/mod.rs").expect("frame_cost");
    let names = rendering
        .lines()
        .find_map(|line| line.strip_prefix("pub const NAMES: &str = \""))
        .and_then(|rest| rest.strip_suffix("\";"))
        .expect("the counter names of the renderer");
    let driver = fs::read_to_string("../../browser/bench/counters.mjs").expect("counters.mjs");
    let list = driver
        .split_once("export const names = [")
        .and_then(|(_, rest)| rest.split_once("];"))
        .expect("the counter names of the driver")
        .0;
    let mut recorded: Vec<String> = names.split(',').map(str::to_owned).collect();
    recorded.extend(list.split('"').skip(1).step_by(2).map(str::to_owned));
    // The upload probe's three counters, named by the frame driver.
    let frame = fs::read_to_string("../../browser/bench/frame.mjs").expect("frame.mjs");
    recorded.extend(
        frame
            .split('"')
            .filter(|part| part.starts_with("upload_probe."))
            .map(str::to_owned),
    );
    recorded.dedup();
    assert_eq!(recorded.len(), 18, "{recorded:?}");
    assert!(recorded.iter().any(|name| name == "camera.request_tiles"));
    for counter in &recorded {
        assert!(
            rows.contains(counter),
            "{counter} has no row in gates/benchmark/browser-rows.json"
        );
    }
    assert_eq!(
        rows.len(),
        recorded.len(),
        "a row names no counter the benchmark records"
    );
}

#[test]
fn counters_cover_the_whole_script_including_sparse_scene_builds() {
    let mut measured = browser("aaaaaaaa11", 130.4);
    measured
        .counters
        .insert("terrain.scene_builds".to_owned(), 0.125);
    let rows = lines(&measured).unwrap();
    assert!(
        rows.iter()
            .any(|(label, n)| label == "WebGL draw calls over the script" && *n == 6259)
    );
    assert!(
        rows.iter()
            .any(|(label, n)| label.starts_with("terrain scene builds") && *n == 6)
    );
}
