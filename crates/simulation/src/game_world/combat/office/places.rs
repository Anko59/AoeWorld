//! The ground beside the fighters of a held battle. A hand weapon strikes
//! from beside its enemy, and only so many bodies stand round one: six of its
//! own size, fewer where its comrades stand. So a crowd fights along its
//! front while its rear waits, and a few men met by many do not all have to
//! fall one after another to blows meant for the nearest of them.
use super::Member;
use super::field::{Body, CELL, Cells, Field, cell, key, squared};
use super::round::Pick;
use crate::game_world::combat::spots::circle_positions;
use crate::game_world::combat::tick::Goal;
use crate::game_world::parallel::par_map_into;
use crate::{GameUnit, GameWorld};
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, PlayerId, WorldPosition};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// The whole way round one body.
const ROUND: i32 = 1 << 12;

/// Rings of cells that hold every enemy `held_goal` lets a hand weapon walk to.
const RINGS: i32 = 4;

/// The free ground beside each body of a `Field`.
pub(super) struct Places {
    radii: Vec<i32>,
    left: Vec<i32>,
    /// The radius of the smallest unit of the battle.
    least: i32,
    /// The units somebody can still stand beside, by owner. A crowd asks
    /// here man by man: it must not read its own men or full enemies again.
    open: Vec<(PlayerId, Cells)>,
    /// The buildings of the battle: round those there is room for everybody.
    buildings: Cells,
}

/// An enemy, the way to it, and how many of a file found ground beside it.
pub(super) type Placed = (EntityId, Goal, u64);

/// What a body of `radius` takes of the way round one of `inner`: its width
/// on the circle through its own middle, and never more than half.
fn share(radius: i32, inner: i32) -> i32 {
    (ROUND * 2 * radius / (6 * (radius + inner))).min(ROUND / 2)
}

impl Places {
    /// How many of `men` hand weapons of `radius` find ground beside
    /// `target`, which they take.
    pub(super) fn take(&mut self, field: &Field, target: EntityId, radius: i32, men: u64) -> u64 {
        let Some(k) = field.index(target) else {
            return 0;
        };
        let width = share(radius, self.radii[k]);
        let placed = men.min((self.left[k] / width) as u64);
        self.left[k] -= placed as i32 * width;
        if placed > 0 && self.full(k) {
            self.close(&field.bodies[k], k as u32);
        }
        placed
    }

    /// Whether nobody finds ground beside body `k`.
    fn full(&self, k: usize) -> bool {
        self.left[k] < share(self.least, self.radii[k])
    }

    fn close(&mut self, body: &Body, k: u32) {
        let at = key(cell(body.at));
        if let Some((_, cells)) = self.open.iter_mut().find(|side| side.0 == body.player)
            && let Some(bodies) = cells.get_mut(&at)
        {
            bodies.retain(|&other| other != k);
            if bodies.is_empty() {
                cells.remove(&at);
            }
        }
    }
}

impl GameWorld {
    /// The width a fighter takes beside its enemy; `None` for one that
    /// strikes from afar, and for a ram: it strikes buildings alone.
    pub(super) fn hand_radius(&self, unit: &GameUnit) -> Option<i32> {
        (self.melee_attack_positions(unit) && !unit.kind.is_naval() && !unit.kind.is_ram())
            .then(|| unit.kind.collision_radius())
    }

    /// Whether a hand weapon struck last round: who has an enemy but no
    /// ground beside him waits in his rank with his weapon ready.
    pub(super) fn strikes_by_hand(&self, unit: &GameUnit, member: &Member) -> bool {
        self.combat.attackers.contains_key(&unit.id)
            && self.hand_radius(unit).is_some()
            && member.charge < self.strike_period(unit)
    }

    /// The men of one file, the front man among them.
    pub(super) fn men(&self, id: EntityId) -> u64 {
        1 + u64::from(self.ranks.count(id))
    }

