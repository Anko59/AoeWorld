use super::{BuildingKind, ConstructionState, GameplayBuildingState, UnitKind};
use aoe_core::{EntityId, TileCoord};
use serde::{Deserialize, Deserializer, Serialize};

/// Owner-visible occupants. They have no map position or targetable unit state.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct GarrisonUnitState {
    pub id: EntityId,
    pub kind: UnitKind,
    pub hp: u16,
    pub max_hp: u16,
    /// Owner-only economy report of a garrisoned, active Steward.
    pub steward: Option<StewardReport>,
    pub vassal: Option<VassalReport>,
    /// Owner-only card of a seated Governor.
    pub governor: Option<GovernorReport>,
}

/// The standing intent of a Governor, as the King last ordered it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum GovernorIntent {
    Focus([u8; 4]),
    FoundTown(TileCoord),
    TrainSteward(TileCoord),
}

/// Owner-only card of a seated Governor. Counts include managers the owner
/// trained and can exceed the land's target.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct GovernorReport {
    pub province: u64,
    pub stewards: u8,
    pub vassals: u8,
    pub held_by_king: bool,
    pub intent: Option<GovernorIntent>,
    /// Steward seats the province's size and resources call for.
    pub capacity: u8,
    /// The province's Town Centers, nearest to the seat first; towns beyond
    /// `GOVERNOR_TOWNS` are left out. Each Steward's own report is on its town.
    pub towns: [Option<EntityId>; GOVERNOR_TOWNS],
    /// One Castle that holds, or could train, a Vassal.
    pub castle: Option<EntityId>,
    /// Resources delivered inside the province in the last minute (food, wood, gold, stone).
    pub income: [u32; 4],
    /// What the Governor's work waits for, one entry for each `GovernorWork`.
    pub stops: aoe_core::GovernorStops,
}

/// Most towns of one province a Governor's card names.
pub const GOVERNOR_TOWNS: usize = 8;

