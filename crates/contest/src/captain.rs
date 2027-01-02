//! All that a guest's mind can name besides the plain parts of `std`
//! (docs/scale/captains-entry.md).
// A mind need not use all of it, and there may be none.
#![allow(unused_imports)]

pub use aoe_core::{CombatStance, EntityId, Formation, PlayerId, TileCoord, WorldPosition};
pub use aoe_simulation::{
    ArmyMarch, BuildingKind, CaptainActor, CaptainCompany, CaptainMind, CaptainOrder, CaptainPlan,
    CaptainSighting, CaptainSite, CaptainSoldier, CaptainState, CaptainView, CompanyKind,
    CompanyPosture, RecruitView, Stockpile, TodaysCaptain, UnitKind,
};
