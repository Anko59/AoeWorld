//! Plays Captain and General minds against each other in staged scenes (docs/scale/captains.md).
mod captains;
mod draw;

use clap::Parser;

type BoxError = Box<dyn std::error::Error + Send + Sync>;

fn main() -> Result<(), BoxError> {
    captains::run(captains::Options::parse())
}
