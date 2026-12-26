//! Where a scout rides next. The regions round it are read in the order a
//! walk reaches them; on their borders to the dark it weighs the way there
//! against how much is dark, where the other scouts are, whether it would
//! turn back, and what hurt it.
use super::goals::{APART_TILES, Goals};
use super::view::{ChunkView, WIDE_DARK};
use super::{AutoScout, OWN_SIGHT_TILES, near, tie};
use crate::{GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId, TileCoord};
use aoe_map::{DIAGONAL_COST, ORTHOGONAL_COST, RegionVisit, Rounds, straight_cost};
use std::collections::BTreeMap;

/// Goals are compared in tiles of way.
const TILE: u64 = ORTHOGONAL_COST as u64;
/// A crumb of dark is worth a full dark border this much farther on.
const CRUMB_TILES: u64 = 32;
/// Turning right back counts as this much farther, half of it to ride aside.
const TURN_TILES: u64 = 12;
/// A Ranger's scout leaves its own side for ground this much nearer.
const SIDE_TILES: u64 = 32;
/// What a ride past an enemy that hit it counts for.
const DANGER_TILES: u64 = 48;
/// Goals nearer than this to such an enemy are left alone.
pub(super) const DANGER_ROUND: i32 = 14;
/// One goal is weighed for each square of this side and each way to ride.
const SQUARE: i32 = 8;

#[derive(Debug)]
pub(super) struct Search {
    rounds: Rounds,
    salt: u64,
    best: Option<Choice>,
}

/// The way it counts for, the tie-breaker and the tile.
type Choice = (u64, u64, TileCoord);

pub(super) enum Found {
    Pending,
    Goal(TileCoord),
    Nothing,
}

/// What a scout weighs besides the ground.
pub(super) struct Mind<'a> {
    who: (PlayerId, EntityId),
    from: TileCoord,
    heading: Option<(i32, i32)>,
    side: Option<(TileCoord, (i32, i32))>,
    goals: &'a Goals,
}

impl Search {
    pub(super) fn new(kind: UnitKind, player: PlayerId, from: TileCoord, salt: u64) -> Self {
        let player = if kind.is_naval() {
            aoe_map::ANY_PLAYER
        } else {
            u32::from(player.0)
        };
        Self {
            rounds: Rounds::new(player, from),
            salt,
            best: None,
        }
    }

    pub(super) fn update_hash(&self, hash: &mut blake3::Hasher) {
        let (trail, last, open) = self.rounds.state();
        super::hash_tile(hash, self.rounds.start());
        hash.update(&self.salt.to_le_bytes());
        hash.update(&trail.to_le_bytes());
        hash.update(&[u8::from(last.is_some())]);
        if let Some((cost, at)) = last {
            hash.update(&cost.to_le_bytes());
            super::hash_tile(hash, at);
        }
        hash.update(&(open.len() as u64).to_le_bytes());
        for &(cost, y, x) in open {
            hash.update(&cost.to_le_bytes());
            super::hash_tile(hash, TileCoord::new(x, y));
        }
        hash.update(&[u8::from(self.best.is_some())]);
        if let Some((cost, tie, tile)) = self.best {
            hash.update(&cost.to_le_bytes());
            hash.update(&tie.to_le_bytes());
            super::hash_tile(hash, tile);
        }
    }
}

/// The way to a goal in the region of `visit`. That is entered where it is
/// nearest, which by itself makes the way to a goal aslant longer, by up to
/// this much of the way in. A goal in sight counts as straight ahead then.
fn way_to(from: TileCoord, visit: &RegionVisit, tile: TileCoord) -> u64 {
    let way = visit.cost + straight_cost(visit.entry, tile);
    let straight = straight_cost(from, tile);
    let aslant = visit.cost * u64::from(2 * ORTHOGONAL_COST - DIAGONAL_COST) / TILE;
    if near(from, tile) <= OWN_SIGHT_TILES && way <= straight + aslant {
        straight
    } else {
        way
    }
}

/// What it counts for to ride along `leg` after `heading`: nothing straight
/// ahead, more the farther it turns, `TURN_TILES` for right back.
pub(super) fn turn(heading: (i32, i32), leg: (i32, i32)) -> u64 {
    let square = |v: i32| u64::from(v.unsigned_abs()).pow(2);
    let long = |(x, y): (i32, i32)| square(x) + square(y);
    let both = long(leg).saturating_mul(long(heading)).isqrt().max(1);
    let along = i64::from(leg.0) * i64::from(heading.0) + i64::from(leg.1) * i64::from(heading.1);
    let off = (both as i64 - along).max(0) as u64;
    off * TURN_TILES * TILE / (2 * both)
}

