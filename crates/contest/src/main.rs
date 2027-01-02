//! Plays Captain and General minds against each other in staged scenes (docs/scale/captains.md).
mod arena;
mod captain;
mod crash;
mod draw;
#[cfg(test)]
mod entry;
mod fingerprint;
mod general;
mod watch;
mod workers;

use clap::Parser;

type BoxError = Box<dyn std::error::Error + Send + Sync>;

fn main() -> Result<(), BoxError> {
    arena::run(arena::Options::parse())
}
