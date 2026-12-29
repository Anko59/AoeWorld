//! Deterministic army command; execution uses ordinary routes and combat orders.
use crate::game_world::{IdList, IdMap, IdTree};
use crate::{GameUnit, GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId, WorldPosition};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
mod crossing;
mod decisions;
mod fight;
mod hash;
mod office;
mod orders;
mod owner_orders;
mod reinforcement;
mod squads;
mod status;
pub use status::{GeneralStatus, SquadKind, SquadStatus};
#[cfg(test)]
#[path = "tests/head_to_head.rs"]
mod head_to_head_tests;
mod stances;
mod survey;
use stances::StanceOverride;

/// Ten squads of at most twenty who fight, and ten Engineers on top of them.
pub const GENERAL_ARMY_LIMIT: usize = 210;
/// Tiles around a General within which he picks production buildings.
pub const GENERAL_INFLUENCE_TILES: i64 = 50;
/// Infantry:archers:heavy cavalry:siege:scouts a new General aims for.
pub const DEFAULT_MIX: [u8; 5] = [35, 30, 20, 10, 5];
pub const GENERAL_CADENCE: u64 = 10;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GeneralState {
    Idle,
    Marching,
    Fighting,
    Retreating,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GeneralWork {
    pub generals: usize,
    pub unit_visits: usize,
    pub building_visits: usize,
    pub orders: usize,
}
#[derive(Debug)]
pub(crate) struct Army {
    pub castle: Option<EntityId>,
    pub home: WorldPosition,
    /// Cached queue heads for fast capacity and composition checks.
    pub pending: BTreeMap<EntityId, UnitKind>,
    pub members: IdList,
    pub squads: Vec<squads::Squad>,
    /// Stable facing across intermediate legs toward the retained destination.
    pub layout: Option<(WorldPosition, WorldPosition)>,
    pub destination: Option<WorldPosition>,
    /// Active owner march, with its attack-move intent. Automation cannot replace it.
    pub owner_march: Option<bool>,
    pub waypoints: VecDeque<(WorldPosition, bool)>,
    pub state: GeneralState,
    pub micro_after: usize,
    pub scan: (usize, usize),
    /// Next bounded slice of each production-kind index.
    pub production_scan: Vec<usize>,
    pub retreat_until: u64,
    /// Objective whose final commander leg is admitted. Squad changes do not invalidate it.
    pub routed: Option<WorldPosition>,
    pub commander_march: Option<(WorldPosition, WorldPosition)>,
    /// Objective the commander was last sent behind; a nearby new one keeps his order.
    pub follow: Option<WorldPosition>,
    /// The player is moving the General alone; the army holds and is not led.
    pub solo: bool,
    /// The water ahead and what is done about it, and when to look again.
    pub crossing: Option<aoe_core::Crossing>,
    pub crossing_after: u64,
    /// The bridge an army that says `Laying` waits for.
    pub bridge: Option<EntityId>,
    /// The player pressed Train: recruits are bought until the army is full.
    pub training: bool,
    /// Unit-mix sliders per role; a role at zero is never bought.
    pub mix: [u8; 5],
    stances: [Option<StanceOverride>; GENERAL_ARMY_LIMIT + 1],
}
#[derive(Debug, Default)]
pub(crate) struct Manager {
    pub armies: crate::game_world::changes::Reports<Army>,
    pub controlled: crate::game_world::changes::Reports<EntityId>,
    // Only an empty building queue can be reserved. Its front is the recruit.
    pub recruits: IdMap<EntityId>,
    /// Soldiers the player ordered directly, with the tick of that order.
    /// Creation censuses exclude them; ordinary General orders never readmit them.
    pub manual: IdMap<u64>,
    pub work: GeneralWork,
    /// Armies a General has sent home (cumulative); the benchmark counter.
    pub retreats: u64,
    /// Bridges armies laid on their way (cumulative); the benchmark counter.
    pub bridges: u64,
    /// Bearing probes and weighted validation work, cumulative.
    pub survey_work: u64,
    pub appearance_changes: IdTree,
}
/// Whether `p` lies inside a General's influence sphere centred on `centre`.
pub(super) fn in_influence(centre: WorldPosition, p: WorldPosition) -> bool {
    distance(centre, p) <= (GENERAL_INFLUENCE_TILES * 1024).pow(2)
}
pub(super) fn distance(a: WorldPosition, b: WorldPosition) -> i64 {
    let x = i64::from(a.x) - i64::from(b.x);
    let y = i64::from(a.y) - i64::from(b.y);
    x * x + y * y
}
impl GameWorld {
    /// The arm `player`'s `kind` serves in, and so whether it is a soldier: the one answer for
    /// built-in and imported units.
    pub(crate) fn soldier_role(&self, player: PlayerId, kind: UnitKind) -> Option<usize> {
        self.unit_class(player, kind).soldier_role()
    }

    pub(crate) fn register_general(&mut self, id: EntityId) {
        let Some(u) = self.unit(id) else { return };
        let castle = self
            .player_buildings_of(u.player, crate::BuildingKind::Castle)
            .take(128)
            .filter(|b| b.is_complete() && b.hp > 0)
            .min_by_key(|b| {
                (
                    distance(
                        u.position,
                        super::placement::position(b.footprint.min).unwrap_or(u.position),
                    ),
                    b.id,
                )
            })
            .map(|b| b.id);
        let home = castle.map_or(u.position, |c| self.general_retreat_home(c, u.position));
        self.economy.generals.armies.insert(
            id,
            Army {
                castle,
                home,
                pending: BTreeMap::new(),
                members: IdList::new(),
                squads: Vec::new(),
                layout: None,
                destination: None,
                owner_march: None,
                waypoints: VecDeque::new(),
                state: GeneralState::Idle,
                micro_after: 0,
                scan: (0, 0),
                production_scan: vec![0; self.military_sites(u.player).len()],
                retreat_until: 0,
                routed: None,
                commander_march: None,
                follow: None,
                solo: false,
                crossing: None,
                crossing_after: 0,
                bridge: None,
                training: false,
                mix: DEFAULT_MIX,
                stances: [None; GENERAL_ARMY_LIMIT + 1],
            },
        );
        self.found_army_office(u, home);
        self.recruit_general_army(id);
        self.resume_army_intent(id);
    }
    pub(crate) fn bind_general_castle(&mut self, id: EntityId, castle: EntityId) {
        let Some(u) = self.unit(id) else { return };
        if let Some(a) = self.economy.generals.armies.get_mut(&id) {
            a.castle = Some(castle);
            a.home = u.position;
            self.move_army_seat(id, u.position);
        }
    }
    fn general_retreat_home(&self, castle: EntityId, fallback: WorldPosition) -> WorldPosition {
        let Some(b) = self.building(castle) else {
            return fallback;
        };
        super::placement::perimeter(b.footprint)
            .into_iter()
            .filter_map(|tile| super::placement::position(tile).ok())
            .filter(|&p| {
                self.config.valid_ground_position(p)
                    && !self.economy.blocked_tiles.contains(&p.tile_floor())
                    && self
                        .unit_tile_passable(UnitKind::General, p.tile_floor(), &|| false)
                        .unwrap_or(false)
            })
            .min_by_key(|&p| (distance(p, fallback), p.x, p.y))
            .unwrap_or(fallback)
    }
    pub fn general_controller(&self, id: EntityId) -> Option<EntityId> {
        self.economy.generals.controlled.get(&id).copied()
    }
    /// Soldiers currently detached from every army by a player order.
    pub fn general_detached_count(&self) -> usize {
        self.economy.generals.manual.len()
    }
    pub fn general_castle(&self, id: EntityId) -> Option<EntityId> {
        self.economy.generals.armies.get(&id)?.castle
    }
    pub fn general_work(&self) -> GeneralWork {
        self.economy.generals.work
    }
    pub(crate) fn forget_general(&mut self, id: EntityId) {
        self.economy.generals.manual.remove(&id);
        self.restore_general_stances(id);
        if let Some(g) = self.general_controller(id) {
            self.restore_general_stance(g, id);
        }
        if let Some(army) = self.economy.generals.armies.remove(&id) {
            self.vacate_army_office(id);
            for member in army.members {
                self.set_sergeant(member, false);
                self.economy.generals.controlled.remove(&member);
            }
            for building in army.pending.keys() {
                self.economy.generals.recruits.remove(building);
            }
        }
        if let Some(g) = self.economy.generals.controlled.remove(&id)
            && let Some(army) = self.economy.generals.armies.get_mut(&g)
        {
            army.members.remove(&id);
            let promoted = army.remove_from_squads(id);
            if let Some(id) = promoted {
                self.set_sergeant(id, true);
            }
        }
    }
    /// Only the army's own bridge is part of the command being stopped.
    fn stop_army_members(
        &mut self,
        members: impl Iterator<Item = EntityId>,
        bridge: Option<EntityId>,
    ) {
        for member in members {
            if self
                .economy
                .builders
                .get(&member)
                .is_some_and(|job| Some(job.building) != bridge)
            {
                continue;
            }
            if let Some(&index) = self.lookup.get(&member) {
                self.stop_unit_orders(index);
            }
        }
    }

    pub(crate) fn stop_general(&mut self, id: EntityId) {
        self.set_army_intent(id, None);
        self.restore_general_stances(id);
        let Some(a) = self.economy.generals.armies.get_mut(&id) else {
            return;
        };
        a.destination = None;
        a.owner_march = None;
        a.waypoints.clear();
        a.crossing = None;
        a.routed = None;
        a.layout = None;
        a.commander_march = None;
        a.follow = None;
        for squad in &mut a.squads {
            squad.march = None;
            squad.final_leg = false;
        }
        a.solo = false;
        a.state = GeneralState::Idle;
        a.retreat_until = 0;
        let mut members = [None; GENERAL_ARMY_LIMIT];
        for (slot, &member) in members.iter_mut().zip(&a.members) {
            *slot = Some(member);
        }
        let bridge = a.bridge;
        self.cancel_general_recall(id);
        self.stop_army_members(members.into_iter().flatten(), bridge);
    }
    pub(crate) fn general_march(&mut self, id: EntityId, destination: WorldPosition) {
        if let Some(a) = self.economy.generals.armies.get_mut(&id) {
            if !a.solo
                && a.destination.is_some_and(|goal| {
                    crate::game_world::orders::diagnostics::near_goal(goal, destination)
                })
            {
                return;
            }
            a.destination = Some(destination);
            a.crossing = None;
            a.routed = None;
            a.layout = None;
            a.commander_march = None;
            a.follow = None;
            a.solo = false;
            self.set_army_intent(id, Some(crate::ArmyGoal::Defend(destination)));
        }
    }
    pub(crate) fn claim_general_unit(&mut self, g: EntityId, u: GameUnit) {
        if self.vassal_controller(u.id).is_some()
            || self.squad_arm(u.player, u.kind).is_none()
            || u.hp == 0
            || self.embarked(u.id)
            || self.economy.generals.controlled.contains_key(&u.id)
        {
            return;
        }

        let mut promotion = None;
        let room = self.economy.generals.armies.get(&g).is_some_and(|a| {
            a.members.len() + a.pending.len() < GENERAL_ARMY_LIMIT
                && self.army_has_room(a, u.player, u.kind)
        });
        if room
            && let Some(arm) = self.squad_arm(u.player, u.kind)
            && let Some(a) = self.economy.generals.armies.get_mut(&g)
        {
            promotion = a.assign_squad(u.id, arm);
            a.members.insert(u.id);
            self.economy.generals.controlled.insert(u.id, g);
        }
        if let Some((old, new)) = promotion {
            if let Some(old) = old {
                self.set_sergeant(old, false);
            }
            self.set_sergeant(new, true);
        }
    }
    #[cfg(test)]
    pub(crate) fn advance_generals(&mut self, changed: &mut Vec<EntityId>) {
        let turns = self.prepare_army_turns();
        self.apply_army_turns(changed, turns);
    }

    pub(super) fn apply_army_turns(
        &mut self,
        changed: &mut Vec<EntityId>,
        turns: Vec<office::ArmyTurn>,
    ) {
        changed.extend(std::mem::take(
            &mut self.economy.generals.appearance_changes,
        ));
        if self.economy.generals.armies.is_empty() {
            return;
        }
        let work = self.advance_army_offices(changed, turns);
        changed.extend(std::mem::take(
            &mut self.economy.generals.appearance_changes,
        ));
        self.record_order_decisions(work.orders as u64);
        self.economy.generals.work = work;
    }
}

impl Manager {
    pub(crate) fn storage_bytes(&self) -> usize {
        self.armies.storage_bytes()
            + self.controlled.storage_bytes()
            + self.recruits.storage_bytes()
            + self.manual.storage_bytes()
            + self.appearance_changes.storage_bytes()
    }
}
