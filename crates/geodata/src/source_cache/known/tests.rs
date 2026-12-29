use super::*;

fn fixture(name: &str, policy: super::super::DownloadPolicy) -> (SourceCache, KnownSource) {
    let root = std::env::temp_dir().join(format!("aoe-known-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let cache = SourceCache::new(root, policy).unwrap();
    let source = KnownSource {
        id: name.to_owned(),
        provider: super::super::Provider::Noaa,
        release: "fixture".to_owned(),
        url: "https://www.ngdc.noaa.gov/fixture.tif".to_owned(),
        expected_checksum: crate::ExpectedChecksum::Sha256(Sha256::digest(b"abc").into()),
        bytes: 3,
        native_resolution: "fixture".to_owned(),
        crs: "EPSG:4326".to_owned(),
        vertical_datum: "fixture".to_owned(),
        license_reference: "fixture".to_owned(),
    };
    (cache, source)
}
fn partial(cache: &SourceCache, source: &KnownSource) -> std::path::PathBuf {
    cache.root.join("partial").join(format!(
        "known-{}.part",
        digest_hex(&Sha256::digest(source.id.as_bytes()))
    ))
}

#[test]
fn completed_partial_is_verified_published_and_reused_below_source_transfer_budget() {
    let (cache, source) = fixture("complete", super::super::DownloadPolicy::default());
    let path = partial(&cache, &source);
    fs::write(&path, b"abc").unwrap();
    let lock = cache
        .acquire_known(&source, &AtomicBool::new(false))
        .unwrap();
    assert!(!path.exists());
    assert_eq!(fs::read(cache.object_path(&lock).unwrap()).unwrap(), b"abc");
    assert_eq!(cache.known_lock(&source.id).unwrap(), Some(lock.clone()));
    let limited = SourceCache::new(
        cache.root.clone(),
        super::super::DownloadPolicy {
            job_acquisition_budget_bytes: 1,
            cache_quota_bytes: 1,
        },
    )
    .unwrap();
    assert_eq!(
        limited
            .acquire_known(&source, &AtomicBool::new(true))
            .unwrap(),
        lock
    );
    fs::remove_dir_all(cache.root).unwrap();
}

#[test]
fn checksum_failure_removes_complete_partial_without_publishing() {
    let (cache, source) = fixture("bad-checksum", super::super::DownloadPolicy::default());
    let path = partial(&cache, &source);
    fs::write(&path, b"bad").unwrap();
    assert!(matches!(
        cache.acquire_known(&source, &AtomicBool::new(false)),
        Err(CacheError::Integrity(_))
    ));
    assert!(!path.exists());
    assert!(cache.known_lock(&source.id).unwrap().is_none());
    assert_eq!(fs::read_dir(cache.root.join("objects")).unwrap().count(), 0);
    fs::remove_dir_all(cache.root).unwrap();
}
