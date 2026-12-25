use super::*;
#[test]
fn actual_registry_and_source_changes_generate_new_closed_subjects() {
    let (owner, oid) = fixture();
    let root = owner.path();
    let (base, candidate) = snapshots(root, &oid, &oid);
    let original = materialize(&base, &candidate).unwrap();
    let registry_path = root.join("gates/registry.json");
    let mut registry: Value = serde_json::from_slice(&fs::read(&registry_path).unwrap()).unwrap();
    registry["suites"][0]["paths"]
        .as_array_mut()
        .unwrap()
        .push(json!("docs/review-fixture/*.md"));
    fs::write(&registry_path, serde_json::to_vec(&registry).unwrap()).unwrap();
    let registry_oid = commit(root, Some(&oid));
    let (base, candidate) = snapshots(root, &oid, &registry_oid);
    let registry_changed = materialize(&base, &candidate).unwrap();
    assert_ne!(
        original.canonical_registry_hash,
        registry_changed.canonical_registry_hash
    );
    assert!(assessment(&registry_changed, Some(&review(&original))).is_err());
    let source = root.join("crates/demo/src/lib.rs");
    let bytes = fs::read_to_string(&source).unwrap();
    fs::write(&source, format!("// changed source bytes\n{bytes}")).unwrap();
    let source_oid = commit(root, Some(&registry_oid));
    let (base, candidate) = snapshots(root, &oid, &source_oid);
    let source_changed = materialize(&base, &candidate).unwrap();
    assert_ne!(
        registry_changed.candidate_content,
        source_changed.candidate_content
    );
    assert!(assessment(&source_changed, Some(&review(&registry_changed))).is_err());
    let plan = Registry::load(root)
        .unwrap()
        .plan(Cadence::Preflight, &BTreeSet::from(["everything".into()]))
        .unwrap();
    assert_eq!(source_changed.mandatory_preflight_plan, plan);
}
