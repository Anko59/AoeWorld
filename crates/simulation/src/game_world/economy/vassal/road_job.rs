//! Owned road planning state, resumed in bounded polls.
use super::super::placement::{distance_squared, perimeter};
use super::plan::{POLL_OPERATIONS, Site, TIER_ROAD};
use super::road_search::Search;
use super::roads::{Out, Reads, STUB, TIER_GATE_ROAD, View, center_of, footprint_of};
use super::*;
#[derive(Debug)]
pub(super) struct Network {
    pub(super) player: PlayerId,
    pub(super) province: Option<u64>,
    pub(super) avoid: BTreeSet<TileCoord>,
    pub(super) gate_tiles: BTreeSet<TileCoord>,
    /// All castle entrances until the first route selects one. Thereafter
    /// only tiles physically joined to that entrance.
    pub(super) goals: BTreeSet<TileCoord>,
    pub(super) rooted: bool,
    pub(super) out: Vec<Site>,
    pub(super) roads: BTreeSet<TileCoord>,
    /// Own bridges already laid (even as foundations), by bank: the route
    /// uses them as they are instead of planning a parallel span.
    pub(super) fixed: BTreeMap<TileCoord, (TileCoord, u32)>,
    /// Banks of own bridges the routes may not use (not wholly in the
    /// province): no second span goes up beside those either.
    pub(super) unroutable: Vec<TileCoord>,
    /// Spans already included in this plan, keyed by canonical bank order.
    pub(super) planned_spans: BTreeSet<(TileCoord, TileCoord)>,
    /// Ground a finished search flooded without reaching the network: no
    /// later endpoint of this plan can get through it either.
    pub(super) dead: BTreeSet<TileCoord>,
}

#[derive(Debug)]
struct Endpoint {
    node: TileRect,
    out: Out,
    tier: u8,
    center: TileCoord,
    nearest: u64,
}