/// Owner-only finite fortification progress and defence alert.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct VassalReport {
    pub military: u8,
    pub developed: bool,
    pub alert: bool,
    pub next: Option<BuildingKind>,
    /// Building, reserve, builders, blocked, paused, developed, age.
    pub wait: u8,
    pub completed: u16,
    pub total: u16,
    pub responding: u16,
    /// Fortification strength, road density and building speed percentages.
    pub settings: [u8; 3],
    pub effects: VassalEffects,
    pub current: VassalJobs,
    pub planned: VassalJobs,
    pub finished: VassalJobs,
    /// Holding, moving and attacking counts for infantry, archers, cavalry, siege and scouts.
    pub squads: [[u8; 3]; 5],
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct VassalEffects {
    /// Planned and complete counts for towers, wall tiles and gates.
    pub fortifications: [[u16; 2]; 3],
    pub ring_radius: u16,
    pub road_tiles_left: u16,
    pub surveying_roads: bool,
    pub builders: u16,
    pub builder_limit: u16,
    pub foundation_limit: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct VassalJob {
    pub kind: BuildingKind,
    pub tile: TileCoord,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct VassalJobs {
    pub count: u32,
    pub recent: [Option<VassalJob>; 3],
}

impl VassalJobs {
    fn valid(self) -> bool {
        self.recent.iter().flatten().count() <= self.count as usize
            && self
                .recent
                .iter()
                .flatten()
                .all(|j| j.tile.checked().is_ok())
    }
}

/// What the Steward's domain is doing and, if it is not growing, why not.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StewardReport {
    pub weights: [u8; 4],
    pub cap: u8,
    pub training: bool,
    pub managed: u16,
    pub residents: u16,
    pub wait: StewardWait,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum StewardWait {
    Growing,
    Census,
    Full,
    NoTownCenter,
    Food,
    Population,
    Paused,
}

impl BuildingKind {
    pub const fn garrison_capacity(self) -> u8 {
        match self {
            kind if kind.is_imported() => 20,
            Self::TownCenter => 15,
            Self::Castle => 20,
            Self::Wonder => 6,
            Self::WatchTower | Self::GuardTower | Self::Keep => 5,
            _ => 0,
        }
    }
    pub const fn admits(self, kind: UnitKind) -> bool {
        // Council seats sit in the Palace (the Wonder) and nowhere else; it holds nothing else.
        if matches!(self, Self::Wonder) || kind.is_councillor() {
            return matches!(self, Self::Wonder) && kind.is_councillor();
        }
        (!matches!(kind, UnitKind::Steward) || matches!(self, Self::TownCenter))
            && (!matches!(kind, UnitKind::Governor)
                || matches!(self, Self::TownCenter | Self::Castle))
            && !kind.is_naval()
            && !kind.is_trader()
            && self.garrison_capacity() > 0
            && (matches!(self, Self::Castle)
                || self.is_imported()
                || matches!(
                    kind,
                    UnitKind::Villager
                        | UnitKind::Engineer
                        | UnitKind::Steward
                        | UnitKind::Governor
                        | UnitKind::Militia
                        | UnitKind::ManAtArms
                        | UnitKind::Spearman
                        | UnitKind::Archer
                        | UnitKind::Skirmisher
                        | UnitKind::LongSwordsman
                        | UnitKind::Pikeman
                        | UnitKind::Crossbowman
                        | UnitKind::EliteSkirmisher
                        | UnitKind::TwoHandedSwordsman
                        | UnitKind::Champion
                        | UnitKind::Halberdier
                        | UnitKind::Arbalester
                ))
    }
}

pub(super) fn bounded_garrison<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<Vec<GarrisonUnitState>, D::Error> {
    super::economy::bounded::<D, _, 20>(d)
}

pub(super) fn valid(b: &GameplayBuildingState) -> bool {
    b.garrison.len() <= usize::from(b.kind.garrison_capacity())
        && (b.garrison.is_empty() || b.construction == ConstructionState::Complete)
        && b.garrison.windows(2).all(|pair| pair[0].id < pair[1].id)
        && b.garrison
            .iter()
            .all(|u| u.id != b.id && b.kind.admits(u.kind) && u.hp > 0 && u.hp <= u.max_hp)
        && b.garrison
            .iter()
            .all(|u| steward_valid(u) && vassal_valid(u) && governor_valid(u))
}

/// A Steward report belongs to a Steward and carries possible settings.
/// `managed` and `residents` are not compared: a villager he manages may be
/// outside the territory just then, and the owner's board must stay (#1967).
fn steward_valid(u: &GarrisonUnitState) -> bool {
    u.steward.is_none_or(|r| {
        u.kind == UnitKind::Steward
            && r.cap <= 100
            && r.weights.iter().all(|w| *w <= 100)
            && r.weights.iter().any(|w| *w > 0)
    })
}

fn governor_valid(u: &GarrisonUnitState) -> bool {
    u.governor.is_none_or(|r| {
        u.kind == UnitKind::Governor
            // The atlas accepts up to 300,000 tiles per province. One
            // automatic district per 25,000, including the last fraction.
            && u32::from(r.capacity) <= 300_000u32.div_ceil(25_000)
            && match r.intent {
                Some(GovernorIntent::Focus(w)) => {
                    w.iter().all(|v| *v <= 100) && w.iter().any(|v| *v > 0)
                }
                Some(GovernorIntent::FoundTown(at) | GovernorIntent::TrainSteward(at)) => {
                    at.checked().is_ok()
                }
                None => !r.held_by_king,
            }
    })
}

fn vassal_valid(u: &GarrisonUnitState) -> bool {
    u.vassal.is_none_or(|r| {
        let squad_total: u16 = r.squads.iter().flatten().copied().map(u16::from).sum();
        u.kind == UnitKind::Vassal
            && r.military <= 20
            && squad_total == u16::from(r.military)
            && r.wait <= 6
            && r.settings.iter().all(|&value| value <= 100)
            && r.effects
                .fortifications
                .iter()
                .all(|[planned, built]| built <= planned)
            && r.completed <= r.total
            && (!r.developed || r.completed == r.total)
            && [r.current, r.planned, r.finished]
                .into_iter()
                .all(VassalJobs::valid)
    })
}

/// Keeps the occupants `valid` accepts, in order and within capacity, so one
/// bad occupant costs only itself.
#[cfg(feature = "server-repair")]
pub(super) fn repair(b: &mut GameplayBuildingState) {
    if b.construction != ConstructionState::Complete {
        b.garrison.clear();
        return;
    }
    let (id, kind) = (b.id, b.kind);
    for u in &mut b.garrison {
        if !governor_valid(u) {
            u.governor = None;
        }
        if !vassal_valid(u) {
            u.vassal = None;
        }
        if !steward_valid(u) {
            u.steward = None;
        }
    }
    b.garrison
        .retain(|u| u.id != id && kind.admits(u.kind) && u.hp > 0 && u.hp <= u.max_hp);
    b.garrison.sort_by_key(|u| u.id);
    b.garrison.dedup_by_key(|u| u.id);
    b.garrison.truncate(usize::from(kind.garrison_capacity()));
}
