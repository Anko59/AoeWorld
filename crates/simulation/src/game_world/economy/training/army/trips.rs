//! The priced walks of one order, one for each producer and size of walker.
//! A walk is kept until ground closes on the tiles it used. Ground that
//! changes elsewhere, or opens, costs nothing: the length only ranks producers
//! and estimates arrival, so an older, longer way may stay.
use super::*;
use aoe_core::{TileCoord, TileRect};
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

impl Walk {
    /// Whether the way runs through `area` or right beside it.
    fn crosses(&self, area: TileRect) -> bool {
        let min = (i64::from(area.min.x) - 1, i64::from(area.min.y) - 1);
        let max = (i64::from(area.max.x), i64::from(area.max.y));
        let at = |tile: TileCoord| (i64::from(tile.x), i64::from(tile.y));
        let ends = self.points.iter().zip(self.points.iter().skip(1));
        ends.map(|(&a, &b)| (at(a), at(b))).any(|(a, b)| {
            if a.0.max(b.0) < min.0
                || a.0.min(b.0) > max.0
                || a.1.max(b.1) < min.1
                || a.1.min(b.1) > max.1
            {
                return false;
            }
            // The segment's line passes the box unless every corner is on
            // one side of it.
            let side =
                |(x, y): (i64, i64)| ((b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0)).signum();
            let corners = [min, (min.0, max.1), (max.0, min.1), max].map(side);
            corners.iter().sum::<i64>().abs() < 4
        })
    }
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
    /// whether the last look found no way.
    pub(super) fn length(
        &mut self,
        key: (EntityId, u8),
        to: TileCoord,
        world: &GameWorld,
        price: impl FnOnce(&mut Spreads, bool) -> Option<Walk>,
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
        let walk = price(&mut self.spreads, blocked);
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
    /// `area` closed: the walks through it are priced again when next asked.
    pub(in crate::game_world) fn army_ground_closed(&mut self, area: TileRect) {
        if self.economy.army_orders.open.is_empty() {
            return;
        }
        // A gate that closes, unlocked, still opens for its owner.
        let admitted = self
            .building_at_tile(area.min)
            .and_then(|id| self.economy.buildings.get(&id))
            .filter(|b| b.kind.is_gate() && b.is_complete() && !b.gate_locked)
            .map(|b| b.player);
        for order in self.economy.army_orders.open.values_mut() {
            if admitted == Some(order.player) {
                continue;
            }
            order
                .trips
                .walks
                .retain(|_, trip| !trip.walk.as_ref().is_some_and(|walk| walk.crosses(area)));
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
    ) -> Option<(usize, March)> {
        let spread = spreads
            .entry((size(kind), to))
            .or_insert_with(|| Spread::new(player.0.into(), to, around));
        self.with_unit_regions(kind, |regions, ground| regions.march(ground, spread, froms))?
    }

    /// Time the region walk, including diagonal steps and road pace.
    pub(super) fn army_walk(
        &self,
        spreads: &mut Spreads,
        walker: (PlayerId, UnitKind),
        froms: &[TileCoord],
        to: TileCoord,
        around: (TileCoord, TileCoord),
    ) -> Option<Walk> {
        let (at, march) = self.army_march(spreads, walker, froms, to, around)?;
        let (player, kind) = walker;
        let from = *froms.get(at)?;
        if !kind.is_naval()
            && let Some(road) = self.army_road(player, from, to, march.cost)
            && let (Some(&first), Some(&last)) = (road.turns.first(), road.turns.last())
        {
            let mut leg = |a: TileCoord, b: TileCoord| {
                if a == b && from != to {
                    return Some((0, vec![a]));
                }
                let (_, march) = self.army_march(spreads, walker, &[a], b, around)?;
                Some((march.cost, march.points))
            };
            if let (Some(start), Some(end)) = (leg(from, first), leg(last, to)) {
                let length = start.0 + road.cost + end.0;
                if length < march.cost {
                    let points = [start.1, road.turns, end.1].concat();
                    return Some(Walk { length, points });
                }
            }
        }
        Some(Walk {
            length: march.cost,
            points: march.points,
        })
    }
}
