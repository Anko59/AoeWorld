//! The scripted person of a headless match (#1109, step 3): slot 0 watches the
//! game the way a browser does and gives a few orders. Everything it does is
//! decided by the tick number, never by the clock, so two runs of one match
//! stay the same game.
//!
//! It joins through `GameplayService::register`, the call a browser's `Hello`
//! makes, with an in-memory channel in place of the socket. Its subscription
//! and its orders take the same `subscribe` and `queue_move` a socket's
//! requests do, and its order budget counts game ticks like an AI seat's.
use crate::GameplayService;
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect, WorldPosition};
use aoe_protocol::{GameplayServerMessage, encode_gameplay_server};
use std::sync::Arc;
use tokio::sync::{Mutex, mpsc, oneshot};

/// The camera moves every this many ticks (3 s of game at 10 ticks per second).
const CAMERA_EVERY: u64 = 30;
/// What a 1920x1080 page shows at the default zoom, in tiles.
const VIEW: (i32, i32) = (64, 36);
/// How far from home the camera looks around, in tiles.
const LOOK_AROUND: i32 = 40;
/// Move orders every this many ticks (30 s of game), each to the units of one
/// selection: the person drags a box around this many.
const ORDERS_EVERY: u64 = 300;
const SELECTION: usize = 4;
/// Messages the channel holds. The caller drains it after every tick; a socket
/// writes concurrently, so this only has to hold one tick's worth.
const CHANNEL: usize = 1024;

/// What the person received: messages and their encoded bytes, as a socket
/// would have written them.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Delivered {
    pub messages: u64,
    pub bytes: u64,
}

impl Delivered {
    pub fn add(&mut self, other: Self) {
        self.messages += other.messages;
        self.bytes += other.bytes;
    }
}

pub(super) struct Human {
    session: u64,
    player: PlayerId,
    home: TileCoord,
    receiver: Arc<Mutex<mpsc::Receiver<GameplayServerMessage>>>,
    pub(super) watch_all: bool,
    revision: u64,
    sequence: u64,
    orders: u64,
}

/// The camera at `tick`: home, then each of the eight directions around it in
/// turn, kept inside the map.
fn camera(tick: u64, home: TileCoord, width: i32, height: i32) -> TileRect {
    const AROUND: [(i32, i32); 9] = [
        (0, 0),
        (0, -1),
        (1, -1),
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
    ];
    let (dx, dy) = AROUND[((tick / CAMERA_EVERY) % AROUND.len() as u64) as usize];
    let (w, h) = (VIEW.0.min(width), VIEW.1.min(height));
    let x = (home.x + dx * LOOK_AROUND - w / 2).clamp(0, width - w);
    let y = (home.y + dy * LOOK_AROUND - h / 2).clamp(0, height - h);
    TileRect::from_xywh(x, y, w, h)
}

impl Human {
    /// Takes slot 0, the human seat, as a browser's `Hello` would.
    pub(super) async fn join(gameplay: &GameplayService) -> Self {
        let (sender, receiver) = mpsc::channel(CHANNEL);
        let (session, welcome) = gameplay.register(None, sender.clone()).await;
        let primary = match welcome {
            GameplayServerMessage::Welcome {
                primary_unit_id, ..
            } => primary_unit_id,
            _ => EntityId(0),
        };
        // The socket handler forwards the welcome through the same channel.
        let _ = sender.try_send(welcome);
        gameplay.start_command_clock(session).await;
        let (player, home) = gameplay
            .inspect_scale_world(|world| {
                world
                    .unit(primary)
                    .map_or((PlayerId(0), TileCoord::new(0, 0)), |unit| {
                        (unit.player, unit.position.tile_floor())
                    })
            })
            .await;
        Self {
            session,
            player,
            home,
            receiver: Arc::new(Mutex::new(receiver)),
            watch_all: false,
            revision: 0,
            sequence: 0,
            orders: 0,
        }
    }

    /// Before the tick: the camera and the orders this tick calls for.
    pub(super) async fn act(&mut self, gameplay: &GameplayService) {
        let (tick, width, height) = gameplay
            .inspect_scale_world(|world| {
                let config = world.config();
                (world.tick().0, config.width_tiles, config.height_tiles)
            })
            .await;
        if tick % CAMERA_EVERY == 0 {
            self.revision += 1;
            let region = camera(tick, self.home, width, height);
            let started = std::time::Instant::now();
            gameplay
                .subscribe(self.session, self.revision, region, true)
                .await;
            crate::gameplay::probe::handoff::work("camera", started);
            if self.watch_all {
                // Widen simulation detail while keeping the camera's normal delivery and orders.
                gameplay
                    .human_views
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .insert(
                        self.session,
                        aoe_simulation::HumanView {
                            player: self.player,
                            region: TileRect::from_xywh(0, 0, width, height),
                            unit_zoom: true,
                        },
                    );
            }
        }
        if tick > 0 && tick % ORDERS_EVERY == 0 {
            self.order(gameplay, tick, width, height).await;
        }
    }

