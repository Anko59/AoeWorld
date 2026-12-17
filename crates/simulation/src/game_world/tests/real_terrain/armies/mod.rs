//! Army march measurements on carved real-terrain shapes: a river with one
//! off-grid bridge, a forest wall with a five-tile gap, and a one-tile pass.
//! `scene` builds a cell, `march` runs it and reports one table row. The full
//! table is an on-demand measurement, written to the ignored `.cache/armies`.
use super::*;

mod cramped;
mod engagement;
mod formation_width;
mod march;
mod mixed_reforms;
mod recovery;
mod scene;
mod sealed_river;
mod short_mixed;
mod table;
mod yielding;