pub(super) struct Planner {
    net: Network,
    /// `None` only while a poll has lent the answers to its view.
    reads: Option<Reads>,
    remaining: Vec<Endpoint>,
    tail: Vec<(TileCoord, u8, bool)>,
    tail_at: usize,
    search: Option<Search>,
    /// The standing network became the goals (first poll, on a worker).
    seeded: bool,
    trunk_slots: std::ops::Range<usize>,
    frontage: Vec<TileCoord>,
    frontage_at: usize,
    frontage_slots: std::ops::Range<usize>,
}
impl std::fmt::Debug for Planner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RoadPlanner")
    }
}
fn edge(r: TileRect, out: Out) -> Vec<TileCoord> {
    let c = center_of(r);
    perimeter(r)
        .into_iter()
        .filter(|t| {
            let side = (r.min.x..r.max.x).contains(&t.x) || (r.min.y..r.max.y).contains(&t.y);
            side && out.is_none_or(|o| (t.x - c.x) * o.0 + (t.y - c.y) * o.1 < 0)
        })
        .collect()
}
impl Planner {
    pub(super) fn new(
        w: &GameWorld,
        center: TileCoord,
        player: PlayerId,
        planned: &[Site],
        density: u8,
    ) -> Option<Self> {
        if density == 0 {
            return None;
        }
        #[cfg(test)]
        super::super::bridge::work::begin_plan();
        let castle = w
            .player_buildings_of(player, BuildingKind::Castle)
            .find(|b| b.footprint.contains(center))?;
        // Work points anywhere in the domain, not just inside the wall square.
        let reach = VASSAL_RADIUS;
        let province = w.economy.provinces.at(center);
        let in_domain = |r: TileRect| {
            let c = center_of(r);
            (c.x - center.x).abs() <= reach
                && (c.y - center.y).abs() <= reach
                && w.economy.provinces.contains(province, c)
        };
        // Include every gate and each distinct operating or planned work
        // and production site in the domain.
        let mut production: BTreeSet<_> = planned
            .iter()
            .filter(|s| {
                matches!(
                    s.kind,
                    BuildingKind::Barracks | BuildingKind::ArcheryRange | BuildingKind::Stable
                )
            })
            .map(footprint_of)
            .map(|r| (r.min, r.max))
            .collect();
        let mut stubs: Vec<(TileCoord, (i32, i32))> = Vec::new();
        let mut nodes: Vec<(TileRect, Out, u8)> = Vec::new();
        for gate in planned.iter().filter(|s| s.kind.is_gate()) {
            let rect = footprint_of(gate);
            let c = center_of(rect);
            // The wall's outward side is away from the castle along the gate's axis.
            let out = if gate.vertical {
                (if c.x < center.x { -1 } else { 1 }, 0)
            } else {
                (0, if c.y < center.y { -1 } else { 1 })
            };
            nodes.push((rect, Some(out), TIER_GATE_ROAD));
            stubs.push((c, out));
        }
        let mut standing: Vec<_> = [
            BuildingKind::TownCenter,
            BuildingKind::Mill,
            BuildingKind::LumberCamp,
            BuildingKind::MiningCamp,
            BuildingKind::Barracks,
            BuildingKind::ArcheryRange,
            BuildingKind::Stable,
            BuildingKind::SiegeWorkshop,
            BuildingKind::Monastery,
            BuildingKind::Dock,
        ]
        .into_iter()
        .flat_map(|k| w.player_buildings_of(player, k))
        .filter(|b| b.hp > 0 && b.is_complete() && in_domain(b.footprint))
        .map(|b| (b.id, b.footprint))
        .collect();
        standing
            .sort_unstable_by_key(|(id, rect)| (distance_squared(center, center_of(*rect)), *id));
        nodes.extend(
            production
                .iter()
                .map(|&(min, max)| (TileRect::new(min, max), None, TIER_ROAD)),
        );
        for (_, r) in standing {
            if production.insert((r.min, r.max)) {
                nodes.push((r, None, TIER_ROAD));
            }
        }
        // Footprints of every other planned building stay clear of roads.
        let avoid: BTreeSet<TileCoord> = planned
            .iter()
            .filter(|s| {
                !matches!(s.kind, BuildingKind::Road | BuildingKind::Bridge) && !s.kind.is_gate()
            })
            .flat_map(|s| {
                let r = footprint_of(s);
                (r.min.y..r.max.y)
                    .flat_map(move |y| (r.min.x..r.max.x).map(move |x| TileCoord::new(x, y)))
            })
            .collect();
        // Routes pass through planned gates (the Vassal builds them), but never
        // lay a road on one.
        let gate_tiles: BTreeSet<TileCoord> = planned
            .iter()
            .filter(|s| s.kind.is_gate())
            .flat_map(|s| {
                let r = footprint_of(s);
                (r.min.y..r.max.y)
                    .flat_map(move |y| (r.min.x..r.max.x).map(move |x| TileCoord::new(x, y)))
            })
            .collect();
        let (routable, unroutable): (Vec<_>, Vec<_>) = w
            .player_buildings_of(player, BuildingKind::Bridge)
            .filter(|b| b.hp > 0)
            .filter_map(|b| b.bridge_span)
            .partition(|&span| w.works_bridge(province, span));
        let net = Network {
            planned_spans: BTreeSet::new(),
            dead: BTreeSet::new(),
            player,
            province,
            avoid,
            gate_tiles,
            goals: edge(castle.footprint, None).into_iter().collect(),
            rooted: false,
            out: Vec::new(),
            roads: BTreeSet::new(),
            fixed: routable
                .into_iter()
                .flat_map(|span| {
                    let len = span.tiles().len() as u32;
                    [(span.from, (span.to, len)), (span.to, (span.from, len))]
                })
                .collect(),
            unroutable: unroutable
                .into_iter()
                .flat_map(|span| [span.from, span.to])
                .collect(),
        };
        let mut tail = Vec::new();
        let share = usize::from(density.min(50));
        let stub_count = (stubs.len() * share).div_ceil(50);
        for (c, (ox, oy)) in stubs.into_iter().take(stub_count) {
            for n in 1..1 + STUB {
                tail.push((
                    TileCoord::new(c.x + ox * n, c.y + oy * n),
                    TIER_GATE_ROAD,
                    false,
                ));
            }
        }
        // Most roads have long stood. Ask only the player's open sites,
        // restoring ID order after the spatial lookup.
        let mut unfinished: Vec<_> = w
            .economy
            .foundations
            .owned(player)
            .filter_map(|id| w.building(id))
            .filter(|b| b.kind == BuildingKind::Road && b.hp > 0 && in_domain(b.footprint))
            .map(|b| (b.id, b.footprint.min))
            .collect();
        unfinished.sort_unstable_by_key(|&(id, _)| id);
        tail.extend(
            unfinished
                .into_iter()
                .map(|(_, tile)| (tile, TIER_ROAD, true)),
        );
        // Slots describe the size of this domain's blueprint over the entire
        // survey. Polls still use the same work quantum at every density.
        let trunk_slots = 0..(nodes.len() * share).div_ceil(50);
        let frontage_slots = 0..usize::from(density.saturating_sub(50)) * nodes.len() / 20;
        let frontage = if frontage_slots.is_empty() {
            Vec::new()
        } else {
            nodes
                .iter()
                .filter(|(_, out, _)| out.is_none())
                .flat_map(|(rect, _, _)| perimeter(*rect))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect()
        };
        Some(Self {
            net,
            reads: Some(Reads::default()),
            trunk_slots,
            frontage,
            frontage_at: 0,
            frontage_slots,
            remaining: nodes
                .into_iter()
                .map(|(node, out, tier)| {
                    let node_center = center_of(node);
                    Endpoint {
                        node,
                        out,
                        tier,
                        center: node_center,
                        nearest: distance_squared(center, node_center),
                    }
                })
                .collect(),
            tail,
            tail_at: 0,
            search: None,
            seeded: false,
        })
    }
    /// Takes up to `operations` steps of the plan: the result once it is done.
    pub(super) fn poll(&mut self, w: &GameWorld, operations: usize) -> Option<Vec<Site>> {
        let mut view = View::new(w, &mut self.net, self.reads.take().unwrap_or_default());
        if let Some(search) = &mut self.search {
            search.begin_poll();
        }
        if !std::mem::replace(&mut self.seeded, true) {
            view.seed_network();
        }
        // A per-domain AI work quantum, not a match-wide admission/refusal cap.
        // Pops, traceback and output each consume one operation.
        let result = 'poll: {
            for _ in 0..operations {
                #[cfg(test)]
                super::super::bridge::work::operation();
                if let Some(search) = &mut self.search {
                    if let Some(joined) = search.step(&mut view) {
                        // Each join contributes one new centre to the ranking.
                        // Keep its distance instead of re-reading the growing
                        // list of connected buildings for every remaining endpoint.
                        if joined {
                            let joined_center = center_of(search.node);
                            for endpoint in &mut self.remaining {
                                endpoint.nearest = endpoint
                                    .nearest
                                    .min(distance_squared(endpoint.center, joined_center));
                            }
                        }
                        self.search = None;
                    }
                } else if let Some((index, _)) = self.trunk_slots.next().and_then(|_| {
                    self.remaining
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, e)| (e.tier, e.nearest, e.center.y, e.center.x))
                }) {
                    let Endpoint {
                        node, out, tier, ..
                    } = self.remaining.swap_remove(index);
                    let edge = edge(node, out);
                    let starts = edge
                        .iter()
                        .copied()
                        .filter(|t| !view.avoid.contains(t))
                        .collect::<Vec<_>>();
                    self.search = Some(Search::new(&view, &starts, node, tier));
                } else if let Some(&(tile, tier, unfinished)) = self.tail.get(self.tail_at) {
                    self.tail_at += 1;
                    if unfinished {
                        if view.roads.insert(tile) {
                            view.out.push(Site::new(BuildingKind::Road, tile, tier));
                        }
                    } else {
                        view.lay(tile, tier);
                    }
                } else if !self.frontage_slots.is_empty()
                    && self.frontage_at < self.frontage.len() * 4
                {
                    let tile = self.frontage[self.frontage_at % self.frontage.len()];
                    self.frontage_at += 1;
                    if !view.goals.contains(&tile)
                        && view.free(tile)
                        && [(0, -1), (-1, 0), (1, 0), (0, 1)]
                            .into_iter()
                            .any(|(dx, dy)| {
                                let neighbour = TileCoord::new(tile.x + dx, tile.y + dy);
                                view.goals.contains(&neighbour) && view.crossable(neighbour, tile)
                            })
                    {
                        view.lay(tile, TIER_GATE_ROAD);
                        let _ = self.frontage_slots.next();
                    }
                } else {
                    break 'poll Some(std::mem::take(&mut view.out));
                }
            }
            None
        };
        self.reads = Some(view.keep());
        result
    }
    pub(super) fn hash(&self, h: &mut blake3::Hasher) {
        // All collections below have canonical ordering. Search hashes its
        // mutation trace instead of iterating its lookup-only hash table.
        h.update(
            format!(
                "{:?}",
                (
                    &self.net,
                    &self.remaining,
                    &self.tail,
                    self.tail_at,
                    self.seeded,
                    &self.trunk_slots,
                    &self.frontage,
                    self.frontage_at,
                    &self.frontage_slots
                )
            )
            .as_bytes(),
        );
        if let Some(search) = &self.search {
            h.update(&[1]);
            search.hash(h);
        } else {
            h.update(&[0]);
        }
    }
}

