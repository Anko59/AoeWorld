//! Deterministic integer-only synthetic motion with a sparse spatial index.
mod game_cache;
mod game_map;
mod game_movement;
mod game_path;
mod game_query;
mod game_waypoints;
mod game_world;
pub use aoe_core::DiplomaticStance;
pub use game_world::IdList;
pub use game_world::apply_research_stats;
pub use game_world::civilisation;
#[cfg(not(target_arch = "wasm32"))]
pub use game_world::parallel::dispatch as parallel_dispatch;
#[cfg(not(target_arch = "wasm32"))]
pub use game_world::parallel::meter as parallel_meter;
#[cfg(not(target_arch = "wasm32"))]
pub use game_world::parallel::workers;
pub use game_world::snapshot::{Captured, RestorePhase};
pub use game_world::snapshot::{
    STAGE_VERSION, StageApplied, StageBuilding, StageList, StagePlayer, StageUnit, TradeRecord,
    UnitRecord,
};
#[cfg(feature = "bench-fixtures")]
pub use game_world::terrain_fixtures;
pub use game_world::{ArmorClass, AttackBonus, BuildingGroup, ConversionTarget, RuleEffect};
pub use game_world::{
    BattleSide, BattleStatistics, CombatRecord, EncounterStatistics, Fight, FightSide,
    MatchStatistics, MinuteStatistics, RealmMinute, RealmStatistics, SelectedCombatRecord,
    StatisticsCheckpoint, army_class,
};
pub use game_world::{BrowserBuilding, BrowserContent, BrowserTech, BrowserUnit};
pub use game_world::{DIFFUSION_NEIGHBOURS, DIFFUSION_PERCENT_PER_NEIGHBOUR, diffused_price};
pub use game_world::{HoldingSpan, LandControl};
pub use game_world::{research_cells, research_shares_line};

/// One 32-by-32 walking-zone bitmap, in chunk coordinates and row order.
pub type OfficeZoneChunk = (aoe_core::TileCoord, [u32; 32]);
pub type OfficeZone = (aoe_core::EntityId, std::sync::Arc<[OfficeZoneChunk]>);
pub use game_world::relics::{RELIC_VICTORY_SECONDS, RelicVictory};
pub use game_world::{
    ArmyGoal, Goal, IntelContact, IntelContactKind, IntelReport, Intent, NavyGoal, Office,
    OfficeAlert, OfficeId, OfficeRank, OfficeReport, OfficeThreat, Territory, WorksGoal,
};
pub use game_world::{
    GOVERNOR_STEWARDS, GOVERNOR_VASSALS, GovernorCard, GovernorGoal, GovernorOrder, GovernorStatus,
    ProvinceRule,
};
pub use game_world::{HumanView, StateCensus, TileVisibility, UnwatchedProbe};
pub use game_world::{RestoreReport, SnapshotError, WORLD_SNAPSHOT_VERSION, WorldSnapshot};
#[cfg(any(not(target_arch = "wasm32"), feature = "content-source"))]
pub use game_world::{browser_content, browser_content_for, browser_research_tooltips};
mod movement_speed;
mod navigation_cache;
mod terrain;

pub(crate) const MAX_ROUTE_WORK_PER_ORDER: u32 = aoe_map::MAX_ROUTE_PLANNER_WORK;

