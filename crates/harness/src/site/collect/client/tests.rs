use super::*;
use std::io::Write;

#[test]
fn the_merged_commits_own_artifact_supplies_browser_measurements() {
    let sha = "b".repeat(40);
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in [
        ("bundle.json",json!({"revision":sha}).to_string()),
        ("optimized.wasm.gz","abcdef".into()),
        ("pressure.json",json!({"snapshot_latency_us":[9,11]}).to_string()),
        ("browser.json",json!({"frames":48,"package":"test","repeatable":true,"counters":{"webgl.draw_calls":1.5}}).to_string()),
    ] {
        zip.start_file(name,zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    let archive = zip.finish().unwrap().into_inner();
    let reader = Reader {
        repository: "o/r".into(),
        json: Box::new(|_| Ok(json!({"artifacts":[{"id":7,"name":"performance-report"}]}))),
        bytes: Box::new(|path| {
            assert_eq!(path, "repos/o/r/actions/artifacts/7/zip");
            Ok(archive.clone())
        }),
        git: Box::new(|_| Err("no git".into())),
    };
    let mut run = Run {
        id: 9,
        event: "push".into(),
        created: String::new(),
        sha: sha.clone(),
        status: "completed".into(),
        conclusion: "success".into(),
        title: "t".into(),
        jobs: vec![],
    };
    let mut commits = HashMap::from([(sha, "2026-12-04T00:00:00Z".to_owned())]);
    let read =
        |r: &Run, c: &HashMap<String, String>| rows(&reader, std::slice::from_ref(r), c).unwrap();
    let entries = read(&run, &commits);
    for (metric, value) in [
        ("Optimized WASM gzip (bytes)", 6),
        ("Pressure snapshot latency p95 (µs)", 11),
        ("WebGL draw calls over the script", 72),
    ] {
        assert!(
            entries
                .iter()
                .any(|r| r["metric"] == metric && r["value"] == value && r["sha"] == "bbbbbbbb")
        );
    }
    assert!(read(&run, &HashMap::new()).is_empty());
    run.sha = "a".repeat(40);
    commits.insert(run.sha.clone(), run.created.clone());
    assert!(read(&run, &commits).is_empty());
}
