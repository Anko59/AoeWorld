//! The values a save is made of.
use crate::game_world::IdMap;
use crate::game_world::economy::MarketCommodity;
use crate::game_world::{
    Age, BuildingKind, ConstructionState, GameBuilding, GameUnit, GameWorldError, HitRecord,
    PlayerEconomy, ProductionEntry, RallyPoint,
};
use crate::game_world::{AnimalKind, Facing, StewardSettings, VassalSettings};
use aoe_core::{EntityId, Formation, PlayerId, TileRect, WorldPosition};
use aoe_map::ResourceOverlaySnapshot;
use serde::{Deserialize, Serialize};

use super::{SavedFormationRoute, SavedRoute};

pub const WORLD_SNAPSHOT_VERSION: u16 = 117;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorldSnapshot {
    pub version: u16,
    pub tick: u64,
    pub next_entity_id: u64,
    pub fog_disabled: bool,
    pub hp_quarters: Vec<u8>,
    pub players: Vec<PlayerEconomy>,
    pub(crate) combat_reward_remainders: std::collections::BTreeMap<PlayerId, [u16; 4]>,
    pub(crate) civilisations: Vec<(PlayerId, crate::civilisation::CivilisationRules)>,
    pub(crate) harvest_progress:
        std::collections::BTreeMap<(PlayerId, u8), super::super::economy::HarvestProgress>,
    pub(crate) farm_progress: IdMap<super::super::economy::FarmProgress>,
    pub(crate) stances: Vec<super::super::diplomacy::StanceRecord>,
    pub(crate) diplomacy_history: super::super::diplomacy::History,
    pub(crate) flares: super::super::diplomacy::SavedFlares,
    pub(crate) chat: super::super::diplomacy::Chat,
    pub(crate) conquests: super::super::diplomacy::Conquests,
    pub(crate) peace: super::super::diplomacy::Peace,
    pub(crate) camps: super::super::economy::SavedCamps,
    pub(crate) waiting_armies:
        std::collections::BTreeMap<EntityId, super::super::economy::WaitingArmy>,
    pub(crate) army_orders: super::super::economy::ArmyOrders,
    pub(crate) alliance_offers: Vec<(PlayerId, PlayerId)>,
    /// Pairs in first-contact order, each with the lower seat first.
    pub(crate) meetings: Vec<(PlayerId, PlayerId)>,
    /// Last damage tick for each unordered pair of seats that fought.
    pub(crate) last_hostile_ticks: Vec<((PlayerId, PlayerId), u64)>,
    /// Remaining server ticks, independent of the save's game-time tick rate.
    pub(crate) market_recovery: Vec<(u64, PlayerId, MarketCommodity)>,
    /// Absent only for worlds without map terrain (test fixtures).
    pub resources: Option<ResourceOverlaySnapshot>,
    pub buildings: Vec<BuildingRecord>,
    pub(crate) dispatch_sites: Vec<(EntityId, Option<EntityId>)>,
    pub(crate) dispatch_cursor: Option<EntityId>,
    pub(crate) office_income: super::super::office::OfficeIncome,
    pub units: Vec<UnitRecord>,
    pub(crate) offices: Vec<crate::Office>,
    pub(crate) navy: super::super::navy::FleetCheckpoint,
    pub formations: Vec<FormationRecord>,
    pub animals: Vec<AnimalRecord>,
    /// Dead animals with meat left.
    pub carcasses: Vec<CarcassRecord>,
    /// Trade Carts and Cogs on a route; the others stand where their owner stopped
    /// them. A run from the trader itself starts at a Market or Dock of its owner.
    pub trades: Vec<TradeRecord>,
    /// Soldiers kept under their owner’s command by a rally or a direct order.
    pub vassal_released: Vec<EntityId>,
    pub(crate) labour: super::orders::SavedLabour,
    /// Ships on their way to take people aboard or to land them.
    pub(crate) transport_trips: Vec<(EntityId, crate::game_world::navy::Journey)>,
    pub(crate) intelligence: super::super::economy::spies::Intelligence,
    pub(crate) graze_steps: u64,
    pub(crate) relics: super::super::relics::Relics,
    pub(crate) herd_recovery: Vec<HerdRecord>,
    pub(crate) next_herd_recruit: u32,
    /// Rung town bells, and where offices see danger (`economy/garrison/office.rs`).
    pub(crate) shelters: super::super::economy::ShelterRecords,
    /// Idle villagers and the tick each went idle (`steward/manager/strays.rs`).
    pub(crate) steward_idle_since: Vec<(PlayerId, EntityId, u64, aoe_core::WorldPosition)>,
    pub explored: Vec<(PlayerId, crate::game_world::visibility::ExploredChunks)>,
    pub(crate) building_memory: Vec<BuildingMemoryRecord>,
    /// Per player, the last seen amount of each changed resource node.
    pub(crate) resource_memory: Vec<(PlayerId, Vec<(u64, u16)>)>,
    pub(crate) next_projectile: u64,
    pub(crate) projectiles: Vec<crate::Projectile>,
    pub(crate) combat_records: super::super::match_statistics::CombatCheckpoint,
    /// (Guard, seated Vassal, out on sortie), in soldier ID order.
    pub(crate) castle_guards: Vec<(EntityId, EntityId, bool)>,
}