use aoe_core::{CHUNK_SIZE, EntityId, PlayerId, Position, Region, Tick};
use aoe_scenario::Scenario;
pub use game_query::GameQueryStats;
pub use game_world::{
    ANIMALS_PER_PLAYER, AnimalKind, AnimalTask, GameAnimal, MAX_ANIMALS, MapHerdSnapshot,
    WILDLIFE_RULES, WildlifeRules, WildlifeStats,
};
pub use game_world::{
    AbbotGoal, AbbotOrder, AbbotStatus, Age, BASE_FISH_TRAP_FOOD, BUILDING_COMBAT, BUILDING_RULES,
    BUILDINGS_PER_PLAYER, BehaviourScene, BuildingAttack, BuildingCombat, BuildingKind,
    BuildingRules, COLUMN_SPANS, COMBAT_SPANS, CORPSE_SECONDS, CarriedResource, CombatStats,
    CombatTelemetry, ConstructionState, ConstructionWork, DYING_SECONDS, DamageKind,
    DamageObservation, DatProjectile, DiplomacyEvent, DiplomacyEventKind, DomainHandover,
    EconomyError, FEUDAL_BUILDINGS, FISHING_SHIP_SPEED_HUNDREDTHS, Facing, FormationMoveRequest,
    GATHER_SPANS, GameBuilding, GameUnit, GameWorld, GameWorldError, GarrisonedUnit, GatherWork,
    GeneralState, GeneralStatus, GeneralWork, GroupProbe, HUNTER_WINDUP_MILLIS, HandoverError,
    HitRecord, ISSUER_SPANS, LateGameSeat, LateGameSeeded, MARKET_RULES, MAX_BUILD_GROUP,
    MarketPrices, MovementOrder, MovementWaypoint, OrderDemand, OrderIssuer, OrderRedundancy,
    OwnerLoad, PASS_NAMES, PLANNING_SPANS, PassCount, PlanningProbe, PlayerEconomy,
    PreparedFormationMove, PreparedResourceDepletion, ProductionEntry, ProductionKind, Projectile,
    ProjectileKind, ROUTE_CATEGORIES, ROUTE_DISTANCES, ROUTE_FAILURES, ROUTE_REACH,
    ROUTE_REQUESTERS, RallyPoint, RallyTarget, RangerGoal, RangerOrder, RangerStatus,
    RouteAttribution, RouteCaller, RouteClass, RouteQueueBreakdown, RouteQueueCell,
    RouteSchedulerStats, SPACING_SPANS, STEWARD_RULES, STEWARD_SPANS, STEWARD_STALL_SECONDS,
    ScoutWork, SelectionSlots, SquadKind, SquadStatus, StewardRules, StewardSettings,
    StewardStatus, StewardWait, StewardWork, Stockpile, TECH_RULES, TREBUCHET_TRANSFORM_WORK,
    TREBUCHET_WORK_PER_SECOND_TENTHS, Tech, TechEffect, TechMask, TechRequirement, TechRules,
    TechTarget, TickPhase, UNIT_COMBAT, UnitCombat, UnitCost, UnitKind, UnitTask, UnitTraining,
    VASSAL_LIMIT, VASSAL_RADIUS, VILLAGE_RULES, VassalEffects, VassalJob, VassalJobs,
    VassalSettings, VassalSquad, VassalStatus, VassalWait, VillageRules, WOOD_UPKEEP_FREE_MINUTES,
    WOOD_UPKEEP_LEAVES, WOOD_UPKEEP_PRICE_MINUTES, WorldLimits, build_speed_percent,
    building_combat, building_max_hp, class_bonus, conversion_chance, convertible_building,
    convertible_unit, damage_dealt, dat_projectile, market_commission_permyriad,
    native_attack_windup_millis, researched_stats, trade_speed_percent, trainable_units,
    training_speed_percent, trebuchet_transform_ticks, tribute_fee_permyriad, unit_building_bonus,
    unit_combat, villager_capacity,
};
pub use navigation_cache::NavigationCacheUsage;
use std::collections::BTreeMap;
pub use terrain::{LandMasses, StartSearchResult, Terrain, UniformGrass, destination_passable};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Entity {
    pub id: EntityId,
    pub player: PlayerId,
    pub position: Position,
    pub velocity: Position,
}

