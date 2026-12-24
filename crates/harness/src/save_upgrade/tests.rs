use super::{Options, run};
use std::fs;

#[test]
fn an_occupied_output_is_rejected_before_converting() {
    let staging = tempfile::tempdir().unwrap();
    let source = staging.path().join("old.save");
    let output = staging.path().join("existing");
    fs::write(&source, b"source").unwrap();
    fs::create_dir(&output).unwrap();
    fs::write(output.join("original"), b"keep me").unwrap();

    let error = run(Options {
        source,
        output: output.clone(),
    })
    .unwrap_err();

    assert!(error.to_string().contains("output already exists"));
    assert_eq!(fs::read(output.join("original")).unwrap(), b"keep me");
}
