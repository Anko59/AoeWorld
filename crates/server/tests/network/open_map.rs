use std::{
    net::TcpListener,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn boot(directory: &std::path::Path, hash: Option<&str>) -> (Server, std::net::SocketAddr) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let mut command = Command::new(env!("CARGO_BIN_EXE_aoe-server"));
    command
        .env("AOE_BIND", address.to_string())
        .env("AOE_MAP_PACKAGE_DIRECTORY", directory)
        .env_remove("AOE_ASSET_PACK")
        .env_remove("AOE_MAP_WORKER")
        .env_remove("AOE_GEODATA_CACHE")
        .env_remove("AOE_OPEN_MAP_PACKAGE")
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if let Some(hash) = hash {
        command.env("AOE_OPEN_MAP_PACKAGE", hash);
    }
    (Server(command.spawn().unwrap()), address)
}

// Constant synthetic elevation guarantees a playable start, unlike a small
// procedural package whose start search can legitimately exhaust its budget.
#[test]
fn unknown_and_invalid_boot_hash_refuse_start_with_one_line_error() {
    use std::io::Read;
    let directory = tempfile::tempdir().unwrap();
    for hash in [
        "ab".repeat(32),
        "invalid-hash".to_owned(),
        "bad\nhash".to_owned(),
        String::new(),
    ] {
        let (mut server, _) = boot(directory.path(), Some(&hash));
        let deadline = Instant::now() + Duration::from_secs(3);
        let status = loop {
            if let Some(status) = server.0.try_wait().unwrap() {
                break status;
            }
            assert!(
                Instant::now() < deadline,
                "server accepted unknown hash {hash:?}"
            );
            std::thread::sleep(Duration::from_millis(25));
        };
        assert!(!status.success());
        let mut error = String::new();
        server
            .0
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut error)
            .unwrap();
        assert_eq!(error.lines().count(), 1, "{error}");
        assert!(error.contains(&hash.replace('\n', "\\n")), "{error}");
        assert!(
            error.contains(&directory.path().display().to_string()),
            "{error}"
        );
        assert!(!error.starts_with("Error:"), "plain startup error: {error}");
    }
}