#[derive(Debug)]
pub struct World {
    scenario: Scenario,
    tick: Tick,
    entities: Vec<Entity>,
    chunks: BTreeMap<(i32, i32), Vec<EntityId>>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct QueryStats {
    pub visited_chunks: u32,
    pub candidate_entities: u32,
}

fn next_random(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

impl World {
    pub fn new(scenario: Scenario) -> Self {
        let mut state = scenario.seed.0.max(1);
        let mut entities = Vec::with_capacity(scenario.entities as usize);
        for raw in 0..scenario.entities {
            let (x, y) = if raw < scenario.hotspot_entities {
                (
                    (next_random(&mut state) % 128) as i32,
                    (next_random(&mut state) % 128) as i32,
                )
            } else {
                (
                    (next_random(&mut state) % scenario.active_extent as u64) as i32,
                    (next_random(&mut state) % scenario.active_extent as u64) as i32,
                )
            };
            let vx = (next_random(&mut state) % 3) as i32 - 1;
            let vy = (next_random(&mut state) % 3) as i32 - 1;
            entities.push(Entity {
                id: EntityId(raw),
                player: PlayerId((raw % u32::from(scenario.players)) as u16),
                position: Position { x, y },
                velocity: Position { x: vx, y: vy },
            });
        }
        let mut world = Self {
            scenario,
            tick: Tick(0),
            entities,
            chunks: BTreeMap::new(),
        };
        world.reindex();
        world
    }

    pub fn tick(&self) -> Tick {
        self.tick
    }
    pub fn scenario(&self) -> Scenario {
        self.scenario
    }
    pub fn entities(&self) -> &[Entity] {
        &self.entities
    }
    pub fn loaded_chunks(&self) -> usize {
        self.chunks.len()
    }

    fn reindex(&mut self) {
        self.chunks.clear();
        for e in &self.entities {
            self.chunks
                .entry((e.position.x / CHUNK_SIZE, e.position.y / CHUNK_SIZE))
                .or_default()
                .push(e.id);
        }
    }

    pub fn advance(&mut self) {
        let mut needs_reindex = false;
        for e in &mut self.entities {
            let limit = if e.id.0 < self.scenario.hotspot_entities {
                128
            } else {
                self.scenario.active_extent
            };
            let old_chunk = (e.position.x / CHUNK_SIZE, e.position.y / CHUNK_SIZE);
            e.position.x = (e.position.x + e.velocity.x).rem_euclid(limit);
            e.position.y = (e.position.y + e.velocity.y).rem_euclid(limit);
            let new_chunk = (e.position.x / CHUNK_SIZE, e.position.y / CHUNK_SIZE);
            if old_chunk != new_chunk {
                let removed = self.chunks.get_mut(&old_chunk).is_some_and(|ids| {
                    if let Ok(index) = ids.binary_search(&e.id) {
                        ids.remove(index);
                        true
                    } else {
                        false
                    }
                });
                if !removed {
                    needs_reindex = true;
                }
                if self.chunks.get(&old_chunk).is_some_and(Vec::is_empty) {
                    self.chunks.remove(&old_chunk);
                }
                let ids = self.chunks.entry(new_chunk).or_default();
                if let Err(index) = ids.binary_search(&e.id) {
                    ids.insert(index, e.id);
                }
            }
        }
        self.tick.0 += 1;
        if needs_reindex {
            self.reindex();
        }
    }

    pub fn query(&self, region: Region) -> Vec<Entity> {
        self.query_with_stats(region).0
    }

    pub fn query_with_stats(&self, region: Region) -> (Vec<Entity>, QueryStats) {
        if !region.valid(self.scenario.world_size) {
            return (Vec::new(), QueryStats::default());
        }
        let mut entities = Vec::new();
        let mut stats = QueryStats::default();
        let end_x = (region.x + i32::from(region.width) - 1) / CHUNK_SIZE;
        let end_y = (region.y + i32::from(region.height) - 1) / CHUNK_SIZE;
        for cy in region.y / CHUNK_SIZE..=end_y {
            for cx in region.x / CHUNK_SIZE..=end_x {
                stats.visited_chunks += 1;
                if let Some(chunk) = self.chunks.get(&(cx, cy)) {
                    stats.candidate_entities += chunk.len() as u32;
                    entities.extend(
                        chunk
                            .iter()
                            .filter_map(|id| self.entities.get(id.0 as usize).copied())
                            .filter(|e| region.contains(e.position)),
                    );
                }
            }
        }
        // Chunks discover entities in spatial order; callers receive id order.
        // Sort the output once instead of allocating an ordered set per query.
        entities.sort_unstable_by_key(|entity| entity.id);
        entities.dedup_by_key(|entity| entity.id);
        (entities, stats)
    }

    pub fn canonical_hash(&self) -> [u8; 32] {
        let mut hash = blake3::Hasher::new();
        hash.update(&self.tick.0.to_le_bytes());
        for e in &self.entities {
            hash.update(&e.id.0.to_le_bytes());
            hash.update(&e.player.0.to_le_bytes());
            hash.update(&e.position.x.to_le_bytes());
            hash.update(&e.position.y.to_le_bytes());
            hash.update(&e.velocity.x.to_le_bytes());
            hash.update(&e.velocity.y.to_le_bytes());
        }
        *hash.finalize().as_bytes()
    }

    pub fn canonical_hash_hex(&self) -> String {
        self.canonical_hash()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aoe_scenario::{SMOKE, SPARSE_LARGE, SPARSE_SMALL};

    #[test]
    fn spatial_query_matches_brute_force() {
        let mut world = World::new(SMOKE);
        for tick in 0..80 {
            let region = Region {
                x: (tick * 37) % 800,
                y: (tick * 53) % 800,
                width: 170,
                height: 122,
            };
            let actual = world.query(region);
            let expected: Vec<_> = world
                .entities()
                .iter()
                .copied()
                .filter(|e| region.contains(e.position))
                .collect();
            assert_eq!(actual, expected);
            world.advance();
        }
    }

    #[test]
    fn replay_is_stable() {
        let mut a = World::new(SMOKE);
        let mut b = World::new(SMOKE);
        for _ in 0..20 {
            a.advance();
            b.advance();
        }
        assert_eq!(a.canonical_hash(), b.canonical_hash());
    }

    #[test]
    fn empty_logical_map_growth_does_not_expand_active_storage_or_query_work() {
        let mut small = World::new(SPARSE_SMALL);
        let mut large = World::new(SPARSE_LARGE);
        let region = Region {
            x: 64,
            y: 64,
            width: 256,
            height: 256,
        };
        for _ in 0..20 {
            assert_eq!(small.loaded_chunks(), large.loaded_chunks());
            assert_eq!(
                small.query_with_stats(region),
                large.query_with_stats(region)
            );
            assert_eq!(small.canonical_hash(), large.canonical_hash());
            small.advance();
            large.advance();
        }
    }
}

/// Local single-unit playground simulation.
pub mod playground;
