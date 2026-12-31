//! The priced walks of one order, one for each producer and size of walker.
//! A walk is kept until ground closes on the tiles it used. Ground that
//! changes elsewhere, or opens, costs nothing: the length only ranks producers
//! and estimates arrival, so an older, longer way may stay.
use super::*;
use aoe_core::{PlayerId, TileCoord, TileRect};
use aoe_map::{LandBucket, March, Spread};

/// The searches of one filling, by size of walker and where they walk to.
pub(super) type Spreads = BTreeMap<(u8, TileCoord), Spread>;

/// Zero walks on water; the rest are the land sizes.
pub(super) fn size(kind: UnitKind) -> u8 {
    if kind.is_naval() {
        return 0;
    }
    LandBucket::for_radius(kind.collision_radius()).unwrap_or(LandBucket::Large) as u8 + 1
}

/// The ground could not be read, so whether there is a way is not known.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::game_world) struct Unread;

/// A place without a way is asked again this often, as only a new search can
/// notice that one opened.
const RETRY_SECONDS: u64 = 10;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Trips {
    walks: BTreeMap<(EntityId, u8), Trip>,
    /// Walks priced in this filling.
    #[serde(skip)]
    pub(super) searches: u64,
    /// Shared by the walks priced now; ground may change before the next.
    #[serde(skip)]
    spreads: Spreads,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Trip {
    to: TileCoord,
    priced: u64,
    walk: Option<Walk>,
}

/// A length, and the turns of the way it was measured along.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Walk {
    pub(super) length: u64,
    pub(super) points: Vec<TileCoord>,
}

/// Side of the squares closed ground is filed by.
const CELL: i64 = 16;

/// The tile box of ground that closed, one tile wider on each side, and the
/// owner of the gate it is, who still passes it.
type Shut = ((i64, i64), (i64, i64), Option<PlayerId>);

/// Ground that closed together, filed by place: a walk asks only about what
/// lies along it, however much closed elsewhere.
struct Closed(BTreeMap<(i64, i64), Vec<Shut>>);

impl Closed {
    fn new(areas: impl Iterator<Item = (TileRect, Option<PlayerId>)>) -> Self {
        let mut cells: BTreeMap<_, Vec<Shut>> = BTreeMap::new();
        for (area, admitted) in areas {
            let min = (i64::from(area.min.x) - 1, i64::from(area.min.y) - 1);
            let max = (i64::from(area.max.x), i64::from(area.max.y));
            for x in min.0.div_euclid(CELL)..=max.0.div_euclid(CELL) {
                for y in min.1.div_euclid(CELL)..=max.1.div_euclid(CELL) {
                    cells.entry((x, y)).or_default().push((min, max, admitted));
                }
            }
        }
        Self(cells)
    }

    /// Whether `walk` of `player` runs through closed ground or right beside it.
    fn crosses(&self, walk: &Walk, player: PlayerId) -> bool {
        let at = |tile: &TileCoord| (i64::from(tile.x), i64::from(tile.y));
        let ends = walk.points.iter().zip(walk.points.iter().skip(1));
        ends.map(|(a, b)| (at(a), at(b))).any(|(a, b)| {
            let (west, east) = if a.0 <= b.0 { (a, b) } else { (b, a) };
            (west.0.div_euclid(CELL)..=east.0.div_euclid(CELL)).any(|x| {
                // The rows the segment passes in this column of squares.
                let rows = if west.0 == east.0 {
                    [west.1, east.1]
                } else {
                    // Up to the next column: a steep segment climbs on the way.
                    [x * CELL, (x + 1) * CELL].map(|column| {
                        let column = column.clamp(west.0, east.0);
                        west.1 + (east.1 - west.1) * (column - west.0) / (east.0 - west.0)
                    })
                };
                let top = (rows[0].min(rows[1]) - 1).div_euclid(CELL);
                let bottom = (rows[0].max(rows[1]) + 1).div_euclid(CELL);
                self.0.range((x, top)..=(x, bottom)).any(|(_, shut)| {
                    shut.iter().any(|&(min, max, admitted)| {
                        admitted != Some(player) && meets(a, b, min, max)
                    })
                })
            })
        })
    }
}

/// Whether the segment from `a` to `b` meets the box.
fn meets(a: (i64, i64), b: (i64, i64), min: (i64, i64), max: (i64, i64)) -> bool {
    if a.0.max(b.0) < min.0 || a.0.min(b.0) > max.0 || a.1.max(b.1) < min.1 || a.1.min(b.1) > max.1
    {
        return false;
    }
    // The segment's line passes the box unless every corner is on one side.
    let side = |(x, y): (i64, i64)| ((b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0)).signum();
    let corners = [min, (min.0, max.1), (max.0, min.1), max].map(side);
    corners.iter().sum::<i64>().abs() < 4
}

impl Trips {
    pub(super) fn begin(&mut self, stands: impl Fn(&EntityId) -> bool) {
        self.searches = 0;
        self.spreads.clear();
        self.walks.retain(|(id, _), _| stands(id));
    }

    pub(super) fn done(&mut self) {
        self.spreads.clear();
    }

