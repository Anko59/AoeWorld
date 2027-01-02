//! Deterministic army command; execution uses ordinary routes and combat orders.
use crate::game_world::{IdList, IdMap, IdTree};
use crate::{GameUnit, GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId, WorldPosition};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
mod companies;
pub(super) use companies::NEAR_OBJECTIVE;
mod crossing;
mod decisions;
mod hash;
mod mind;
mod office;
mod orders;
mod owner_orders;
mod posture;
mod reinforcement;
mod status;
mod succession;
mod today;
pub use mind::{
    ArmyMarch, CaptainActor, CaptainCompany, CaptainMind, CaptainOrder, CaptainPlan,
    CaptainSighting, CaptainSite, CaptainSoldier, CaptainView, CompanyPosture, RecruitView,
};
pub use status::{CaptainStatus, CompanyKind, CompanyStatus};
pub(crate) use succession::WaitingArmy;
pub use today::TodaysCaptain;
#[cfg(test)]
#[path = "tests/head_to_head.rs"]
mod head_to_head_tests;
#[cfg(test)]
#[path = "tests/types.rs"]
mod type_tests;
// Preserve the survey file identity used by the movement cap ratchet.
#[path = "../general/survey.rs"]
mod survey;

/// Tiles around a Captain within which he picks production buildings.
pub const CAPTAIN_INFLUENCE_TILES: i64 = 50;
/// Infantry:archers:heavy cavalry:siege:scouts a new Captain aims for.
pub const DEFAULT_MIX: [u8; 5] = [35, 30, 20, 10, 5];
pub const CAPTAIN_CADENCE: u64 = 10;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CaptainState {
    Idle,
    Marching,
    Fighting,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CaptainWork {
    pub captains: usize,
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
    pub companies: Vec<companies::Company>,
    /// Stable facing across intermediate legs toward the retained destination.
    pub layout: Option<(WorldPosition, WorldPosition)>,
    pub destination: Option<WorldPosition>,
    /// Active owner march, with its attack-move intent. Automation cannot replace it.
    pub owner_march: Option<bool>,
    pub waypoints: VecDeque<(WorldPosition, bool)>,
    pub state: CaptainState,
    pub scan: (usize, usize),
    /// Next bounded slice of each production-kind index.
    pub production_scan: Vec<usize>,
    /// Objective whose final commander leg is admitted. Company changes do not invalidate it.
    pub routed: Option<WorldPosition>,
    pub commander_march: Option<(WorldPosition, WorldPosition)>,
    /// Objective the commander was last sent behind; a nearby new one keeps his order.
    pub follow: Option<WorldPosition>,
    /// Another mind's standing order to the Captain himself. Not saved.
    pub order: Option<(WorldPosition, bool)>,
    /// Turns of the player's current march on which a mind did something else. Not saved.
    pub strayed: u8,
    /// The office is repositioning its own holder while the army holds.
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
}
#[derive(Debug, Default)]
pub(crate) struct Manager {
    /// Minds the match gave to realms; every other realm has today's. An input of the running
    /// match: neither saved nor hashed.
    minds: BTreeMap<PlayerId, std::sync::Arc<dyn CaptainMind>>,
    pub armies: crate::game_world::changes::Reports<Army>,
    pub controlled: crate::game_world::changes::Reports<EntityId>,
    // Only an empty building queue can be reserved. Its front is the recruit.
    pub recruits: IdMap<EntityId>,
    /// Soldiers the player ordered directly, with the tick of that order.
    /// Assigned soldiers keep their places until they can serve again.
    pub manual: IdMap<u64>,
    /// Army soldiers whose stance the player chose. A mind leaves it. Not saved, as its orders.
    pub stances: IdTree,
    pub work: CaptainWork,
    /// Direct orders completed by company members (cumulative); the benchmark counter.
    pub returns: u64,
    /// Bridges armies laid on their way (cumulative); the benchmark counter.
    pub bridges: u64,
    /// Bearing probes and weighted validation work, cumulative.
    pub survey_work: u64,
    pub appearance_changes: IdTree,
    /// Fallen leader to companies, and the reverse index for members and successors.
    pub vacancies: BTreeMap<EntityId, WaitingArmy>,
    pub waiting: BTreeMap<EntityId, EntityId>,
}
impl Army {
    /// The player spoke: whatever a mind ordered before no longer stands.
    fn forget_standing_orders(&mut self) {
        self.order = None;
        self.strayed = 0;
        for company in &mut self.companies {
            company.order = None;
        }
    }
}
/// Whether `p` lies inside a Captain's influence sphere centred on `centre`.
pub(super) fn in_influence(centre: WorldPosition, p: WorldPosition) -> bool {
    distance(centre, p) <= (CAPTAIN_INFLUENCE_TILES * 1024).pow(2)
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

    pub(crate) fn register_captain(&mut self, id: EntityId) {
        let Some(u) = self.unit(id) else { return };
        let castle = self
            .player_buildings_of(u.player, crate::BuildingKind::Castle)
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
        let home = u.position;
        self.economy.captains.armies.insert(
            id,
            Army {
                castle,
                home,
                pending: BTreeMap::new(),
                members: IdList::new(),
                companies: Vec::new(),
                layout: None,
                destination: None,
                owner_march: None,
                waypoints: VecDeque::new(),
                state: CaptainState::Idle,
                scan: (0, 0),
                production_scan: vec![0; self.military_sites(u.player).len()],
                routed: None,
                commander_march: None,
                follow: None,
                order: None,
                strayed: 0,
                solo: false,
                crossing: None,
                crossing_after: 0,
                bridge: None,
                training: false,
                mix: DEFAULT_MIX,
            },
        );
        self.found_army_office(u, home);
        if self.open_command(u.player, castle).is_none()
            && !self.economy.generals.commissioning_successor
        {
            self.recruit_captain_army(id);
            self.resume_army_intent(id);
        }
    }
    pub(crate) fn bind_captain_castle(&mut self, id: EntityId, castle: EntityId) {
        let Some(u) = self.unit(id) else { return };
        if let Some(a) = self.economy.captains.armies.get_mut(&id) {
            a.castle = Some(castle);
            a.home = u.position;
            self.move_army_seat(id, u.position);
        }
    }
    /// The officer currently allowed to issue orders to this soldier.
    pub fn captain_controller(&self, id: EntityId) -> Option<EntityId> {
        if self.economy.captains.manual.contains_key(&id) {
            return None;
        }
        self.captain_of(id)
    }
    /// Company membership persists while the player has control.
    pub fn captain_of(&self, id: EntityId) -> Option<EntityId> {
        self.economy.captains.controlled.get(&id).copied()
    }
    /// Soldiers currently detached from every army by a player order.
    pub fn captain_detached_count(&self) -> usize {
        self.economy.captains.manual.len()
    }
    pub fn captain_castle(&self, id: EntityId) -> Option<EntityId> {
        self.economy.captains.armies.get(&id)?.castle
    }
    pub fn captain_work(&self) -> CaptainWork {
        self.economy.captains.work
    }
    pub(crate) fn forget_captain(&mut self, id: EntityId) {
        if !self.economy.generals.commands.is_empty() {
            self.forget_general_link(id);
        }
        self.leave_waiting_army(id);
        self.economy.captains.manual.remove(&id);
        self.economy.captains.stances.remove(&id);
        if let Some(army) = self.economy.captains.armies.remove(&id) {
            self.vacate_army_office(id);
            for member in army.members {
                if !self.awaiting_captain(member) {
                    self.economy.captains.manual.remove(&member);
                }
                self.set_sergeant(member, false);
                self.economy.captains.controlled.remove(&member);
            }
            for building in army.pending.keys() {
                self.economy.captains.recruits.remove(building);
            }
        }
        if let Some(g) = self.economy.captains.controlled.remove(&id)
            && let Some(army) = self.economy.captains.armies.get_mut(&g)
        {
            army.members.remove(&id);
            let promoted = army.remove_from_companies(id);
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
            if self.economy.captains.manual.contains_key(&member) {
                continue;
            }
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

    pub(crate) fn stop_captain(&mut self, id: EntityId) {
        self.set_army_intent(id, None);
        let Some(a) = self.economy.captains.armies.get_mut(&id) else {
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
        a.forget_standing_orders();
        for company in &mut a.companies {
            company.march = None;
            company.final_leg = false;
        }
        a.solo = false;
        a.state = CaptainState::Idle;
        let members: Vec<_> = a.members.iter().copied().collect();
        let bridge = a.bridge;
        self.cancel_captain_recall(id);
        self.stop_army_members(members.into_iter(), bridge);
    }
    pub(crate) fn captain_march(&mut self, id: EntityId, destination: WorldPosition) {
        // Restoring the successor's individual walk must not make it the
        // destination of the companies he is on his way to meet.
        if self.awaiting_captain(id) {
            return;
        }
        if let Some(a) = self.economy.captains.armies.get_mut(&id) {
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
            a.forget_standing_orders();
            a.solo = false;
            self.set_army_intent(id, Some(crate::ArmyGoal::Defend(destination)));
        }
    }
    pub(crate) fn claim_captain_unit(&mut self, g: EntityId, u: GameUnit) {
        if self.awaiting_captain(g)
            || self.awaiting_captain(u.id)
            || self.vassal_controller(u.id).is_some()
            || self.company_arm(u.player, u.kind).is_none()
            || u.hp == 0
            || self.embarked(u.id)
            || self.is_deserter(u.id)
            || self.economy.captains.controlled.contains_key(&u.id)
        {
            return;
        }

        let mut promotion = None;
        let room = self
            .economy
            .captains
            .armies
            .get(&g)
            .is_some_and(|a| self.army_has_room(a, u.player, u.kind));
        if room
            && let Some(arm) = self.company_arm(u.player, u.kind)
            && let Some(a) = self.economy.captains.armies.get_mut(&g)
        {
            promotion = a.assign_company(u.id, arm);
            a.members.insert(u.id);
            self.economy.captains.controlled.insert(u.id, g);
        }
        if let Some((old, new)) = promotion {
            if let Some(old) = old {
                self.set_sergeant(old, false);
            }
            self.set_sergeant(new, true);
        }
    }
    #[cfg(test)]
    pub(crate) fn advance_captains(&mut self, changed: &mut Vec<EntityId>) {
        let turns = self.prepare_army_turns();
        self.apply_army_turns(changed, turns);
    }

    pub(super) fn apply_army_turns(
        &mut self,
        changed: &mut Vec<EntityId>,
        turns: Vec<office::ArmyTurn>,
    ) {
        changed.extend(std::mem::take(
            &mut self.economy.captains.appearance_changes,
        ));
        if self.economy.captains.armies.is_empty() {
            return;
        }
        let work = self.advance_army_offices(changed, turns);
        changed.extend(std::mem::take(
            &mut self.economy.captains.appearance_changes,
        ));
        self.record_order_decisions(work.orders as u64);
        self.economy.captains.work = work;
    }
}

impl Manager {
    pub(crate) fn storage_bytes(&self) -> usize {
        self.armies.storage_bytes()
            + self.controlled.storage_bytes()
            + self.recruits.storage_bytes()
            + self.manual.storage_bytes()
            + self.stances.storage_bytes()
            + self.appearance_changes.storage_bytes()
    }
}
