//! A `Brain` as the player of a seat program (`aoe_sdk::program`), and its diplomacy
//! beside another player.
use crate::{
    Brain, Config, Seat,
    sdk_view::{DecisionView, QueryLimitExceeded},
    view::Tile,
};
use aoe_sdk::{
    AllianceOffer, DiplomacyMessage, DiplomacyView, Event, Order, TileCoord, World,
    program::{Orders, Player},
};
use std::{
    collections::BTreeSet,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
};

pub struct BrainPlayer(pub Brain);

struct Channel<'a>(&'a mut Orders);

impl Seat for Channel<'_> {
    fn focus_view(&mut self, tile: Option<Tile>) {
        self.0.focus_view(tile.map(|(x, y)| TileCoord::new(x, y)));
    }

    fn send(&mut self, order: Order) -> u64 {
        self.0.send(order)
    }
}

/// Past the query limit the seat keeps the orders it already gave and thinks again at its
/// next decision, instead of losing its program.
fn within_limit(think: impl FnOnce()) {
    if let Err(panic) = catch_unwind(AssertUnwindSafe(think))
        && !panic.is::<QueryLimitExceeded>()
    {
        resume_unwind(panic);
    }
}

impl Player for BrainPlayer {
    fn decide(&mut self, world: &World, events: &[Event], orders: &mut Orders) {
        within_limit(|| {
            self.0
                .decide(&DecisionView::new(world), events, &mut Channel(orders));
        });
    }
}

/// How often a realm looks for somebody to talk to when nobody waits for its answer.
const PARLEY_SECONDS: u64 = 10;

/// A tournament winner's player with the diplomacy of today's AI: the league has no
/// alliances, so its AIs know none, and an offer would stay without an answer.
pub struct Diplomat {
    player: Box<dyn Player + Send + Sync>,
    envoy: Brain,
    next: u64,
}

impl Diplomat {
    pub fn new(player: Box<dyn Player + Send + Sync>) -> Self {
        Self {
            player,
            envoy: Brain::new(Config::default()),
            next: 0,
        }
    }
}

/// Whether somebody waits for this realm: an offer, or a message without a reply.
fn waiting(view: &DiplomacyView) -> bool {
    let replied: BTreeSet<_> = view
        .log
        .iter()
        .filter_map(|entry| match entry.message {
            DiplomacyMessage::Reply { request, .. } => Some(request),
            _ => None,
        })
        .collect();
    let offered = |seat: &aoe_sdk::DiplomacySeat| seat.offer == AllianceOffer::Received;
    view.offers.iter().any(|offer| offer.to == view.viewer)
        || view.seats.iter().any(offered)
        || view.log.iter().any(|entry| {
            entry.to == view.viewer && entry.message.replyable() && !replied.contains(&entry.id)
        })
}

impl Player for Diplomat {
    fn decide(&mut self, world: &World, events: &[Event], orders: &mut Orders) {
        let view = world.diplomacy();
        if view.is_some_and(|view| view.defeated) {
            return; // the realm obeys another one now
        }
        self.player.decide(world, events, orders);
        // An order of its own still open: its verdict is among the events of a coming decision.
        let open = !self.envoy.board.tracked.is_empty();
        if open || world.tick() >= self.next || view.is_some_and(waiting) {
            self.next = world.tick() + PARLEY_SECONDS * u64::from(world.tick_hz());
            within_limit(|| {
                self.envoy
                    .parley(&DecisionView::new(world), events, &mut Channel(orders));
            });
        }
    }
}
