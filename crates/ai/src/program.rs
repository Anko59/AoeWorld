//! A `Brain` as the player of a seat program (`aoe_sdk::program`).
use crate::{
    Brain, Seat,
    sdk_view::{DecisionView, QueryLimitExceeded},
    view::Tile,
};
use aoe_sdk::{
    Event, Order, TileCoord, World,
    program::{Orders, Player},
};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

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

impl Player for BrainPlayer {
    fn decide(&mut self, world: &World, events: &[Event], orders: &mut Orders) {
        // Past the query limit the seat keeps the orders it already gave and thinks again at its
        // next decision, instead of losing its program.
        let decided = catch_unwind(AssertUnwindSafe(|| {
            self.0
                .decide(&DecisionView::new(world), events, &mut Channel(orders));
        }));
        if let Err(panic) = decided
            && !panic.is::<QueryLimitExceeded>()
        {
            resume_unwind(panic);
        }
    }
}
