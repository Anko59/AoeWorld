//! Shared portal answers (#1524 W4): a portal route found for one order
//! answers every later order to the same destination component whose origin
//! lies in a component the route passes through, so an army sent to one
//! place pays one portal search, not one per carrier.
//!
//! Each answer keeps a witness per chunk it crosses (that chunk's collision
//! fingerprint). It is used only while every chunk of the used part reads the
//! same, so the waypoints are a portal path on today's ground; a route found
//! elsewhere may be shorter, which only makes this one a guide, as the
//! weighted search already is.
//!
//! A search that ends without a route (unreachable, or out of expansions)
//! is kept per exact origin and destination with every chunk it read: while
//! they all read the same, the same search would end the same way, so it is
//! answered without running again (one asia14 order ran its 8,193-expansion
//! search 295 times in 12 ticks).
//!
//! A tile leg searched for one order (`legs.rs`) answers the same leg of
//! later orders the same way.
//!
//! Determinism: an answer found in tick `t` answers only from tick `t + 1`,
//! and the answers kept per destination are the newest by a total order on
//! their content, so which worker found what first never changes a result.
use super::*;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

#[path = "answers/legs.rs"]
mod legs;
pub(crate) use legs::{LegKey, SharedLeg};

/// Shared answers and the tick a search runs in.
pub(crate) type Shared<'a> = Option<(&'a PortalAnswers, u64)>;
/// A chunk-local land component: a chunk and a label of its grid.
pub(super) type Component = (Key, u16);
/// Answers kept per destination component.
const ANSWERS_PER_DESTINATION: usize = 4;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Answer {
    /// Reversed tick, so the newest sort first.
    newest: Reverse<u64>,
    origin: Component,
    waypoints: Vec<TileCoord>,
    /// The component of each waypoint.
    components: Vec<Component>,
    /// Each chunk the waypoints cross with its fingerprint, in path order.
    chunks: Vec<(Key, [u8; 32])>,
    cost: u64,
}

/// A search that found no route, and the chunks it read.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Refusal {
    newest: Reverse<u64>,
    bounded: bool,
    chunks: Vec<(Key, [u8; 32])>,
}

/// The portal routes of recent ticks, by destination component, and the
/// refusals by exact endpoints. Not part of the game state: what it answers
/// is a pure function of earlier ticks.
#[derive(Debug, Default)]
pub struct PortalAnswers {
    answers: Mutex<BTreeMap<Component, Vec<Answer>>>,
    /// By origin, destination and expansion bound.
    refusals: Mutex<BTreeMap<(TileCoord, TileCoord, u32), Vec<Refusal>>>,
    /// Searches answered by a kept route, and routes kept (a report only).
    answered: AtomicU64,
    kept: AtomicU64,
    /// Tile legs by view, start, target and proof mode (`legs.rs`).
    legs: Mutex<BTreeMap<LegKey, Vec<SharedLeg>>>,
    legs_answered: AtomicU64,
    legs_kept: AtomicU64,
}

/// The fingerprint of `key` an answer is checked against: zero for a chunk
/// whose neighbourhood reads as the empty overlay (no hash to compute).
pub(super) fn witness(overlay: &ResourceOverlay, key: Key) -> [u8; 32] {
    if overlay.navigation_unchanged(key) {
        [0; 32]
    } else {
        overlay.navigation_key(key)
    }
}

impl PortalAnswers {
    /// Forgets the answers found before `tick`, and all but the newest
    /// few of each destination. Called between parallel stages only: a
    /// search never sees an answer evicted by another worker's find.
    pub fn forget_before(&self, tick: u64) {
        if let Ok(mut answers) = self.answers.lock() {
            answers.retain(|_, kept| {
                kept.retain(|answer| answer.newest.0 >= tick);
                kept.truncate(ANSWERS_PER_DESTINATION);
                !kept.is_empty()
            });
        }
        if let Ok(mut refusals) = self.refusals.lock() {
            refusals.retain(|_, kept| {
                kept.retain(|refusal| refusal.newest.0 >= tick);
                kept.truncate(1);
                !kept.is_empty()
            });
        }
        self.forget_legs_before(tick);
    }