    /// The kept length to `to`, or the one `price` finds now. It is told
    /// whether the last look found no way. Nothing is kept of ground that
    /// could not be read: it is asked again next time.
    pub(super) fn length(
        &mut self,
        key: (EntityId, u8),
        to: TileCoord,
        world: &GameWorld,
        price: impl FnOnce(&mut Spreads, bool) -> Result<Option<Walk>, Unread>,
    ) -> Option<u64> {
        let now = world.tick.0;
        let retry = RETRY_SECONDS * u64::from(world.config.tick_hz);
        let known = self.walks.get(&key).filter(|trip| trip.to == to);
        let blocked = known.is_some_and(|trip| trip.walk.is_none());
        if let Some(trip) = known
            && (!blocked || now < trip.priced.saturating_add(retry))
        {
            return trip.walk.as_ref().map(|walk| walk.length);
        }
        self.searches += 1;
        let Ok(walk) = price(&mut self.spreads, blocked) else {
            // A search cut short by the read is no good to the next walk.
            self.spreads.clear();
            return None;
        };
        let length = walk.as_ref().map(|walk| walk.length);
        let trip = Trip {
            to,
            priced: now,
            walk,
        };
        self.walks.insert(key, trip);
        length
    }

    pub(super) fn hash(&self, hash: &mut blake3::Hasher) {
        hash.update(&(self.walks.len() as u64).to_le_bytes());
        for (&(building, size), trip) in &self.walks {
            hash.update(&building.0.to_le_bytes());
            hash.update(&[size, u8::from(trip.walk.is_some())]);
            hash.update(&trip.priced.to_le_bytes());
            let points = trip.walk.iter().flat_map(|walk| &walk.points);
            for tile in std::iter::once(&trip.to).chain(points) {
                hash.update(&tile.x.to_le_bytes());
                hash.update(&tile.y.to_le_bytes());
            }
            if let Some(walk) = &trip.walk {
                hash.update(&walk.length.to_le_bytes());
            }
        }
    }
}

impl ArmyOrders {
    /// The ground changed everywhere.
    pub(in crate::game_world) fn forget_walks(&mut self) {
        for order in self.open.values_mut() {
            order.trips.walks.clear();
        }
    }
}

impl GameWorld {
    /// `areas` closed: the walks through them are priced again when next
    /// asked.
    pub(in crate::game_world) fn army_ground_closed(&mut self, areas: &[TileRect]) {
        if self.economy.army_orders.open.is_empty() {
            return;
        }
        // A gate that closes, unlocked, still opens for its owner.
        let admitted = |area: TileRect| {
            self.building_at_tile(area.min)
                .and_then(|id| self.economy.buildings.get(&id))
                .filter(|b| b.kind.is_gate() && b.is_complete() && !b.gate_locked)
                .map(|b| b.player)
        };
        let closed = Closed::new(areas.iter().map(|&area| (area, admitted(area))));
        for order in self.economy.army_orders.open.values_mut() {
            let player = order.player;
            order.trips.walks.retain(|_, trip| {
                !trip
                    .walk
                    .as_ref()
                    .is_some_and(|walk| closed.crosses(walk, player))
            });
        }
    }

    /// The walk from the first of `froms` that has one, along the same
    /// cliffs, bridges and gates as movement. `around` says where the walkers
    /// of this search are, so it spreads that way first.
    fn army_march(
        &self,
        spreads: &mut Spreads,
        (player, kind): (PlayerId, UnitKind),
        froms: &[TileCoord],
        to: TileCoord,
        around: (TileCoord, TileCoord),
    ) -> Result<Option<(usize, March)>, Unread> {
        let spread = spreads
            .entry((size(kind), to))
            .or_insert_with(|| Spread::new(player.0.into(), to, around));
        self.with_unit_regions(kind, |regions, ground| regions.march(ground, spread, froms))
            .ok_or(Unread)
    }

    /// Time the region walk, including diagonal steps and road pace.
    pub(super) fn army_walk(
        &self,
        spreads: &mut Spreads,
        walker: (PlayerId, UnitKind),
        froms: &[TileCoord],
        to: TileCoord,
        around: (TileCoord, TileCoord),
    ) -> Result<Option<Walk>, Unread> {
        let Some((at, march)) = self.army_march(spreads, walker, froms, to, around)? else {
            return Ok(None);
        };
        let (player, kind) = walker;
        let Some(&from) = froms.get(at) else {
            return Ok(None);
        };
        if !kind.is_naval()
            && let Some(road) = self.army_road(player, from, to, march.cost)
            && let (Some(&first), Some(&last)) = (road.turns.first(), road.turns.last())
        {
            // A leg that could not be read is not one that is missing.
            let mut leg = |a: TileCoord, b: TileCoord| {
                if a == b && from != to {
                    return Ok(Some((0, vec![a])));
                }
                let march = self.army_march(spreads, walker, &[a], b, around)?;
                Ok(march.map(|(_, march)| (march.cost, march.points)))
            };
            if let (Some(start), Some(end)) = (leg(from, first)?, leg(last, to)?) {
                let length = start.0 + road.cost + end.0;
                if length < march.cost {
                    let points = [start.1, road.turns, end.1].concat();
                    return Ok(Some(Walk { length, points }));
                }
            }
        }
        Ok(Some(Walk {
            length: march.cost,
            points: march.points,
        }))
    }
}

#[cfg(test)]
mod tests;
