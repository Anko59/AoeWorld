use aoe_core::Region;
use aoe_map::MapRequest;
use aoe_protocol::{ClientMessage, ServerMessage, VERSION, decode_server, encode_client};
use aoe_scenario::{SMOKE, Scenario};
use aoe_server::{AppState, Config, app};
use futures_util::{SinkExt, StreamExt};
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    time::Duration,
};
use tokio::{net::TcpListener, task::JoinHandle, time::timeout};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};

type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

async fn setup_scenario(scenario: Scenario) -> (SocketAddr, JoinHandle<()>, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let state = AppState::new(
        &Config {
            bind: address,
            scenario,
            tick_hz: 20,
            asset_pack: None,
            map_package_directory: None,
            open_map_package: None,
            map_worker: None,
            geodata_cache_directory: ".cache/geodata".into(),
        },
        "test-build",
    )
    .expect("state");
    let ticker = tokio::spawn(state.clone().run_ticks());
    let server = tokio::spawn(async move {
        axum::serve(listener, app(state)).await.unwrap();
    });
    (address, server, ticker)
}

async fn setup() -> (SocketAddr, JoinHandle<()>, JoinHandle<()>) {
    setup_scenario(SMOKE).await
}

async fn setup_with_fallback_map() -> (
    SocketAddr,
    JoinHandle<()>,
    JoinHandle<()>,
    tempfile::TempDir,
    String,
) {
    let directory = tempfile::tempdir().expect("map directory");
    let package = aoe_map::MapPackage::new(
        aoe_map::MAP_GENERATOR_VERSION,
        MapRequest::default(),
        Vec::new(),
    )
    .expect("fallback package");
    let hash = package.content_hash_hex();
    aoe_server::bake_package_provinces(directory.path(), &package).expect("province atlas");
    std::fs::write(
        directory.path().join(format!("{hash}.json")),
        serde_json::to_vec(&package).expect("package JSON"),
    )
    .expect("package file");
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("listener");
    let address = listener.local_addr().expect("address");
    let config = Config {
        bind: address,
        scenario: SMOKE,
        tick_hz: 20,
        asset_pack: None,
        map_package_directory: Some(directory.path().to_owned()),
        open_map_package: None,
        map_worker: None,
        geodata_cache_directory: ".cache/geodata".into(),
    };
    let state = AppState::new(&config, "test-build").expect("state");
    let ticker = tokio::spawn(state.clone().run_ticks());
    let server = tokio::spawn(async move {
        axum::serve(listener, app(state)).await.expect("server");
    });
    (address, server, ticker, directory, hash)
}

async fn receive(socket: &mut Socket) -> ServerMessage {
    let frame = timeout(Duration::from_secs(2), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let Message::Binary(bytes) = frame else {
        panic!("expected binary frame");
    };
    decode_server(&bytes).unwrap()
}

async fn send(socket: &mut Socket, message: ClientMessage) {
    let bytes = encode_client(&message).unwrap();
    socket.send(Message::Binary(bytes.into())).await.unwrap();
}

async fn open(address: SocketAddr) -> Socket {
    let (mut socket, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    send(&mut socket, ClientMessage::Hello { version: VERSION }).await;
    assert!(matches!(
        receive(&mut socket).await,
        ServerMessage::Hello {
            version: VERSION,
            ..
        }
    ));
    socket
}

fn http(address: SocketAddr, method: &str, path: &str) -> String {
    let mut stream = TcpStream::connect(address).expect("connect HTTP");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("read timeout");
    write!(stream, "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").expect("request");
    stream.flush().expect("flush");
    let mut result = String::new();
    stream.read_to_string(&mut result).expect("response");
    result
}

#[tokio::test]
async fn saved_map_preview_is_read_only_and_bounded() {
    let (address, server, ticker, _directory, hash) = setup_with_fallback_map().await;
    let response =
        tokio::task::spawn_blocking(move || http(address, "GET", &format!("/maps/{hash}/preview")))
            .await
            .expect("response");
    assert!(response.starts_with("HTTP/1.1 200"));
    assert!(response.contains("\"samples_per_axis\":16"));
    assert!(response.contains("\"source_backed\":false"));
    assert!(response.contains("\"cells\":"));
    server.abort();
    ticker.abort();
}

#[tokio::test]
async fn stale_version_and_invalid_region_are_rejected() {
    let (address, server, ticker) = setup().await;
    let (mut stale, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    send(
        &mut stale,
        ClientMessage::Hello {
            version: VERSION + 1,
        },
    )
    .await;
    assert!(matches!(
        receive(&mut stale).await,
        ServerMessage::Error { code: 426, .. }
    ));
    let mut invalid = open(address).await;
    send(
        &mut invalid,
        ClientMessage::Subscribe {
            region: Region {
                x: -1,
                y: 0,
                width: 1,
                height: 1,
            },
        },
    )
    .await;
    assert!(matches!(
        receive(&mut invalid).await,
        ServerMessage::Error { code: 400, .. }
    ));
    server.abort();
    ticker.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn http_health_replay_and_scenario_validation_use_authoritative_state() {
    let (address, server, ticker) = setup().await;
    let health = http(address, "GET", "/health");
    assert!(health.starts_with("HTTP/1.1 200"));
    assert!(health.contains("\"build\":\"test-build\""));
    assert!(health.contains("\"entities\":8000"));
    assert!(health.contains("\"tick_deadline_misses\":"));
    assert!(health.contains("\"terrain_cache\":{\"entries\":0"));
    assert!(health.contains("\"navigation_cache\":{\"entries\":0"));

    let replay = http(address, "GET", "/replay-hash?scenario=smoke&ticks=2");
    assert!(replay.starts_with("HTTP/1.1 200"));
    assert!(replay.contains("\"ticks\":2"));
    assert!(replay.contains("\"hash\":\""));
    assert!(
        http(address, "GET", "/replay-hash?scenario=missing&ticks=1").starts_with("HTTP/1.1 400")
    );
    assert!(
        http(address, "GET", "/replay-hash?scenario=smoke&ticks=65").starts_with("HTTP/1.1 400")
    );
    assert!(http(address, "POST", "/scenario/missing").starts_with("HTTP/1.1 400"));
    assert!(http(address, "POST", "/scenario/smoke").starts_with("HTTP/1.1 200"));
    server.abort();
    ticker.abort();
}
