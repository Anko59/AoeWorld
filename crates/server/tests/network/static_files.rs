//! Static files are gzip-encoded the first time a request that allows gzip
//! asks for them, and served from that encoding afterwards: the encoder runs
//! once however many requests come, and a rebuilt file is encoded again.
use aoe_scenario::SMOKE;
use aoe_server::{AppState, Config, app};
use std::{
    io::Read,
    net::SocketAddr,
    path::Path,
    time::{Duration, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

const KIB: usize = 1024;

/// Repetitive text of `length` bytes; another `seed` gives other bytes.
fn text(seed: u8, length: usize) -> Vec<u8> {
    let line = format!("const value_{seed} = \"static fixture {seed}\";\n");
    line.bytes().cycle().take(length).collect()
}

fn write_at(file: &Path, bytes: &[u8], seconds: u64) {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, bytes).unwrap();
    let handle = std::fs::File::options().write(true).open(file).unwrap();
    handle
        .set_modified(UNIX_EPOCH + Duration::from_secs(seconds))
        .unwrap();
}

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn header(&self, name: &str) -> Vec<&str> {
        let same = self.headers.iter().filter(|(key, _)| key == name);
        same.map(|(_, value)| value.as_str()).collect()
    }

    /// The bytes a client ends up with, once a gzip coding is undone.
    fn decoded(&self) -> Vec<u8> {
        if self.header("content-encoding") != ["gzip"] {
            return self.body.clone();
        }
        let mut bytes = Vec::new();
        let mut decoder = flate2::read::GzDecoder::new(&self.body[..]);
        decoder.read_to_end(&mut bytes).unwrap();
        bytes
    }
}

async fn get(address: SocketAddr, path: &str, extra: &[&str]) -> Reply {
    let mut message = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n");
    for line in extra.iter().chain(&["Connection: close", ""]) {
        message.push_str(line);
        message.push_str("\r\n");
    }
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream.write_all(message.as_bytes()).await.unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).await.unwrap();
    let end = bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&bytes[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines.next().unwrap().split(' ').nth(1).unwrap();
    let headers = lines
        .map(|line| {
            let (name, value) = line.split_once(':').unwrap();
            (name.to_ascii_lowercase(), value.trim().to_owned())
        })
        .collect();
    Reply {
        status: status.parse().unwrap(),
        headers,
        body: bytes.split_off(end + 4),
    }
}

#[tokio::test]
async fn a_file_is_encoded_once_and_served_from_the_cache() {
    // The server resolves `web` against its working directory, and this is the
    // only test of the binary, so it may enter a temporary root.
    let root = tempfile::tempdir().unwrap();
    let script = root.path().join("web/pkg/client.js");
    let small = root.path().join("web/small.js");
    write_at(&script, &text(1, 100 * KIB), 1_700_000_000);
    write_at(&small, &text(2, KIB - 1), 1_700_000_000);
    for font in ["serif.otf", "title.ttf", "packed.woff2"] {
        let file = root.path().join("web/fonts").join(font);
        write_at(&file, &text(4, 50 * KIB), 1_700_000_000);
    }
    std::env::set_current_dir(root.path()).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let config = Config {
        bind: address,
        scenario: SMOKE,
        tick_hz: 20,
        asset_pack: None,
        map_package_directory: None,
        open_map_package: None,
        map_worker: None,
        geodata_cache_directory: ".cache/geodata".into(),
    };
    let state = AppState::new(&config, "static-files-test").unwrap();
    let router = app(state.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let gzip = ["Accept-Encoding: gzip"];

    let plain = get(address, "/pkg/client.js", &[]).await;
    assert_eq!(plain.body, text(1, 100 * KIB), "without gzip: the file");
    assert_eq!(plain.header("vary"), ["Accept-Encoding"]);
    assert_eq!(state.static_compressions(), 0);

    let first = get(address, "/pkg/client.js", &gzip).await;
    assert_eq!(first.status, 200);
    assert_eq!(first.header("content-encoding"), ["gzip"]);
    assert_eq!(first.header("vary"), ["Accept-Encoding"]);
    assert_eq!(
        first.header("content-length"),
        [first.body.len().to_string()]
    );
    assert!(first.body.len() < 20 * KIB, "{} bytes", first.body.len());
    assert_eq!(first.decoded(), text(1, 100 * KIB));
    assert_eq!(state.static_compressions(), 1);

    for _ in 0..20 {
        let again = get(address, "/pkg/client.js", &gzip).await;
        assert_eq!(again.body, first.body, "the cached bytes");
    }
    assert_eq!(state.static_compressions(), 1, "21 requests, one encoding");

    // A rebuilt file (new date and length) is never answered from a stale entry.
    write_at(&script, &text(3, 50 * KIB), 1_700_000_100);
    let rebuilt = get(address, "/pkg/client.js", &gzip).await;
    assert_eq!(rebuilt.decoded(), text(3, 50 * KIB));
    assert_eq!(state.static_compressions(), 2);

    // Too small to be worth it: sent as it is.
    let tiny = get(address, "/small.js", &gzip).await;
    assert!(tiny.header("content-encoding").is_empty());
    assert_eq!(tiny.body, text(2, KIB - 1));
    assert_eq!(state.static_compressions(), 2);

    // Fonts are, unless their format is compressed already.
    for font in ["serif.otf", "title.ttf"] {
        let sent = get(address, &format!("/fonts/{font}"), &gzip).await;
        assert_eq!(sent.header("content-encoding"), ["gzip"], "{font}");
        assert_eq!(sent.decoded(), text(4, 50 * KIB));
    }
    let packed = get(address, "/fonts/packed.woff2", &gzip).await;
    assert!(packed.header("content-encoding").is_empty());
    assert_eq!(state.static_compressions(), 4);

    // An asset manifest of tens of megabytes is what a client waits for at start.
    let manifest = text(5, 20 * KIB * KIB);
    write_at(
        &root.path().join("web/manifest.json"),
        &manifest,
        1_700_000_000,
    );
    let sent = get(address, "/manifest.json", &gzip).await;
    assert_eq!(sent.header("content-encoding"), ["gzip"]);
    assert_eq!(sent.decoded(), manifest);
}
