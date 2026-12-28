//! Military roster and observations only. Iteration order cannot affect sums.
use super::{GameWorld, army};
use crate::{GameUnit, UnitTask};
use aoe_core::{EntityId, PlayerId, TileCoord, WorldPosition};
use std::collections::BTreeMap;

const NAMES: [&str; 3] = [
    "ai_march_reversals",
    "ai_army_idle_minutes",
    "ai_stuck_unit_minutes",
];

#[derive(Debug, Default)]
pub(crate) struct Waste {
    pub(super) marches: aoe_map::FastMap<EntityId, Packed>,
    wide: aoe_map::FastMap<EntityId, March>,
    seats: Vec<Option<Seat>>,
    /// The tick these observations started from: 0 for a new world, the
    /// restored tick after a load (observations are not saved).
    since: u64,
    /// Tests switch tracking off to prove it only observes.
    #[cfg(test)]
    pub(super) off: bool,
}

#[derive(Debug, Default, Clone, Copy)]
struct Seat {
    reversals: u64,
    idle: u64,
    stuck: u64,
    waiting: u64,
}

#[derive(Debug, Clone, Copy)]
struct March {
    start: TileCoord,
    last: WorldPosition,
}

// Legal ground coordinates are nonnegative. Keep exact sub-tile progress.
const EMPTY: March = March {
    start: TileCoord::new(-1, -1),
    last: WorldPosition::new(-1, -1),
};

// Each axis holds an exact 24-bit sub-tile coordinate and a signed
// eight-bit tile offset back to the start. Before the first sample the
// coordinate holds the start tile itself. Reserve -128 for no sample
// and -127 for a restored order whose original start is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Packed([u32; 2]);

impl Packed {
    const EMPTY: Self = Self([u32::MAX; 2]);
    const WIDE: Self = Self([u32::MAX - 1; 2]);

    fn pack(m: March) -> Option<Self> {
        fn axis(start: i32, last: i32) -> Option<u32> {
            if last == -1 {
                return Some((128 << 24) | start as u32);
            }
            if start == -1 && (0..1 << 24).contains(&last) {
                return Some((129 << 24) | last as u32);
            }
            let delta = start - last / aoe_core::FIXED_SUBUNITS_PER_TILE;
            ((0..1 << 24).contains(&last) && (-126..=127).contains(&delta))
                .then_some(((delta as u32) << 24) | last as u32)
        }
        let value = Self([axis(m.start.x, m.last.x)?, axis(m.start.y, m.last.y)?]);
        (value != Self::EMPTY && value != Self::WIDE).then_some(value)
    }

    fn unpack(self, id: EntityId, wide: &aoe_map::FastMap<EntityId, March>) -> March {
        fn axis(bits: u32) -> (i32, i32) {
            let delta = (bits as i32) >> 24;
            let position = (bits & 0xffffff) as i32;
            if delta == -128 {
                (position, -1)
            } else if delta == -127 {
                (-1, position)
            } else {
                (
                    position / aoe_core::FIXED_SUBUNITS_PER_TILE + delta,
                    position,
                )
            }
        }
        match self {
            Self::EMPTY => EMPTY,
            Self::WIDE => wide[&id],
            Self([x, y]) => {
                let (sx, lx) = axis(x);
                let (sy, ly) = axis(y);
                March {
                    start: TileCoord::new(sx, sy),
                    last: WorldPosition::new(lx, ly),
                }
            }
        }
    }

    fn store(&mut self, id: EntityId, m: March, wide: &mut aoe_map::FastMap<EntityId, March>) {
        if let Some(value) = Self::pack(m) {
            if *self == Self::WIDE {
                release(wide, id);
            }
            *self = value;
        } else {
            wide.insert(id, m);
            *self = Self::WIDE;
        }
    }
}

fn release<T>(map: &mut aoe_map::FastMap<EntityId, T>, id: EntityId) {
    if map.remove(&id).is_some() && map.len() < map.capacity() / 3 {
        map.shrink_to_fit();
    }
}

fn squared(a: TileCoord, b: TileCoord) -> i64 {
    i64::from(a.x - b.x).pow(2) + i64::from(a.y - b.y).pow(2)
}

impl Waste {
    pub(crate) fn register(&mut self, unit: &GameUnit) {
        if army::class(unit.kind).is_some() {
            self.marches.insert(unit.id, Packed::EMPTY);
        }
        self.register_seat(unit.player);
    }

    pub(crate) fn register_seat(&mut self, player: PlayerId) {
        let seat = usize::from(player.0);
        if seat >= self.seats.len() {
            self.seats.resize(seat + 1, None);
        }
        self.seats[seat].get_or_insert_default();
    }

