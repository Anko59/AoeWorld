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
    assert_eq!(recorded.len(), 17, "{recorded:?}");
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
fn dev_is_compared_only_on_the_same_map() {
    let dev_same = browser("aaaaaaaa11", 120.0);
    let dev_other = browser("bbbbbbbb22", 90.0);
    let pr = browser("aaaaaaaa11", 130.4);
    let rows = lines(&[Some(&dev_other), None, Some(&dev_same)], Some(&pr));
    let draws = rows
        .iter()
        .find(|row| row.label == "WebGL draw calls over the script")
        .unwrap();
    // Over the 48 frames of the script: 120 and 130.4 per frame.
    assert_eq!((draws.dev, draws.pr), (Some(5760), Some(6259)));
    assert_eq!(draws.note, "Chromium, 48-frame script, map aaaaaaaa");
    // A counter under one per frame still shows: one scene build every eighth frame.
    let mut sparse = pr.clone();
    sparse
        .counters
        .insert("terrain.scene_builds".to_owned(), 0.125);
    let builds = lines(&[], Some(&sparse));
    let builds = builds
        .iter()
        .find(|row| row.label.starts_with("terrain scene builds"))
        .unwrap();
    assert_eq!(builds.pr, Some(6));
    let alone = lines(&[Some(&dev_other)], Some(&pr));
    assert_eq!(alone[0].dev, None);
    assert!(alone[0].note.contains("no recent `dev` run on this map"));
    let mut shaky = pr.clone();
    shaky.repeatable = false;
    assert!(
        lines(&[], Some(&shaky))[0]
            .note
            .contains("differ by more than 1%")
    );
    assert!(
        lines(&[Some(&dev_same)], None).is_empty(),
        "nothing measured, no rows"
    );
}
