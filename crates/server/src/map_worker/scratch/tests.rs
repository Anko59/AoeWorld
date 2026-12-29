use super::*;

#[test]
fn live_lease_survives_recovery_and_drop_removes_only_owned_scratch() {
    let cache = tempfile::tempdir().expect("cache");
    let scratch = Scratch::new(cache.path()).expect("scratch");
    let path = scratch.root.clone();
    fs::write(path.join("page"), b"owned").expect("page");
    fs::write(cache.path().join("source"), b"cached").expect("source");
    recover(cache.path()).expect("recover around active lease");
    assert!(path.join("page").is_file());
    drop(scratch);
    assert!(!path.exists());
    assert_eq!(
        fs::read(cache.path().join("source")).expect("source"),
        b"cached"
    );
}

#[test]
fn recovery_removes_unleased_allocation_and_preserves_unowned_names() {
    let cache = tempfile::tempdir().expect("cache");
    let (root, registry) = directory(cache.path()).expect("registry");
    fs::create_dir(root.join("job-incomplete-allocation")).expect("allocation");
    fs::create_dir(root.join("unrelated")).expect("unrelated");
    drop(registry);
    recover(cache.path()).expect("recovery");
    assert!(!root.join("job-incomplete-allocation").exists());
    assert!(root.join("unrelated").is_dir());
}
