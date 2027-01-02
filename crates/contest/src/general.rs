//! All that a guest's mind for a General can name besides the plain parts of `std`.
// A mind need not use all of it, and there may be none.
#![allow(unused_imports)]

pub use aoe_core::{
    ArmyState, EntityId, GeneralArmy, GeneralOrder, PlayerId, TileCoord, WorldPosition,
};
pub use aoe_simulation::{
    ArmyDispatch, ArmyReportView, GeneralMind, GeneralPlan, GeneralView, OfficeReport,
    TodaysGeneral,
};