    pub(super) fn battle_places(&self, field: &Field) -> Places {
        let radii: Vec<i32> = field
            .bodies
            .iter()
            .map(|b| self.unit(b.id).map_or(0, |u| u.kind.collision_radius()))
            .collect();
        // His comrades beside him are those of the formation he came in who
        // have not gone out of it to strike.
        let mut ranks = Cells::default();
        for (k, body) in field.bodies.iter().enumerate() {
            if body.building || body.strikes {
                continue;
            }
            let near = ranks.entry(key(cell(body.entered))).or_default();
            near.push(k as u32);
        }
        let mut left = Vec::new();
        par_map_into(field.bodies.len(), &mut left, |k| {
            if field.bodies[k].building {
                // Its wall is wide, and a siege has its own pace.
                return i32::MAX;
            }
            self.free_round(field, &ranks, &radii, k)
        });
        let least = radii.iter().copied().filter(|&radius| radius > 0).min();
        let mut places = Places {
            radii,
            left,
            least: least.unwrap_or(1),
            open: Vec::new(),
            buildings: Cells::default(),
        };
        for (k, body) in field.bodies.iter().enumerate() {
            if body.building {
                let near = places.buildings.entry(key(cell(body.at))).or_default();
                near.push(k as u32);
                continue;
            }
            if places.full(k) {
                continue;
            }
            let open = &mut places.open;
            let side = open.iter().position(|side| side.0 == body.player);
            let side = side.unwrap_or_else(|| {
                open.push((body.player, Cells::default()));
                open.len() - 1
            });
            let bodies = open[side].1.entry(key(cell(body.at))).or_default();
            bodies.push(k as u32);
        }
        places
    }

    /// How much of the way round body `k` its comrades and allies leave free:
    /// of the points beside it that a watched attacker looks at, those where
    /// one of its own size would stand clear of them. Who strikes has gone out
    /// to his enemy, and nobody hems him in there.
    fn free_round(&self, field: &Field, ranks: &Cells, radii: &[i32], k: usize) -> i32 {
        let body = &field.bodies[k];
        if body.strikes {
            return self.men(body.id) as i32 * ROUND;
        }
        let radius = radii[k];
        let beside = 2 * radius + 8;
        let points = circle_positions(body.entered, beside);
        let mut free = (1_u32 << points.len()) - 1;
        // No body but a ship is wider than half a tile.
        let reach = beside + radius + FIXED_SUBUNITS_PER_TILE / 2;
        let corner = |by: i32| cell(WorldPosition::new(body.entered.x + by, body.entered.y + by));
        let (low, high) = (corner(-reach), corner(reach));
        for (x, y) in (low.1..=high.1).flat_map(|y| (low.0..=high.0).map(move |x| (x, y))) {
            for &other in ranks.get(&key((x, y))).into_iter().flatten() {
                let comrade = &field.bodies[other as usize];
                if other as usize == k
                    || self.is_enemy(comrade.player, body.player)
                    || squared(comrade.entered, body.entered) >= i64::from(reach).pow(2)
                {
                    continue;
                }
                let clear = i64::from(radius + radii[other as usize]).pow(2);
                for (n, &point) in points.iter().enumerate() {
                    if squared(comrade.entered, point) < clear {
                        free &= !(1 << n);
                    }
                }
                if free == 0 {
                    return 0;
                }
            }
        }
        let free = free.count_ones() as i32 * ROUND / points.len() as i32;
        self.men(body.id) as i32 * free
    }

    /// Finds every hand weapon ground beside its enemy, or beside the next
    /// one that has some. Who struck last round keeps his place, the others
    /// take what is left in the order they arrive. Returns how many men of
    /// each fighter's file strike; none of those who wait for a place. Who
    /// strikes a building leaves it for a man with ground beside him, as when
    /// he is watched, unless he was ordered onto it.
    pub(super) fn stand_beside(
        &self,
        field: &Field,
        places: &mut Places,
        fighters: &[(EntityId, Member)],
        picks: &mut [Option<Pick>],
    ) -> Vec<u64> {
        let mut hands = Vec::new();
        par_map_into(fighters.len(), &mut hands, |i| {
            let (id, member) = fighters[i];
            let unit = self.unit(id)?;
            let radius = self.hand_radius(&unit)?;
            let (target, new) = picks[i]?;
            let razing = field
                .index(target)
                .is_some_and(|k| field.bodies[k].building);
            let free = new.is_some()
                || (self.combat.attackers.get(&id)).is_some_and(|a| a.origin.is_some());
            let waited = member.charge >= self.strike_period(&unit);
            Some((unit, radius, waited, razing && free))
        });
        let mut striking: Vec<u64> = fighters.iter().map(|&(id, _)| self.men(id)).collect();
        let now = self.tick.0;
        let mut turns: Vec<_> = (0..fighters.len())
            .filter_map(|i| {
                let (unit, radius, waited, razing) = hands[i]?;
                let (_, new) = picks[i]?;
                let (id, member) = fighters[i];
                let last = waited || new.is_some() || member.from > now;
                let turn = u8::from(last).max(2 * u8::from(razing));
                Some(((turn, member.from, id), i, unit, radius, razing))
            })
            .collect();
        turns.sort_unstable_by_key(|turn| turn.0);
        for (_, i, unit, radius, razing) in turns {
            let men = striking[i];
            if razing && let Some((target, goal)) = self.open_man(field, places, &unit, true) {
                picks[i] = Some((target, Some(goal)));
                striking[i] = places.take(field, target, radius, men);
                continue;
            }
            striking[i] = picks[i].map_or(0, |(target, _)| places.take(field, target, radius, men));
            if striking[i] == 0
                && let Some((target, goal, placed)) = self.open_enemy(field, places, &unit, men)
            {
                picks[i] = Some((target, Some(goal)));
                striking[i] = placed;
            }
        }
        striking
    }

