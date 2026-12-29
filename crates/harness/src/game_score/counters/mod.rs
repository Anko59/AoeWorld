//! The observer of a run: after every tick it reads the structures the engine
//! overwrites at the next tick (combat, the Steward's and the General's work,
//! the deliveries window) and watches every unit's movement order; at sampled
//! ticks it takes the census and the cumulative counters. It only reads, so a
//! run's play is the same with or without it. The windows are summed from what
//! it keeps (`windows`).
mod arrival;
mod begun;
mod income;
mod row;
mod sample;
#[cfg(test)]
mod tests;
mod turns;

pub(super) use row::{Delay, Events, GeneralTotals, OrderCounts, StewardTotals, TickRow};
pub(super) use sample::{ISSUERS, IssuerTotals, RouteTotals, Sample};
pub(super) use turns::TurnBacks;

use super::choke::{Choke, ChokeWatch, Corridor, Ground, MapGround, Moves, Traffic, Walker};
use aoe_core::PlayerId;
use aoe_simulation::{GameWorld, army_class};
use arrival::{Orders, Seen};
pub(super) use begun::Begun;
pub(super) use income::Income;
use std::time::Duration;
use turns::{Step, Turns};

pub(super) struct Recorder {
    seats: usize,
    realm: Option<PlayerId>,
    orders: Orders,
    turns: Turns,
    /// The orders a staged scenario gave before its first tick: they count in that tick.
    staged: TickRow,
    income: Income,
    /// The highest unit id seen: ids only grow, so an id above it is a unit
    /// that did not exist before.
    max_unit: u32,
    begun: Begun,
    /// The watch at the choke of a staged scenario, and the units that fought for the first time
    /// since the last row (told by `blows`, which the driver calls after each tick).
    choke: Option<ChokeWatch>,
    /// The watch at the necks of the map, in a game played from a stage.
    traffic: Option<Traffic>,
    fighters_new: u64,
    /// One row per played tick: `rows[n - 1]` is tick `n`.
    pub rows: Vec<TickRow>,
    pub samples: Vec<Sample>,
    pub events: Events,
}

impl Recorder {
    pub fn new(seats: usize, tick_hz: u32) -> Self {
        Self {
            seats,
            realm: None,
            orders: Orders::default(),
            turns: Turns::default(),
            staged: TickRow::default(),
            income: Income::new(tick_hz),
            max_unit: 0,
            begun: Begun::after(std::iter::empty()),
            choke: None,
            traffic: None,
            fighters_new: 0,
            rows: Vec::new(),
            samples: Vec::new(),
            events: Events::default(),
        }
    }

    /// Only the census, production, combat totals and movement can be attributed
    /// to one seat. The ranked report omits all other rows for this recorder.
    pub fn for_realm(mut self, realm: PlayerId) -> Self {
        self.realm = Some(realm);
        self
    }

    /// Watches `choke` as well: crossings, standing still in the neck, who fought. Call it before
    /// `start`.
    pub fn stage(&mut self, choke: &Choke) {
        self.choke = Some(ChokeWatch::new(choke));
    }

    /// Watches the lines across `necks` as well: crossings and standing still inside a neck. Call
    /// it before `start`.
    pub fn watch_necks(&mut self, necks: &[Corridor]) {
        self.traffic = Some(Traffic::new(necks));
    }

    /// The hits of the tick just played, as (attacker, target) pairs, for the next row. The
    /// engine keeps them only on request (`set_damage_observation`), so only a staged scenario
    /// has them.
    pub fn blows(&mut self, hits: impl IntoIterator<Item = (u32, u32)>) {
        if let Some(watch) = &mut self.choke {
            self.fighters_new += watch.blows(hits);
        }
    }

    /// The match as it starts, before its first tick: the orders already given
    /// and the highest ids are known, and the first sample is taken.
    pub fn start(&mut self, world: &GameWorld) {
        let given = self.read(world);
        // A save played on had its orders before; a staged army gets its own now.
        if self.choke.is_some() {
            self.staged = given;
        }
        self.begun = Begun::after(world.buildings().map(|building| building.id.0));
        self.sample(world, 0);
    }

    /// After a played tick that took `spent` inside `tick()`.
    pub fn tick(&mut self, world: &GameWorld, spent: Duration) {
        let mut row = self.read(world);
        let staged = std::mem::take(&mut self.staged);
        row.marches += &staged.marches;
        row.short_orders += &staged.short_orders;
        row.chases += &staged.chases;
        row.turn_backs += &staged.turn_backs;
        row.nanos = u64::try_from(spent.as_nanos()).unwrap_or(u64::MAX);
        self.rows.push(row);
    }

    /// What the viewer of the tick just recorded received, and the fan-out phases it cost.
    pub fn viewer(&mut self, messages: u64, bytes: u64, micros: [u64; 5]) {
        if let Some(row) = self.rows.last_mut() {
            row.viewer_messages = messages;
            row.viewer_bytes = bytes;
            row.viewer_us = micros;
        }
    }