/// A player's last sight of foreign buildings, including unseen destruction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct BuildingMemoryRecord {
    pub(crate) viewer: PlayerId,
    pub(crate) buildings: Vec<BuildingRecord>,
    /// In eviction order, oldest first.
    pub(crate) ghosts: Vec<EntityId>,
}

/// One army group: posture, members, destination and the waypoints behind it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FormationRecord {
    pub form: Formation,
    pub members: Vec<EntityId>,
    pub destination: WorldPosition,
    pub queue: Vec<(WorldPosition, bool)>,
    pub attack_move: bool,
    pub pace_limit: Option<(u64, u64)>,
    pub(crate) route: Option<SavedFormationRoute>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct HerdRecord {
    pub(crate) id: EntityId,
    pub(crate) kind: AnimalKind,
    pub(crate) capacity: u16,
    pub(crate) members: Vec<EntityId>,
    pub(crate) due: Option<u64>,
    /// The species of a mixed patch other than `kind`, one for each animal.
    #[serde(default)]
    pub(crate) others: Vec<AnimalKind>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnimalRecord {
    pub id: EntityId,
    pub kind: AnimalKind,
    pub owner: Option<PlayerId>,
    pub hp: u16,
    pub(crate) hp_quarters: u8,
    pub position: WorldPosition,
    pub food_remaining: u16,
    pub facing: Facing,
    pub home: WorldPosition,
    pub(crate) graze: Option<WorldPosition>,
    pub(crate) returning: bool,
    pub(crate) speed_carry: u64,
}

/// A dead animal: when it died, and the hundredths of food already rotting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CarcassRecord {
    pub animal: AnimalRecord,
    pub(crate) died: u64,
    pub(crate) decay_carry: u64,
}

/// The route of one trader (`economy/trade/mod.rs`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TradeRecord {
    pub unit: EntityId,
    pub from: EntityId,
    /// It has stood at `from`, so it is paid at `to`.
    pub visited: bool,
    pub to: Option<EntityId>,
}

/// What a management unit was set to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Management {
    Steward(StewardSettings),
    Captain {
        training: bool,
        mix: [u8; 5],
        solo: bool,
        destination: Option<WorldPosition>,
        /// Presence marks an owner march, and the flag records attack-move.
        owner_march: Option<bool>,
        /// A commander's separate leg and the turns used on detours.
        order: Option<(WorldPosition, bool)>,
        strayed: u8,
        /// What the army does about the water ahead of it.
        crossing: Option<aoe_core::Crossing>,
        /// The tick a waiting army looks again.
        crossing_after: u64,
        /// The bridge it waits for.
        bridge: Option<EntityId>,
        /// Members in company order, sergeant first.
        companies: Vec<Vec<EntityId>>,
    },
    Vassal(VassalSettings),
    Abbot {
        goal: Option<crate::AbbotGoal>,
        held_by_king: bool,
    },
    Ranger {
        goal: Option<crate::RangerGoal>,
        held_by_king: bool,
    },
    /// Ticks of reveal left; zero while the disguise holds.
    Spy {
        reveal_left: u64,
    },
    Ranks {
        size: u16,
        soldiers: Vec<super::super::ranks::Soldier>,
    },
    General(Box<super::super::economy::general::Command>),
}

