//! Observations only. Dense entity ids follow UnitIndex, never the order of
//! the swap-removed unit slots. Only military ids participate in the pass.
use super::{GameWorld, army};
use crate::game_world::IdSet;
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
    military: IdSet,
    pub(super) marches: Vec<March>,
    seats: Vec<Option<Seat>>,
}

#[derive(Debug, Default, Clone, Copy)]
struct Seat {
    reversals: u64,
    idle: u64,
    stuck: u64,
    waiting: u64,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct March {
    start: TileCoord,
    last: WorldPosition,
}

// Legal ground coordinates are nonnegative. Keep exact sub-tile progress.
const EMPTY: March = March {
    start: TileCoord::new(-1, -1),
    last: WorldPosition::new(-1, -1),
};

fn squared(a: TileCoord, b: TileCoord) -> i64 {
    i64::from(a.x - b.x).pow(2) + i64::from(a.y - b.y).pow(2)
}

impl Waste {
    pub(crate) fn register(&mut self, unit: &GameUnit) {
        if army::class(unit.kind).is_some() {
            self.military.insert(unit.id);
        }
        let seat = usize::from(unit.player.0);
        if seat >= self.seats.len() {
            self.seats.resize(seat + 1, None);
        }
        self.seats[seat].get_or_insert_default();
    }

    pub(crate) fn remove(&mut self, id: EntityId) {
        self.military.remove(id);
        if let Some(entry) = self.marches.get_mut(id.0 as usize) {
            *entry = EMPTY;
        }
    }

    pub(crate) fn reset_observations(&mut self) {
        self.marches.clear();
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

    fn march(&mut self, id: EntityId) -> &mut March {
        let i = id.0 as usize;
        if i >= self.marches.len() {
            self.marches.resize(i + 1, EMPTY);
        }
        &mut self.marches[i]
    }
}

impl GameWorld {
    pub(crate) fn record_march(&mut self, id: EntityId, goal: WorldPosition, unfinished: bool) {
        let u = &self.units[self.lookup[&id]].state;
        let here = u.position.tile_floor();
        let march = self.waste.march(id);
        if !unfinished {
            march.last = EMPTY.last;
        }
        let start = std::mem::replace(&mut march.start, here);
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
        let mut waste = std::mem::take(&mut self.waste);
        for id in waste.military.iter() {
            let unit = &self.units[self.lookup[&id]];
            let u = &unit.state;
            if u.hp == 0 || self.embarked(id) {
                continue;
            }
            let seat = &mut waste.seats[usize::from(u.player.0)];
            let i = id.0 as usize;
            if unit.order.is_some()
                || unit.formation.is_some()
                    && (u.moving || u.planning || self.movement_goal(id).is_some())
            {
                if i >= waste.marches.len() {
                    waste.marches.resize(i + 1, EMPTY);
                }
                let march = &mut waste.marches[i];
                if march.last == u.position {
                    seat.get_or_insert_default().stuck += 1;
                }
                march.last = u.position;
            } else {
                if let Some(march) = waste.marches.get_mut(i) {
                    *march = EMPTY;
                }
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
                if idle > 0 && self.knows_enemy(PlayerId(i as u16)) {
                    s.idle += idle;
                }
            }
        }
        self.waste = waste;
    }
}