    /// The census and the cumulative counters now.
    pub fn sample(&mut self, world: &GameWorld, counter_attacks: u64) {
        self.begun.see(world.buildings().map(|building| {
            let included = self.realm.is_none_or(|id| building.player == id);
            (building.id.0, included.then_some(building.kind))
        }));
        let mut sample = sample::capture(world, self.seats, self.begun.total(), self.realm);
        sample.counters.extend(self.begun.counters());
        sample.choke = self.choke.as_ref().map(ChokeWatch::totals);
        sample.necks_watched = self.traffic.as_ref().map(|traffic| traffic.len() as u64);
        sample.counter_attacks = counter_attacks;
        self.samples.push(sample);
    }

    fn read(&mut self, world: &GameWorld) -> TickRow {
        let tick = world.tick().0;
        let mut row = TickRow::default();
        let combat = world.combat_stats();
        row.hits = u64::from(combat.hits);
        row.attackers = u64::from(combat.attackers);
        row.attack_searches = u64::from(combat.attack_searches);
        row.combat_visits = combat.combat_visits();
        row.first_blows = u64::from(combat.first_hits);
        row.first_blow_wait_ticks = combat.first_hit_wait_ticks;
        row.steward = world.steward_work().into();
        row.general = world.general_work().into();
        let scouts = world.scout_work();
        row.scouts = [scouts.searching, scouts.regions, scouts.longest];
        let mut recent = [0_u64; 4];
        for seat in 0..self.seats {
            for (total, amount) in recent
                .iter_mut()
                .zip(world.recent_deliveries(PlayerId(seat as u16)))
            {
                *total += amount;
            }
        }
        let (credits, fault) = self.income.credits(tick, recent);
        row.delivered = credits;
        row.income_faults = u64::from(fault);
        let mut highest = self.max_unit;
        let mut moves = Moves::default();
        let mut necks = Moves::default();
        let ground = MapGround::of(world);
        for unit in world.units() {
            if self.realm.is_some_and(|id| id != unit.player) {
                highest = highest.max(unit.id.0);
                continue;
            }
            if unit.id.0 > self.max_unit {
                row.units_born += 1;
                highest = highest.max(unit.id.0);
            }
            let goal = (unit.hp > 0)
                .then(|| world.movement_order(unit.id))
                .flatten()
                .map(|order| (order.destination.x, order.destination.y));
            // A soldier in a formation arrives at the slot it was assigned, not at the
            // destination of the army (twelve tiles wide): the slot is its goal.
            let slot = (unit.hp > 0)
                .then(|| world.formation_destination_slot(unit.id))
                .flatten()
                .map(|slot| (slot.x, slot.y));
            if let Some(watch) = &mut self.choke {
                watch.see(
                    Walker {
                        id: unit.id.0,
                        seat: unit.player.0,
                        position: (unit.position.x, unit.position.y),
                        stepped: unit.position != unit.previous_position,
                        goal: slot.or(goal),
                        alive: unit.hp > 0,
                    },
                    &mut moves,
                );
            }
            if let Some(traffic) = &mut self.traffic {
                traffic.see(
                    Walker {
                        id: unit.id.0,
                        seat: unit.player.0,
                        position: (unit.position.x, unit.position.y),
                        stepped: unit.position != unit.previous_position,
                        goal,
                        alive: unit.hp > 0,
                    },
                    &mut necks,
                );
            }
            if unit.hp == 0 {
                continue;
            }
            let fighting = unit.attack_target.is_some();
            let (goal, in_group) = Seen::sent(slot, goal, fighting);
            let seen = Seen {
                id: unit.id.0,
                position: (unit.position.x, unit.position.y),
                stepped: unit.position != unit.previous_position,
                goal,
                in_group,
                ordered: world.last_order_tick(unit.id),
                moving: unit.moving || unit.planning,
                fighting,
            };
            let marches = row.marches.given;
            self.orders.watch(tick, seen, &mut row, &mut self.events);
            if army_class(unit.kind).is_none() || unit.kind.is_naval() {
                continue;
            }
            let tile = unit.position.tile_floor();
            let step = Step {
                seen: &seen,
                began: row.marches.given > marches,
                giver: world.last_order_issuer(unit.id).map(Into::into),
                watched: world.watched_tile(tile),
            };
            let hard = || {
                let walkable = |tile| ground.as_ref().is_none_or(|ground| ground.walkable(tile));
                turns::hard_ground((tile.x, tile.y), walkable)
            };
            self.turns.watch(tick, &step, hard, &mut row.turn_backs);
        }
        self.max_unit = highest;
        self.orders.finish(tick, &mut row, &mut self.events);
        self.turns.finish(tick);
        row.crossed = moves.crossed;
        row.still_inside_peak = moves.still_peak;
        row.neck_crossed = necks.crossed;
        row.neck_still_peak = necks.still_peak;
        row.alive_by_seat = moves.alive;
        row.fighters_new = std::mem::take(&mut self.fighters_new);
        row
    }
}
