//! Starting a match over HTTP and joining its slots over WebSocket.
use aoe_scenario::SMOKE;
use aoe_server::{AppState, Config, app};
use std::net::SocketAddr;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
const SECRET: &str = "test-match-secret-0123456789";

async fn server() -> SocketAddr {
    let packages = tempfile::tempdir().unwrap().keep();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let state = AppState::new(
        &Config {
            bind: address,
            scenario: SMOKE,
            tick_hz: 20,
            asset_pack: None,
            map_package_directory: Some(packages),
            open_map_package: None,
            map_worker: None,
            geodata_cache_directory: ".cache/geodata".into(),
        },
        "match-test",
    )
    .unwrap()
    .with_match_admin_token(SECRET);
    tokio::spawn(state.clone().run_ticks());
    tokio::spawn(async move { axum::serve(listener, app(state)).await.unwrap() });
    address
}

async fn post(address: SocketAddr, secret: Option<&str>, body: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(address).await.unwrap();
    let header = secret.map_or(String::new(), |s| {
        format!("X-AoeWorld-Admin-Token: {s}\r\n")
    });
    let request = format!(
        "POST /match HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\n{header}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut text = String::new();
    stream.read_to_string(&mut text).await.unwrap();
    let status = text.split_whitespace().nth(1).unwrap().parse().unwrap();
    (
        status,
        text.split("\r\n\r\n").nth(1).unwrap_or("").to_owned(),
    )
}

#[tokio::test]
async fn a_flat_match_seats_many_players_apart_on_connected_ground() {
    let address = server().await;
    let slots = ["ai"; 8].join("\",\"");
    let body = format!(r#"{{"flat":{{"tiles_per_side":300,"seed":2}},"slots":["{slots}"]}}"#);
    let (status, body) = post(address, Some(SECRET), &body).await;
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["tiles_per_side"], 300);
    let starts: Vec<(i64, i64)> = json["slots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|slot| {
            let tile = &slot["start_tile"];
            (tile[0].as_i64().unwrap(), tile[1].as_i64().unwrap())
        })
        .collect();
    assert_eq!(starts.len(), 8);
    for (i, a) in starts.iter().enumerate() {
        for b in &starts[i + 1..] {
            assert!((a.0 - b.0).abs().max((a.1 - b.1).abs()) >= 20, "{starts:?}");
        }
    }
    // Missing storage or a bad size is a client error, not a crash.
    let (status, _) = post(
        address,
        Some(SECRET),
        r#"{"flat":{"tiles_per_side":10},"slots":["ai"]}"#,
    )
    .await;
    assert_eq!(status, 400);
}

#[tokio::test]
async fn startup_extras_have_a_memory_bound_without_a_gameplay_population_cap() {
    let address = server().await;
    let rules = |extra: &str| {
        format!(r#"{{"flat":{{"tiles_per_side":300,"seed":2}},"slots":["human","ai"]{extra}}}"#)
    };
    let (status, body) = post(
        address,
        Some(SECRET),
        &rules(r#", "start_units":{"villagers":30,"militia":10}"#),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["seeded_units"], 80);
    assert_eq!(json["partial_starting_kits"], 0);
    let (status, body) = post(address, Some(SECRET), &rules("")).await;
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["seeded_units"], 0);
    // Setup allocation remains bounded independently of later unit training.
    let (status, body) = post(
        address,
        Some(SECRET),
        &rules(r#", "start_units":{"villagers":65533}"#),
    )
    .await;
    assert_eq!(status, 400, "{body}");
}

#[tokio::test]
async fn explicit_benchmark_starts_are_reproducible_over_http() {
    let address = server().await;
    let request = serde_json::json!({"flat":{"tiles_per_side":300,"seed":3},
        "seed":7,"slots":["ai","ai"],"start_tiles":[[60,60],[200,200]]});
    let mut prior = None;
    for _ in 0..2 {
        let (status, body) = post(address, Some(SECRET), &request.to_string()).await;
        assert_eq!(status, 200, "{body}");
        let doc: serde_json::Value = serde_json::from_str(&body).unwrap();
        let starts: Vec<_> = doc["slots"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["start_tile"].clone())
            .collect();
        if let Some(prior) = &prior {
            assert_eq!(prior, &starts);
        }
        prior = Some(starts);
        assert_eq!(doc["seed"], 7);
        assert!(doc["slots"][0]["main_land"].is_boolean());
    }
    let invalid = serde_json::json!({"flat":{"tiles_per_side":300,"seed":3},
        "slots":["ai","ai"],"start_tiles":[[60,60]]});
    assert_eq!(
        post(address, Some(SECRET), &invalid.to_string()).await.0,
        400
    );
}
