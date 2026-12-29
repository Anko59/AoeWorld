//! Compile the HTTP and WebSocket fixtures together. Each test still owns its server.
use aoe_scenario::SMOKE;
use aoe_server::{AppState, Config, app};
use std::net::SocketAddr;
use tempfile::TempDir;
use tokio::{net::TcpListener, task::JoinHandle};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

mod gameplay;
mod match_http;
mod open_map;
#[path = "../service/mod.rs"]
mod service;
mod static_files;
mod websocket;

type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

struct Server {
    address: SocketAddr,
    listener: JoinHandle<()>,
    ticker: JoinHandle<()>,
    _packages: Option<TempDir>,
}

impl Server {
    async fn start(packages: Option<TempDir>, admin: Option<&str>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let config = Config {
            bind: address,
            scenario: SMOKE,
            tick_hz: 20,
            asset_pack: None,
            map_package_directory: packages.as_ref().map(|dir| dir.path().to_owned()),
            open_map_package: None,
            map_worker: None,
            geodata_cache_directory: ".cache/geodata".into(),
        };
        let mut state = AppState::new(&config, "test-build").expect("state");
        if let Some(token) = admin {
            state = state.with_match_admin_token(token);
        }
        let ticker = tokio::spawn(state.clone().run_ticks());
        let listener = tokio::spawn(async move {
            axum::serve(listener, app(state)).await.unwrap();
        });
        Self {
            address,
            listener,
            ticker,
            _packages: packages,
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.listener.abort();
        self.ticker.abort();
    }
}
