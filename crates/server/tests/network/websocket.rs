use super::{Server, Socket};
use aoe_core::Region;

use aoe_protocol::{ClientMessage, ServerMessage, VERSION, decode_server, encode_client};
use futures_util::{SinkExt, StreamExt};
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    time::Duration,
};
use tokio::time::timeout;
use tokio_tungstenite::{connect_async, tungstenite::Message};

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

#[tokio::test]
async fn stale_version_and_invalid_region_are_rejected() {
    let server = Server::start(None, None).await;
    let address = server.address;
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn replay_hash_validates_scenario_and_tick_limit() {
    let server = Server::start(None, None).await;
    let address = server.address;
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
}
