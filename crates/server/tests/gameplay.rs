use aoe_core::{EntityId, TileCoord, TileRect, WorldPosition};
use aoe_protocol::{
    CommandResult, GAMEPLAY_VERSION, GameplayClientMessage, GameplayServerMessage, ResumeToken,
    decode_gameplay_server, encode_gameplay_client,
};
use aoe_scenario::SMOKE;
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

#[cfg(test)]
#[path = "gameplay/subscription.rs"]
mod subscription;

#[path = "gameplay/start_fixture.rs"]
mod start_fixture;

async fn setup() -> (SocketAddr, JoinHandle<()>, JoinHandle<()>) {
    setup_with_directory(None).await
}

async fn setup_with_directory(
    directory: Option<std::path::PathBuf>,
) -> (SocketAddr, JoinHandle<()>, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let state = AppState::new(
        &Config {
            bind: address,
            scenario: SMOKE,
            tick_hz: 20,
            asset_pack: None,
            map_package_directory: directory,
            open_map_package: None,
            map_worker: None,
            geodata_cache_directory: ".cache/geodata".into(),
        },
        "game-test",
    )
    .expect("state");
    let ticker = tokio::spawn(state.clone().run_ticks());
    let server = tokio::spawn(async move {
        axum::serve(listener, app(state)).await.unwrap();
    });
    (address, server, ticker)
}

async fn send(socket: &mut Socket, message: GameplayClientMessage) {
    socket
        .send(Message::Binary(
            encode_gameplay_client(&message).unwrap().into(),
        ))
        .await
        .unwrap();
}

