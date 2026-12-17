use super::{Options, run};
use std::fs;

#[test]
fn an_occupied_output_is_rejected_before_exporting() {
    let staging = tempfile::tempdir().unwrap();
    let source = staging.path().join("old.save");
    let intermediate = staging.path().join("old.cbor");
    let output = staging.path().join("existing");
    fs::write(&source, b"source").unwrap();
    fs::create_dir(&output).unwrap();
    fs::write(output.join("original"), b"keep me").unwrap();

    let error = run(Options {
        source,
        intermediate: Some(intermediate.clone()),
        output: output.clone(),
    })
    .unwrap_err();

    assert!(error.to_string().contains("output already exists"));
    assert!(!intermediate.exists());
    assert_eq!(fs::read(output.join("original")).unwrap(), b"keep me");
}

#[test]
fn the_writer_is_chosen_from_the_save_envelope() {
    let staging = tempfile::tempdir().unwrap();
    for (envelope, expected) in [(47u16, Some(53)), (52, Some(58)), (48, None)] {
        let save = staging.path().join(format!("{envelope}.save"));
        fs::write(&save, postcard::to_allocvec(&(envelope, 0u8)).unwrap()).unwrap();
        let found = super::source_for(&save).ok().map(|source| source.snapshot);
        assert_eq!(found, expected);
    }
}
