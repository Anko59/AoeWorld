use super::*;

#[cfg(target_os = "linux")]
#[test]
fn safe_mapping_survives_truncation_of_an_unsealed_source() {
    use std::io::Write;
    let mut source = tempfile::tempfile().unwrap();
    source.write_all(b"immutable navigation").unwrap();
    let mapping = immutable::map(&mut source, 20, &|| false).unwrap();
    source.set_len(0).unwrap();
    assert_eq!(&mapping[..], b"immutable navigation");
}

#[test]
fn active_bake_does_not_block_match_start_or_lazy_queries() {
    let directory = tempfile::tempdir().unwrap();
    let world = fixture::flat_world(64);
    let hash = [93; 32];
    let path = navigation_path(directory.path(), hash);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("lock"))
        .unwrap();
    lock.lock().unwrap();
    // The bake cannot finish while this test holds its lock, so a startup that
    // waited for the lock would never return; one that returns did not wait.
    prepare_world(&world, hash, Some(directory.path()), &|| false).unwrap();
    let Terrain::Map { generator, .. } = world.terrain() else {
        panic!()
    };
    assert!(!generator.has_static_navigation());
    assert!(
        generator
            .walk_at_with_cancel(aoe_core::TileCoord::new(10, 10), &|| false)
            .unwrap()
            .is_some()
    );
    drop(lock);
    // The background bake takes the released lock and ends when it ends; the
    // bound only turns a hung bake into a failure, it is not a speed check.
    let start = Instant::now();
    while !generator.has_static_navigation() {
        assert!(
            start.elapsed() < Duration::from_secs(600),
            "the bake never ended"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn cancellation_during_streaming_removes_staging_without_publication() {
    let directory = tempfile::tempdir().unwrap();
    let world = fixture::flat_world(16_000);
    let Terrain::Map { generator, .. } = world.terrain() else {
        panic!()
    };
    let calls = std::cell::Cell::new(0);
    let result = prepare(generator, [95; 32], Some(directory.path()), &|| {
        calls.set(calls.get() + 1);
        calls.get() > 2
    });
    assert!(result.unwrap_err().contains("cancelled"));
    assert!(!generator.has_static_navigation());
    assert!(
        fs::read_dir(directory.path().join("navigation"))
            .unwrap()
            .all(|entry| entry
                .unwrap()
                .path()
                .extension()
                .is_some_and(|ext| ext == "lock"))
    );
}
