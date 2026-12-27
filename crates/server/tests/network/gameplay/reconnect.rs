//! A player whose connection drops comes back while the game is busy: other
//! clients watch the same crowd and give orders without a pause.
use super::{Server, Socket, send};
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, PlayerId, TileRect, WorldPosition};
use aoe_protocol::{
    CommandResult, GAMEPLAY_VERSION, GameplayClientMessage, GameplayServerMessage, ResumeToken,
    decode_gameplay_server,
};
use futures_util::StreamExt;
use std::{
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{task::JoinSet, time::timeout};
use tokio_tungstenite::{connect_async, tungstenite::Message};

const BUSY_CLIENTS: i32 = 16;
const RETURNS: u32 = 4;
/// Orders the others must get through while the player is back, each time.
const ORDERS_MEANWHILE: u64 = 32;
/// Only a hang takes this long: an unoptimized server with a full crowd is slow.
const PATIENCE: Duration = Duration::from_secs(60);

async fn receive(socket: &mut Socket) -> GameplayServerMessage {
    let frame = timeout(PATIENCE, socket.next())
        .await
        .expect("the server went silent")
        .expect("the server closed the connection")
        .unwrap();
    let Message::Binary(bytes) = frame else {
        panic!("expected a binary gameplay frame, received {frame:?}")
    };
    decode_gameplay_server(&bytes).unwrap()
}

/// Connects, with the token of a held seat or without one, and returns the welcome.
async fn open(address: SocketAddr, token: Option<ResumeToken>) -> (Socket, GameplayServerMessage) {
    let connect = connect_async(format!("ws://{address}/game/ws"));
    let (mut socket, _) = timeout(PATIENCE, connect).await.unwrap().unwrap();
    let hello = GameplayClientMessage::Hello {
        version: GAMEPLAY_VERSION,
        resume_token: token,
    };
    send(&mut socket, hello).await;
    let welcome = receive(&mut socket).await;
    (socket, welcome)
}

async fn subscribe(socket: &mut Socket, region: TileRect) {
    let subscribe = GameplayClientMessage::Subscribe {
        revision: 1,
        region,
        unit_zoom: true,
    };
    send(socket, subscribe).await;
}

/// The whole first view: its tick, and the units in it that the seat commands.
async fn first_view(socket: &mut Socket) -> (u64, Vec<(EntityId, WorldPosition)>) {
    match receive(socket).await {
        GameplayServerMessage::Snapshot {
            revision: 1,
            tick,
            units,
            ..
        } => {
            let own = units.iter().filter(|unit| unit.player == PlayerId(0));
            (tick.0, own.map(|unit| (unit.id, unit.position)).collect())
        }
        other => panic!("a new connection gets the whole view first, not {other:?}"),
    }
}

async fn order(socket: &mut Socket, sequence: u64, (id, from): (EntityId, WorldPosition)) {
    // There and back, so that the units stay in view and keep moving.
    let step = if sequence.is_multiple_of(2) { 0 } else { 3 };
    let move_order = GameplayClientMessage::MoveOrder {
        attack_move: false,
        sequence,
        entity_id: id,
        destination: WorldPosition::new(from.x + step * FIXED_SUBUNITS_PER_TILE, from.y),
    };
    send(socket, move_order).await;
}

/// Orders its units about, one order after the other, until it is stopped.
async fn keep_busy(address: SocketAddr, index: i32, accepted: Arc<AtomicU64>) {
    let (mut socket, _) = open(address, None).await;
    subscribe(
        &mut socket,
        TileRect::from_xywh(index * 40, index * 40, 200, 200),
    )
    .await;
    let (_, units) = first_view(&mut socket).await;
    assert!(!units.is_empty(), "client {index} sees none of its units");
    for (sequence, unit) in (1..).zip(units.iter().cycle()) {
        order(&mut socket, sequence, *unit).await;
        loop {
            if let GameplayServerMessage::CommandAck {
                sequence: answered,
                result,
                ..
            } = receive(&mut socket).await
            {
                assert_eq!(answered, sequence, "client {index} lost an answer");
                if result == CommandResult::Accepted {
                    accepted.fetch_add(1, Ordering::Relaxed);
                }
                break;
            }
        }
    }
}

/// Plays until the other clients got through their orders. Returns the last tick seen.
async fn play_on(socket: &mut Socket, since: u64, accepted: &AtomicU64) -> u64 {
    let goal = accepted.load(Ordering::Relaxed) + ORDERS_MEANWHILE;
    let (mut seen, mut ticks) = (since, 0);
    while ticks < 2 || accepted.load(Ordering::Relaxed) < goal {
        if let GameplayServerMessage::Tick {
            revision: 1, tick, ..
        } = receive(socket).await
        {
            assert!(tick.0 > seen, "tick {} came after {seen}", tick.0);
            seen = tick.0;
            ticks += 1;
        }
    }
    seen
}

fn seat(welcome: &GameplayServerMessage) -> (ResumeToken, EntityId) {
    match welcome {
        GameplayServerMessage::Welcome {
            resume_token,
            primary_unit_id,
            ..
        } => (*resume_token, *primary_unit_id),
        other => panic!("expected a welcome, received {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_player_comes_back_to_the_same_seat_while_other_clients_keep_the_game_busy() {
    let server = Server::start_crowded().await;
    let address = server.address;
    let accepted = Arc::new(AtomicU64::new(0));
    let mut others = JoinSet::new();
    for index in 0..BUSY_CLIENTS {
        others.spawn(keep_busy(address, index, accepted.clone()));
    }

    let region = TileRect::from_xywh(0, 0, 200, 200);
    let (mut player, welcome) = open(address, None).await;
    let held = seat(&welcome);
    subscribe(&mut player, region).await;
    let (tick, _) = first_view(&mut player).await;
    let mut seen = play_on(&mut player, tick, &accepted).await;

    for round in 0..RETURNS {
        // Half of the time the page says goodbye, half of the time the line just breaks.
        if round % 2 == 0 {
            player.close(None).await.unwrap();
        }
        drop(player);
        let welcome;
        (player, welcome) = open(address, Some(held.0)).await;
        assert_eq!(seat(&welcome), held, "return {round} took another seat");
        subscribe(&mut player, region).await;
        let (tick, units) = first_view(&mut player).await;
        assert!(
            tick >= seen,
            "return {round} went back from {seen} to {tick}"
        );
        // The new connection commands the seat's units, and orders start at one again.
        order(&mut player, 1, units[0]).await;
        loop {
            match receive(&mut player).await {
                GameplayServerMessage::CommandAck {
                    sequence, result, ..
                } => {
                    assert_eq!((sequence, result), (1, CommandResult::Accepted));
                    break;
                }
                GameplayServerMessage::Tick { tick, .. } => seen = tick.0,
                _ => {}
            }
        }
        seen = play_on(&mut player, seen.max(tick), &accepted).await;
        if let Some(ended) = others.try_join_next() {
            panic!("a busy client stopped during return {round}: {ended:?}");
        }
    }
}
