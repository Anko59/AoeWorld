//! A player whose connection drops comes back while the game is busy: other
//! clients in another seat give orders without a pause.
use super::{Socket, send};
use crate::match_http::{SECRET, post, server};
use aoe_core::{EntityId, TileRect, WorldPosition};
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

const BUSY_CLIENTS: u32 = 16;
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

/// A seat that a connection holds: its token and first unit.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Seat {
    token: ResumeToken,
    unit: EntityId,
}

fn seat(welcome: &GameplayServerMessage) -> Seat {
    match welcome {
        GameplayServerMessage::Welcome {
            resume_token,
            primary_unit_id,
            ..
        } => Seat {
            token: *resume_token,
            unit: *primary_unit_id,
        },
        other => panic!("expected a welcome, received {other:?}"),
    }
}

/// Looks at `region`. Returns the tick of the first view and the seat's own units in it.
async fn first_view(
    socket: &mut Socket,
    region: TileRect,
    seat: Seat,
) -> (u64, Vec<(EntityId, WorldPosition)>) {
    let subscribe = GameplayClientMessage::Subscribe {
        revision: 1,
        region,
        unit_zoom: true,
    };
    send(socket, subscribe).await;
    match receive(socket).await {
        GameplayServerMessage::Snapshot {
            revision: 1,
            tick,
            units,
            ..
        } => {
            let first = units.iter().find(|unit| unit.id == seat.unit);
            let player = first.expect("the seat's first unit is in view").player;
            let own = units.iter().filter(|unit| unit.player == player);
            (tick.0, own.map(|unit| (unit.id, unit.position)).collect())
        }
        other => panic!("a new connection gets the whole view first, not {other:?}"),
    }
}

/// Sends one unit to the place where another one stood: the ground there can be walked on.
async fn order(socket: &mut Socket, sequence: u64, units: &[(EntityId, WorldPosition)]) {
    let unit = |index: u64| units[index as usize % units.len()];
    let move_order = GameplayClientMessage::MoveOrder {
        attack_move: false,
        sequence,
        entity_id: unit(sequence).0,
        destination: unit(sequence + 1).1,
    };
    send(socket, move_order).await;
}

/// Orders the units of a seat about, one order after the other, until it is stopped.
async fn keep_busy(address: SocketAddr, held: Seat, region: TileRect, accepted: Arc<AtomicU64>) {
    let (mut socket, welcome) = open(address, Some(held.token)).await;
    assert_eq!(seat(&welcome), held);
    let (_, units) = first_view(&mut socket, region, held).await;
    for sequence in 1.. {
        order(&mut socket, sequence, &units).await;
        loop {
            if let GameplayServerMessage::CommandAck {
                sequence: answered,
                result,
                ..
            } = receive(&mut socket).await
            {
                assert_eq!(answered, sequence, "a busy client lost an answer");
                if result == CommandResult::Accepted {
                    accepted.fetch_add(1, Ordering::Relaxed);
                }
                break;
            }
        }
    }
}

struct Others {
    clients: JoinSet<()>,
    accepted: Arc<AtomicU64>,
}

impl Others {
    /// Receives until two ticks came and the others got through their orders.
    /// Returns the last tick seen. Fails at once when one of the others stops.
    async fn play_on(&mut self, player: &mut Socket, since: u64) -> u64 {
        let goal = self.accepted.load(Ordering::Relaxed) + ORDERS_MEANWHILE;
        let (mut seen, mut ticks) = (since, 0);
        let play = async {
            while ticks < 2 || self.accepted.load(Ordering::Relaxed) < goal {
                let message = tokio::select! {
                    ended = self.clients.join_next() => panic!("a busy client stopped: {ended:?}"),
                    message = receive(player) => message,
                };
                if let GameplayServerMessage::Tick {
                    revision: 1, tick, ..
                } = message
                {
                    assert!(tick.0 > seen, "tick {} came after {seen}", tick.0);
                    seen = tick.0;
                    ticks += 1;
                }
            }
        };
        (timeout(PATIENCE, play).await).expect("the others get their orders through");
        seen
    }
}

/// Starts a match with three seats for people and returns what each start looks like.
async fn start_match(address: SocketAddr) -> Vec<TileRect> {
    let rules = r#"{"flat":{"tiles_per_side":300,"seed":2},"slots":["human","human","human"],
        "start_units":{"villagers":30,"militia":300}}"#;
    let (status, body) = post(address, Some(SECRET), rules).await;
    assert_eq!(status, 200, "{body}");
    let game: serde_json::Value = serde_json::from_str(&body).unwrap();
    let edge = |tile: &serde_json::Value| (tile.as_i64().unwrap() as i32 - 50).clamp(0, 200);
    let slots = game["slots"].as_array().unwrap().iter();
    slots
        .map(|slot| &slot["start_tile"])
        .map(|tile| TileRect::from_xywh(edge(&tile[0]), edge(&tile[1]), 100, 100))
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_player_comes_back_to_the_same_seat_while_other_clients_keep_the_game_busy() {
    let server = server().await;
    let address = server.address;
    let regions = start_match(address).await;

    // The first seat becomes free again and stays free: whoever comes without a valid
    // token gets it. So only the token leads the player back to the second seat.
    let (mut guest, welcome) = open(address, None).await;
    let free = seat(&welcome);
    let (mut player, welcome) = open(address, None).await;
    let held = seat(&welcome);
    let (third, welcome) = open(address, None).await;
    let busy = seat(&welcome);
    assert!(free != held && held != busy && busy != free);
    guest.close(None).await.unwrap();

    let accepted = Arc::new(AtomicU64::new(0));
    let mut clients = JoinSet::new();
    for _ in 0..BUSY_CLIENTS {
        clients.spawn(keep_busy(address, busy, regions[2], accepted.clone()));
    }
    let mut others = Others { clients, accepted };
    let (tick, _) = first_view(&mut player, regions[1], held).await;
    let mut seen = others.play_on(&mut player, tick).await;
    drop(third);

    for round in 0..RETURNS {
        // Half of the time the page says goodbye, half of the time the line just breaks.
        if round % 2 == 0 {
            player.close(None).await.unwrap();
        }
        drop(player);
        let (stranger, welcome) = open(address, None).await;
        assert_eq!(seat(&welcome), free, "a stranger gets the free seat");
        drop(stranger);

        let welcome;
        (player, welcome) = open(address, Some(held.token)).await;
        assert_eq!(seat(&welcome), held, "return {round} took another seat");
        let (tick, units) = first_view(&mut player, regions[1], held).await;
        assert!(
            tick >= seen,
            "return {round} went back from {seen} to {tick}"
        );
        seen = tick;
        // The new connection commands the seat's units, and orders start at one again.
        order(&mut player, 1, &units).await;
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
        seen = others.play_on(&mut player, seen).await;
    }
}
