//! What the observer keeps of every tick: the numbers that add up over a
//! window (`TickRow`) and the observations that do not (`Events`).
use super::turns::TurnBacks;
use aoe_simulation::{GeneralWork, StewardWork};
use serde::{Deserialize, Serialize};
use std::ops::AddAssign;

/// The Steward's work, summed over ticks (`StewardWork` is for one tick).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct StewardTotals {
    pub domains: u64,
    pub unit_visits: u64,
    pub building_visits: u64,
    pub orders: u64,
    pub resource_searches: u64,
    pub resource_nodes: u64,
    pub site_checks: u64,
}

/// The General's work, summed over ticks (`GeneralWork` is for one tick).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct GeneralTotals {
    pub generals: u64,
    pub unit_visits: u64,
    pub building_visits: u64,
    pub orders: u64,
}

impl From<StewardWork> for StewardTotals {
    fn from(work: StewardWork) -> Self {
        Self {
            domains: work.domains as u64,
            unit_visits: work.unit_visits as u64,
            building_visits: work.building_visits as u64,
            orders: work.orders as u64,
            resource_searches: work.resource_searches as u64,
            resource_nodes: work.resource_nodes as u64,
            site_checks: work.site_checks as u64,
        }
    }
}

impl From<GeneralWork> for GeneralTotals {
    fn from(work: GeneralWork) -> Self {
        Self {
            generals: work.generals as u64,
            unit_visits: work.unit_visits as u64,
            building_visits: work.building_visits as u64,
            orders: work.orders as u64,
        }
    }
}

impl AddAssign<&StewardTotals> for StewardTotals {
    fn add_assign(&mut self, other: &Self) {
        self.domains += other.domains;
        self.unit_visits += other.unit_visits;
        self.building_visits += other.building_visits;
        self.orders += other.orders;
        self.resource_searches += other.resource_searches;
        self.resource_nodes += other.resource_nodes;
        self.site_checks += other.site_checks;
    }
}

impl AddAssign<&GeneralTotals> for GeneralTotals {
    fn add_assign(&mut self, other: &Self) {
        self.generals += other.generals;
        self.unit_visits += other.unit_visits;
        self.building_visits += other.building_visits;
        self.orders += other.orders;
    }
}

/// Orders of one kind (`arrival`): how many began, got within two tiles of
/// their goal, and ended without that.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct OrderCounts {
    pub given: u64,
    pub arrived: u64,
    /// Another goal took its place.
    pub replaced: u64,
    /// Its unit turned to a target; a chase came within reach of its own.
    pub into_fight: u64,
    /// The order is gone and its unit stands far from the goal.
    pub stopped: u64,
    /// Its unit died or went inside something.
    pub lost: u64,
    /// The engine set the soldier down short of its place when the head of its
    /// group arrived, because nobody watches it. No fault of movement, no arrival.
    pub parked: u64,
}

impl OrderCounts {
    /// The orders that are over, or arrived. A parked soldier's still stands.
    pub fn ended(&self) -> u64 {
        self.arrived + self.replaced + self.into_fight + self.stopped + self.lost
    }
}

impl AddAssign<&OrderCounts> for OrderCounts {
    fn add_assign(&mut self, other: &Self) {
        self.given += other.given;
        self.arrived += other.arrived;
        self.replaced += other.replaced;
        self.into_fight += other.into_fight;
        self.stopped += other.stopped;
        self.lost += other.lost;
        self.parked += other.parked;
    }
}

/// One played tick. The engine overwrites most of these every tick, so each
/// is read right after the tick and summed by whoever reads a window.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct TickRow {
    /// Nanoseconds inside `tick()`: wall time, so noisy.
    pub nanos: u64,
    pub hits: u64,
    /// Units that attacked, summed: attacker-ticks.
    pub attackers: u64,
    pub attack_searches: u64,
    /// Attacker steps, held-battle contact checks and round members.
    pub combat_visits: u64,
    /// First blows struck after a target came into reach, and the ticks they
    /// had waited since contact.
    pub first_blows: u64,
    pub first_blow_wait_ticks: u64,
    /// Food, wood, gold and stone credited this tick, every seat together.
    pub delivered: [u64; 4],
    /// Units whose id showed for the first time this tick.
    pub units_born: u64,
    /// Movement orders seen: marches, those that begin within eight tiles of
    /// their goal, and those towards a target to attack.
    pub marches: OrderCounts,
    pub short_orders: OrderCounts,
    pub chases: OrderCounts,
    /// Soldiers who turned back on a march.
    pub turn_backs: TurnBacks,
    /// Ticks where the delivery bookkeeping contradicted itself (a negative
    /// amount): 0 when the reading of `recent_deliveries` is sound.
    pub income_faults: u64,
    pub steward: StewardTotals,
    pub general: GeneralTotals,
    /// Scouts that searched for a goal, the regions they read, and the ticks the longest of these
    /// searches has taken (a window takes the highest of each).
    pub scouts: [u64; 3],
    /// At a choke (the staged scenarios): units that crossed the line this tick, the longest a
    /// unit has stood still inside the neck as of this tick (not additive: a window takes the
    /// highest), units that struck or were struck for the first time, and units alive after the
    /// tick, seat 0 first and every other seat second.
    pub crossed: u64,
    pub still_inside_peak: u64,
    pub fighters_new: u64,
    pub alive_by_seat: [u64; 2],
    /// At the necks of the map (a game played from a stage): crossings of a neck line this tick,
    /// and the longest a unit has stood still inside a neck as of this tick (a window takes the
    /// highest).
    pub neck_crossed: u64,
    pub neck_still_peak: u64,
    /// What the scripted person of a match received this tick (messages, encoded bytes) and the
    /// server's fan-out phases in microseconds: fanout_wait, viewers, frame, session_views,
    /// delivery. Zero in a staged world, which nobody watches.
    pub viewer_messages: u64,
    pub viewer_bytes: u64,
    pub viewer_us: [u64; 5],
}

/// A delay observed at a tick: how many ticks an order took to show a
/// result. Not additive, so a window keeps the values and takes percentiles.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct Delay {
    /// The tick where it was observed.
    pub tick: u64,
    pub ticks: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct Events {
    /// Ticks between an order showing and the unit stepping.
    pub first_steps: Vec<Delay>,
    /// Ticks between a march showing and the unit within two tiles of its goal.
    pub arrivals: Vec<Delay>,
}
