//! Soldiers who turn back on a march (#1669): the owner sees units "going back in force over
//! short distances". Seen from outside like `arrival`: the observer keeps each marching soldier's
//! own track of the last minute, and what gave him his last orders.
//!
//! He has turned back when he comes again within a tile of a point of his own track after he had
//! been four tiles or more away from it. The way round a wood or to a bridge does not come back
//! over itself, so it does not count. A walk ends at its goal and with its order; a fight ends only
//! the track, and a new one begins when he marches on.
use super::arrival::{Point, Seen, TILE, near, squared};
use aoe_simulation::OrderIssuer;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    ops::AddAssign,
};

/// How far from a point of his track he must have been.
const AWAY: i64 = 4 * TILE;
/// How near to that point he must come again.
const BACK: i64 = TILE;
/// Ticks within which he must be back (a minute).
const WITHIN: u64 = 600;
/// A turn without a new order this soon after one is counted apart too (ten seconds): it tells how
/// many could still be the late effect of an order. No cause depends on it.
const SOON: u64 = 100;
/// A soldier this far from where his way back ended has gone on. One who goes on over his own track
/// is found there sooner.
const ON_AGAIN: i64 = AWAY + 2 * BACK;
/// Points of the track (about a tile each) on hard ground that make a march across it.
const CROSSED: u8 = 3;

/// Who gave an order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::game_score) enum Giver {
    Person,
    Ai,
    Captain,
    Other,
}

impl From<OrderIssuer> for Giver {
    fn from(issuer: OrderIssuer) -> Self {
        match issuer {
            OrderIssuer::Player => Self::Person,
            OrderIssuer::ExternalAi | OrderIssuer::RustAi => Self::Ai,
            OrderIssuer::Captain => Self::Captain,
            OrderIssuer::AutoScout
            | OrderIssuer::Steward
            | OrderIssuer::Vassal
            | OrderIssuer::Automation => Self::Other,
        }
    }
}

/// Turns back, by what made the soldier turn.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct Turned {
    /// A new order sent him the other way, in all, by who gave it, and those he obeyed only after
    /// he had walked on for a tile or more.
    pub sent_back: u64,
    pub sent_back_late: u64,
    pub sent_back_by_person: u64,
    pub sent_back_by_ai: u64,
    pub sent_back_by_captain: u64,
    pub sent_back_by_other: u64,
    /// A new order led him on, and he walked back first.
    pub went_back_first: u64,
    /// No new order: his route or his place in the army led him back. And those of them that came
    /// within ten seconds of an order that did not send him back.
    pub without_order: u64,
    pub without_order_soon_after_one: u64,
}

impl Turned {
    fn count(&mut self, cause: Cause) {
        match cause {
            Cause::SentBack { giver, late } => {
                self.sent_back += 1;
                self.sent_back_late += u64::from(late);
                *match giver {
                    Giver::Person => &mut self.sent_back_by_person,
                    Giver::Ai => &mut self.sent_back_by_ai,
                    Giver::Captain => &mut self.sent_back_by_captain,
                    Giver::Other => &mut self.sent_back_by_other,
                } += 1;
            }
            Cause::WentBackFirst => self.went_back_first += 1,
            Cause::WithoutOrder { soon } => {
                self.without_order += 1;
                self.without_order_soon_after_one += u64::from(soon);
            }
            Cause::OnAgain => {}
        }
    }
}

