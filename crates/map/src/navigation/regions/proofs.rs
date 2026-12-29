//! Exact directed answers shared by walkers and contacts on the same regions.
use super::flood::{Flood, Node};
pub(super) use super::witness::{Proofs, Query, Reuse};
use super::{CHUNK, RegionGround, RegionReachability, Regions, label};
use aoe_core::TileCoord;

/// Work counters; `relabels` counts chunks whose classes changed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RegionStats {
    /// Kept answers (proofs, reaches, sparse closures) asked and still current.
    pub proof_hits: u64,
    /// Kept answers asked after an edit to a chunk their witness read.
    pub proof_stale: u64,
    /// Answers kept with their witness.
    pub proofs_kept: u64,
    /// Region floods run because no current answer was kept.
    pub proof_floods: u64,
    /// Route refusal verdicts asked; of them current, stale; and kept.
    pub refusal_asked: u64,
    pub refusal_hits: u64,
    pub refusal_stale: u64,
    pub refusals_kept: u64,
    /// Hits on kept answers (proofs; refusals) that an edit elsewhere since
    /// they were last asked would have dropped under one global generation.
    pub proof_survived: u64,
    pub refusal_survived: u64,
    /// Ground or gate edits, and the chunks they stamped.
    pub edits: u64,
    pub edited_chunks: u64,
    pub builds: u64,
    pub relabels: u64,
    pub unchanged: u64,
    pub super_rebuilds: u64,
    pub global_rebuilds: u64,
    /// Region nodes a connectivity search expanded.
    pub searched: u64,
    /// Tiles a lazy frontier search examined as candidates.
    pub frontier_cells: u64,
}

impl Regions {
    pub fn stats(&self) -> RegionStats {
        let counts = self.proofs.counts;
        RegionStats {
            proof_hits: counts.hits,
            proof_stale: counts.stale,
            proofs_kept: counts.kept,
            proof_floods: counts.floods,
            refusal_asked: counts.refusal_asked,
            refusal_hits: counts.refusal_hits,
            refusal_stale: counts.refusal_stale,
            refusals_kept: counts.refusals_kept,
            proof_survived: counts.survived,
            refusal_survived: counts.refusal_survived,
            ..self.stats
        }
    }

    pub(super) fn current_lazy_node(&self, tile: TileCoord) -> Option<Node> {
        let chunk = self.chunk_of(tile)?;
        if self.pending_dirty.contains(&chunk) {
            return None;
        }
        let label = self.pending.get(&chunk)?.labels.at(label::index(tile));
        (label != 0).then_some((chunk, label))
    }

    pub(super) fn current_query(
        &self,
        player: u32,
        from: TileCoord,
        to: TileCoord,
    ) -> Option<Query> {
        Some(Query(
            player,
            self.current_lazy_node(from)?,
            self.current_lazy_node(to)?,
        ))
    }

    /// `flood`'s verdict on `query`, read from and kept in the proofs of
    /// today's ground (#978: 68% of Eurasia's steady floods repeated one
    /// since the last ground edit). A finished flood is exact; `reuse` says
    /// which kept verdict may stand for this flood without changing anything
    /// else it would have done.
    pub(super) fn proved(
        &mut self,
        ground: &dyn super::RegionGround,
        query: Query,
        reuse: Reuse,
        flood: impl FnOnce(&mut Self) -> Flood,
    ) -> Option<bool> {
        let kept = match reuse {
            Reuse::Any => self.known_reach(query).map(Some),
            Reuse::Within(limit) => self
                .proofs
                .get_steps(query)
                // A ray between other endpoints in these regions says
                // nothing about the flood's cost for this bounded query.
                .filter(|&(_, steps)| steps != u32::MAX)
                .map(|(answer, steps)| (steps <= limit).then_some(answer)),
            Reuse::Reachable => self
                .known_reach(query)
                .filter(|&reachable| reachable)
                .map(Some),
        };
        if let Some(answer) = kept {
            return answer;
        }
        if let Reuse::Within(limit) = reuse
            && self.proofs.exhausted(query, limit)
        {
            return None;
        }
        self.proofs.counts.floods += 1;
        let flood = flood(self);
        if let Reuse::Within(limit) = reuse
            && flood.answer.is_none()
            && flood.steps == limit
            && ground.available()
        {
            self.proofs.exhaust(query, limit, flood.read);
            return None;
        }
        if let Some(reachable) = flood.answer
            && ground.available()
        {
            let witness = self.proofs.stamps.witness(flood.read);
            self.proofs.insert(query, reachable, flood.steps, witness);
        }
        flood.answer
    }

