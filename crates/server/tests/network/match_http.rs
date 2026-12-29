//! Starting a match over HTTP and joining its slots over WebSocket.
use super::Server;
use std::net::SocketAddr;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
pub(crate) const SECRET: &str = "test-match-secret-0123456789";

pub(crate) async fn server() -> Server {
    Server::start(Some(tempfile::tempdir().unwrap()), Some(SECRET)).await
}

pub(crate) async fn post(address: SocketAddr, secret: Option<&str>, body: &str) -> (u16, String) {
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
async fn startup_extras_have_a_memory_bound_without_a_gameplay_population_cap() {
    let server = server().await;
    let address = server.address;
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
