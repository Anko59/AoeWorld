//! Queries against the live world, remembered for the life of one road plan.
//! A plan runs over several ticks, so an answer can be a few ticks old: a road
//! site laid on a tile that was built on since is refused at placement, and
//! the next replan reads the world afresh.
use super::plan::Site;
use super::road_cache::{Memo, Steps, Store};
use super::road_job::Network;
use super::*;
use aoe_core::BridgeSpan;
use std::cell::{Cell, RefCell};
use std::ops::{Deref, DerefMut};
pub(super) const TIER_GATE_ROAD: u8 = 5;
const BRIDGE_SPACING: i32 = 30;
pub(super) const STUB: i32 = 3;
pub(super) type Out = Option<(i32, i32)>;
pub(super) fn footprint_of(site: &Site) -> TileRect {
    let r = site.kind.rules();
    let (w, h) = if site.vertical {
        (r.depth, r.side)
    } else {
        (r.side, r.depth)
    };
    TileRect::from_xywh(site.tile.x, site.tile.y, w, h)
}

/// Two banks this close belong to one crossing: a second span there is never
/// wanted.
fn banks_crowd(a: TileCoord, b: TileCoord) -> bool {
    a.x.abs_diff(b.x) <= BRIDGE_SPACING as u32 && a.y.abs_diff(b.y) <= BRIDGE_SPACING as u32
}

impl GameWorld {
    /// Whether an own bridge (a foundation too) already serves the crossing
    /// `span` is planned for. The bridges of `planned` were drawn together with
    /// it, so a route over two channels may lay both; one laid from the plan
    /// may start a tile beside its site, so they are told by their ground.
    pub(super) fn bridge_crowded(
        &self,
        player: PlayerId,
        span: BridgeSpan,
        planned: &[Site],
    ) -> bool {
        let planned: Vec<_> = planned
            .iter()
            .filter_map(|s| BridgeSpan::new(s.tile, s.end?))
            .map(|s| s.footprint())
            .collect();
        self.live_work_sites(player, BuildingKind::Bridge)
            .filter_map(|b| b.bridge_span)
            .filter(|other| {
                let tiles = other.tiles();
                !planned.iter().any(|p| tiles.iter().any(|&t| p.contains(t)))
            })
            .any(|other| {
                [span.from, span.to]
                    .into_iter()
                    .any(|a| banks_crowd(a, other.from) || banks_crowd(a, other.to))
            })
    }
}

pub(super) fn center_of(r: TileRect) -> TileCoord {
    TileCoord::new((r.min.x + r.max.x) / 2, (r.min.y + r.max.y) / 2)
}

/// World answers one plan has read; owned by its planner across polls and
/// lent to each poll's view.
#[derive(Default)]
pub(super) struct Reads {
    passability: Store<TileCoord>,
    free_tiles: Store<TileCoord>,
    existing_tiles: Store<TileCoord>,
    edges: Steps,
    bridge_ok: BTreeMap<(TileCoord, TileCoord), bool>,
}

pub(super) struct View<'a> {
    pub(super) w: &'a GameWorld,
    net: &'a mut Network,
    last_building: Cell<Option<(TileCoord, Option<EntityId>)>>,
    passability: Memo<TileCoord>,
    free_tiles: Memo<TileCoord>,
    existing_tiles: Memo<TileCoord>,
    edges: RefCell<Steps>,
    bridge_ok: BTreeMap<(TileCoord, TileCoord), bool>,
}
impl Deref for View<'_> {
    type Target = Network;
    fn deref(&self) -> &Network {
        self.net
    }
}
impl DerefMut for View<'_> {
    fn deref_mut(&mut self) -> &mut Network {
        self.net
    }
}
impl<'a> View<'a> {
    pub(super) fn new(w: &'a GameWorld, net: &'a mut Network, reads: Reads) -> Self {
        #[cfg(test)]
        super::super::bridge::work::begin_poll();
        Self {
            w,
            net,
            last_building: Cell::new(None),
            passability: Memo::lend(reads.passability),
            free_tiles: Memo::lend(reads.free_tiles),
            existing_tiles: Memo::lend(reads.existing_tiles),
            edges: RefCell::new(reads.edges),
            bridge_ok: reads.bridge_ok,
        }
    }

    /// Hands the answers back to the planner for its next poll.
    pub(super) fn keep(self) -> Reads {
        Reads {
            passability: self.passability.keep(),
            free_tiles: self.free_tiles.keep(),
            existing_tiles: self.existing_tiles.keep(),
            edges: self.edges.into_inner(),
            bridge_ok: self.bridge_ok,
        }
    }
    pub(super) fn passable(&self, tile: TileCoord) -> bool {
        self.passability.get(tile, || {
            #[cfg(test)]
            super::super::bridge::work::tile_read(tile);
            self.w.cached_tile_passable(tile)
        })
    }

    pub(super) fn crossable(&self, from: TileCoord, to: TileCoord) -> bool {
        self.edges
            .borrow_mut()
            .get(from, [to], |t| self.w.road_ground_step(from, t))[0]
    }

