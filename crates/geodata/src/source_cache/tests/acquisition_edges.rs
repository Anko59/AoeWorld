use super::*;

#[test]
fn cache_transport_rejects_unexpected_status_and_invalid_resume_range() {
    let root = temporary_directory();
    fs::create_dir_all(&root).expect("temporary root");
    let partial = root.join("payload.part");
    let cancelled = AtomicBool::new(false);

    let server = serve(201, &[], b"created".to_vec());
    assert!(matches!(
        download_once(&server.url, 3, &partial, &cancelled),
        Err(CacheError::Download(message)) if message.contains("201")
    ));
    drop(server);

    fs::write(&partial, b"ab").expect("partial payload");
    let server = serve(206, &[("Content-Range", "bytes 1-2/3")], b"c".to_vec());
    assert!(matches!(
        download_once(&server.url, 3, &partial, &cancelled),
        Err(CacheError::Download(message)) if message.contains("invalid ranged response")
    ));
    assert!(!partial.exists(), "invalid range must discard the partial");
    drop(server);
    fs::remove_dir_all(root).expect("remove temporary cache");
}

#[cfg(unix)]
#[test]
fn content_addressed_cache_rejects_symlink_objects() {
    use std::os::unix::fs::symlink;

    let root = temporary_directory();
    let cache = SourceCache::new(root.clone(), DownloadPolicy::default()).expect("cache");
    let source = lock();
    let target = root.join("target");
    fs::write(&target, b"abc").expect("target bytes");
    symlink(target, cache.object_path(&source).expect("object path")).expect("object symlink");
    assert!(!cache.is_verified(&source).expect("symlink is invalid"));
    fs::remove_dir_all(root).expect("remove temporary cache");
}