impl WorldSnapshot {
    pub fn all_unit_count(&self) -> usize {
        self.units.len()
            + self
                .units
                .iter()
                .map(|u| match &u.management {
                    Some(Management::Ranks { soldiers, .. }) => soldiers.len(),
                    _ => 0,
                })
                .sum::<usize>()
    }
    pub(super) fn entity_ids_fit(&self) -> bool {
        use crate::game_world::wildlife::HERD_RECRUIT_ID_START;

        let Some(recruit_end) = HERD_RECRUIT_ID_START.checked_add(self.next_herd_recruit) else {
            return false;
        };
        let ordinary_id = |id: EntityId| u64::from(id.0) < self.next_entity_id;
        self.next_entity_id <= u64::from(HERD_RECRUIT_ID_START)
            && self.next_entity_id == self.hp_quarters.len() as u64
            && self.units.iter().all(|u| ordinary_id(u.unit.id))
            && self.buildings.iter().all(|b| ordinary_id(b.id))
            && self.combat_records.valid_ids(ordinary_id)
            && self
                .castle_guards
                .iter()
                .all(|&(soldier, vassal, _)| ordinary_id(soldier) && ordinary_id(vassal))
            && self.vassal_released.iter().all(|&id| ordinary_id(id))
            && self
                .animals
                .iter()
                .chain(self.carcasses.iter().map(|c| &c.animal))
                .all(|a| {
                    a.hp_quarters < 4
                        && (ordinary_id(a.id)
                            || (HERD_RECRUIT_ID_START..recruit_end).contains(&a.id.0))
                })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BuildingRecord {
    pub id: EntityId,
    pub player: PlayerId,
    pub kind: BuildingKind,
    pub footprint: TileRect,
    pub age: Age,
    pub state: ConstructionState,
    pub bridge_span: Option<aoe_core::BridgeSpan>,
    pub production_queue: Vec<ProductionEntry>,
    pub last_production_id: u64,
    /// The Captain who reserved the queue head. The entry holds its current unit kind.
    pub captain_recruit: Option<EntityId>,
    pub last_hit: Option<HitRecord>,
    pub work_done: u64,
    pub work_total: u64,
    pub construction_paid: crate::Stockpile,
    pub hp: u16,
    pub max_hp: u16,
    pub los: u8,
    pub food_remaining: Option<u16>,
    pub gate_open: bool,
    pub gate_locked: bool,
    pub rally_point: Option<RallyPoint>,
    pub farm_reseeds: u8,
    /// Tick from which it costs wood; a finished building without one counts as new.
    pub upkeep_from: Option<u64>,
}

impl From<&GameBuilding> for BuildingRecord {
    fn from(building: &GameBuilding) -> Self {
        Self {
            id: building.id,
            player: building.player,
            kind: building.kind,
            footprint: building.footprint,
            age: building.age,
            state: building.state,
            bridge_span: building.bridge_span,
            production_queue: building.production_queue.iter().copied().collect(),
            last_production_id: building.last_production_id,
            captain_recruit: None,
            last_hit: building.last_hit,
            work_done: building.work_done,
            work_total: building.work_total,
            construction_paid: building.construction_paid,
            hp: building.hp,
            max_hp: building.max_hp,
            los: building.los,
            food_remaining: building.food_remaining,
            gate_open: building.gate_open,
            gate_locked: building.gate_locked,
            rally_point: building.rally_point,
            farm_reseeds: building.farm_reseeds,
            upkeep_from: building.upkeep_from,
        }
    }
}

impl BuildingRecord {
    pub(crate) fn last_sighting(&self) -> GameBuilding {
        GameBuilding {
            id: self.id,
            player: self.player,
            kind: self.kind,
            footprint: self.footprint,
            age: self.age,
            state: self.state,
            bridge_span: self.bridge_span,
            production_queue: self.production_queue.iter().copied().collect(),
            last_production_id: self.last_production_id,
            last_hit: self.last_hit,
            work_done: self.work_done,
            work_total: self.work_total,
            construction_paid: self.construction_paid,
            hp: self.hp,
            max_hp: self.max_hp,
            los: self.los,
            food_remaining: self.food_remaining,
            gate_open: self.gate_open,
            gate_locked: self.gate_locked,
            rally_point: self.rally_point,
            farm_reseeds: self.farm_reseeds,
            upkeep_from: self.upkeep_from,
            upkeep_price: 0,
            garrison: Vec::new(),
            seat: Default::default(),
        }
    }
}

/// Work booked on an order. Restore validates the ordinary order before
/// recovering its remaining trip or weapon time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum SavedWork {
    Idle,
    Assigned((u64, Option<EntityId>)),
    InTransit(Box<TimedLoad>),
    Engaged(Box<Engagement>),
    /// The first delivery after work starts may be a partial cart.
    /// Save its unworked remainder so resuming never grants a full load.
    ShortLoad(Box<TimedLoad>, u16),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Engagement {
    pub(crate) from: u64,
    pub(crate) charge: u64,
    pub(crate) round: u64,
    /// Where a walking man set out and where he will stand; a save older
    /// than this field has none.
    pub(crate) way: Option<(WorldPosition, WorldPosition)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct TimedLoad {
    pub(crate) site: (u64, Option<EntityId>),
    pub(crate) due: u64,
    pub(crate) dropoff: EntityId,
    pub(crate) first: bool,
}

impl SavedWork {
    pub(crate) fn trip(&self) -> Option<(&TimedLoad, u16)> {
        match self {
            Self::InTransit(load) => Some((load, 0)),
            Self::ShortLoad(load, short) => Some((load, *short)),
            _ => None,
        }
    }

    pub(crate) fn site(&self) -> Option<(u64, Option<EntityId>)> {
        match self {
            Self::Idle | Self::Engaged(_) => None,
            Self::Assigned(site) => Some(*site),
            Self::InTransit(load) | Self::ShortLoad(load, _) => Some(load.site),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UnitRecord {
    pub unit: GameUnit,
    /// Military deadlines are in half-ticks of the owner's weapon clock.
    pub next_hit_tick: u64,
    pub(crate) transform_until: Option<u64>,
    pub(crate) swing_started: Option<u64>,
    pub(crate) scalar_attack_move: Option<WorldPosition>,
    pub(crate) patrol: Option<[WorldPosition; 2]>,
    /// The resource or farm this worker was working, or a delivery-only trip.
    pub(crate) gather: SavedWork,
    /// The building this villager was working on and whether Works assigned the repair.
    pub build: Option<(EntityId, bool)>,
    /// The foundations it goes on to after that one.
    pub build_queue: Vec<EntityId>,
    /// The building this unit was sheltering in.
    pub garrison_in: Option<EntityId>,
    /// The scalar movement destination of a unit outside formations.
    pub move_to: Option<WorldPosition>,
    /// When the trip of a villager nobody watches began and when it lands on
    /// `move_to`; it stands at its start until then
    /// (`route_scheduler/order/commute.rs`).
    pub(crate) trip: Option<(u64, u64)>,
    pub(crate) route: Option<SavedRoute>,
    /// Pending personal waypoints, or the Captain's pending army waypoints.
    pub queue: Vec<(WorldPosition, bool)>,
    pub hunt: Option<EntityId>,
    /// The building this unit was walking to shelter in.
    pub garrison_order: Option<EntityId>,
    /// What it left for its shelter; with no shelter saved, it is out on a sortie.
    pub(crate) shelter_intent: crate::game_world::economy::ShelterIntent,
    /// The transport this unit was aboard.
    pub embarked_in: Option<EntityId>,
    /// Exact army membership, independent of unit allocation/spawn order.
    pub captain_controller: Option<EntityId>,
    /// Last owner order for a soldier excluded from automatic recruitment, or
    /// for a villager its owner stopped or sent somewhere.
    pub captain_order_tick: Option<u64>,
    pub management: Option<Management>,
}

/// What `restore_snapshot` could not put back.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RestoreReport {
    pub buildings: usize,
    pub units: usize,
    pub buildings_lost: usize,
    /// Finished bridges whose deck cannot stand (it crosses another deck): a
    /// seeding fault, dropped as the deckless shells they were, not a failure.
    pub bridges_dropped: usize,
    pub units_lost: usize,
    pub jobs_resumed: usize,
    pub jobs_lost: usize,
    pub animals: usize,
    pub animals_lost: usize,
    pub formations: usize,
    pub managers: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum SnapshotError {
    #[error("the snapshot contains invalid in-flight projectiles")]
    Projectiles,
    #[error("the snapshot is from an unsupported version")]
    Version,
    #[error("invalid soldiers in a saved file")]
    Soldiers,
    #[error("invalid herd recovery records")]
    Recovery,
    #[error("invalid saved diplomacy records")]
    Diplomacy,
    #[error("invalid saved war camps")]
    Camps,
    #[error("invalid saved army orders")]
    ArmyOrders,
    #[error("invalid saved civilisation rules")]
    Civilisation,
    #[error("invalid saved entity identities")]
    EntityIds,
    #[error("invalid saved office records")]
    Offices,
    #[error("invalid saved production queue")]
    Production,
    #[error("invalid saved Farm progress")]
    FarmProgress,
    #[error("the world already holds units or buildings")]
    NotEmpty,
    #[error("the snapshot does not fit this map: {0}")]
    Map(String),
    #[error("{units} units and {buildings} buildings could not be placed")]
    Unplaced { units: usize, buildings: usize },
    #[error(transparent)]
    World(#[from] GameWorldError),
}
