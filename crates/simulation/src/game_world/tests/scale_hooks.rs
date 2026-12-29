//! The scale-measurement hooks: capacity limits, determinism and movement work.
use super::*;
use crate::{EconomyError, WorldLimits};

mod capacity;
mod determinism;
mod passes;
