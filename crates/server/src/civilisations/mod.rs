//! Private install data for the server and asset importer.

use aoe_simulation::civilisations::{bindings, imported};
mod catalog;

mod homelands;

mod named;

mod routes;
#[cfg(test)]
mod tests;

pub(crate) use catalog::Catalog;
pub use catalog::study_trees;
pub(crate) use homelands::SeatCivilisations;
pub use named::Civilisations;
pub(crate) use named::{install, playable, resolve};

pub(crate) use routes::routes;

pub use aoe_simulation::civilisations::{
    Civilisation, CivilisationPack, CivilisationTreeNode, NativeCombat, NativeEffectCommand,
    NativeLocation, NativeObject, NativeResearch, TreeKind,
};
pub use imported::dropped::{Dropped, KNOWN, Kind, Side, Source, WaitingBonus, What, unlisted};