    /// How a search between `endpoints` ended before `tick`,
    /// when every chunk it read still reads the same on `overlay`.
    pub(super) fn refused(
        &self,
        endpoints: (TileCoord, TileCoord, u32),
        tick: u64,
        overlay: &ResourceOverlay,
    ) -> Option<HierarchicalOutcome> {
        let refusals = self.refusals.lock().ok()?;
        let refusal = refusals.get(&endpoints)?.iter().find(|r| {
            r.newest.0 < tick
                && r.chunks
                    .iter()
                    .all(|&(key, stamp)| witness(overlay, key) == stamp)
        })?;
        self.answered.fetch_add(1, Ordering::Relaxed);
        Some(if refusal.bounded {
            HierarchicalOutcome::Bounded
        } else {
            HierarchicalOutcome::Unreachable
        })
    }

    /// Keeps a search between `endpoints` (and with their expansion bound)
    /// that ended without a route in `tick`, having read `chunks`.
    pub(super) fn refuse(
        &self,
        tick: u64,
        endpoints: (TileCoord, TileCoord, u32),
        bounded: bool,
        chunks: Vec<(Key, [u8; 32])>,
    ) {
        let refusal = Refusal {
            newest: Reverse(tick),
            bounded,
            chunks,
        };
        self.kept.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut refusals) = self.refusals.lock() {
            let kept = refusals.entry(endpoints).or_default();
            if let Err(at) = kept.binary_search(&refusal) {
                kept.insert(at, refusal);
            }
        }
    }

    /// Answers and refusals kept, over all destinations.
    pub fn len(&self) -> usize {
        let answers = self
            .answers
            .lock()
            .map_or(0, |answers| answers.values().map(Vec::len).sum());
        let refusals = self
            .refusals
            .lock()
            .map_or(0, |refusals| refusals.values().map(Vec::len).sum());
        let legs = self
            .legs
            .lock()
            .map_or(0, |legs| legs.values().map(Vec::len).sum());
        answers + refusals + legs
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Searches answered by a kept route and routes kept, since the start.
    pub fn counts(&self) -> (u64, u64) {
        (
            self.answered.load(Ordering::Relaxed),
            self.kept.load(Ordering::Relaxed),
        )
    }

    /// Waypoints from `origin` to `destination` found before `tick` whose
    /// chunks all still read the same on `overlay`.
    pub(super) fn find(
        &self,
        origin: Component,
        destination: Component,
        tick: u64,
        overlay: &ResourceOverlay,
    ) -> Option<(Vec<TileCoord>, u64)> {
        let answers = self.answers.lock().ok()?;
        for answer in answers.get(&destination)? {
            if answer.newest.0 >= tick {
                continue;
            }
            let start = if answer.origin == origin {
                0
            } else {
                match answer.components.iter().position(|c| *c == origin) {
                    Some(at) => at,
                    None => continue,
                }
            };
            let first = chunk_of(answer.waypoints[start]);
            let used = answer.chunks.iter().skip_while(|(key, _)| *key != first);
            if used
                .clone()
                .all(|&(key, stamp)| witness(overlay, key) == stamp)
                && used.count() > 0
            {
                let cost = if start == 0 { answer.cost } else { 0 };
                self.answered.fetch_add(1, Ordering::Relaxed);
                return Some((answer.waypoints[start..].to_vec(), cost));
            }
        }
        None
    }

    /// Keeps a route found in `tick`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn remember(
        &self,
        tick: u64,
        origin: Component,
        destination: Component,
        waypoints: Vec<TileCoord>,
        components: Vec<Component>,
        chunks: Vec<(Key, [u8; 32])>,
        cost: u64,
    ) {
        let answer = Answer {
            newest: Reverse(tick),
            origin,
            waypoints,
            components,
            chunks,
            cost,
        };
        self.kept.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut answers) = self.answers.lock() {
            let kept = answers.entry(destination).or_default();
            if let Err(at) = kept.binary_search(&answer) {
                kept.insert(at, answer);
            }
        }
    }
}