impl AddAssign<&Turned> for Turned {
    fn add_assign(&mut self, other: &Self) {
        self.sent_back += other.sent_back;
        self.sent_back_late += other.sent_back_late;
        self.sent_back_by_person += other.sent_back_by_person;
        self.sent_back_by_ai += other.sent_back_by_ai;
        self.sent_back_by_captain += other.sent_back_by_captain;
        self.sent_back_by_other += other.sent_back_by_other;
        self.went_back_first += other.went_back_first;
        self.without_order += other.without_order;
        self.without_order_soon_after_one += other.without_order_soon_after_one;
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct TurnBacks {
    /// Marches of soldiers that began, counted as in `Arrival::marches`.
    pub marches: u64,
    /// Marches a person saw a part of, and those seen on hard ground (`hard_ground`).
    pub watched_marches: u64,
    pub watched_hard_marches: u64,
    /// Turns back where a person was looking, and where nobody was.
    pub watched: Turned,
    pub unwatched: Turned,
}

impl AddAssign<&TurnBacks> for TurnBacks {
    fn add_assign(&mut self, other: &Self) {
        self.marches += other.marches;
        self.watched_marches += other.watched_marches;
        self.watched_hard_marches += other.watched_hard_marches;
        self.watched += &other.watched;
        self.unwatched += &other.unwatched;
    }
}

/// A river bank, a forest edge or a narrow place: nature blocks five or more of the 25 tiles
/// around `tile`, as a straight edge two tiles away does. A few trees or rocks do not.
pub(super) fn hard_ground(tile: (i32, i32), walkable: impl Fn((i32, i32)) -> bool) -> bool {
    let around = (-2..=2).flat_map(|dx| (-2..=2).map(move |dy| (tile.0 + dx, tile.1 + dy)));
    around.filter(|&tile| !walkable(tile)).nth(4).is_some()
}

/// One soldier after a tick.
pub(super) struct Step<'a> {
    pub seen: &'a Seen,
    /// A march of his began with this tick.
    pub began: bool,
    /// Who gave the order of `Seen::ordered`.
    pub giver: Option<Giver>,
    /// A person looks at the ground where he is.
    pub watched: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Cause {
    SentBack {
        giver: Giver,
        late: bool,
    },
    WentBackFirst,
    WithoutOrder {
        soon: bool,
    },
    /// The end of a turn back already counted: he goes on where he was going.
    OnAgain,
}

struct Order {
    /// When it showed.
    tick: u64,
    /// Where he was going until then, if anywhere.
    before: Option<Point>,
    goal: Point,
    giver: Giver,
}

struct Walk {
    /// Where he was, about a tile apart, the oldest first.
    track: VecDeque<(u64, Point)>,
    goal: Option<Point>,
    ordered: Option<u64>,
    orders: Vec<Order>,
    /// He turned back and has not gone on again: the place farthest from his goal since then.
    back: Option<Point>,
    watched: bool,
    hard: u8,
    seen: u64,
}

impl Walk {
    /// Whether an order showed while he was about the point `at` of his track. The track knows
    /// where he was to a tile, so the tile before and the one after belong to it.
    fn ordered_at(&self, at: usize) -> bool {
        let about = self.track[at.saturating_sub(1)].0..=self.track[at + 1].0;
        self.orders.iter().any(|order| about.contains(&order.tick))
    }

    /// The order that sent him back on his way out, from the point `start` of his track to the
    /// point `far` where he turned: until it came he was sent on, and since then back. However
    /// long he still walked on, that order turned him.
    fn sent_back(&self, start: usize, old: usize, far: usize) -> Option<&Order> {
        let (place, turned) = (self.track[old].1, self.track[far].1);
        let back = |goal: Point| squared(goal, place) < squared(goal, turned);
        let on_the_way = self.track[start].0..=self.track[far + 1].0;
        let orders = self.orders.iter().rev();
        orders
            .filter(|order| on_the_way.contains(&order.tick))
            .take_while(|order| back(order.goal))
            // An order that only says again where he was going already turned nobody.
            .find(|order| order.before.is_some_and(|before| !back(before)))
    }

    /// Why he is back on his own track, on the way to `goal`; `None` when he is not.
    fn turn(&self, goal: Point) -> Option<Cause> {
        let track = &self.track;
        let last = track.len().checked_sub(1)?;
        let now = track[last].1;
        let (old, far) = (0..last).rev().find_map(|old| {
            let place = track[old].1;
            if squared(place, now) > BACK * BACK {
                return None;
            }
            let far = (old + 1..last).max_by_key(|&at| squared(place, track[at].1))?;
            (squared(place, track[far].1) >= AWAY * AWAY).then_some((old, far))
        })?;
        let (place, turned) = (track[old].1, track[far].1);
        let mut start = old;
        while start > 0 && squared(track[start - 1].1, turned) > squared(track[start].1, turned) {
            start -= 1;
        }
        if let Some(order) = self.sent_back(start, old, far) {
            return Some(Cause::SentBack {
                giver: order.giver,
                late: order.tick < track[far - 1].0,
            });
        }
        // Which half led away from the goal: the way out, begun at `start`, or the way back?
        let out_was_back = squared(goal, turned) > squared(goal, place);
        Some(if self.ordered_at(if out_was_back { start } else { far }) {
            Cause::WentBackFirst
        } else if out_was_back && self.back.is_some() {
            Cause::OnAgain
        } else {
            let soon = track[far].0.saturating_sub(SOON)..=track[far + 1].0;
            Cause::WithoutOrder {
                soon: self.orders.iter().any(|order| soon.contains(&order.tick)),
            }
        })
    }
}

/// The marching soldiers.
#[derive(Default)]
pub(super) struct Turns(HashMap<u32, Walk>);

impl Turns {
    /// One soldier after tick `tick`. `hard` says whether he stands on hard ground; it is asked
    /// only where a person is looking.
    pub fn watch(
        &mut self,
        tick: u64,
        step: &Step<'_>,
        hard: impl FnOnce() -> bool,
        counts: &mut TurnBacks,
    ) {
        let (id, here) = (step.seen.id, step.seen.position);
        counts.marches += u64::from(step.began);
        if step.seen.fighting {
            if let Some(walk) = self.0.get_mut(&id) {
                walk.seen = tick;
                walk.track.clear();
                walk.orders.clear();
                (walk.goal, walk.back) = (None, None);
            }
            return;
        }
        let Some(goal) = step.seen.goal.filter(|&goal| !near(here, goal)) else {
            self.0.remove(&id);
            return;
        };
        if step.began {
            // An order in the middle of a walk is a new march on the same track.
            let walk = self.0.entry(id).or_insert_with(|| Walk {
                track: VecDeque::from([(tick, here)]),
                goal: None,
                ordered: None,
                orders: Vec::new(),
                back: None,
                watched: false,
                hard: 0,
                seen: tick,
            });
            (walk.watched, walk.hard) = (false, 0);
        }
        let Some(walk) = self.0.get_mut(&id) else {
            return;
        };
        walk.seen = tick;
        if walk.ordered != step.seen.ordered {
            walk.ordered = step.seen.ordered;
            if let Some(giver) = step.giver {
                walk.orders.push(Order {
                    tick,
                    before: walk.goal,
                    goal,
                    giver,
                });
            }
        }
        walk.goal = Some(goal);
        if step.watched && !walk.watched {
            walk.watched = true;
            counts.watched_marches += 1;
        }
        let last = walk.track.back().map(|&(_, place)| place);
        if last.is_some_and(|last| squared(last, here) < TILE * TILE) {
            return;
        }
        walk.track.push_back((tick, here));
        let since = tick.saturating_sub(WITHIN);
        while walk.track.front().is_some_and(|&(at, _)| at < since) {
            walk.track.pop_front();
        }
        walk.orders.retain(|order| order.tick >= since);
        if step.watched && walk.hard < CROSSED && hard() {
            walk.hard += 1;
            counts.watched_hard_marches += u64::from(walk.hard == CROSSED);
        }
        if let Some(end) = walk.back {
            if squared(goal, here) > squared(goal, end) {
                walk.back = Some(here);
            } else if squared(end, here) > ON_AGAIN * ON_AGAIN {
                walk.back = None;
            }
        }
        if let Some(cause) = walk.turn(goal) {
            let turned = if step.watched {
                &mut counts.watched
            } else {
                &mut counts.unwatched
            };
            turned.count(cause);
            // The rest of the same way back is no second turn.
            walk.back = (cause != Cause::OnAgain).then_some(here);
            walk.track = VecDeque::from([(tick, here)]);
        }
    }

    /// Forgets the soldiers that did not show after tick `tick`: dead or inside something.
    pub fn finish(&mut self, tick: u64) {
        self.0.retain(|_, walk| walk.seen == tick);
    }
}