    /// A blocked step can ask about the same building three times in a
    /// row (free ground, existing road, water). Only reuse that lookup
    /// within this immutable poll. A bridge probe in the next poll must
    /// see any new foundation, even when the plan remembers old ground.
    pub(super) fn building_at(&self, tile: TileCoord) -> Option<EntityId> {
        if let Some((at, id)) = self.last_building.get()
            && at == tile
        {
            return id;
        }
        let id = self.w.building_at_for(self.player, tile);
        self.last_building.set(Some((tile, id)));
        id
    }

    /// Free open ground a road tile may be laid on.
    pub(super) fn free(&self, tile: TileCoord) -> bool {
        self.free_tiles.get(tile, || {
            !self.avoid.contains(&tile)
                && !self.gate_tiles.contains(&tile)
                && self.w.economy.provinces.contains(self.province, tile)
                && self.building_at(tile).is_none()
                && self.passable(tile)
        })
    }

    /// An own road, finished gate or bridge (a foundation too: re-planning
    /// must keep the span it already laid, not lay a parallel one).
    pub(super) fn existing(&self, tile: TileCoord) -> bool {
        self.existing_tiles.get(tile, || {
            self.w.economy.provinces.contains(self.province, tile)
                && self
                    .building_at(tile)
                    .and_then(|id| self.w.economy.buildings.get(&id))
                    .is_some_and(|b| {
                        b.player == self.player
                            && (b.kind == BuildingKind::Road
                                || b.kind == BuildingKind::Bridge
                                || b.kind.is_gate() && b.is_complete())
                    })
        })
    }

    /// Own roads, bridges and gates already joined to the castle become the
    /// goals: a route that reaches the standing network is connected. Every
    /// survey used to route each endpoint back to the castle wall afresh,
    /// which kept most late-game domains searching (asia-10: about 100
    /// endpoints a domain, a survey lasting most of its replan period).
    pub(super) fn seed_network(&mut self) {
        let joined =
            |view: &Self, tile: TileCoord| view.existing(tile) || view.gate_tiles.contains(&tile);
        let mut stack: Vec<TileCoord> = self
            .goals
            .iter()
            .copied()
            .filter(|&tile| joined(self, tile))
            .collect();
        if stack.is_empty() {
            return;
        }
        let mut network: BTreeSet<TileCoord> = stack.iter().copied().collect();
        while let Some(tile) = stack.pop() {
            let span = self.fixed.get(&tile).map(|&(bank, _)| bank);
            let neighbours = [(0, -1), (-1, 0), (1, 0), (0, 1)]
                .map(|(dx, dy)| TileCoord::new(tile.x + dx, tile.y + dy));
            let open = self
                .edges
                .get_mut()
                .get(tile, neighbours, |t| self.w.road_ground_step(tile, t));
            for next in neighbours
                .into_iter()
                .zip(open)
                .filter_map(|(next, open)| open.then_some(next))
                .chain(span)
            {
                if !network.contains(&next) && joined(self, next) {
                    network.insert(next);
                    stack.push(next);
                }
            }
        }
        self.goals = network;
        self.rooted = true;
    }

    pub(super) fn walkable(&self, tile: TileCoord) -> bool {
        self.free(tile) || self.existing(tile) || self.gate_tiles.contains(&tile)
    }

    pub(super) fn lay(&mut self, tile: TileCoord, tier: u8) {
        if self.free(tile) && self.roads.insert(tile) {
            self.out.push(Site::new(BuildingKind::Road, tile, tier));
            self.goals.insert(tile);
        } else if self.gate_tiles.contains(&tile) || self.existing(tile) {
            self.goals.insert(tile);
            // An unfinished road stays a deficit until it is complete.
            let unfinished = self
                .building_at(tile)
                .and_then(|id| self.w.economy.buildings.get(&id))
                .is_some_and(|b| b.kind == BuildingKind::Road && !b.is_complete());
            if unfinished && self.roads.insert(tile) {
                self.out.push(Site::new(BuildingKind::Road, tile, tier));
            }
        }
    }

    /// A bridge from bank `a` to bank `b`, checked once per pair.
    pub(super) fn bridgeable(&mut self, a: TileCoord, b: TileCoord) -> bool {
        // A second span near a laid or planned one is never wanted: cross by
        // that one and walk the bank.
        let near = |tile: TileCoord| {
            self.fixed
                .range(
                    TileCoord::new(tile.x - BRIDGE_SPACING, i32::MIN)
                        ..=TileCoord::new(tile.x + BRIDGE_SPACING, i32::MAX),
                )
                .any(|(&bank, _)| banks_crowd(tile, bank))
                || self.unroutable.iter().any(|&bank| banks_crowd(tile, bank))
        };
        if self.roads.contains(&a) || self.roads.contains(&b) || near(a) || near(b) {
            return false;
        }
        let (w, player, province) = (self.w, self.player, self.province);
        *self.bridge_ok.entry((a, b)).or_insert_with(|| {
            BridgeSpan::new(a, b).is_some_and(|span| w.works_bridge(province, span))
                && w.bridge_site_valid(player, a, b)
        })
    }
}
