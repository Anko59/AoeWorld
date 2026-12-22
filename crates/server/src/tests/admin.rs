//! Live administration exercises the same HTTP auth and session delivery paths.
use super::*;
use crate::{GameplayService, app};
use aoe_core::{PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};
use aoe_protocol::{GameplayServerMessage as M, encode_gameplay_server};
use aoe_simulation::GameWorld;
use serde_json::{Value, json};
use std::path::PathBuf;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

const SECRET: &str = "admin-observability-test-secret";

mod client_perf_tests;
mod client_stop_tests;
mod order_demand_tests;

struct Server {
    address: SocketAddr,
    state: AppState,
    task: JoinHandle<()>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn server(gameplay: GameplayService, secret: bool) -> Server {
    server_with_match_data(gameplay, secret, None).await
}

async fn server_with_match_data(
    gameplay: GameplayService,
    secret: bool,
    map_package_directory: Option<PathBuf>,
) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let mut state = AppState::new(
        &Config {
            bind: address,
            scenario: SMOKE,
            tick_hz: 20,
            asset_pack: None,
            map_package_directory,
            open_map_package: None,
            map_worker: None,
            geodata_cache_directory: ".cache/geodata".into(),
        },
        "admin-test",
    )
    .unwrap();
    state.gameplay = std::sync::Arc::new(tokio::sync::RwLock::new(gameplay));
    // Clear any inherited AOE_MATCH_TOKEN before testing disabled administration.
    state.match_admin_token = secret.then(|| SECRET.into());
    let served = state.clone();
    let task = tokio::spawn(async move { axum::serve(listener, app(served)).await.unwrap() });
    Server {
        address,
        state,
        task,
    }
}

async fn request(
    server: &Server,
    method: &str,
    path: &str,
    secret: Option<&str>,
    body: &str,
) -> (u16, Value) {
    tokio::time::timeout(Duration::from_secs(5), async {
        let mut stream = TcpStream::connect(server.address).await.unwrap();
        let header = secret.map_or_else(String::new, |s| format!("X-AoeWorld-Admin-Token: {s}\r\n"));
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\n{header}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        let status = response.split_whitespace().nth(1).unwrap().parse().unwrap();
        let body = response.split_once("\r\n\r\n").unwrap().1;
        (status, serde_json::from_str(body).unwrap_or_else(|_| json!(body)))
    })
    .await
    .expect("admin request completed")
}

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn villages() -> GameplayService {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let first = world
        .initialize_village(PlayerId(0), TileCoord::new(32, 32))
        .unwrap();
    let second = world
        .initialize_village(PlayerId(1), TileCoord::new(180, 180))
        .unwrap();
    GameplayService::from_scale_world_slots(
        world,
        [(PlayerId(0), first, true), (PlayerId(1), second, false)],
    )
}

#[tokio::test]
async fn every_admin_endpoint_requires_the_configured_secret() {
    for enabled in [false, true] {
        let server = server(villages(), enabled).await;
        for secret in [None, Some("wrong"), Some(SECRET)] {
            if enabled && secret == Some(SECRET) {
                continue;
            }
            for (method, path, body) in [
                ("GET", "/admin/match", ""),
                ("GET", "/admin/match/players/0", ""),
                ("GET", "/admin/perf", ""),
            ] {
                let (status, body) = request(&server, method, path, secret, body).await;
                assert_eq!(status, 403, "{method} {path}: {body}");
            }
        }
    }
}

#[tokio::test]
async fn player_details_page_entities_and_reject_unbounded_limits() {
    let server = server(villages(), true).await;
    let mut ids = std::collections::BTreeSet::new();
    let mut categories = std::collections::BTreeSet::new();
    for offset in [0, 2, 4] {
        let path = format!("/admin/match/players/1?offset={offset}&limit=2");
        let (status, body) = request(&server, "GET", &path, Some(SECRET), "").await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["id"], 1);
        assert_eq!(body["offset"], offset);
        assert_eq!(body["limit"], 2);
        // The village's five entities and the AI seat's start-kit Steward (#1976).
        assert_eq!(body["total"], 6);
        let entities = body["entities"].as_array().unwrap();
        assert_eq!(entities.len(), 2);
        assert_eq!(
            body["next_offset"],
            if offset == 4 {
                Value::Null
            } else {
                json!(offset + 2)
            }
        );
        for entity in entities {
            assert!(
                ids.insert(entity["id"].as_u64().unwrap()),
                "duplicate entity {entity}"
            );
            categories.insert(entity["category"].as_str().unwrap().to_owned());
            assert!(entity["kind"].as_str().is_some());
            assert!(
                entity["position"]["x"].as_f64().unwrap() > 100.0,
                "wrong player's position: {entity}"
            );
            assert!(entity["position"]["y"].as_f64().unwrap() > 100.0);
            assert!(entity["task"].as_str().is_some());
        }
    }
    assert_eq!(
        categories.into_iter().collect::<Vec<_>>(),
        ["building", "unit"]
    );
    for query in ["limit=0", "limit=501", "limit=4294967295"] {
        let path = format!("/admin/match/players/1?{query}");
        assert_eq!(
            request(&server, "GET", &path, Some(SECRET), "").await.0,
            400
        );
    }
    assert_eq!(
        request(&server, "GET", "/admin/match/players/99", Some(SECRET), "")
            .await
            .0,
        404
    );
    let (_, empty) = request(
        &server,
        "GET",
        "/admin/match/players/1?offset=999999",
        Some(SECRET),
        "",
    )
    .await;
    assert!(empty["entities"].as_array().unwrap().is_empty());
}
