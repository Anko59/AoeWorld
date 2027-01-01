//! Persistent building state, including gate admission and construction.
use super::{BuildingKind, ConstructionState, GarrisonedUnit, ProductionEntry, RallyPoint};
use aoe_core::{EntityId, PlayerId, TileRect};
use std::collections::VecDeque;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GameBuilding {
    /// Age of this building, retained in player observations.
    pub age: crate::Age,
    pub id: EntityId,
    pub player: PlayerId,
    pub kind: BuildingKind,
    pub footprint: TileRect,
    pub production_queue: VecDeque<ProductionEntry>,
    pub(crate) last_production_id: u64,
    pub last_hit: Option<crate::game_world::HitRecord>,
    pub state: ConstructionState,
    /// Work done and work needed; one builder adds 3 per tick, n add n + 2.
    pub work_done: u64,
    pub work_total: u64,
    /// What was paid for the foundation before any later price changes.
    pub(crate) construction_paid: crate::Stockpile,
    pub hp: u16,
    pub max_hp: u16,
    pub los: u8,
    /// Food left on a farm; `Some(0)` is an exhausted farm.
    pub food_remaining: Option<u16>,
    /// Authoritative gate state, also retained in fog observations.
    pub gate_open: bool,
    /// A lock blocks planning even while a unit holds the physical gate open.
    pub gate_locked: bool,
    pub rally_point: Option<RallyPoint>,
    /// Prepaid farm rebuilds held by a Mill (at most 99).
    pub farm_reseeds: u8,
    pub garrison: Vec<GarrisonedUnit>,
    pub bridge_span: Option<aoe_core::BridgeSpan>,
    /// Tick from which a finished building costs wood upkeep; `None`: never.
    pub upkeep_from: Option<u64>,
    /// The wood price its upkeep is a share of; 0 without upkeep. Derived.
    pub upkeep_price: u32,
    /// What players see of a siege of this seat. Derived from the sieges.
    pub seat: SeatMark,
}

/// Progress of an occupation and whether soldiers hold their fire.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SeatMark {
    pub occupier: Option<PlayerId>,
    /// Occupation progress, 0 to 15.
    pub progress: u8,
    pub held: bool,
    pub razers: Vec<PlayerId>,
}
impl GameBuilding {
    pub(crate) fn training_head(&self) -> Option<&ProductionEntry> {
        self.production_queue
            .front()
            .filter(|entry| entry.kind.unit().is_some())
    }

    pub(crate) fn training_head_mut(&mut self) -> Option<&mut ProductionEntry> {
        self.production_queue
            .front_mut()
            .filter(|entry| entry.kind.unit().is_some())
    }

    pub(crate) fn research_head(&self) -> Option<&ProductionEntry> {
        self.production_queue
            .front()
            .filter(|entry| entry.kind.technology().is_some())
    }

    pub(crate) fn research_head_mut(&mut self) -> Option<&mut ProductionEntry> {
        self.production_queue
            .front_mut()
            .filter(|entry| entry.kind.technology().is_some())
    }

    pub fn queued_units(&self) -> impl Iterator<Item = crate::UnitKind> + '_ {
        self.production_queue
            .iter()
            .filter_map(|entry| entry.kind.unit())
    }

    pub fn queued_technologies(&self) -> impl Iterator<Item = crate::Tech> + '_ {
        self.production_queue
            .iter()
            .filter_map(|entry| entry.kind.technology())
    }

    /// Construction progress in thousandths, 1000 once complete.
    pub fn progress_permille(&self) -> u16 {
        if self.state == ConstructionState::Complete || self.work_total == 0 {
            return 1000;
        }
        (self.work_done.saturating_mul(1000) / self.work_total).min(1000) as u16
    }
    pub(crate) fn costs_upkeep(&self, tick: u64) -> bool {
        self.upkeep_from.is_some_and(|from| from <= tick)
    }

    pub fn is_unstarted(&self) -> bool {
        self.state == ConstructionState::Planned
    }

    pub fn is_complete(&self) -> bool {
        self.state == ConstructionState::Complete
    }
}
