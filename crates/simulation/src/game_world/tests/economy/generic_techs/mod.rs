//! Generic technologies (content track B): one focused test per mechanic.
//! Costs and times are pinned to the licensed DE DAT (research/generic.rs).
use super::*;
use crate::{Age, Tech};

mod monks;
fn tile(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

/// A Castle Age player 0 with a deep stockpile, and its Town Center.
fn castle_player() -> (GameWorld, EntityId) {
    let (mut w, _, tc) = village();
    let p = w.economy.players.get_mut(&PlayerId(0)).unwrap();
    p.age = Age::Castle;
    p.researched = Tech::FeudalAge.bit() | Tech::CastleAge.bit();
    p.stockpile = crate::Stockpile {
        food: 20000,
        wood: 20000,
        gold: 20000,
        stone: 20000,
    };
    (w, tc)
}

fn learn(w: &mut GameWorld, tech: Tech) {
    w.complete_research(PlayerId(0), tech, &mut Vec::new());
}