async fn receive(socket: &mut Socket) -> GameplayServerMessage {
    let frame = timeout(Duration::from_secs(2), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let Message::Binary(bytes) = frame else {
        panic!("expected binary gameplay frame")
    };
    decode_gameplay_server(&bytes).unwrap()
}

async fn assert_command_ack(socket: &mut Socket, sequence: u64, expected: CommandResult) {
    timeout(Duration::from_secs(2), async {
        loop {
            match receive(socket).await {
                GameplayServerMessage::CommandAck {
                    sequence: actual,
                    result,
                    ..
                } => {
                    assert_eq!((actual, result), (sequence, expected));
                    break;
                }
                GameplayServerMessage::Tick { .. }
                | GameplayServerMessage::WildlifeState { .. }
                | GameplayServerMessage::FogState(_)
                | GameplayServerMessage::Projectiles { .. }
                | GameplayServerMessage::Holdings { .. }
                | GameplayServerMessage::OfficeZone { .. } => {}
                GameplayServerMessage::Diplomacy(view) if view.revision == 1 => {}
                other => {
                    panic!("unexpected frame while awaiting command acknowledgement: {other:?}")
                }
            }
        }
    })
    .await
    .expect("command acknowledgement within two seconds");
}

async fn open(address: SocketAddr, token: Option<ResumeToken>) -> (Socket, GameplayServerMessage) {
    let (mut socket, _) = connect_async(format!("ws://{address}/game/ws"))
        .await
        .unwrap();
    send(
        &mut socket,
        GameplayClientMessage::Hello {
            version: GAMEPLAY_VERSION,
            resume_token: token,
        },
    )
    .await;
    let welcome = receive(&mut socket).await;
    (socket, welcome)
}

#[tokio::test]
async fn gameplay_protocol_seven_handshake_is_rejected_by_version_eight() {
    let (address, server, ticker) = setup().await;
    let (mut stale, _) = connect_async(format!("ws://{address}/game/ws"))
        .await
        .expect("connect gameplay websocket");
    send(
        &mut stale,
        GameplayClientMessage::Hello {
            version: GAMEPLAY_VERSION - 1,
            resume_token: None,
        },
    )
    .await;
    assert!(matches!(
        receive(&mut stale).await,
        GameplayServerMessage::Error { code: 426, .. }
    ));
    server.abort();
    ticker.abort();
}

fn http_json(address: SocketAddr, path: &str, body: &str) -> String {
    let mut stream = TcpStream::connect(address).expect("connect HTTP");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("read timeout");
    write!(
        stream,
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .expect("request");
    stream.flush().expect("flush");
    let mut result = String::new();
    stream.read_to_string(&mut result).expect("response");
    result
}

fn http_json_as_controller(
    address: SocketAddr,
    path: &str,
    body: &str,
    token: ResumeToken,
) -> String {
    let token = token
        .0
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let mut stream = TcpStream::connect(address).expect("connect HTTP");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("read timeout");
    write!(
        stream,
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nX-AoeWorld-Controller-Token: {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .expect("request");
    stream.flush().expect("flush");
    let mut result = String::new();
    stream.read_to_string(&mut result).expect("response");
    result
}

#[tokio::test]
async fn controller_owns_orders_and_reconnects_with_a_resume_token() {
    let (address, server, ticker) = setup().await;
    let (mut controller, welcome) = open(address, None).await;
    let GameplayServerMessage::Welcome {
        primary_unit_id,
        resume_token: token,
        ..
    } = welcome
    else {
        panic!("first client must be welcomed")
    };
    let center = TileRect::new(TileCoord::new(8_000, 8_000), TileCoord::new(8_384, 8_384));
    send(
        &mut controller,
        GameplayClientMessage::Subscribe {
            revision: 1,
            region: center,
            unit_zoom: false,
        },
    )
    .await;
    let GameplayServerMessage::Snapshot {
        revision: 1, units, ..
    } = receive(&mut controller).await
    else {
        panic!("controller snapshot")
    };
    assert!(units.iter().any(|unit| unit.id == primary_unit_id));
    assert!(matches!(
        receive(&mut controller).await,
        GameplayServerMessage::WildlifeState { revision: 1, .. }
    ));
    assert!(matches!(receive(&mut controller).await,
        GameplayServerMessage::FogState(state) if state.revision == 1));
    assert!(matches!(receive(&mut controller).await,
        GameplayServerMessage::Projectiles { revision: 1, projectiles, .. } if projectiles.is_empty()));

    // A second page is a full player of the same seat: its own order stream
    // is accepted, never demoted to an observer.
    let (mut second, welcome) = open(address, None).await;
    assert!(matches!(
        welcome,
        GameplayServerMessage::Welcome { resume_token, primary_unit_id: unit, .. }
            if resume_token == token && unit == primary_unit_id
    ));
    send(
        &mut second,
        GameplayClientMessage::MoveOrder {
            attack_move: false,
            sequence: 1,
            entity_id: primary_unit_id,
            destination: WorldPosition::new(8_388_608, 8_388_608),
        },
    )
    .await;
    assert_command_ack(&mut second, 1, CommandResult::Accepted).await;

    send(
        &mut controller,
        GameplayClientMessage::MoveOrder {
            attack_move: false,
            sequence: 1,
            entity_id: primary_unit_id,
            destination: WorldPosition::new(8_389_632, 8_388_608),
        },
    )
    .await;
    assert_command_ack(&mut controller, 1, CommandResult::Accepted).await;
    send(
        &mut second,
        GameplayClientMessage::MoveOrder {
            attack_move: false,
            sequence: 2,
            entity_id: primary_unit_id,
            destination: WorldPosition::new(-1, 0),
        },
    )
    .await;
    assert_command_ack(&mut second, 2, CommandResult::RejectedInvalidDestination).await;
    send(
        &mut controller,
        GameplayClientMessage::MoveOrder {
            attack_move: false,
            sequence: 2,
            entity_id: EntityId(999_999),
            destination: WorldPosition::new(8_389_632, 8_388_608),
        },
    )
    .await;
    assert_command_ack(&mut controller, 2, CommandResult::RejectedUnknownEntity).await;
    send(
        &mut controller,
        GameplayClientMessage::MoveOrder {
            attack_move: false,
            sequence: 3,
            entity_id: primary_unit_id,
            destination: WorldPosition::new(-1, 0),
        },
    )
    .await;
    assert_command_ack(
        &mut controller,
        3,
        CommandResult::RejectedInvalidDestination,
    )
    .await;
    drop(controller);
    let (_replacement, welcome) = open(address, Some(token)).await;
    assert!(matches!(
        welcome,
        GameplayServerMessage::Welcome { resume_token, .. } if resume_token == token
    ));
    server.abort();
    ticker.abort();
}

#[tokio::test]
async fn gameplay_rejects_obsolete_revisions_and_invalid_regions() {
    let (address, server, ticker) = setup().await;
    let (mut socket, _) = open(address, None).await;
    send(
        &mut socket,
        GameplayClientMessage::Subscribe {
            revision: 1,
            region: TileRect::new(TileCoord::new(0, 0), TileCoord::new(1, 1)),
            unit_zoom: false,
        },
    )
    .await;
    assert!(matches!(
        receive(&mut socket).await,
        GameplayServerMessage::Snapshot { revision: 1, .. }
    ));
    assert!(matches!(receive(&mut socket).await,
        GameplayServerMessage::WildlifeState { revision: 1, animals, .. } if animals.iter().all(|a| a.owner == Some(aoe_core::PlayerId(0)))));
    assert!(matches!(receive(&mut socket).await,
        GameplayServerMessage::FogState(state) if state.revision == 1 && state.tiles == [0]));
    assert!(matches!(receive(&mut socket).await,
        GameplayServerMessage::Projectiles { revision: 1, projectiles, .. } if projectiles.is_empty()));
    send(
        &mut socket,
        GameplayClientMessage::Subscribe {
            revision: 1,
            region: TileRect::new(TileCoord::new(0, 0), TileCoord::new(2, 2)),
            unit_zoom: false,
        },
    )
    .await;
    subscription::receive_error(&mut socket, 409).await;
    send(
        &mut socket,
        GameplayClientMessage::Subscribe {
            revision: 2,
            region: TileRect::new(TileCoord::new(0, 0), TileCoord::new(513, 1)),
            unit_zoom: false,
        },
    )
    .await;
    subscription::receive_error(&mut socket, 400).await;
    server.abort();
    ticker.abort();
}

#[tokio::test]
async fn map_activation_keeps_existing_gameplay_when_no_land_start_exists() {
    let directory = tempfile::tempdir().unwrap();
    let hash = start_fixture::ocean_package(directory.path());
    let path = format!("/maps/{hash}");
    let (address, server, ticker) =
        setup_with_directory(Some(directory.path().to_path_buf())).await;
    let (mut controller, welcome) = open(address, None).await;
    let GameplayServerMessage::Welcome {
        world_id: previous_world_id,
        resume_token: token,
        ..
    } = welcome
    else {
        panic!("welcome");
    };
    send(
        &mut controller,
        GameplayClientMessage::Subscribe {
            revision: 1,
            region: TileRect::new(TileCoord::new(0, 0), TileCoord::new(32, 32)),
            unit_zoom: false,
        },
    )
    .await;
    assert!(matches!(
        receive(&mut controller).await,
        GameplayServerMessage::Snapshot { .. }
    ));
    let request = "{}".to_owned();
    let unauthorized_request = request.clone();
    let unauthorized_path = path.clone();
    let response = tokio::task::spawn_blocking(move || {
        http_json(address, &unauthorized_path, &unauthorized_request)
    })
    .await
    .expect("response");
    assert!(response.starts_with("HTTP/1.1 403"));
    let response = tokio::task::spawn_blocking(move || {
        http_json_as_controller(address, &path, &request, token)
    })
    .await
    .expect("response");
    assert!(response.starts_with("HTTP/1.1 200"));
    let body = response.split_once("\r\n\r\n").expect("HTTP body").1;
    let activation = serde_json::from_str::<serde_json::Value>(body).expect("activation JSON");
    assert_eq!(activation["start_available"], false);
    assert_eq!(activation["message"], "no suitable land start.");
    // A second page is a full player too: it may create maps while the first
    // page stays connected.
    let (_second, welcome) = open(address, None).await;
    let GameplayServerMessage::Welcome {
        world_id,
        resume_token: second_token,
        map_content_hash: None,
        map_metadata: None,
        ..
    } = welcome
    else {
        panic!("existing gameplay must remain active");
    };
    assert_eq!(world_id, previous_world_id);
    let second_path = format!("/maps/{hash}");
    let response = tokio::task::spawn_blocking(move || {
        http_json_as_controller(address, &second_path, "{}", second_token)
    })
    .await
    .expect("response");
    assert!(response.starts_with("HTTP/1.1 200"));
    server.abort();
    ticker.abort();
}

#[allow(dead_code)]
fn _entity_id_is_wire_stable(id: EntityId) -> u32 {
    id.0
}