    /// Sends a few of its units, lowest ids first, to where the camera looks.
    async fn order(&mut self, gameplay: &GameplayService, tick: u64, width: i32, height: i32) {
        let player = self.player;
        let mut units: Vec<EntityId> = gameplay
            .inspect_scale_world(|world| {
                world
                    .units()
                    .filter(|unit| unit.player == player)
                    .map(|unit| unit.id)
                    .collect()
            })
            .await;
        units.sort_unstable();
        let view = camera(tick, self.home, width, height);
        let centre = TileCoord::new(
            view.min.x + view.width() / 2,
            view.min.y + view.height() / 2,
        );
        let Ok(destination) = WorldPosition::from_tile_center(centre) else {
            return;
        };
        let selection = &units[..units.len().min(SELECTION)];
        for &unit in selection {
            self.sequence += 1;
            gameplay
                .queue_move(self.session, self.sequence, unit, destination)
                .await;
            self.orders += 1;
        }
    }

    /// The messages that arrived since the last call, encoded as a socket
    /// would write them.
    pub(super) async fn take_delivered(&mut self) -> Delivered {
        self.drain(|message| encode_gameplay_server(&message).map_or(0, |bytes| bytes.len()))
            .await
    }

    async fn drain(&mut self, mut size: impl FnMut(GameplayServerMessage) -> usize) -> Delivered {
        let mut delivered = Delivered::default();
        let mut receiver = self.receiver.lock().await;
        while let Ok(message) = receiver.try_recv() {
            delivered.messages += 1;
            delivered.bytes += size(message) as u64;
        }
        delivered
    }

    pub(super) fn orders(&self) -> u64 {
        self.orders
    }
}

impl super::HeadlessMatch {
    /// Run one untimed census tick with the socket writer already waiting
    /// for the scripted person's frames. Drain the welcome before calling.
    pub async fn tick_with_writer(&self) -> Result<(Delivered, u64), super::HeadlessError> {
        use super::HeadlessError;
        let human = self
            .human
            .as_ref()
            .ok_or_else(|| HeadlessError("no scripted person".into()))?;
        let receiver = human.lock().await.receiver.clone();
        let (ready, waiting) = oneshot::channel();
        let (finish, finished) = oneshot::channel();
        let writer = tokio::spawn(crate::gameplay_transport::stage::receive(
            receiver.lock_owned().await,
            ready,
            finished,
        ));
        let stepped = if waiting.await.is_ok() {
            self.tick().await
        } else {
            Err(HeadlessError("writer did not start".into()))
        };
        let _ = finish.send(());
        let sent = writer
            .await
            .map_err(|e| HeadlessError(e.to_string()))?
            .map_err(HeadlessError)?;
        stepped?;
        Ok(sent)
    }

    /// Also compare the content and order of each tick's frames between
    /// builds with the same toolchain. The welcome contains the wall clock
    /// world ID and a fresh secret. Count its volume but omit its contents.
    pub async fn take_checked_delivery(&self) -> Result<(Delivered, u64), super::HeadlessError> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let Some(human) = &self.human else {
            return Ok((Delivered::default(), 0));
        };
        let mut digest = DefaultHasher::new();
        let mut failure = None;
        let delivered = human
            .lock()
            .await
            .drain(|message| {
                let welcome = matches!(message, GameplayServerMessage::Welcome { .. });
                match crate::gameplay_transport::stage::encode(message) {
                    Ok(bytes) => {
                        if !welcome {
                            bytes.as_slice().hash(&mut digest);
                        }
                        bytes.len()
                    }
                    Err(error) => {
                        failure = Some(error);
                        0
                    }
                }
            })
            .await;
        if let Some(error) = failure {
            return Err(super::HeadlessError(error));
        }
        Ok((delivered, digest.finish()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_stays_on_the_map_and_goes_round_home() {
        let home = TileCoord::new(100, 100);
        let first = camera(0, home, 500, 500);
        assert_eq!((first.width(), first.height()), VIEW);
        assert_ne!(camera(CAMERA_EVERY, home, 500, 500), first);
        assert_eq!(camera(9 * CAMERA_EVERY, home, 500, 500), first);
        let corner = camera(8 * CAMERA_EVERY, TileCoord::new(0, 0), 500, 500);
        assert_eq!((corner.min.x, corner.min.y), (0, 0));
        let small = camera(0, home, 20, 10);
        assert_eq!((small.width(), small.height()), (20, 10));
    }
}