impl GameWorld {
    /// The planning domains due this tick take their steps at once on
    /// workers (each reads the world, writes only its own planner); results
    /// land in domain order (#978: one after another they were 209M of R1's
    /// 1,453M main-thread instructions a tick once Vassals were uncapped).
    /// A domain plans on its own phase of the office period, with the steps
    /// of every tick of that period: the same road-search work per second,
    /// a period's share of the domains each tick.
    pub(super) fn advance_vassal_plans(&mut self) {
        let period = self.config.ticks(PASS_TICKS).max(1);
        let phase = self.tick.0 % period;
        let operations = POLL_OPERATIONS * period as usize;
        let active = self
            .economy
            .vassals
            .planning
            .iter()
            .copied()
            .filter(|id| u64::from(id.0) % period == phase)
            .filter(|id| {
                !self
                    .economy
                    .vassals
                    .domains
                    .get(id)
                    .is_some_and(|d| self.works_paused(d))
            })
            .collect::<Vec<_>>();
        let mut polls = active
            .into_iter()
            .map(|id| {
                let pending = self
                    .economy
                    .vassals
                    .domains
                    .get_mut(&id)
                    .and_then(|d| d.pending.take());
                (id, pending, None)
            })
            .collect::<Vec<_>>();
        {
            let world = &*self;
            crate::game_world::parallel::par_each_mut(&mut polls, |(_, pending, result)| {
                if let Some(pending) = pending {
                    *result = pending.poll(world, operations);
                }
            });
        }
        for (id, pending, result) in polls {
            let Some(pending) = pending else {
                self.economy.vassals.planning.remove(&id);
                continue;
            };
            if result.is_some()
                && self.economy.vassals.domains.get(&id).is_some_and(|d| {
                    !self.vision.human_seats.is_empty()
                        && !self.vision.human_seats.contains(&d.player)
                })
            {
                if let Some(domain) = self.economy.vassals.domains.get_mut(&id) {
                    domain.inspection = 0;
                }
                self.route_metrics.ai_plans += 1;
                self.route_metrics.ai_road_sites +=
                    result.as_ref().map_or(0, |sites| sites.len() as u64);
            }
            self.finish_vassal_poll(id, pending, result);
        }
    }
}

#[cfg(test)]
#[path = "../../tests/economy/vassal/planning/foundations.rs"]
mod tests;
