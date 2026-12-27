//! Compile the HTTP and WebSocket fixtures together. Each test still owns its server.
use aoe_scenario::SMOKE;
use aoe_server::{AppState, Config, app};
use std::{net::SocketAddr, path::PathBuf};
use tempfile::TempDir;
use tokio::{net::TcpListener, task::JoinHandle};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

mod gameplay;
mod match_http;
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
        let directory = packages.as_ref().map(|dir| dir.path().to_owned());
        let (listener, config) = Self::bind(directory).await;
        let mut state = AppState::new(&config, "test-build").expect("state");
        if let Some(token) = admin {
            state = state.with_match_admin_token(token);
        }
        Self::serve(listener, state, packages)
    }

    /// A game with 8,000 units of eight players on a small map, and no fog.
    async fn start_crowded() -> Self {
        let (listener, config) = Self::bind(None).await;
        let state = AppState::with_gameplay_population(&config, "test-build").expect("state");
        Self::serve(listener, state, None)
    }

    async fn bind(map_package_directory: Option<PathBuf>) -> (TcpListener, Config) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let config = Config {
            bind: listener.local_addr().unwrap(),
            scenario: SMOKE,
            tick_hz: 20,
            asset_pack: None,
            map_package_directory,
            open_map_package: None,
            map_worker: None,
            geodata_cache_directory: ".cache/geodata".into(),
        };
        (listener, config)
    }

    fn serve(listener: TcpListener, state: AppState, packages: Option<TempDir>) -> Self {
        let address = listener.local_addr().unwrap();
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
