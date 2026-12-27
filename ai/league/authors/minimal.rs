//! Minimal compiling Player.
use aoe_sdk::{Event, World, program::{Orders, Player}};

struct Minimal;

pub fn new() -> impl Player {
    Minimal
}

impl Player for Minimal {
    fn decide(&mut self, _: &World, _: &[Event], _: &mut Orders) {}
}