    /// The soldier and its roster entry survive a change of allegiance.
    pub(crate) fn end_march(&mut self, id: EntityId) {
        if let Some(previous) = self.marches.get_mut(&id) {
            if *previous == Packed::WIDE {
                release(&mut self.wide, id);
            }
            *previous = Packed::EMPTY;
        }
    }

    pub(crate) fn remove(&mut self, id: EntityId) {
        release(&mut self.marches, id);
        release(&mut self.wide, id);
    }

    pub(crate) fn reset_observations(&mut self, tick: u64) {
        self.since = tick;
        self.marches.values_mut().for_each(|m| *m = Packed::EMPTY);
        self.wide = aoe_map::FastMap::default();
        for seat in self.seats.iter_mut().flatten() {
            *seat = Seat::default();
        }
    }

    pub(super) fn report(&self, out: &mut BTreeMap<String, u64>) {
        let mut totals = [0; 3];
        for (i, seat) in self.seats.iter().enumerate() {
            if let Some(s) = seat {
                for (j, value) in [s.reversals, s.idle, s.stuck].into_iter().enumerate() {
                    totals[j] += value;
                    out.insert(format!("{}_{i}", NAMES[j]), value);
                }
            }
        }
        out.extend(NAMES.map(String::from).into_iter().zip(totals));
    }
}

impl GameWorld {
    /// A seat's march reversals, idle army minutes and stuck unit minutes.
    pub fn march_waste(&self, player: PlayerId) -> [u64; 3] {
        self.waste
            .seats
            .get(usize::from(player.0))
            .copied()
            .flatten()
            .map_or([0; 3], |s| [s.reversals, s.idle, s.stuck])
    }

    /// The tick the waste and per-owner route/fight figures began counting
    /// from: they restart on load, the game clock does not.
    pub fn waste_observed_since(&self) -> aoe_core::Tick {
        aoe_core::Tick(self.waste.since)
    }

    pub(crate) fn record_march(&mut self, id: EntityId, goal: WorldPosition, unfinished: bool) {
        #[cfg(test)]
        if self.waste.off {
            return;
        }
        let Some(entry) = self.waste.marches.get_mut(&id) else {
            return;
        };
        let u = &self.units[self.lookup[&id]].state;
        let here = u.position.tile_floor();
        let mut march = entry.unpack(id, &self.waste.wide);
        if !unfinished {
            march.last = EMPTY.last;
        }
        let start = std::mem::replace(&mut march.start, here);
        entry.store(id, march, &mut self.waste.wide);
        if unfinished
            && start != EMPTY.start
            && 4 * squared(start, goal.tile_floor()) < squared(start, here)
        {
            self.waste.seats[usize::from(u.player.0)]
                .get_or_insert_default()
                .reversals += 1;
        }
    }

    #[inline(never)]
    pub(crate) fn sample_waste(&mut self) {
        #[cfg(test)]
        if self.waste.off {
            return;
        }
        let mut waste = std::mem::take(&mut self.waste);
        for (&id, entry) in &mut waste.marches {
            let unit = &self.units[self.lookup[&id]];
            let u = &unit.state;
            if u.hp == 0 || self.embarked(id) {
                continue;
            }
            let seat = &mut waste.seats[usize::from(u.player.0)];

            if unit.order.is_some()
                || unit.formation.is_some()
                    && (u.moving || u.planning || self.movement_goal(id).is_some())
            {
                let mut march = entry.unpack(id, &waste.wide);
                if march.last == u.position {
                    seat.get_or_insert_default().stuck += 1;
                }
                march.last = u.position;
                entry.store(id, march, &mut waste.wide);
            } else {
                if *entry == Packed::WIDE {
                    release(&mut waste.wide, id);
                }
                *entry = Packed::EMPTY;
                if u.task == UnitTask::Idle
                    && u.attack_target.is_none()
                    && !u.auto_scout
                    && !self.combat.resuming.contains_key(&id)
                    && !self.combat.patrols.contains_key(&id)
                    && !self.economy.garrison_orders.contains_key(&id)
                {
                    seat.get_or_insert_default().waiting += 1;
                }
            }
        }
        for (i, seat) in waste.seats.iter_mut().enumerate() {
            if let Some(s) = seat {
                let idle = std::mem::take(&mut s.waiting);
                if idle != 0 && self.knows_enemy(PlayerId(i as u16)) {
                    s.idle += idle;
                }
            }
        }
        self.waste = waste;
    }
}
