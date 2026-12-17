//! Gameplay sessions driven through the service, without a listening socket.
use aoe_core::{TileCoord, TileRect};
use aoe_protocol::{GameplayServerMessage, decode_gameplay_server, encode_gameplay_server};
use tokio::sync::mpsc;

mod economy;
mod scale_world;
mod slots;
mod wildlife;

type Rx = mpsc::Receiver<GameplayServerMessage>;

fn village_view() -> TileRect {
    TileRect::new(TileCoord::new(8000, 8000), TileCoord::new(8384, 8384))
}

fn drain(rx: &mut Rx) -> Vec<GameplayServerMessage> {
    std::iter::from_fn(|| rx.try_recv().ok()).collect()
}

fn on_wire(message: GameplayServerMessage) -> GameplayServerMessage {
    decode_gameplay_server(&encode_gameplay_server(&message).unwrap()).unwrap()
}