    /// The nearest enemy that `men` hand weapons of `unit`'s file still find
    /// ground beside and have a clear way to, a man before a building; they
    /// take it.
    pub(super) fn open_enemy(
        &self,
        field: &Field,
        places: &mut Places,
        unit: &GameUnit,
        men: u64,
    ) -> Option<Placed> {
        if let Some((target, goal)) = self.open_man(field, places, unit, false) {
            let placed = places.take(field, target, unit.kind.collision_radius(), men);
            return Some((target, goal, placed));
        }
        self.open_building(field, places, unit, men)
    }

    /// The nearest enemy unit with ground beside it that `unit` has a clear
    /// way to; of the very `nearest` alone if asked so, as a watched soldier
    /// on a building looks: a wall hides all behind it, one look each.
    fn open_man(
        &self,
        field: &Field,
        places: &Places,
        unit: &GameUnit,
        nearest: bool,
    ) -> Option<(EntityId, Goal)> {
        let foes: Vec<usize> = (0..places.open.len())
            .filter(|&n| {
                let (player, cells) = &places.open[n];
                !cells.is_empty() && self.is_enemy(unit.player, *player)
            })
            .collect();
        if foes.is_empty() {
            return None;
        }
        let radius = unit.kind.collision_radius();
        let here = field.stands(unit);
        let home = cell(here);
        let mut near: BinaryHeap<Reverse<(i64, EntityId, usize)>> = BinaryHeap::new();
        for ring in 0..=RINGS + 1 {
            // Nothing in this ring or beyond is nearer than `proved`.
            let proved = if ring > RINGS {
                i64::MAX
            } else {
                i64::from((ring - 1).max(0) * CELL).pow(2)
            };
            while let Some(&Reverse((away, target, k))) = near.peek()
                && away <= proved
            {
                near.pop();
                if !self.field_target(field, &field.bodies[k], unit.player) {
                    continue;
                }
                let goal = self.held_goal(unit, target);
                if goal.is_some() || nearest {
                    return goal.map(|goal| (target, goal));
                }
            }
            if ring > RINGS {
                break;
            }
            for at in field_ring(home, ring).map(key) {
                let bodies = foes.iter().filter_map(|&n| places.open[n].1.get(&at));
                for &k in bodies.flatten() {
                    let k = k as usize;
                    if places.left[k] >= share(radius, places.radii[k]) {
                        let b = &field.bodies[k];
                        near.push(Reverse((squared(b.at, here), b.id, k)));
                    }
                }
            }
        }
        None
    }

    /// The nearest enemy building `unit` has a clear way to.
    fn open_building(
        &self,
        field: &Field,
        places: &mut Places,
        unit: &GameUnit,
        men: u64,
    ) -> Option<Placed> {
        if places.buildings.is_empty() {
            return None;
        }
        // One ring more than for men: its wall is nearer than its middle.
        let here = field.stands(unit);
        let home = cell(here);
        let near = (0..=RINGS + 1).flat_map(|ring| field_ring(home, ring));
        let near = near.filter_map(|at| places.buildings.get(&key(at)));
        let mut near: Vec<_> = near
            .flatten()
            .map(|&k| &field.bodies[k as usize])
            .filter(|b| self.is_enemy(unit.player, b.player))
            .map(|b| (squared(b.at, here), b.id))
            .collect();
        near.sort_unstable();
        near.into_iter().find_map(|(_, target)| {
            let body = &field.bodies[field.index(target)?];
            let open = self.field_target(field, body, unit.player);
            let goal = open.then(|| self.held_goal(unit, target)).flatten()?;
            let radius = unit.kind.collision_radius();
            Some((target, goal, places.take(field, target, radius, men)))
        })
    }
}

/// The cells `ring` cells away from `home`.
fn field_ring(home: (i32, i32), ring: i32) -> impl Iterator<Item = (i32, i32)> {
    (-ring..=ring).flat_map(move |dy| {
        let step = if dy.abs() == ring { 1 } else { 2 * ring };
        (-ring..=ring)
            .step_by(step.max(1) as usize)
            .map(move |dx| (home.0 + dx, home.1 + dy))
    })
}
