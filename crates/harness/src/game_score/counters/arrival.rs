//! Movement orders seen from outside, at tick boundaries: when an order
//! shows, when its unit first moves, and when it gets within two tiles of the
//! goal (the convention of `quality_metrics` and the save replay). Nothing here
//! reads an engine counter: it watches `movement_order` and the unit.
//!
//! In a group only the carrier holds the order of the player; the orders of the
//! others are detours that the engine gives and takes back. A soldier of a group
//! is therefore judged on its own place in it, from setting off to arriving.
//!
//! Only marches say how well units move. An order that begins close to its goal
//! nearly always arrives, and a chase ends where the weapon reaches, so both are
//! counted apart (#2398).
use super::row::{Delay, Events, OrderCounts, TickRow};
use std::collections::{HashMap, hash_map::Entry};

/// Subunits of one tile.
pub(super) const TILE: i64 = 1024;
/// A unit within this distance of its goal has arrived.
const ARRIVED_WITHIN: i64 = 2 * TILE;
/// An order that begins closer to its goal than this is a short one.
const MARCH_FROM: i64 = 8 * TILE;
/// A soldier of a group that stays within two tiles of one spot for this long (a
/// minute) has stopped if the engine still has it try. One that the engine set down
/// for all that time is parked: it does so to the last soldiers of a group that
/// nobody watches once its head has arrived. Their next try is no new order.
const HALTED_AFTER: u64 = 600;

pub(in crate::game_score) type Point = (i32, i32);

pub(super) fn squared(a: Point, b: Point) -> i64 {
    let x = i64::from(a.0) - i64::from(b.0);
    let y = i64::from(a.1) - i64::from(b.1);
    x * x + y * y
}

pub(super) fn near(a: Point, b: Point) -> bool {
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
    /// Where it is sent: its place in its group, else the goal of its own
    /// movement order; `None` without either.
    pub goal: Option<Point>,
    /// The goal is its place in a group, which it keeps after it got there.
    pub in_group: bool,
    /// The tick of the last movement order it took, if the engine knows one.
    pub ordered: Option<u64>,
    /// The engine walks it, has it wait its turn or searches its route.
    pub moving: bool,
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

impl Seen {
    /// Its goal and whether that is a place in a group. A soldier with a target
    /// and an order of its own is after that target, whatever its group does.
    pub fn sent(slot: Option<Point>, own: Option<Point>, fighting: bool) -> (Option<Point>, bool) {
        match slot {
            Some(place) if !fighting || own.is_none() => (Some(place), true),
            _ => (own, false),
        }
    }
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

#[derive(Clone, Copy)]
struct Order {
    kind: Kind,
    goal: Point,
    in_group: bool,
    /// The order it took last, by its tick (`Seen::ordered`).
    ordered: Option<u64>,
    begun: u64,
    stepped: bool,
    /// It arrived, stopped or was parked: nothing more to say about it.
    closed: bool,
    /// Where it was when it last got on, and the tick.
    spot: (u64, Point),
    /// The last tick the engine had it try.
    tried: u64,
    /// The last tick and place the unit showed.
    seen: (u64, Point),
}

impl Order {
    /// The unit still follows this order. A group that takes another shape or
    /// finds a place taken moves its soldiers' places a little. Once the march is
    /// over, an order the soldier took since then sends it out again, however close
    /// its new place is to the last one.
    fn goes_on(&self, unit: &Seen, goal: Point) -> bool {
        if self.closed && self.in_group && unit.in_group && self.ordered != unit.ordered {
            return false;
        }
        self.goal == goal && self.in_group == unit.in_group
            || self.in_group && unit.in_group && squared(self.goal, goal) < MARCH_FROM * MARCH_FROM
    }
}

/// The orders of every unit that has one.
#[derive(Default)]
pub(in crate::game_score) struct Orders(HashMap<u32, Order>);

impl Orders {
    /// One unit after tick `tick`. `row` and `events` take what it shows.
    pub fn watch(&mut self, tick: u64, unit: Seen, row: &mut TickRow, events: &mut Events) {
        let entry = self.0.entry(unit.id);
        let Some(goal) = unit.goal else {
            // The order ended (or never was): near the goal it arrived.
            if let Entry::Occupied(old) = entry {
                let order = old.remove();
                let how = if unit.fighting {
                    End::IntoFight
                } else {
                    End::Stopped
                };
                Self::end(order, unit.position, how, tick, row, events);
            }
            return;
        };
        let tracked = match &entry {
            Entry::Occupied(old) => Some(*old.get()),
            Entry::Vacant(_) => None,
        };
        let mut order = match tracked {
            Some(order) if order.goes_on(&unit, goal) => Order {
                goal,
                ordered: unit.ordered,
                ..order
            },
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
                // A soldier that already stands at its place, or was left behind
                // before the watch began, is not being sent anywhere.
                if unit.in_group && (!unit.moving || near(unit.position, goal)) {
                    if let Entry::Occupied(old) = entry {
                        old.remove();
                    }
                    return;
                }
                let kind = Kind::of(&unit, goal);
                kind.counts(row).given += 1;
                Order {
                    kind,
                    goal,
                    in_group: unit.in_group,
                    ordered: unit.ordered,
                    begun: tick,
                    stepped: false,
                    closed: false,
                    spot: (tick, unit.position),
                    tried: tick,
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
        if !near(order.spot.1, unit.position) {
            order.spot = (tick, unit.position);
        }
        if !order.closed && near(unit.position, goal) {
            order.closed = true;
            Self::arrive(&order, tick, row, events);
        }
        if unit.moving {
            order.tried = tick;
        }
        if !order.closed && order.in_group && tick - order.spot.0 >= HALTED_AFTER {
            let counts = order.kind.counts(row);
            order.closed = true;
            if unit.fighting {
                counts.into_fight += 1;
            } else if unit.moving {
                counts.stopped += 1;
            } else if tick - order.tried >= HALTED_AFTER {
                counts.parked += 1;
            } else {
                order.closed = false; // set down lately: it may still try again
            }
        }
        entry.insert_entry(order);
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
        if order.closed {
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
