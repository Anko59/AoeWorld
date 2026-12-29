//! The server's computer player reads only the SDK's fog-filtered world
//! and sends ordinary orders. The same world and events give the same orders.
pub mod blackboard;
pub mod brain;
pub mod candidate;
pub mod config;
pub mod context;
pub mod corpus;
pub mod geometry;
pub mod levels;
pub mod play;
pub mod program;
pub mod roster;
pub mod sdk_view;
pub mod seat;
pub mod view;
pub mod worker_view;

pub use brain::Brain;
pub use candidate::{Candidate, Reference};
pub use config::Config;
pub use seat::Seat;
pub use view::View;

#[cfg(test)]
mod tests;