    pub(super) fn known_reach(&mut self, query: Query) -> Option<bool> {
        let Query(player, from, to) = query;
        if from == to {
            let gate = self.pending[&from.0].gates[usize::from(from.1) - 1];
            return Some(!self.locked(gate));
        }
        if let Some(at) = self.proofs.current_sparse(player, from) {
            return Some(
                self.proofs.sparse[at]
                    .chunks
                    .get(&to.0)
                    .is_some_and(|labels| labels.contains(&to.1)),
            );
        }
        self.proofs.get(query)
    }
}

impl Regions {
    /// A bounded optional certificate. Exhaustion is unknown, never a proof
    /// of disconnection. The node allowance counts cached labels too, so
    /// warming changes cost but cannot change the returned verdict.
    pub fn reachable_bounded(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        to: TileCoord,
        limit: u32,
    ) -> RegionReachability {
        if limit == 0 {
            return RegionReachability::Unknown;
        }
        if self
            .current_query(player, from, to)
            .and_then(|query| self.proofs.get_steps(query))
            .is_some_and(|(reachable, steps)| !reachable && steps <= limit)
        {
            return RegionReachability::Unreachable;
        }
        let distance = (i64::from(from.x) - i64::from(to.x))
            .abs()
            .max((i64::from(from.y) - i64::from(to.y)).abs());
        if distance <= i64::from(limit) * i64::from(CHUNK)
            && self.clear_ray(ground, player, from, to)
        {
            return RegionReachability::Straight;
        }
        match self.lazy_reachable_bounded(ground, player, from, to, limit) {
            None => RegionReachability::Unknown,
            Some(false) => RegionReachability::Unreachable,
            Some(true) => RegionReachability::Connected,
        }
    }

    /// Retain a failed route's region verdict only when today's directed
    /// graph proves it, either way, with the chunks the proof read. A route
    /// may also fail at a refined endpoint or after exhausting its work
    /// allowance; neither establishes disconnection, and a bounded check that
    /// ran out is not kept at all.
    pub fn remember_failed_route(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        to: TileCoord,
        limit: u32,
    ) {
        let Some(start) = self.lazy_node(ground, from) else {
            return;
        };
        let Some(goal) = self.lazy_node(ground, to) else {
            return;
        };
        let query = Query(player, start, goal);
        if self.proofs.refusal(query).is_none()
            && let Some(reachable) = self.lazy_reachable_bounded(ground, player, from, to, limit)
            && ground.available()
            && let Some(witness) = self.proofs.witness_of(query)
        {
            self.proofs.keep_refusal(query, !reachable, witness);
        }
    }

    /// Transfer a current atlas proof to the directed region pair. A player
    /// can reach any other tile in either ordinary local label using only
    /// its reversible edges. Gate endpoints use the player-specific proof.
    pub fn remember_certified_disconnection(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        planner: &super::super::RoutePlanner,
        overlay: &crate::ResourceOverlay,
    ) -> bool {
        let Some(from) = planner.certified_disconnection(overlay) else {
            return false;
        };
        let to = planner.destination();
        let Some(start) = self.lazy_node(ground, from) else {
            return false;
        };
        let Some(goal) = self.lazy_node(ground, to) else {
            return false;
        };
        if start == goal
            || [start, goal]
                .into_iter()
                .any(|(chunk, label)| self.pending[&chunk].gates[usize::from(label) - 1].is_some())
            || !ground.available()
        {
            return false;
        }
        // The atlas proved it on map-wide components: any edit voids it.
        let witness = self.proofs.stamps.whole();
        self.proofs
            .keep_refusal(Query(player, start, goal), true, witness);
        true
    }

    /// The remembered disconnection is shared by every walker in the same
    /// start region. A destination beside reachable ground still gets its
    /// endpoint refinement, so check its immediate neighbours only.
    pub fn cached_route_refusal(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        to: TileCoord,
        limit: u32,
    ) -> bool {
        !self.proofs.refusals.is_empty()
            && self
                .current_query(player, from, to)
                .is_some_and(|query| self.proofs.refusal(query) == Some(true))
            && !self.may_reach_beside(ground, player, from, to, limit)
    }

    /// Once the target is proved disconnected, a substitute contact can use
    /// one of its eight neighbours. They have smaller squared
    /// distance than any other tile. An unknown neighbour leaves refinement
    /// available, as does a reachable one.
    pub fn may_reach_beside(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        to: TileCoord,
        limit: u32,
    ) -> bool {
        let disconnected = self.lazy_node(ground, to);
        label::NEIGHBOURS.into_iter().any(|(dx, dy)| {
            let beside = TileCoord::new(to.x.saturating_add(dx), to.y.saturating_add(dy));
            let Some(node) = self.lazy_node(ground, beside) else {
                return false;
            };
            Some(node) != disconnected
                && self.pending[&node.0].gates[usize::from(node.1) - 1].is_none()
                && self.lazy_reachable_bounded(ground, player, from, beside, limit) != Some(false)
        })
    }
}