/// Which of the four sides of `from` a tile lies on.
fn side(from: TileCoord, tile: TileCoord) -> u8 {
    let (x, y) = (tile.x - from.x, tile.y - from.y);
    if x.abs() >= y.abs() {
        u8::from(x < 0)
    } else {
        2 + u8::from(y < 0)
    }
}

impl GameWorld {
    pub(super) fn scout_mind<'a>(
        &self,
        who: (PlayerId, EntityId),
        job: &AutoScout,
        goals: &'a Goals,
    ) -> Mind<'a> {
        let id = who.1;
        let from = self.unit(id).map(|unit| unit.position.tile_floor());
        Mind {
            who,
            from: from.unwrap_or_default(),
            heading: job.heading,
            side: self.ranger_side(id),
            goals,
        }
    }

    /// Reads up to `regions` more regions; also returns how many it read.
    pub(super) fn scout_search(
        &self,
        kind: UnitKind,
        job: &AutoScout,
        mind: &Mind<'_>,
        search: &mut Search,
        regions: u32,
    ) -> (Found, u32) {
        let player = mind.who.0;
        let known = |chunk| self.explored_chunk(player, chunk).is_some();
        let answer = self.with_unit_regions(kind, |layer, ground| {
            for read in 0..regions {
                let visit = layer.next_round(ground, &mut search.rounds, &known);
                let Some(visit) =
                    visit.filter(|v| search.best.is_none_or(|(best, ..)| v.cost < best))
                else {
                    // Everything farther on costs more than the best.
                    let found = search
                        .best
                        .map_or(Found::Nothing, |best| Found::Goal(best.2));
                    return (found, read);
                };
                let view = ChunkView::of(self, player, visit.chunk);
                // The nearest tile of each square: its neighbours differ little.
                // Near the scout one square holds goals to two sides.
                let mut squares = BTreeMap::<(u8, i32, i32), Choice>::new();
                for tile in view.border() {
                    if tile == mind.from
                        || !layer.visited(&visit, tile)
                        || job.avoids(tile, self.tick.0)
                    {
                        continue;
                    }
                    let way = way_to(mind.from, &visit, tile);
                    let choice = (way, tie(search.salt, tile), tile);
                    squares
                        .entry((side(mind.from, tile), tile.x / SQUARE, tile.y / SQUARE))
                        .and_modify(|kept| *kept = choice.min(*kept))
                        .or_insert(choice);
                }
                for (way, tie, tile) in squares.into_values() {
                    let weight = mind.weigh(job, self.tick.0, way, view.dark_round(tile), tile);
                    let choice = (weight, tie, tile);
                    if search.best.is_none_or(|best| choice < best) {
                        search.best = Some(choice);
                    }
                }
            }
            (Found::Pending, regions)
        });
        // A failed terrain read says nothing about the ground: ask again.
        answer.unwrap_or((Found::Pending, regions))
    }

    /// Whether `tile` still lies beside ground its player has not seen.
    pub(super) fn beside_dark(&self, player: PlayerId, tile: TileCoord) -> bool {
        let config = self.config();
        [(0, -1), (-1, 0), (1, 0), (0, 1)].iter().any(|(dx, dy)| {
            let next = TileCoord::new(tile.x + dx, tile.y + dy);
            (0..config.width_tiles).contains(&next.x)
                && (0..config.height_tiles).contains(&next.y)
                && self.visibility(player, next) == crate::TileVisibility::Unexplored
        })
    }
}

impl Mind<'_> {
    fn weigh(&self, job: &AutoScout, now: u64, way: u64, dark: u32, tile: TileCoord) -> u64 {
        let wide = u64::from(WIDE_DARK);
        let crumb = (wide - u64::from(dark).min(wide)) * CRUMB_TILES * TILE / wide;
        let leg = (tile.x - self.from.x, tile.y - self.from.y);
        let towards =
            |(x, y): (i32, i32)| i64::from(leg.0) * i64::from(x) + i64::from(leg.1) * i64::from(y);
        let mut weight = way + crumb;
        weight += self.heading.map_or(0, |heading| turn(heading, leg));
        let close = self.goals.close(self.who.0, self.who.1, tile);
        weight += close.map_or(0, |close| (APART_TILES - close) as u64 * TILE);
        if let Some((ranger, (x, y))) = self.side
            && (tile.x - ranger.x) * x + (tile.y - ranger.y) * y <= 0
        {
            weight += way + SIDE_TILES * TILE;
        }
        let past = job.dangers.iter().any(|&(at, until)| {
            until > now
                && near(at, self.from) <= 2 * DANGER_ROUND
                && towards((at.x - self.from.x, at.y - self.from.y)) > 0
        });
        weight + if past { DANGER_TILES * TILE } else { 0 }
    }
}
