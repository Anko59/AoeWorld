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
        output: output.clone(),
    })
    .unwrap_err();

    assert!(error.to_string().contains("output already exists"));
    assert!(!intermediate.exists());
    assert_eq!(fs::read(output.join("original")).unwrap(), b"keep me");
}

#[path = "kills.rs"]
mod kills;

#[test]
fn raw_victim_codes_move_with_land_and_naval_units() {
    use std::collections::BTreeMap;
    #[derive(serde::Serialize)]
    struct Tallies(#[serde(serialize_with = "kills::serialize")] BTreeMap<u16, u32>);
    let old = Tallies(BTreeMap::from([
        (65, 1),
        (66, 2),
        (385, 3),
        (386, 4),
        (409, 5),
    ]));
    let bytes = postcard::to_allocvec(&old).unwrap();
    let converted = postcard::from_bytes::<BTreeMap<u16, u32>>(&bytes).unwrap();
    assert_eq!(
        converted,
        BTreeMap::from([(65, 1), (67, 2), (386, 3), (387, 4), (410, 5)])
    );
    assert!(postcard::to_allocvec(&Tallies(BTreeMap::from([(410, 1)]))).is_err());
}
