//! Movement orders seen from outside, at tick boundaries: when an order
//! shows, when its unit first moves, and when it gets within two tiles of the
//! goal (the convention of `quality_metrics` and the save replay). Nothing here
//! reads an engine counter: it watches `movement_order` and the unit.
//!
//! Only marches say how well units move. An order that begins close to its goal
//! nearly always arrives, and a chase ends where the weapon reaches, so both are
//! counted apart (#2398).
use super::row::{Delay, Events, OrderCounts, TickRow};
use std::collections::HashMap;

/// Subunits of one tile.
const TILE: i64 = 1024;
/// A unit within this distance of its goal has arrived.
const ARRIVED_WITHIN: i64 = 2 * TILE;
/// An order that begins closer to its goal than this is a short one.
const MARCH_FROM: i64 = 8 * TILE;

pub(in crate::game_score) type Point = (i32, i32);

fn squared(a: Point, b: Point) -> i64 {
    let x = i64::from(a.0) - i64::from(b.0);
    let y = i64::from(a.1) - i64::from(b.1);
    x * x + y * y
}

fn near(a: Point, b: Point) -> bool {
    squared(a, b) <= ARRIVED_WITHIN * ARRIVED_WITHIN
}

/// One unit as the observer saw it after a tick.
#[derive(Clone, Copy, Debug)]
pub(in crate::game_score) struct Seen {
    pub id: u32,
    pub position: Point,
    /// The unit's position changed during the tick (`previous_position`, which
    /// the engine resets at the start of every mover's turn, differs from it).
    pub stepped: bool,
    /// The goal of its movement order; `None` without one.
    pub goal: Option<Point>,
    /// It has a target to attack.
    pub fighting: bool,
}

/// What an order was for, as it looked when it began.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    March,
    /// It began within eight tiles of its goal.
    Short,
    /// Its unit had a target to attack: the goal is that target.
    Chase,
}

impl Kind {
    fn of(unit: &Seen, goal: Point) -> Self {
        if unit.fighting {
            Self::Chase
        } else if squared(unit.position, goal) < MARCH_FROM * MARCH_FROM {
            Self::Short
        } else {
            Self::March
        }
    }

    fn counts(self, row: &mut TickRow) -> &mut OrderCounts {
        match self {
            Self::March => &mut row.marches,
            Self::Short => &mut row.short_orders,
            Self::Chase => &mut row.chases,
        }
    }
}

/// How an order that did not arrive ended.
#[derive(Clone, Copy)]
enum End {
    /// Another goal took its place.
    Replaced,
    /// Its unit turned to a target, or a chase came within reach of it.
    IntoFight,
    /// It is gone and its unit stands far from the goal.
    Stopped,
    /// Its unit died or went inside something.
    Lost,
}

struct Order {
    kind: Kind,
    goal: Point,
    begun: u64,
    stepped: bool,
    arrived: bool,
    /// The last tick and place the unit showed.
    seen: (u64, Point),
}

/// The orders of every unit that has one.
#[derive(Default)]
pub(in crate::game_score) struct Orders(HashMap<u32, Order>);

impl Orders {
    /// One unit after tick `tick`. `row` and `events` take what it shows.
    pub fn watch(&mut self, tick: u64, unit: Seen, row: &mut TickRow, events: &mut Events) {
        let tracked = self.0.remove(&unit.id);
        let Some(goal) = unit.goal else {
            // The order ended (or never was): near the goal it arrived.
            if let Some(order) = tracked {
                let how = if unit.fighting {
                    End::IntoFight
                } else {
                    End::Stopped
                };
                Self::end(order, unit.position, how, tick, row, events);
            }
            return;
        };
        let mut order = match tracked {
            Some(order) if order.goal == goal => order,
            replaced => {
                if let Some(old) = replaced {
                    // A chase whose target moved goes on as a new one.
                    let how = if unit.fighting && old.kind != Kind::Chase {
                        End::IntoFight
                    } else {
                        End::Replaced
                    };
                    Self::end(old, unit.position, how, tick, row, events);
                }
                let kind = Kind::of(&unit, goal);
                kind.counts(row).given += 1;
                Order {
                    kind,
                    goal,
                    begun: tick,
                    stepped: false,
                    arrived: false,
                    seen: (tick, unit.position),
                }
            }
        };
        order.seen = (tick, unit.position);
        if unit.stepped && !order.stepped {
            order.stepped = true;
            events.first_steps.push(Delay {
                tick,
                ticks: tick - order.begun,
            });
        }
        if !order.arrived && near(unit.position, goal) {
            order.arrived = true;
            Self::arrive(&order, tick, row, events);
        }
        self.0.insert(unit.id, order);
    }

    /// Ends the orders of units that did not show after tick `tick`: dead,
    /// removed or inside a building. Near the goal where last seen counts as
    /// arrived at the tick of that last sight.
    pub fn finish(&mut self, tick: u64, row: &mut TickRow, events: &mut Events) {
        let gone: Vec<u32> = self
            .0
            .iter()
            .filter(|(_, order)| order.seen.0 != tick)
            .map(|(&id, _)| id)
            .collect();
        for id in gone {
            if let Some(order) = self.0.remove(&id) {
                let (at, place) = order.seen;
                Self::end(order, place, End::Lost, at, row, events);
            }
        }
    }

    /// Only the marches keep how long they took.
    fn arrive(order: &Order, tick: u64, row: &mut TickRow, events: &mut Events) {
        order.kind.counts(row).arrived += 1;
        if order.kind == Kind::March {
            events.arrivals.push(Delay {
                tick,
                ticks: tick - order.begun,
            });
        }
    }

    /// An order is over at `place`: arrived if it was close enough, else as `how` says.
    fn end(
        order: Order,
        place: Point,
        how: End,
        tick: u64,
        row: &mut TickRow,
        events: &mut Events,
    ) {
        if order.arrived {
            return;
        }
        if near(place, order.goal) {
            Self::arrive(&order, tick, row, events);
            return;
        }
        let counts = order.kind.counts(row);
        match how {
            End::Replaced => counts.replaced += 1,
            End::IntoFight => counts.into_fight += 1,
            End::Stopped => counts.stopped += 1,
            End::Lost => counts.lost += 1,
        }
    }

    /// Orders being followed now.
    #[cfg(test)]
    pub fn open(&self) -> usize {
        self.0.len()
    }
}
